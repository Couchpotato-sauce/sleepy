//! Suppresses the unlabelled horizontal divider rules inside the account popup
//! menu cards on the desktop target when `declutter.profileDividers` is on.
//!
//! The account popup (`0xb9e12a4` -> `0xba18e53` -> `0xb63d640` -> `0xb8365c5`
//! -> `0xb76662a` -> `0xb75dacb`) populates `account-profile-menu`,
//! `account-switch-menu`, `account-inventory-menu` and `account-menu` using a
//! dedicated `FlatMap::next` iterator at `0xb9bf3b1`. For every item after the
//! first (`[state + 0xd0] != 0`), `0xb9bf4bf` (`status.rs:1823:13`) emits an
//! anonymous `div().h(px(1.0)).my(px(4.0)).mx(px(8.0)).bg(divider_color)` with
//! no `Div::id`, so `divhide` never sees it and hiding neighboring rows leaves
//! stacked lines inside the rounded cards.
//!
//! `0xb9bf3b1` has only two callers (`0xb75dce9` and `0xb75dd54`, both inside
//! `0xb75dacb` for `0xb8365c5`), and `[state + 0xd0]` is used solely as the
//! `idx == 0` divider gate at `0xb9bf4b6`. Resetting `[state + 0xd0]` to `0` on
//! entry when `profile_dividers` is active routes every item through the
//! client's own no-divider branch (`0xb9bf554`) and live-reloads via
//! `quiet.json`.
//!
//! Set `SLEEPY_NO_PROFILE_DIVIDERS=1` to keep the stock divider rules.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::OnceLock;

use phoenix_hook::image::Image;

use crate::config;

type NextFn = unsafe extern "C" fn(*mut u8, *mut u8) -> *mut u8;

static ORIGINAL: OnceLock<NextFn> = OnceLock::new();

const ITER_NEXT: usize = 0x0BD0_FB05;
const ITER_NEXT_END: usize = 0x0BD0_FF2B;
const COUNT_OFFSET: usize = 0xD0;
/// `push rbp; push r15; push r14; push r13; push r12; push rbx; sub rsp, 0x158`
const PROLOGUE: [u8; 17] = [
   0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x53, 0x48, 0x81, 0xEC, 0x58, 0x01, 0x00,
   0x00,
];
/// `mov rax, [r14+0xd0]; lea rcx, [rax+1]; mov [r14+0xd0], rcx` at `0xb9bf484`.
const COUNT_ANCHOR_RVA: usize = 0x0BD0_FBD8;
const COUNT_ANCHOR: [u8; 18] = [
   0x49, 0x8B, 0x86, 0xD0, 0x00, 0x00, 0x00, 0x48, 0x8D, 0x48, 0x01, 0x49, 0x89, 0x8E, 0xD0, 0x00,
   0x00, 0x00,
];
/// `test rax, rax; je 0xb9bf554` at `0xb9bf4b6`.
const BRANCH_ANCHOR_RVA: usize = 0x0BD0_FC0A;
const BRANCH_ANCHOR: [u8; 9] = [0x48, 0x85, 0xC0, 0x0F, 0x84, 0x95, 0x00, 0x00, 0x00];
/// `mov qword ptr [rsp+0xb0], 0` (`divider = None`) at `0xb9bf554`.
const NONE_ANCHOR_RVA: usize = 0x0BD0_FCA8;
const NONE_ANCHOR: [u8; 12] = [
   0x48, 0xC7, 0x84, 0x24, 0xB0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];
/// Direct call `call 0xb9bf3b1` inside `0xb75dacb` at `0xb75dce9`.
const CALLER_ANCHOR_RVA: usize = 0x0BAF_93EF;
const CALLER_ANCHOR: [u8; 5] = [0xE8, 0x11, 0x67, 0x21, 0x00];
/// Zero-initialization `mov qword ptr [r15+0xd0], 0` inside `0xb8365c5` at `0xb8366ff`.
const INIT_ANCHOR_RVA: usize = 0x0BBB_AE67;
const INIT_ANCHOR: [u8; 11] = [
   0x49, 0xC7, 0x87, 0xD0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];

fn verify(image: &Image<'_>) -> Option<usize> {
   if image.pointer_width != 8 || !phoenix_sigs::desktop::is_target(image) {
      return None;
   }
   let base = image.segments.iter().map(|segment| segment.addr).min()?;
   let func = base.checked_add(ITER_NEXT)?;
   let end = base.checked_add(ITER_NEXT_END)?;
   if !image.is_code(func)
      || !image.is_function(func)
      || image.function_bounds(func) != Some((func, end))
      || image.read(func, PROLOGUE.len()) != Some(&PROLOGUE[..])
   {
      return None;
   }
   for (rva, expected) in [
      (COUNT_ANCHOR_RVA, &COUNT_ANCHOR[..]),
      (BRANCH_ANCHOR_RVA, &BRANCH_ANCHOR[..]),
      (NONE_ANCHOR_RVA, &NONE_ANCHOR[..]),
      (CALLER_ANCHOR_RVA, &CALLER_ANCHOR[..]),
      (INIT_ANCHOR_RVA, &INIT_ANCHOR[..]),
   ] {
      let at = base.checked_add(rva)?;
      if image.read(at, expected.len()) != Some(expected) {
         return None;
      }
   }
   Some(func)
}

pub fn install(image: &Image<'static>) {
   if std::env::var_os("SLEEPY_NO_PROFILE_DIVIDERS").is_some() {
      return;
   }
   let Some(func) = verify(image) else {
      log::warn!("profile dividers: account menu iterator changed; leaving dividers stock");
      return;
   };
   let prologue =
      phoenix_hook::pattern::Pattern::new("55 41 57 41 56 41 55 41 54 53 48 81 EC 58 01 00 00");
   // SAFETY: constructor time, before Discord's threads. Exact target build,
   // bounds, 17-byte prologue, divider gate, caller and init anchors were
   // verified above, and the trampoline is published before patching entry.
   let hooked = unsafe {
      image.hook_entry_with(
         func,
         prologue,
         PROLOGUE.len(),
         detour as *const () as usize,
         |trampoline| {
            // SAFETY: the trampoline replays the displaced 17-byte prologue.
            let original = std::mem::transmute::<usize, NextFn>(trampoline);
            let _ = ORIGINAL.set(original);
         },
      )
   };
   match hooked {
      Ok(_) => log::info!("profile dividers: account card dividers suppressed @ {func:#x}"),
      Err(err) => log::warn!("profile dividers: {err}"),
   }
}

/// Resets the iterator's `Enumerate::count` slot when `hide` is active.
///
/// # Safety
/// When `hide` is true and `state` passes alignment/range checks, `state` must
/// point to a live `0xe0`-byte account-menu `FlatMap` iterator.
unsafe fn reset_divider_index(state: *mut u8, hide: bool) {
   if !hide {
      return;
   }
   let addr = state as usize;
   if state.is_null() || addr < 0x10000 || addr >> 47 != 0 || !addr.is_multiple_of(8) {
      return;
   }
   // SAFETY: `COUNT_OFFSET` (`0xd0`) is `Enumerate::count` inside `FlatMap`.
   unsafe { state.add(COUNT_OFFSET).cast::<u64>().write(0) };
}

unsafe extern "C" fn detour(out: *mut u8, state: *mut u8) -> *mut u8 {
   let _ = catch_unwind(AssertUnwindSafe(|| {
      let hide = config::flags().profile_dividers;
      // SAFETY: `state` is the live `FlatMap` iterator passed by `0xb75dacb`.
      unsafe { reset_divider_index(state, hide) };
   }));
   let original = *ORIGINAL.wait();
   // SAFETY: forwards exact System V arguments to the original `FlatMap::next`.
   unsafe { original(out, state) }
}

#[cfg(test)]
mod tests {
   use super::{COUNT_OFFSET, reset_divider_index};

   #[test]
   fn resets_only_the_enumerate_count_slot_when_hidden() {
      let mut state = [0xAA55_AA55_AA55_AA55_u64; 0xE0 / 8];
      let slot = COUNT_OFFSET / 8;
      state[slot] = 3;
      // SAFETY: `state` is aligned to 8 and covers `0xe0` bytes.
      unsafe { reset_divider_index(state.as_mut_ptr().cast::<u8>(), false) };
      assert_eq!(state[slot], 3);
      // SAFETY: `state` is aligned to 8 and covers `0xe0` bytes.
      unsafe { reset_divider_index(state.as_mut_ptr().cast::<u8>(), true) };
      assert_eq!(state[slot], 0);
      assert_eq!(state[slot - 1], 0xAA55_AA55_AA55_AA55);
      assert_eq!(state[slot + 1], 0xAA55_AA55_AA55_AA55);
   }

   #[test]
   fn ignores_null_or_unaligned_state_pointer() {
      // SAFETY: null pointer is rejected before any dereference.
      unsafe { reset_divider_index(std::ptr::null_mut(), true) };
      let mut buf = [1u8; 0xF0];
      // SAFETY: unaligned pointer is rejected before any dereference.
      unsafe { reset_divider_index(buf.as_mut_ptr().wrapping_add(1), true) };
      assert!(buf.iter().all(|&b| b == 1));
   }

   #[cfg(feature = "file-bench")]
   #[test]
   fn real_elf_verifies_divider_iterator_and_rejects_drift() {
      use super::{
         BRANCH_ANCHOR_RVA, CALLER_ANCHOR_RVA, COUNT_ANCHOR_RVA, INIT_ANCHOR_RVA, ITER_NEXT,
         NONE_ANCHOR_RVA, PROLOGUE, verify,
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
      assert_eq!(verify(&image), Some(ITER_NEXT));
      assert!(phoenix_hook::x86::relocatable(&PROLOGUE, ITER_NEXT));
      for at in [
         ITER_NEXT,
         COUNT_ANCHOR_RVA,
         BRANCH_ANCHOR_RVA,
         NONE_ANCHOR_RVA,
         CALLER_ANCHOR_RVA,
         INIT_ANCHOR_RVA,
      ] {
         flip(&mut image, at);
         assert!(verify(&image).is_none(), "accepted drift at {at:#x}");
         flip(&mut image, at);
      }

      const BIAS: usize = 0x5555_0000_0000;
      for seg in &mut image.segments {
         seg.addr += BIAS;
      }
      image.eh_frame_hdr = image.eh_frame_hdr.map(|addr| addr + BIAS);
      assert_eq!(verify(&image), Some(BIAS + ITER_NEXT));

      image.build_id = None;
      assert!(verify(&image).is_none());
   }
}
