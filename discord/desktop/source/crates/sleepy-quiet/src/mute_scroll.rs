//! In 101605, Mute is a localized check item. The action and the selected-row
//! reveal are separate. A pointer press sets menu+0x15c, pointer tracking can
//! request a reveal at +0x15f, and keyboard navigation sets +0x154. Even after
//! the click clears +0x15f, the view flag at rsp+0x1d can still cause a reveal,
//! and a held pointer press can reveal through +0x15f again.
//!
//! Guard the reveal decision before either the indexed or grouped scroll target
//! is built. Only keyboard mode or a pointer hover without a held press may
//! reveal. The view flag alone and a held press no longer scroll the menu.
//! Leave event handling, the selected index and wheel scrolling alone.

use crate::ui_patch::{Recipe, Site};

const RENDER: (usize, usize) = (0x1475_3630, 0x1475_a848);
const GATE: usize = 0x1475_7b48;

// Only entry at GATE. Stock tests the three reveal flags, then checks the
// selected index and row discriminant. Both exits are inside the same FDE.
const STOCK: &[u8; 86] = &[
   0x0f, 0xb6, 0x44, 0x24, 0x1d, 0x41, 0x0a, 0x84, 0x24, 0x54, 1, 0, 0, 0xa8, 1, 0x75, 0x18, 0x41,
   0x80, 0xbc, 0x24, 0x5f, 1, 0, 0, 0, 0x75, 0x0d, 0xc6, 0x84, 0x24, 0x30, 0x11, 0, 0, 0xfe, 0xe9,
   0x3a, 1, 0, 0, 0x48, 0x8b, 0x44, 0x24, 8, 0x48, 0x89, 0x84, 0x24, 0x30, 0x11, 0, 0, 0xb3, 0xfe,
   0x48, 0x3b, 0x44, 0x24, 0x58, 0x0f, 0x83, 0xed, 0, 0, 0, 0x48, 0x69, 0xc0, 0xb0, 4, 0, 0, 0x41,
   0x83, 0x7c, 5, 0, 3, 0x0f, 0x8f, 0xda, 0, 0, 0,
];

// R12 = menu. The first 28 bytes replace the stock flag test; the rest is
// Phoenix's own reveal path. Allow only the keyboard flag or a hover without
// a held press. All other paths fall into the stock no-target arm at
// 0x14757b64. The reveal path keeps the stock index, length and row checks.
#[rustfmt::skip]
const POINTER_GATE: &[u8; STOCK.len()] = &[
   0x49,0x8d,0x8c,0x24,0x54,0x01,0x00,0x00, // lea rcx, [r12+0x154]
   0xf6,0x01,0x01,                         // test byte [rcx], 1
   0x75,0x1c,                              // jne 0x14757b71 (keyboard reveal)
   0x80,0x79,0x0b,0x00,                    // cmp byte [rcx+11], 0 (hover)
   0x74,0x09,                              // je 0x14757b64 (no target)
   0x80,0x79,0x08,0x00,                    // cmp byte [rcx+8], 0 (press)
   0x75,0x03,                              // jne 0x14757b64 (no target)
   0xeb,0x0e,                              // jmp 0x14757b71 (hover reveal)
   0x90,                                   // nop
   0xc6,0x84,0x24,0x30,0x11,0x00,0x00,0xfe, // stock no-target arm
   0xe9,0x3a,0x01,0x00,0x00,
   0x48,0x8b,0x44,0x24,0x08,0x48,0x89,0x84,0x24,0x30,0x11,0x00,0x00,0xb3,0xfe,
   0x48,0x3b,0x44,0x24,0x58,0x0f,0x83,0xed,0x00,0x00,0x00,0x48,0x69,0xc0,0xb0,0x04,0x00,0x00,
   0x41,0x83,0x7c,0x05,0x00,0x03,0x0f,0x8f,0xda,0x00,0x00,0x00,
];

pub(super) const MENU: Recipe = Recipe {
   name: "menu pointer reveal",
   opt_out: "SLEEPY_NO_MUTE_SCROLL_FIX",
   sites: &[Site {
      function: RENDER,
      at: GATE,
      stock: STOCK,
      patch: POINTER_GATE,
   }],
   pointers: &[
      (0x1ade_7a30, RENDER.0),
      (0x1ade_0b70, 0x13fe_e9a0),
      (0x1aca_c140, 0x1378_c881),
      (0x1aca_6b98, 0x0e62_47f5),
   ],
   anchors: &[
      // Voice item builder, keyboard activation, click and pointer tracking.
      (
         0x0e4f_2d2c,
         &[
            0xba, 1, 0, 0, 0, 0x4c, 0x8d, 0x44, 0x24, 0x50, 0xff, 0x15, 0x5c, 0x3e, 0x7b, 0x0c,
         ],
      ),
      (0x1467_fd91, &[0xc6, 0x86, 0x54, 1, 0, 0, 1]),
      (0x1467_fded, &[0xc6, 0x86, 0x5c, 1, 0, 0, 1]),
      (0x1467_fe37, &[0xc6, 0x86, 0x5c, 1, 0, 0, 1]),
      (0x1468_041a, &[0x88, 0x8b, 0x5f, 1, 0, 0]),
      // Check item discriminator, case 1 in the jump table and checked value.
      (0x1475_5d60, &[0x41, 0x0f, 0xb6, 0x95, 0x9c, 4, 0, 0]),
      (0x055d_fed4, &[0x1b, 0x60, 0x17, 0x0f]),
      (0x1475_5ef9, &[0x41, 0x0f, 0xb6, 0x9d, 0x9d, 4, 0, 0]),
      // Selected index, length and the stack slot used by the gate.
      (
         0x1475_7a2e,
         &[
            0x49, 0x8b, 0x84, 0x24, 0x30, 1, 0, 0, 0x48, 0x3b, 0x44, 0x24, 0x58, 0x48, 0x89, 0x44,
            0x24, 8,
         ],
      ),
      (0x1475_7b9e, &[0x31, 0xc0, 0x41, 0x83, 0x7c, 5, 0, 5]),
      (
         0x1475_7c78,
         &[
            0x8b, 0x84, 0x24, 0xe0, 1, 0, 0, 0x8b, 0x8c, 0x24, 0xe3, 1, 0, 0, 0x89, 0x84, 0x24,
            0x31, 0x11, 0, 0, 0x89, 0x8c, 0x24, 0x34, 0x11, 0, 0, 0x88, 0x9c, 0x24, 0x30, 0x11, 0,
            0, 0x4c, 0x89, 0xb4, 0x24, 0x38, 0x11, 0, 0, 0x4c, 0x89, 0xbc, 0x24, 0x40, 0x11, 0, 0,
         ],
      ),
      (0x1475_8409, &[0x0f, 0xb6, 0x9c, 0x24, 0x30, 0x11, 0, 0]),
      (0x1475_8453, &[0xe8, 0xd8, 0x21, 0xd8, 0xff]),
      (0x1475_8471, &[0x80, 0xfb, 0xfe, 0x41, 0x0f, 0x93, 0xc7]),
      (0x1475_84b8, &[0xff, 0x15, 0xb2, 0x86, 0x68, 0x06]),
   ],
};

#[cfg(test)]
mod tests {
   use super::{GATE, POINTER_GATE, STOCK};

   // Execute only the two literal instruction blocks above. Provide the five
   // inputs in their 101605 locations and return the low byte of the index or
   // the absent tag at each original exit. No file or host code runs here.
   fn exercise(gate: &[u8; STOCK.len()], patched: bool) {
      type Gate = unsafe extern "C" fn(*const u8, *const u8, usize, usize, u8) -> u8;
      // Save rbx/r12/r13, allocate the stack slots, pass the menu in r12
      // and the row base in r13, and copy index, length and view flag.
      let mut code = vec![
         0x53, 0x41, 0x54, 0x41, 0x55, 0x48, 0x81, 0xec, 0x50, 0x11, 0, 0, 0x49, 0x89, 0xfc, 0x49,
         0x89, 0xf5, 0x48, 0x89, 0x54, 0x24, 8, 0x48, 0x89, 0x4c, 0x24, 0x58, 0x44, 0x88, 0x44,
         0x24, 0x1d,
      ];
      let start = code.len();
      let finish = [
         0x8a, 0x84, 0x24, 0x30, 0x11, 0, 0, 0x48, 0x81, 0xc4, 0x50, 0x11, 0, 0, 0x41, 0x5d, 0x41,
         0x5c, 0x5b, 0xc3,
      ];
      code.extend(gate);
      code.extend(finish);
      code.resize(start + (0x1475_7c78 - GATE), 0xcc);
      code.extend([0x88, 0x9c, 0x24, 0x30, 0x11, 0, 0]); // store BL, as at 0x14757c94
      code.extend(finish);
      code.resize(start + (0x1475_7cab - GATE), 0xcc);
      code.extend(finish);

      // SAFETY: private scratch space, writable only until sealed RX. Both
      // self-contained fragments use the System V wrapper above.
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
      // SAFETY: the successful mapping covers the exact code length.
      let run: Gate = unsafe {
         std::ptr::copy_nonoverlapping(code.as_ptr(), page.cast(), code.len());
         assert_eq!(
            libc::mprotect(page, code.len(), libc::PROT_READ | libc::PROT_EXEC),
            0
         );
         std::mem::transmute(page)
      };

      let mut state = [0_u8; 0x160];
      let mut rows = [0_u8; 2 * 0x4b0];
      for flags in 0_u8..16 {
         let view = flags & 1;
         let keyboard = flags >> 1 & 1;
         let press = flags >> 2 & 1;
         let hover = flags >> 3;
         state[0x154] = keyboard;
         state[0x15c] = press;
         state[0x15f] = hover;
         for tag in [-1_i64, 0, 3, 4, 5] {
            rows[0x4b0..0x4b8].copy_from_slice(&tag.to_le_bytes());
            for kind in [0, 1, 2] {
               rows[0x4b0 + 0x49c] = kind;
               for checked in [0, 1] {
                  rows[0x4b0 + 0x49d] = checked;
                  for index in [1, 2, usize::MAX] {
                     let reveal = if patched {
                        keyboard != 0 || (hover != 0 && press == 0)
                     } else {
                        (view | keyboard | hover) != 0
                     };
                     let expected = if reveal && index < 2 && tag <= 3 {
                        1
                     } else {
                        0xfe
                     };
                     // SAFETY: both arrays cover the fields referenced by the
                     // gate. It checks index against length before row access.
                     let result = unsafe { run(state.as_ptr(), rows.as_ptr(), index, 2, view) };
                     assert_eq!(
                        result, expected,
                        "flags={flags} tag={tag} kind={kind} index={index}"
                     );
                  }
               }
            }
         }
      }
      // SAFETY: no call or reference to this mapping survives the test.
      assert_eq!(unsafe { libc::munmap(page, code.len()) }, 0);
   }

   #[test]
   fn view_only_and_held_press_reveals_are_suppressed() {
      exercise(STOCK, false);
      exercise(POINTER_GATE, true);
   }
}
