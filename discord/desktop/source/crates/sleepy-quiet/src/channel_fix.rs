//! Keep participant rows at their final height while voice membership changes.
//! The channel list calls the voice adapter through its vtable. With an
//! inactive window the adapter still refreshes the membership snapshot, clears
//! the maps and lets the default scale apply. Use that path on both edges.
//! Tag 11 has its own visibility spring. Use its built-in immediate spec (10).
//! Keep the window queries, timers, layout invalidations and shared scrollbars.

use crate::ui_patch::{Recipe, Site};

const VOICE_UPDATE: (usize, usize) = (0x0eec_8311, 0x0eec_99fe);

pub(super) const SIDEBAR: Recipe = Recipe {
   name: "voice row heights",
   opt_out: "SLEEPY_NO_CHANNEL_FIX",
   sites: &[
      Site {
         function: VOICE_UPDATE,
         at: 0x0eec_853c,
         stock: &[0x0f, 0x84, 0x6d, 0x0d, 0, 0],
         // After building a changed snapshot, take the existing replace and
         // clear path at 0xeec92af. Keep the end of the rel32 instruction.
         patch: &[0x90, 0xe9, 0x6d, 0x0d, 0, 0],
      },
      Site {
         function: VOICE_UPDATE,
         at: 0x0eec_92ab,
         stock: &[0x74, 0x77],
         // Unchanged snapshot. Clear any pending transitions at 0xeec9324.
         patch: &[0xeb, 0x77],
      },
      Site {
         function: (0x0d9d_5fa6, 0x0d9d_6174),
         at: 0x0d9d_6094,
         stock: &[0x74, 0x1f],
         // Fall through to the immediate vis-height spec, even with motion on.
         patch: &[0x90, 0x90],
      },
   ],
   pointers: &[
      (0x1add_90c0, VOICE_UPDATE.0),
      (0x1b63_5100, 0x0d93_6ed8),
      (0x1b59_1fc0, 0x1670_a3e0),
      (0x1b58_9e50, 0x1566_be60),
      (0x1b63_5888, 0x0d9d_5fa6),
   ],
   anchors: &[
      // Window query and its result.
      (
         0x0eec_8354,
         &[
            0x48, 0x89, 0xdf, 0xff, 0x15, 0xf3, 0x1a, 0x6c, 0x0c, 0x34, 0x01, 0x89, 0x84, 0x24,
            0xa0, 0x00, 0x00,
         ],
      ),
      (
         0x0eec_852f,
         &[
            0xe8, 0x31, 0x2a, 0xf1, 0xff, 0x80, 0xbc, 0x24, 0xa0, 0x00, 0x00, 0x00, 0x00,
         ],
      ),
      (
         0x0eec_929f,
         &[
            0x80, 0xbc, 0x24, 0xa0, 0x00, 0x00, 0x00, 0x00, 0x4c, 0x8b, 0x3c, 0x24,
         ],
      ),
      // Commit the new snapshot and release the old one before clearing.
      (
         0x0eec_92af,
         &[0x0f, 0x10, 0x84, 0x24, 0xc0, 0x00, 0x00, 0x00],
      ),
      (0x0eec_92f1, &[0xff, 0x15, 0xd1, 0xf5, 0x7a, 0x0c]),
      (0x0eec_931c, &[0xf3, 0x0f, 0x7f, 0x03]),
      (
         0x0eec_9324,
         &[0x4c, 0x89, 0xff, 0xe8, 0x7b, 0x62, 0xe5, 0xff],
      ),
      // Optional participant scale and its default.
      (
         0x0d9b_6579,
         &[
            0x41, 0xff, 0x50, 0x30, 0xa8, 0x01, 0x75, 0x08, 0xf3, 0x0f, 0x10, 0x05, 0x3f, 0xe5,
            0xf7, 0xf3,
         ],
      ),
      (0x0193_4ac8, &1.0_f32.to_le_bytes()),
      (
         0x0d9d_608c,
         &[0xff, 0x15, 0xbe, 0x3d, 0xbb, 0x0d, 0x84, 0xc0],
      ),
      (
         0x0d9d_6096,
         &[0xc7, 0x84, 0x24, 0xa0, 0, 0, 0, 10, 0, 0, 0, 0xeb, 0x46],
      ),
      (0x0d9d_60e9, &[0x48, 0x8b, 0x6c, 0x24, 8]),
      (0x0d9d_613c, &[0xff, 0x15, 0xbe, 0xef, 0xc5, 0x0d]),
      (0x01bb_ee74, b"vis-height"),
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
         assert_eq!(changed.at + bytes.len() + offset as usize, 0x0eec_92af);
      }
      assert_eq!([same.stock[0], same.patch[0]], [0x74, 0xeb]);
      for bytes in [same.stock, same.patch] {
         assert_eq!(same.at + bytes.len() + usize::from(bytes[1]), 0x0eec_9324);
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
