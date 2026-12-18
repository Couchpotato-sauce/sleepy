//! Suppresses the guild Boost Goal across all desktop render paths
//! when `declutter.serverBoost` is on.
//!
//! The desktop client renders the sidebar Boost Goal through a native retained UI
//! tree (`0xd9f3f6a` -> `0x10c5b410`), a hosted GPUI `WindowSlot`
//! (`0xdaaf967` / `channel-list-boost-goal`), and the Boost Goal popover
//! (`0x104c181a`), none of which pass through GPUI `Div::id` or
//! `TextBlock::new`. Every path reads its `Option<BoostGoalState>` from the
//! single selector `0x15ae6db0` (called only at `0x104c1869` and `0x15ae8e8a`).
//!
//! Returning `Option::None` (writing `0u32` to the sret tag at `out`, matching
//! the selector's own `None` branch at `0x15ae6edc`) removes the row, preserves
//! top spacing for the first action row, and live-reloads with `quiet.json`.
//!
//! Set `SLEEPY_NO_BOOST_GOAL=1` to keep the stock selector.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::OnceLock;

use phoenix_hook::image::Image;

use crate::config;

type SelectorFn = unsafe extern "C" fn(*mut u8, *const u8, u64, u8) -> *mut u8;

static ORIGINAL: OnceLock<SelectorFn> = OnceLock::new();

const SELECTOR: usize = 0x1639_e7a0;
const SELECTOR_END: usize = 0x1639_e91d;
const SELECTOR_GOT: usize = 0x1B6C_4378;
/// `push rbp; push r15; push r14; push r13; push r12; push rbx; sub rsp, 0x68; mov rbx, rdi`
const PROLOGUE: [u8; 17] = [
   0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x53, 0x48, 0x83, 0xEC, 0x68, 0x48, 0x89,
   0xFB,
];
/// Stock `Option::None` return: `mov dword ptr [rbx], 0; jmp` to the epilogue.
const NONE_ANCHOR_RVA: usize = 0x1639_e8cc;
const NONE_ANCHOR: [u8; 8] = [0xC7, 0x03, 0x00, 0x00, 0x00, 0x00, 0xEB, 0x37];
/// Epilogue `mov rax, rbx`.
const RET_ANCHOR_RVA: usize = 0x1639_e90b;
const RET_ANCHOR: [u8; 3] = [0x48, 0x89, 0xD8];

fn verify(image: &Image<'_>) -> Option<usize> {
   if image.pointer_width != 8 || !phoenix_sigs::desktop::is_target(image) {
      return None;
   }
   let base = image.segments.iter().map(|segment| segment.addr).min()?;
   let func = base.checked_add(SELECTOR)?;
   let end = base.checked_add(SELECTOR_END)?;
   let got = base.checked_add(SELECTOR_GOT)?;
   let none_at = base.checked_add(NONE_ANCHOR_RVA)?;
   let ret_at = base.checked_add(RET_ANCHOR_RVA)?;
   if !image.is_code(func)
      || !image.is_function(func)
      || image.function_bounds(func) != Some((func, end))
      || image.read_usize(got) != Some(func)
      || image.read(func, PROLOGUE.len()) != Some(&PROLOGUE[..])
      || image.read(none_at, NONE_ANCHOR.len()) != Some(&NONE_ANCHOR[..])
      || image.read(ret_at, RET_ANCHOR.len()) != Some(&RET_ANCHOR[..])
   {
      return None;
   }
   Some(func)
}

pub fn install(image: &Image<'static>) {
   if std::env::var_os("SLEEPY_NO_BOOST_GOAL").is_some() {
      return;
   }
   let Some(func) = verify(image) else {
      log::warn!("boost goal: selector changed; leaving boost goal stock");
      return;
   };
   let prologue =
      phoenix_hook::pattern::Pattern::new("55 41 57 41 56 41 55 41 54 53 48 83 EC 68 48 89 FB");
   // SAFETY: constructor time, before Discord's threads. Exact target build,
   // GOT slot, bounds, 17-byte prologue and `None`-return anchors were checked
   // above, and the trampoline is published before patching the entry.
   let hooked = unsafe {
      image.hook_entry_with(
         func,
         prologue,
         PROLOGUE.len(),
         detour as *const () as usize,
         |trampoline| {
            // SAFETY: the trampoline replays the displaced 17-byte prologue.
            let original = std::mem::transmute::<usize, SelectorFn>(trampoline);
            let _ = ORIGINAL.set(original);
         },
      )
   };
   match hooked {
      Ok(_) => log::info!("boost goal: selector suppressed @ {func:#x}"),
      Err(err) => log::warn!("boost goal: {err}"),
   }
}

/// Writes `Option::None` tag (`0u32`) when `hide` is active and `out` is valid.
///
/// # Safety
/// When returning `true`, `out` must point to writable 4-byte-aligned sret
/// storage for `select_guild_boost_goal`.
unsafe fn write_none_if_hidden(out: *mut u8, hide: bool) -> bool {
   if !hide {
      return false;
   }
   let addr = out as usize;
   if out.is_null() || addr < 0x10000 || addr >> 47 != 0 || !addr.is_multiple_of(4) {
      return false;
   }
   // SAFETY: mirrors the stock `None` return (`mov dword ptr [rbx], 0`).
   unsafe { out.cast::<u32>().write(0) };
   true
}

unsafe extern "C" fn detour(out: *mut u8, store: *const u8, guild_id: u64, flag: u8) -> *mut u8 {
   let suppressed = catch_unwind(AssertUnwindSafe(|| {
      let hide = config::flags().server_boost;
      // SAFETY: `out` is the caller's live sret buffer for this call.
      unsafe { write_none_if_hidden(out, hide) }
   }))
   .unwrap_or(false);
   if suppressed {
      return out;
   }
   let original = *ORIGINAL.wait();
   // SAFETY: forwards borrowed/Copy arguments to the original selector.
   unsafe { original(out, store, guild_id, flag) }
}

#[cfg(test)]
mod tests {
   use super::write_none_if_hidden;

   #[test]
   fn writes_none_tag_only_when_hidden() {
      let mut slot = [1u32, 7u32, 14u32];
      // SAFETY: `slot` is valid writable aligned storage.
      assert!(!unsafe { write_none_if_hidden(slot.as_mut_ptr().cast::<u8>(), false) });
      assert_eq!(slot, [1, 7, 14]);
      // SAFETY: `slot` is valid writable aligned storage.
      assert!(unsafe { write_none_if_hidden(slot.as_mut_ptr().cast::<u8>(), true) });
      assert_eq!(slot[0], 0);
      assert_eq!(slot[1], 7);
      assert_eq!(slot[2], 14);
   }

   #[test]
   fn rejects_null_or_unaligned_sret_pointer() {
      // SAFETY: null pointer is rejected before any dereference.
      assert!(!unsafe { write_none_if_hidden(std::ptr::null_mut(), true) });
      let mut bytes = [1u8; 8];
      let unaligned = bytes.as_mut_ptr().wrapping_add(1);
      // SAFETY: unaligned pointer is rejected before any dereference.
      assert!(!unsafe { write_none_if_hidden(unaligned, true) });
   }

   #[cfg(feature = "file-bench")]
   #[test]
   fn real_elf_verifies_selector_and_rejects_drift() {
      use super::{NONE_ANCHOR_RVA, PROLOGUE, RET_ANCHOR_RVA, SELECTOR, SELECTOR_GOT, verify};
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
      assert_eq!(verify(&image), Some(SELECTOR));
      assert!(phoenix_hook::x86::relocatable(&PROLOGUE, SELECTOR));
      for at in [SELECTOR, SELECTOR_GOT, NONE_ANCHOR_RVA, RET_ANCHOR_RVA] {
         flip(&mut image, at);
         assert!(verify(&image).is_none(), "accepted drift at {at:#x}");
         flip(&mut image, at);
      }

      const BIAS: usize = 0x5555_0000_0000;
      let seg = image
         .segments
         .iter_mut()
         .find(|s| s.contains(SELECTOR_GOT))
         .unwrap();
      let offset = SELECTOR_GOT - seg.addr;
      seg.bytes.owned_mut().unwrap()[offset..offset + 8]
         .copy_from_slice(&(SELECTOR + BIAS).to_le_bytes());
      for seg in &mut image.segments {
         seg.addr += BIAS;
      }
      image.eh_frame_hdr = image.eh_frame_hdr.map(|addr| addr + BIAS);
      assert_eq!(verify(&image), Some(BIAS + SELECTOR));

      image.build_id = None;
      assert!(verify(&image).is_none());
   }
}
