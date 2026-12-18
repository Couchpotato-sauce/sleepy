//! Drops the server dropdown's **Server Boost** and **Server Tag** items from the list.
//!
//! The server dropdown builds its `Vec<Option<ServerMenuItem>>` in the list builder
//! (variant `0`, discriminant `0x8000_0000_0000_0000`, unit/no-drop; `None`
//! separators use `u64::MAX`). Its renderer (`0x10c2f29c`) only runs the host
//! item-visibility predicate `0x10466136` when `0x1046616a` reports a
//! workspace filter, which returns `false` on stock desktop builds, so the
//! predicate hook alone is never reached for the server dropdown.
//!
//! We hook the single list builder `0x10c8a078` directly to strip variant `0`
//! and any orphaned separators in place whenever `declutter.serverBoost` is on,
//! and keep the `0x10466136` predicate hook as defense-in-depth for any host
//! filter path or sibling caller (`0xc73bbe9`).

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{
   OnceLock,
   atomic::{AtomicUsize, Ordering},
};

use phoenix_hook::image::Image;

use crate::config;

type PredicateFn = unsafe extern "C" fn(*const u8, usize, *mut u8) -> u8;
type BuilderFn = unsafe extern "C" fn(*mut u8, *const u8, u64, u64) -> *mut u8;

static ORIGINAL_PREDICATE: OnceLock<PredicateFn> = OnceLock::new();
static ORIGINAL_BUILDER: OnceLock<BuilderFn> = OnceLock::new();

const PREDICATE: usize = 0x11D8_29CA;
const PREDICATE_END: usize = 0x11D8_29FE;
const PREDICATE_PROLOGUE: [u8; 14] = [
   0x41, 0x57, 0x41, 0x56, 0x53, 0x48, 0x89, 0xD3, 0x49, 0x89, 0xF6, 0x49, 0x89, 0xFF,
];
const BOOST_ID: &[u8] = b"guild-header-popout-premium-subscribe";
const TAG_ID: &[u8] = b"guild-header-popout-guild-tag";

const BUILDER: usize = 0x1002_DA13;
const BUILDER_END: usize = 0x1002_EFF4;
const BUILDER_GOT: usize = 0x1B6C_6F40;
/// `push rbp; push r15; push r14; push r13; push r12; push rbx; sub rsp, 0x1a8`
const BUILDER_PROLOGUE: [u8; 17] = [
   0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x53, 0x48, 0x81, 0xEC, 0xA8, 0x01, 0x00,
   0x00,
];
/// Variant `0` (`PremiumSubscribe`) push at `0x10c8a4e0`:
/// `movabs rcx, 0x8000_0000_0000_0015; add rcx, -0x15; mov [rax], rcx`
const BUILDER_BOOST_ANCHOR_RVA: usize = 0x1002_DE7B;
const BUILDER_BOOST_ANCHOR: [u8; 17] = [
   0x48, 0xB9, 0x15, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x48, 0x83, 0xC1, 0xEB, 0x48, 0x89,
   0x08,
];
/// `Drop::drop` for `ServerMenuItem` (`0x10bcd565..0x10bcd5c1`): variant 0
/// dispatches through jump table `0x4202bc8` to `0x10bcd586` (`ret`).
const ITEM_DROP: (usize, usize) = (0x0FF7_FA76, 0x0FF7_FAD2);
const ITEM_DROP_UNIT_RET_RVA: usize = 0x0FF7_FA97;
/// `Drop::drop` for the `GuildTag` variant (`1`), which carries two owned
/// optional strings. Skipping it must drop the payload to avoid a leak.
const TAG_ITEM_DROP: (usize, usize) = (0x0FF7_9DDF, 0x0FF7_9E31);
const TAG_ITEM_DROP_PROLOGUE: [u8; 7] = [0x41, 0x56, 0x53, 0x50, 0x48, 0x89, 0xFB];

/// `Option<ServerMenuItem>` layout on the desktop target.
const ITEM_STRIDE: usize = 0x38;
const VARIANT_PREMIUM_SUBSCRIBE: u64 = 0x8000_0000_0000_0000;
const VARIANT_HIGH_BIT: u64 = 0x8000_0000_0000_0000;
const VARIANT_GUILD_TAG: u64 = 0x8000_0000_0000_0001;
const NONE_SEPARATOR: u64 = u64::MAX;
const MAX_MENU_ITEMS: usize = 256;

static TAG_DROP_FN: AtomicUsize = AtomicUsize::new(0);

/// `Vec<Option<ServerMenuItem>>` field order verified in `0x10c8a4f7..0x10c8a505`
/// and caller `0x10c2f377..0x10c2f38b`: `(cap, ptr, len)`.
#[repr(C)]
struct RawItemVec {
   cap: usize,
   ptr: *mut u8,
   len: usize,
}

fn is_boost_item(id: &[u8]) -> bool {
   id == BOOST_ID
}

fn is_guild_tag_item(id: &[u8]) -> bool {
   id == TAG_ID
}

/// The desktop enum encodes variants `0` and `2..=26` with the top bit set and
/// keeps variant `1` (`GuildTag`, which carries the optional tag strings) as a
/// plain low value, so its first word has the top bit clear.
fn is_guild_tag_tag(tag: u64) -> bool {
   tag & VARIANT_HIGH_BIT == 0 || tag == VARIANT_GUILD_TAG
}

fn canonical_ptr(addr: usize) -> bool {
   addr >= 0x10000 && addr >> 47 == 0
}

fn verify_builder(image: &Image<'_>) -> Option<usize> {
   if image.pointer_width != 8 || !phoenix_sigs::desktop::is_target(image) {
      return None;
   }
   let base = image.segments.iter().map(|segment| segment.addr).min()?;
   let func = base.checked_add(BUILDER)?;
   let end = base.checked_add(BUILDER_END)?;
   let got = base.checked_add(BUILDER_GOT)?;
   let anchor = base.checked_add(BUILDER_BOOST_ANCHOR_RVA)?;
   let drop_start = base.checked_add(ITEM_DROP.0)?;
   let drop_end = base.checked_add(ITEM_DROP.1)?;
   let drop_ret = base.checked_add(ITEM_DROP_UNIT_RET_RVA)?;
   let tag_drop = base.checked_add(TAG_ITEM_DROP.0)?;
   let tag_drop_end = base.checked_add(TAG_ITEM_DROP.1)?;
   if !image.is_code(func)
      || !image.is_function(func)
      || image.function_bounds(func) != Some((func, end))
      || image.read_usize(got) != Some(func)
      || image.read(func, BUILDER_PROLOGUE.len()) != Some(&BUILDER_PROLOGUE[..])
      || image.read(anchor, BUILDER_BOOST_ANCHOR.len()) != Some(&BUILDER_BOOST_ANCHOR[..])
      || image.function_bounds(drop_start) != Some((drop_start, drop_end))
      || image.read(drop_ret, 1) != Some(&[0xC3][..])
      || image.function_bounds(tag_drop) != Some((tag_drop, tag_drop_end))
      || image.read(tag_drop, TAG_ITEM_DROP_PROLOGUE.len()) != Some(&TAG_ITEM_DROP_PROLOGUE[..])
   {
      return None;
   }
   // SAFETY: the entry bytes and function bounds checked above match the
   // variant drop thunk for this exact build.
   let drop_fn = unsafe { std::mem::transmute::<usize, unsafe extern "C" fn(*mut u8)>(tag_drop) };
   TAG_DROP_FN.store(drop_fn as usize, Ordering::Release);
   Some(func)
}

fn verify_predicate(image: &Image<'_>) -> Option<usize> {
   if image.pointer_width != 8 || !phoenix_sigs::desktop::is_target(image) {
      return None;
   }
   let base = image.segments.iter().map(|segment| segment.addr).min()?;
   let func = base.checked_add(PREDICATE)?;
   let end = base.checked_add(PREDICATE_END)?;
   if !image.is_code(func)
      || !image.is_function(func)
      || image.function_bounds(func) != Some((func, end))
      || image.read(func, PREDICATE_PROLOGUE.len()) != Some(&PREDICATE_PROLOGUE[..])
   {
      return None;
   }
   Some(func)
}

pub fn install(image: &Image<'static>) {
   install_builder(image);
   install_predicate(image);
}

fn install_builder(image: &Image<'static>) {
   let Some(func) = verify_builder(image) else {
      log::warn!("server menu: item list builder changed; leaving list builder stock");
      return;
   };
   let prologue =
      phoenix_hook::pattern::Pattern::new("55 41 57 41 56 41 55 41 54 53 48 81 EC A8 01 00 00");
   // SAFETY: constructor time, before Discord's threads. The exact target
   // build, GOT slot, function bounds, prologue, variant-0 push and unit-drop
   // anchors were checked above, and the trampoline is published before patch.
   let hooked = unsafe {
      image.hook_entry_with(
         func,
         prologue,
         BUILDER_PROLOGUE.len(),
         builder_detour as *const () as usize,
         |trampoline| {
            // SAFETY: the trampoline replays the displaced 17-byte prologue.
            let original = std::mem::transmute::<usize, BuilderFn>(trampoline);
            let _ = ORIGINAL_BUILDER.set(original);
         },
      )
   };
   match hooked {
      Ok(_) => {
         log::info!("server menu: Server Boost and Server Tag stripped at list builder @ {func:#x}");
      },
      Err(err) => log::warn!("server menu: list builder hook failed: {err}"),
   }
}

fn install_predicate(image: &Image<'static>) {
   let Some(func) = verify_predicate(image) else {
      log::warn!("server menu: boost item predicate changed; leaving predicate stock");
      return;
   };
   let prologue = phoenix_hook::pattern::Pattern::new("41 57 41 56 53 48 89 D3 49 89 F6 49 89 FF");
   // SAFETY: constructor time, before Discord's threads. The exact target
   // predicate bounds and entry bytes were checked above, and the trampoline
   // is published before the entry patch.
   let hooked = unsafe {
      image.hook_entry_with(
         func,
         prologue,
         PREDICATE_PROLOGUE.len(),
         predicate_detour as *const () as usize,
         |trampoline| {
            // SAFETY: the trampoline replays the displaced prologue.
            let original = std::mem::transmute::<usize, PredicateFn>(trampoline);
            let _ = ORIGINAL_PREDICATE.set(original);
         },
      )
   };
   match hooked {
      Ok(_) => log::info!("server menu: boost and tag item predicate hooked @ {func:#x}"),
      Err(err) => log::warn!("server menu: predicate hook failed: {err}"),
   }
}

/// Removes hidden menu variants in place and cleans up any leading,
/// consecutive or trailing `NONE_SEPARATOR` entries left behind.
///
/// # Safety
/// `buf` must point to `len` initialized `ITEM_STRIDE`-byte slots aligned to 8.
unsafe fn filter_hidden_items(buf: *mut u8, len: usize, hide_boost: bool, hide_tag: bool) -> usize {
   if !hide_boost && !hide_tag {
      return len;
   }
   let mut has_hidden = false;
   for idx in 0..len {
      // SAFETY: `idx < len`, aligned to 8 (`ITEM_STRIDE = 0x38`).
      let tag = unsafe { buf.add(idx * ITEM_STRIDE).cast::<u64>().read() };
      if (hide_boost && tag == VARIANT_PREMIUM_SUBSCRIBE) || (hide_tag && is_guild_tag_tag(tag)) {
         has_hidden = true;
         break;
      }
   }
   if !has_hidden {
      return len;
   }

   let drop_fn = if hide_tag {
      let raw = TAG_DROP_FN.load(Ordering::Acquire);
      if raw == 0 {
         None
      } else {
         // SAFETY: the install verified this address as the variant drop.
         Some(unsafe { std::mem::transmute::<usize, unsafe extern "C" fn(*mut u8)>(raw) })
      }
   } else {
      None
   };

   let mut write = 0usize;
   let mut last_was_separator = false;
   for read in 0..len {
      // SAFETY: `read < len`, slot is initialized and 8-byte aligned.
      let src = unsafe { buf.add(read * ITEM_STRIDE) };
      // SAFETY: first 8 bytes of each slot hold the discriminant.
      let tag = unsafe { src.cast::<u64>().read() };
      let skip_boost = hide_boost && tag == VARIANT_PREMIUM_SUBSCRIBE;
      let skip_tag = hide_tag && is_guild_tag_tag(tag);
      if skip_boost || skip_tag {
         if skip_tag && let Some(drop) = drop_fn {
            // SAFETY: the skipped slot owns the variant payload; dropping it
            // once before the slot is overwritten keeps the menu off the leak.
            unsafe { drop(src) };
         }
         continue;
      }
      if tag == NONE_SEPARATOR {
         if write == 0 || last_was_separator {
            continue;
         }
         last_was_separator = true;
      } else {
         last_was_separator = false;
      }
      if write != read {
         // SAFETY: `write < read < len`; moving a Rust enum bitwise leaves the
         // skipped unit/None slot overwritten without dropping live payloads
         // (any hidden payload was dropped above).
         unsafe {
            let dst = buf.add(write * ITEM_STRIDE);
            std::ptr::copy(src, dst, ITEM_STRIDE);
         }
      }
      write += 1;
   }
   while write > 0 {
      // SAFETY: `write - 1 < len`, slot holds a kept element.
      let tail_tag = unsafe { buf.add((write - 1) * ITEM_STRIDE).cast::<u64>().read() };
      if tail_tag == NONE_SEPARATOR {
         write -= 1;
      } else {
         break;
      }
   }
   write
}

unsafe extern "C" fn builder_detour(
   out: *mut u8,
   store: *const u8,
   guild_id: u64,
   user_id: u64,
) -> *mut u8 {
   let original = *ORIGINAL_BUILDER.wait();
   // SAFETY: forwards the builder's exact System V ABI arguments.
   let ret = unsafe { original(out, store, guild_id, user_id) };
   let _ = catch_unwind(AssertUnwindSafe(|| {
      let flags = config::flags();
      if !flags.server_boost && !flags.server_tags {
         return;
      }
      let out_addr = out as usize;
      if out.is_null() || !canonical_ptr(out_addr) || !out_addr.is_multiple_of(8) {
         return;
      }
      // SAFETY: `original` initialized `Vec<Option<ServerMenuItem>>` at `out`.
      let vec = unsafe { &mut *out.cast::<RawItemVec>() };
      let ptr_addr = vec.ptr as usize;
      if vec.len == 0
         || vec.len > vec.cap
         || vec.len > MAX_MENU_ITEMS
         || vec.ptr.is_null()
         || !canonical_ptr(ptr_addr)
         || !ptr_addr.is_multiple_of(8)
      {
         return;
      }
      // SAFETY: `vec.ptr` owns `vec.len` initialized `ITEM_STRIDE`-byte slots.
      vec.len =
         unsafe { filter_hidden_items(vec.ptr, vec.len, flags.server_boost, flags.server_tags) };
   }));
   ret
}

unsafe extern "C" fn predicate_detour(id: *const u8, len: usize, ctx: *mut u8) -> u8 {
   let skip = catch_unwind(AssertUnwindSafe(|| {
      let flags = config::flags();
      if id.is_null() || !canonical_ptr(id as usize) || len == 0 {
         return false;
      }
      let boost = flags.server_boost && len == BOOST_ID.len();
      let tag = flags.server_tags && len == TAG_ID.len();
      if !boost && !tag {
         return false;
      }
      // SAFETY: the predicate's id slice is live for this call.
      let bytes = unsafe { std::slice::from_raw_parts(id, len) };
      (boost && is_boost_item(bytes)) || (tag && is_guild_tag_item(bytes))
   }))
   .unwrap_or(false);
   if skip {
      return 1;
   }
   let original = *ORIGINAL_PREDICATE.wait();
   // SAFETY: forwards the predicate's own arguments to the original.
   unsafe { original(id, len, ctx) }
}

#[cfg(test)]
mod tests {
   use super::{
      BOOST_ID, ITEM_STRIDE, NONE_SEPARATOR, TAG_ID, VARIANT_PREMIUM_SUBSCRIBE,
      filter_hidden_items, is_boost_item, is_guild_tag_item, is_guild_tag_tag,
   };

   fn pack_items(tags: &[u64]) -> Vec<u8> {
      let mut buf = vec![0u8; tags.len() * ITEM_STRIDE];
      for (idx, &tag) in tags.iter().enumerate() {
         let slot = &mut buf[idx * ITEM_STRIDE..(idx + 1) * ITEM_STRIDE];
         slot[..8].copy_from_slice(&tag.to_le_bytes());
         // Sentinel payload byte to ensure surviving items move intact.
         slot[8] = (idx as u8).wrapping_add(1);
      }
      buf
   }

   fn unpack_tags_and_sentinels(buf: &[u8], len: usize) -> Vec<(u64, u8)> {
      (0..len)
         .map(|idx| {
            let slot = &buf[idx * ITEM_STRIDE..(idx + 1) * ITEM_STRIDE];
            let tag = u64::from_le_bytes(slot[..8].try_into().unwrap());
            (tag, slot[8])
         })
         .collect()
   }

   #[test]
   fn hides_only_the_server_boost_menu_id() {
      assert!(is_boost_item(BOOST_ID));
      assert!(!is_boost_item(b"guild-header-popout-copy-server-info"));
      assert!(!is_boost_item(b"guild-header-popout-invite-people"));
      assert!(!is_boost_item(
         b"guild-header-popout-premium-subscribe-extra"
      ));
      assert!(!is_boost_item(b"premium-subscribe"));
      assert!(is_guild_tag_item(TAG_ID));
      assert!(!is_guild_tag_item(b"guild-header-popout-invite-people"));
      assert!(is_guild_tag_tag(0x8000_0000_0000_0001));
      assert!(is_guild_tag_tag(0x42));
      assert!(!is_guild_tag_tag(VARIANT_PREMIUM_SUBSCRIBE));
      assert!(!is_guild_tag_tag(NONE_SEPARATOR));
   }

   #[test]
   fn strips_boost_and_orphaned_leading_separator() {
      let invite = 0x8000_0000_0000_0002;
      let copy = 0x8000_0000_0000_001A;
      let mut buf = pack_items(&[
         VARIANT_PREMIUM_SUBSCRIBE,
         NONE_SEPARATOR,
         invite,
         NONE_SEPARATOR,
         copy,
      ]);
      // SAFETY: `buf` is aligned to at least 1 byte; allocate aligned u64 words.
      let mut aligned = vec![0u64; buf.len() / 8];
      // SAFETY: copying packed bytes into identically sized aligned u64 storage.
      unsafe {
         std::ptr::copy_nonoverlapping(buf.as_ptr(), aligned.as_mut_ptr().cast::<u8>(), buf.len());
      }
      // SAFETY: `aligned` holds 5 initialized `ITEM_STRIDE`-byte slots aligned to 8.
      let kept = unsafe { filter_hidden_items(aligned.as_mut_ptr().cast::<u8>(), 5, true, false) };
      // SAFETY: reading back the packed bytes from aligned storage.
      unsafe {
         std::ptr::copy_nonoverlapping(aligned.as_ptr().cast::<u8>(), buf.as_mut_ptr(), buf.len());
      }
      assert_eq!(kept, 3);
      assert_eq!(
         unpack_tags_and_sentinels(&buf, kept),
         vec![(invite, 3), (NONE_SEPARATOR, 4), (copy, 5)]
      );
   }

   #[test]
   fn strips_boost_between_separators_without_doubling_dividers() {
      let guild_tag = 0x8000_0000_0000_0001;
      let invite = 0x8000_0000_0000_0002;
      let tags = [
         guild_tag,
         NONE_SEPARATOR,
         VARIANT_PREMIUM_SUBSCRIBE,
         NONE_SEPARATOR,
         invite,
         NONE_SEPARATOR,
      ];
      let mut aligned = vec![0u64; tags.len() * (ITEM_STRIDE / 8)];
      let raw = pack_items(&tags);
      // SAFETY: copying packed bytes into identically sized aligned u64 storage.
      unsafe {
         std::ptr::copy_nonoverlapping(raw.as_ptr(), aligned.as_mut_ptr().cast::<u8>(), raw.len());
      }
      // SAFETY: `aligned` holds 6 initialized `ITEM_STRIDE`-byte slots aligned to 8.
      let kept =
         unsafe { filter_hidden_items(aligned.as_mut_ptr().cast::<u8>(), tags.len(), true, false) };
      let mut out = vec![0u8; raw.len()];
      // SAFETY: copying packed bytes back for inspection.
      unsafe {
         std::ptr::copy_nonoverlapping(aligned.as_ptr().cast::<u8>(), out.as_mut_ptr(), out.len());
      }
      assert_eq!(kept, 3);
      assert_eq!(
         unpack_tags_and_sentinels(&out, kept),
         vec![(guild_tag, 1), (NONE_SEPARATOR, 2), (invite, 5)]
      );
   }

   #[test]
   fn leaves_menu_untouched_when_boost_is_absent() {
      let invite = 0x8000_0000_0000_0002;
      let copy = 0x8000_0000_0000_001A;
      let tags = [NONE_SEPARATOR, invite, NONE_SEPARATOR, copy];
      let raw = pack_items(&tags);
      let mut aligned = vec![0u64; tags.len() * (ITEM_STRIDE / 8)];
      // SAFETY: copying packed bytes into identically sized aligned u64 storage.
      unsafe {
         std::ptr::copy_nonoverlapping(raw.as_ptr(), aligned.as_mut_ptr().cast::<u8>(), raw.len());
      }
      // SAFETY: `aligned` holds 4 initialized `ITEM_STRIDE`-byte slots aligned to 8.
      let kept =
         unsafe { filter_hidden_items(aligned.as_mut_ptr().cast::<u8>(), tags.len(), true, false) };
      assert_eq!(kept, 4);
   }

   #[test]
   fn strips_guild_tag_variant_and_orphaned_separators() {
      let tag_variant = 0x0000_0000_0000_0042;
      let invite = 0x8000_0000_0000_0002;
      let copy = 0x8000_0000_0000_001A;
      let tags = [
         NONE_SEPARATOR,
         tag_variant,
         NONE_SEPARATOR,
         VARIANT_PREMIUM_SUBSCRIBE,
         NONE_SEPARATOR,
         invite,
         NONE_SEPARATOR,
         copy,
      ];
      let raw = pack_items(&tags);
      let mut aligned = vec![0u64; tags.len() * (ITEM_STRIDE / 8)];
      // SAFETY: copying packed bytes into identically sized aligned u64 storage.
      unsafe {
         std::ptr::copy_nonoverlapping(raw.as_ptr(), aligned.as_mut_ptr().cast::<u8>(), raw.len());
      }
      // SAFETY: `aligned` holds initialized `ITEM_STRIDE`-byte slots aligned to 8.
      let kept =
         unsafe { filter_hidden_items(aligned.as_mut_ptr().cast::<u8>(), tags.len(), true, true) };
      let mut out = vec![0u8; raw.len()];
      // SAFETY: copying packed bytes back for inspection.
      unsafe {
         std::ptr::copy_nonoverlapping(aligned.as_ptr().cast::<u8>(), out.as_mut_ptr(), out.len());
      }
      assert_eq!(kept, 3);
      assert_eq!(
         unpack_tags_and_sentinels(&out, kept),
         vec![(invite, 6), (NONE_SEPARATOR, 7), (copy, 8)]
      );
   }

   #[cfg(feature = "file-bench")]
   #[test]
   fn real_elf_verifies_builder_and_predicate_and_rejects_drift() {
      use super::{
         BUILDER, BUILDER_BOOST_ANCHOR_RVA, BUILDER_GOT, BUILDER_PROLOGUE, ITEM_DROP_UNIT_RET_RVA,
         PREDICATE, PREDICATE_PROLOGUE, verify_builder, verify_predicate,
      };
      use phoenix_hook::image::Image;

      fn flip(image: &mut Image<'_>, at: usize) {
         let segment = image.segments.iter_mut().find(|s| s.contains(at)).unwrap();
         segment.bytes.owned_mut().unwrap()[at - segment.addr] ^= 1;
      }

      let Some(path) = std::env::var_os("SLEEPY_LOCATOR_BENCH") else {
         return;
      };
      let data = std::fs::read(&path).unwrap();
      let mut image = phoenix_sigs::file::BinaryFile::parse(path.to_str().unwrap(), &data)
         .unwrap()
         .image;
      assert_eq!(verify_builder(&image), Some(BUILDER));
      assert_eq!(verify_predicate(&image), Some(PREDICATE));
      assert!(phoenix_hook::x86::relocatable(&BUILDER_PROLOGUE, BUILDER));
      assert!(phoenix_hook::x86::relocatable(
         &PREDICATE_PROLOGUE,
         PREDICATE
      ));
      for at in [
         BUILDER,
         BUILDER_GOT,
         BUILDER_BOOST_ANCHOR_RVA,
         ITEM_DROP_UNIT_RET_RVA,
         super::TAG_ITEM_DROP.0,
      ] {
         flip(&mut image, at);
         assert!(
            verify_builder(&image).is_none(),
            "accepted drift at {at:#x}"
         );
         flip(&mut image, at);
      }
      flip(&mut image, PREDICATE);
      assert!(verify_predicate(&image).is_none());
      flip(&mut image, PREDICATE);

      const BIAS: usize = 0x5555_0000_0000;
      let seg = image
         .segments
         .iter_mut()
         .find(|s| s.contains(BUILDER_GOT))
         .unwrap();
      let offset = BUILDER_GOT - seg.addr;
      seg.bytes.owned_mut().unwrap()[offset..offset + 8]
         .copy_from_slice(&(BUILDER + BIAS).to_le_bytes());
      for seg in &mut image.segments {
         seg.addr += BIAS;
      }
      image.eh_frame_hdr = image.eh_frame_hdr.map(|addr| addr + BIAS);
      assert_eq!(verify_builder(&image), Some(BIAS + BUILDER));
      assert_eq!(verify_predicate(&image), Some(BIAS + PREDICATE));

      image.build_id = None;
      assert!(verify_builder(&image).is_none());
      assert!(verify_predicate(&image).is_none());
   }
}
