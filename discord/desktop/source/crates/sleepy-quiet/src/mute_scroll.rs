//! Keep check items such as Mute from scrolling the menu on pointer input.
//! The action and the selected-row reveal are separate. A pointer press sets
//! menu+0x15c, pointer tracking can request a reveal at +0x15f, and keyboard
//! navigation sets +0x154. Pointer hover and activation also write +0x154 in
//! the stock build; clearing those writes leaves only keyboard navigation to
//! request a reveal.
//!
//! Guard the reveal decision before either the indexed or grouped scroll target
//! is built. Only the keyboard/reveal flag at +0x154 bit 0 enters the reveal
//! path; the view flag, hover and press flags and pointer writes do not scroll
//! the menu. Leave the action, selected index and wheel scrolling alone.
//!
//! The ContextMenuView host also re-attaches the selection anchor stored in its
//! state (`+0x358`) to every rendered menu element, including the re-render
//! after a check-item click. Skip that attach so the rebuilt menu stays at its
//! current scroll offset; the menu renderer's own keyboard reveal is separate.

use crate::ui_patch::{Recipe, Site};

const RENDER: (usize, usize) = (0x1501_af30, 0x1502_2223);
const EVENT: (usize, usize) = (0x14f5_3c20, 0x14f5_4a66);
const GATE: usize = 0x1501_f9ee;
// Mouse-up activation in the menu event handler sets `menu+0x154`, the same
// reveal flag keyboard navigation uses. Keep the flag clear for activation so
// clicking a check item does not shift the menu.
const ACTIVATE_REVEAL: usize = 0x14f5_40d7;
const ACTIVATE_STOCK: [u8; 8] = [0x41, 0xc6, 0x86, 0x54, 0x01, 0x00, 0x00, 0x01];
const ACTIVATE_PATCH: [u8; 8] = [0x41, 0xc6, 0x86, 0x54, 0x01, 0x00, 0x00, 0x00];
// Pointer movement selects the hovered row and sets the same reveal flag.
// Clear that write too so pointer motion never scrolls a check menu.
const HOVER_REVEAL: usize = 0x14f5_45c8;
const HOVER_STOCK: [u8; 7] = [0xc6, 0x86, 0x54, 0x01, 0x00, 0x00, 0x01];
const HOVER_PATCH: [u8; 7] = [0xc6, 0x86, 0x54, 0x01, 0x00, 0x00, 0x00];

// ContextMenuView host renderer. Both paths that reach the selection anchor
// at `state+0x360` converge on `lea rsi,[rbx+0x360]`, then attach it to the
// menu element. Redirect that block to the host's own skip-attach arm at
// 0x14e1212f so parent re-renders after a toggle keep the menu's current scroll
// offset. The menu renderer's keyboard reveal is separate.
const HOST: (usize, usize) = (0x14e1_57a0, 0x14e1_9537);
const HOST_ATTACH: usize = 0x14e1_65a5;
// `lea rsi,[rbx+0x360]` (7 bytes) directly before the attach call.
const HOST_ATTACH_STOCK: [u8; 7] = [0x48, 0x8d, 0xb3, 0x60, 0x03, 0x00, 0x00];
// `jmp 0x14e1212f` (rel32 -0x2b) plus two NOPs to fill the 7-byte block.
const HOST_ATTACH_PATCH: [u8; 7] = [0xe9, 0xd5, 0xff, 0xff, 0xff, 0x90, 0x90];

// Only entry at GATE: the stock flag test at 0x1501a94e..0x1501a967.
// At the no-target arm (`tag >= 0xfe`), stock still calls the frame-state
// scroll-target setter with `None`, which rewrites the element target slot and
// stamps the dirty byte on every re-render. Skip that call on the no-target
// path only; keyboard targets still copy and call the setter as stock.
const NO_TARGET_SKIP: usize = 0x1502_02e7;
const NO_TARGET_SKIP_STOCK: [u8; 2] = [0xeb, 0x20];
// `jmp 0x1501b27f` (rel8 +0x36 from next at 0x1501b249), past the 6-byte call.
const NO_TARGET_SKIP_PATCH: [u8; 2] = [0xeb, 0x36];

const GATE_STOCK: &[u8; 25] = &[
   0x0f, 0xb6, 0x4c, 0x24, 0x1e, 0x0a, 0x88, 0x54, 0x01, 0x00, 0x00, 0xf6, 0xc1, 0x01, 0x75, 0x16,
   0x80, 0xb8, 0x5f, 0x01, 0x00, 0x00, 0x00, 0x75, 0x0d,
];
// RAX = menu. Replace the flag test with: only keyboard/reveal flag bit 0
// enters the stock reveal path at +0x26; everything else takes the stock
// no-target arm at +0x19.
#[rustfmt::skip]
const GATE_PATCH: &[u8; 25] = &[
   0xf6, 0x80, 0x54, 0x01, 0x00, 0x00, 0x01, // test byte [rax+0x154], 1
   0x75, 0x1d,                              // jne reveal (+0x26)
   0xeb, 0x0e,                              // jmp no target (+0x19)
   0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, // 14 filler bytes
   0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90,
];

pub(super) const MENU: Recipe = Recipe {
   name: "menu pointer reveal",
   opt_out: "SLEEPY_NO_MUTE_SCROLL_FIX",
   sites: &[
      Site {
         function: RENDER,
         at: GATE,
         stock: GATE_STOCK,
         patch: GATE_PATCH,
      },
      Site {
         function: RENDER,
         at: NO_TARGET_SKIP,
         stock: &NO_TARGET_SKIP_STOCK,
         patch: &NO_TARGET_SKIP_PATCH,
      },
      Site {
         function: EVENT,
         at: ACTIVATE_REVEAL,
         stock: &ACTIVATE_STOCK,
         patch: &ACTIVATE_PATCH,
      },
      Site {
         function: EVENT,
         at: HOVER_REVEAL,
         stock: &HOVER_STOCK,
         patch: &HOVER_PATCH,
      },
      Site {
         function: HOST,
         at: HOST_ATTACH,
         stock: &HOST_ATTACH_STOCK,
         patch: &HOST_ATTACH_PATCH,
      },
   ],
   pointers: &[
      (0x1b75_0c50, RENDER.0),
      (0x1b7c_96f8, 0x14dd_5b80),
      (0x1b67_f6e0, 0x1402_3427),
      (0x1b67_a010, 0x0ea0_788e),
   ],
   anchors: &[
      // Voice item builder, keyboard activation, click and pointer tracking.
      (
         0x0ea0_798a,
         &[
            0xba, 1, 0, 0, 0, 0x4c, 0x8d, 0x44, 0x24, 0x50, 0xff, 0x15, 0x7e, 0x26, 0xc7, 0x0c,
         ],
      ),
      (0x14f5_462d, &[0xc6, 0x86, 0x5c, 1, 0, 0, 1]),
      (0x14f5_4677, &[0xc6, 0x86, 0x5c, 1, 0, 0, 1]),
      (0x14f5_4caa, &[0x88, 0x8b, 0x5f, 1, 0, 0]),
      // Check item discriminator, jump table and checked value.
      (0x1501_da5b, &[0x0f, 0xb6, 0x93, 0x9c, 4, 0, 0, 0x48]),
      (0x057c_9830, &[0x7e, 0x45, 0x85, 0x0f]),
      (0x1501_ddb7, &[0x0f, 0xb6, 0xab, 0x9d, 4, 0, 0, 0x0f]),
      // Selected index and the stack slot used by the gate.
      (
         0x1501_f8c4,
         &[
            0x48, 0x8b, 0x44, 0x24, 0x38, 0x4c, 0x8b, 0xb0, 0x30, 1, 0, 0, 0x4c, 0x3b, 0x74,
         ],
      ),
      (0x1501_f9e9, &[0x48, 0x8b, 0x44, 0x24, 0x38]),
      (
         0x1501_fb3c,
         &[0x8b, 0x84, 0x24, 0xc0, 1, 0, 0, 0x8b, 0x8c, 0x24, 0xc3, 1],
      ),
      // ContextMenuView host: selection-anchor attach block and both branches.
      (0x14e1_659c, &[0x80, 0xbb, 0x60, 3, 0, 0, 0xfe, 0x74, 0xda]),
      (0x14e1_6576, &[0x80, 0xbb, 0x60, 3, 0, 0, 0xfe, 0x75, 0x26]),
   ],
};

#[cfg(test)]
mod tests {
   use super::{GATE_PATCH, GATE_STOCK, NO_TARGET_SKIP, NO_TARGET_SKIP_PATCH};

   // Execute the 25-byte flag test block with compact stubs at the stock
   // reveal (+0x26) and no-target (+0x19) arms. Returns 1 for reveal, 0xfe for
   // no target.
   fn run(gate: &[u8; 25], flags: u8, view: u8, hover: u8) -> u8 {
      type Gate = unsafe extern "C" fn(*const u8, u8) -> u8;
      let mut code = vec![
         0x48, 0x83, 0xec, 0x28, // sub rsp, 0x28
         0x48, 0x89, 0xf8, // mov rax, rdi
         0x40, 0x88, 0x74, 0x24, 0x1e, // mov [rsp+0x1e], sil
         0x90, 0x90, 0x90, 0x90,
      ];
      let start = code.len();
      assert_eq!(start, 16);
      code.extend(gate);
      // +0x19: mov al, 0xfe; jmp +0x32
      code.extend([0xb0, 0xfe, 0xe9, 0x12, 0x00, 0x00, 0x00]);
      // pad to +0x26
      code.extend([0x90; 6]);
      // +0x26: mov al, 1; jmp +0x32
      code.extend([0xb0, 0x01, 0xeb, 0x08]);
      code.extend([0x90; 8]);
      // +0x32: add rsp, 0x28; ret
      code.extend([0x48, 0x83, 0xc4, 0x28, 0xc3]);
      assert_eq!(code.len(), start + 0x37);

      // SAFETY: anonymous private executable scratch page holds the stub.
      let page = unsafe {
         libc::mmap(
            std::ptr::null_mut(),
            code.len(),
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
            -1,
            0,
         )
      };
      assert_ne!(page, libc::MAP_FAILED);
      // SAFETY: the stub page was filled with the copied and patched code.
      let run_fn: Gate = unsafe {
         std::ptr::copy_nonoverlapping(code.as_ptr(), page.cast(), code.len());
         assert_eq!(
            libc::mprotect(page, code.len(), libc::PROT_READ | libc::PROT_EXEC),
            0
         );
         std::mem::transmute(page)
      };
      let mut state = [0_u8; 0x160];
      state[0x154] = flags;
      state[0x15f] = hover;
      // SAFETY: the stub takes the gate's declared arguments and state is live.
      let result = unsafe { run_fn(state.as_ptr(), view) };
      // SAFETY: unmaps the scratch page created above once.
      assert_eq!(unsafe { libc::munmap(page, code.len()) }, 0);
      result
   }

   #[test]
   fn no_target_skip_jumps_past_the_setter_call() {
      let next = NO_TARGET_SKIP + 2;
      assert_eq!(next, 0x1502_02e9);
      assert_eq!(NO_TARGET_SKIP_PATCH[0], 0xeb);
      let target = next + NO_TARGET_SKIP_PATCH[1] as usize;
      assert_eq!(target, 0x1502_031f);
      assert_eq!(target, 0x1502_0319 + 6);
   }

   #[test]
   fn pointer_and_view_flags_are_suppressed_while_keyboard_reveals() {
      for view in [0, 1] {
         for flags in 0_u8..16 {
            for hover in [0, 1] {
               let stock_reveal = (view != 0 || flags & 1 != 0) || hover != 0;
               let stock = run(GATE_STOCK, flags, view, hover);
               assert_eq!(
                  stock,
                  if stock_reveal { 1 } else { 0xfe },
                  "stock flags={flags} view={view} hover={hover}"
               );
               let patched = run(GATE_PATCH, flags, view, hover);
               assert_eq!(
                  patched,
                  if flags & 1 != 0 { 1 } else { 0xfe },
                  "patch flags={flags} view={view} hover={hover}"
               );
            }
         }
      }
   }
}
