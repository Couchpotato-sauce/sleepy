//! Keep participant rows at their final height while voice membership changes.
//! The channel list calls the voice adapter through vtable 0x1a420d80. Slot
//! +0x18 updates the transition maps and +0x30 supplies a scale for tag 8.
//! With an inactive window the adapter still refreshes the membership snapshot,
//! clears the maps and lets 0xda8e1d1 supply 1.0. Use that path on both edges.
//! Tag 11 has its own visibility spring. Use its built-in immediate spec (10).
//! Keep the window queries, timers, layout invalidations and shared scrollbars.

use crate::ui_patch::{Recipe, Site};

const VOICE_UPDATE: (usize, usize) = (0x0e9d_8eb2, 0x0e9d_a601);

pub(super) const SIDEBAR: Recipe = Recipe {
   name: "voice row heights",
   opt_out: "SLEEPY_NO_CHANNEL_FIX",
   sites: &[
      Site {
         function: VOICE_UPDATE,
         at: 0x0e9d_9133,
         stock: &[0x0f, 0x84, 0x7e, 0x0d, 0, 0],
         // After building a changed snapshot, take the existing replace and
         // clear path at 0xe9d9eb7. Keep the end of the rel32 instruction.
         patch: &[0x90, 0xe9, 0x7e, 0x0d, 0, 0],
      },
      Site {
         function: VOICE_UPDATE,
         at: 0x0e9d_9eb3,
         stock: &[0x74, 0x73],
         // Unchanged snapshot. Clear any pending transitions at 0xe9d9f28.
         patch: &[0xeb, 0x73],
      },
      Site {
         function: (0x0dab_0949, 0x0dab_0b17),
         at: 0x0dab_0a37,
         stock: &[0x74, 0x1f],
         // Fall through to the immediate vis-height spec, even with motion on.
         patch: &[0x90, 0x90],
      },
   ],
   pointers: &[
      (0x1a42_0d98, VOICE_UPDATE.0),
      (0x1a42_0db0, 0x0e9d_8845),
      (0x1aca_57b8, 0x0e4d_2cd8),
      (0x1abc_c230, 0x15e2_c710),
      (0x1abc_2500, 0x14e2_c6c0),
      (0x1ac7_c158, 0x0da0_bfd3),
   ],
   anchors: &[
      // Window query and both reads of its result at rsp+0xb0.
      (
         0x0e9d_8edf,
         &[
            0xff, 0x15, 0x4b, 0x33, 0x1f, 0x0c, 0x88, 0x84, 0x24, 0xb0, 0, 0, 0,
         ],
      ),
      (
         0x0e9d_9126,
         &[
            0xe8, 0x32, 0x20, 0xf1, 0xff, 0x80, 0xbc, 0x24, 0xb0, 0, 0, 0, 0,
         ],
      ),
      (
         0x0e9d_9ea6,
         &[
            0x80, 0xbc, 0x24, 0xb0, 0, 0, 0, 0, 0x4c, 0x8b, 0x7c, 0x24, 8,
         ],
      ),
      // Commit the new snapshot and release the old one before clearing.
      (0x0e9d_9eb7, &[0x0f, 0x10, 0x84, 0x24, 0xc0, 0, 0, 0]),
      (0x0e9d_9ef9, &[0xff, 0x15, 0xb9, 0xb8, 0x2c, 0x0c]),
      (0x0e9d_9f24, &[0xf3, 0x0f, 0x7f, 0x03]),
      (
         0x0e9d_9f28,
         &[0x4c, 0x89, 0xff, 0xe8, 0xa4, 0x3e, 0xe4, 0xff],
      ),
      // Optional participant scale and its default.
      (
         0x0da8_e1c9,
         &[
            0x41, 0xff, 0x50, 0x30, 0xa8, 1, 0x75, 8, 0xf3, 0x0f, 0x10, 5, 0x37, 0x82, 0xe1, 0xf3,
         ],
      ),
      (0x018a_6410, &1.0_f32.to_le_bytes()),
      (
         0x0dab_0a2f,
         &[0xff, 0x15, 0xcb, 0x1a, 0x11, 0x0d, 0x84, 0xc0],
      ),
      (
         0x0dab_0a39,
         &[0xc7, 0x84, 0x24, 0xa0, 0, 0, 0, 10, 0, 0, 0, 0xeb, 0x46],
      ),
      (0x0dab_0a8c, &[0x48, 0x8b, 0x6c, 0x24, 8]),
      (0x0dab_0adf, &[0xff, 0x15, 0x73, 0xb6, 0x1c, 0x0d]),
      (0x01a7_949f, b"vis-height"),
   ],
};

#[cfg(test)]
mod tests {
   use super::SIDEBAR;

   #[test]
   fn both_snapshot_edges_land_on_the_inactive_paths() {
      let [changed, same, visibility] = SIDEBAR.sites else {
         panic!("unexpected write set")
      };
      assert_eq!(&changed.stock[..2], &[0x0f, 0x84]);
      assert_eq!(&changed.patch[..2], &[0x90, 0xe9]);
      for bytes in [changed.stock, changed.patch] {
         let offset = u32::from_le_bytes(bytes[2..].try_into().unwrap());
         assert_eq!(changed.at + bytes.len() + offset as usize, 0x0e9d_9eb7);
      }
      assert_eq!([same.stock[0], same.patch[0]], [0x74, 0xeb]);
      for bytes in [same.stock, same.patch] {
         assert_eq!(same.at + bytes.len() + usize::from(bytes[1]), 0x0e9d_9f28);
      }
      assert_eq!(visibility.patch, &[0x90, 0x90]);
      let (_, immediate) = SIDEBAR
         .anchors
         .iter()
         .find(|(at, _)| *at == visibility.at + 2)
         .unwrap();
      assert_eq!(&immediate[7..11], &10u32.to_le_bytes());
   }
}
