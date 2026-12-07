//! Verified SQLite persist debounce and cache size sites for Linux Phoenix.
//!
//! Phoenix's session persist actor flushes dirty in-memory tables every 2 seconds
//! with a 2,000 KiB (`-2000`) SQLite page cache on a ~45 MB incremental-vacuum
//! WAL database. Lengthening the dirty debounce interval lets rapid gateway
//! updates coalesce in RAM before touching `cache.sqlite-wal`, and a 16 MiB
//! SQLite page cache avoids spilling hot index and pointer-map pages during
//! commits. Clean shutdown (`PersistAndDetachStore`) and the >20,000-item
//! backlog guard still flush immediately without waiting on the timer.
//!
//! Both sites are gated on the exact build ID, unwind bounds, and surrounding
//! opcode bytes so any other build fails closed.

use phoenix_hook::image::{
   BuildId,
   Image,
};

use super::{LINUX_2498_BUILD_ID, LINUX_100825_BUILD_ID};
use crate::Found;

const PERSIST_DEBOUNCE_IMM_OFFSET: usize = 5;
// The low u32 of the packed default options immediate. The high u32 is
// `wal_autocheckpoint` (1,000 pages) and must not change.
const SQLITE_CACHE_IMM_OFFSET: usize = 0x13;

/// Default dirty-flush debounce interval in seconds when patched (stock is 2s).
pub const DEFAULT_DEBOUNCE_SECS: u32 = 120;
/// Stock dirty-flush debounce interval in seconds.
pub const STOCK_DEBOUNCE_SECS: u32 = 2;
/// Default SQLite page cache size in KiB (`PRAGMA cache_size = -16384`; stock is `-2000`).
pub const DEFAULT_SQLITE_CACHE_KIB: u32 = 16_384;
/// Stock SQLite page cache size in KiB (`PRAGMA cache_size = -2000`).
pub const STOCK_SQLITE_CACHE_KIB: u32 = 2_000;

struct Recipe {
   build_id:       &'static [u8; 20],
   runtime:        usize,
   timers:         usize,
   timers_stock:   &'static [u8],
   runtime_head:   [u8; 30],
   sqlite_options: usize,
   sqlite_stock:   [u8; 77],
}

const RECIPES: &[Recipe] = &[
   Recipe {
      build_id:       &LINUX_2498_BUILD_ID,
      runtime:        0x186b_32f0,
      timers:         0x186b_35d0,
      timers_stock:   &PERSIST_TIMERS_STOCK,
      runtime_head:   [
         0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x53, 0x48, 0x81, 0xec, 0xf0, 0x01, 0x00,
         0x00, 0x48, 0x89, 0xf3, 0x49, 0x89, 0xfe, 0x48, 0x8d, 0x7c, 0x24, 0x30, 0xff, 0x15,
         0x70, 0x52,
      ],
      sqlite_options: 0x0ac8_b4d0,
      sqlite_stock:   [
         0x53, 0x48, 0x83, 0xec, 0x30, 0x48, 0x89, 0xfb, 0x48, 0xc7, 0x44, 0x24, 0x18, 0x00,
         0x00, 0x00, 0x02, 0x48, 0xb8, 0xd0, 0x07, 0x00, 0x00, 0xe8, 0x03, 0x00, 0x00, 0x48,
         0x89, 0x44, 0x24, 0x20, 0xc7, 0x44, 0x24, 0x28, 0x00, 0x20, 0x00, 0x00, 0x48, 0xc7,
         0x44, 0x24, 0x08, 0x05, 0x00, 0x00, 0x00, 0xc7, 0x44, 0x24, 0x10, 0x00, 0x00, 0x00,
         0x00, 0x48, 0x8d, 0x4c, 0x24, 0x08, 0xff, 0x15, 0x1c, 0x51, 0xad, 0x10, 0x48, 0x89,
         0xd8, 0x48, 0x83, 0xc4, 0x30, 0x5b, 0xc3,
      ],
   },
   Recipe {
      build_id:       &LINUX_100825_BUILD_ID,
      runtime:        0x1531_c310,
      timers:         0x1531_c6a8,
      timers_stock:   &PERSIST_TIMERS_STOCK_100825,
      runtime_head:   [
         0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x53, 0x48, 0x81, 0xec, 0x08,
         0x02, 0x00, 0x00, 0x49, 0x89, 0xcf, 0x48, 0x89, 0xd3, 0x49, 0x89, 0xf4, 0x49, 0x89,
         0xfe, 0x48,
      ],
      sqlite_options: 0x15ce_6490,
      sqlite_stock:   [
         0x53, 0x48, 0x83, 0xec, 0x30, 0x48, 0x89, 0xfb, 0x48, 0xc7, 0x44, 0x24, 0x18, 0x00,
         0x00, 0x00, 0x02, 0x48, 0xb8, 0xd0, 0x07, 0x00, 0x00, 0xe8, 0x03, 0x00, 0x00, 0x48,
         0x89, 0x44, 0x24, 0x20, 0xc7, 0x44, 0x24, 0x28, 0x00, 0x20, 0x00, 0x00, 0x48, 0xc7,
         0x44, 0x24, 0x08, 0x05, 0x00, 0x00, 0x00, 0xc7, 0x44, 0x24, 0x10, 0x00, 0x00, 0x00,
         0x00, 0x48, 0x8d, 0x4c, 0x24, 0x08, 0xff, 0x15, 0x4c, 0x49, 0xcf, 0x02, 0x48, 0x89,
         0xd8, 0x48, 0x83, 0xc4, 0x30, 0x5b, 0xc3,
      ],
   },
];

// `mov qword ptr [rsp+30h], 2` (timer_A secs, at +5..+9)
// `mov dword ptr [rsp+38h], 0` (timer_A nanos)
// `mov qword ptr [rsp+40h], 12Ch` (timer_B secs = 300)
// `mov dword ptr [rsp+48h], 0` (timer_B nanos)
const PERSIST_TIMERS_STOCK: [u8; 34] = [
   0x48, 0xc7, 0x44, 0x24, 0x30, 0x02, 0x00, 0x00, 0x00, 0xc7, 0x44, 0x24, 0x38, 0x00, 0x00, 0x00,
   0x00, 0x48, 0xc7, 0x44, 0x24, 0x40, 0x2c, 0x01, 0x00, 0x00, 0xc7, 0x44, 0x24, 0x48, 0x00, 0x00,
   0x00, 0x00,
];

// Same timer pair in build 100825: `[rsp+78h]` (`disp8`) and `[rsp+80h..+90h]`
// (`disp32`).
const PERSIST_TIMERS_STOCK_100825: [u8; 43] = [
   0x48, 0xc7, 0x44, 0x24, 0x78, 0x02, 0x00, 0x00, 0x00, 0xc7, 0x84, 0x24, 0x80, 0x00, 0x00, 0x00,
   0x00, 0x00, 0x00, 0x00, 0x48, 0xc7, 0x84, 0x24, 0x88, 0x00, 0x00, 0x00, 0x2c, 0x01, 0x00, 0x00,
   0xc7, 0x84, 0x24, 0x90, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];

/// Verified immediate addresses inside Phoenix's persist runtime and SQLite option defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StorePersistPatch {
   /// Virtual address of the 4-byte `timer_A` debounce seconds immediate.
   pub debounce_imm:     usize,
   /// Virtual address of the 4-byte SQLite `cache_size` KiB immediate.
   pub sqlite_cache_imm: usize,
}

/// Finds the verified persist debounce and SQLite cache option immediates or refuses to patch.
pub fn store_persist(image: &Image<'_>) -> Found<StorePersistPatch> {
   const UNSUPPORTED: &str = "no verified store persist sites for this build";
   if image.eh_frame_hdr.is_none() || image.pointer_width != 8 {
      return Err(UNSUPPORTED.to_owned());
   }
   let build_id = image.build_id.as_ref().map(BuildId::as_bytes);
   let recipe = RECIPES.iter().find(|recipe| build_id == Some(recipe.build_id)).ok_or(UNSUPPORTED)?;
   let base = image
      .segments
      .iter()
      .map(|segment| segment.addr)
      .min()
      .ok_or("no image base")?;
   let debounce_imm = debounce_site(image, base, recipe).ok_or("persist runtime timer shape changed")?;
   let sqlite_cache_imm = sqlite_options_site(image, base, recipe).ok_or("sqlite default options shape changed")?;
   Ok(StorePersistPatch {
      debounce_imm,
      sqlite_cache_imm,
   })
}

fn debounce_site(image: &Image<'_>, base: usize, recipe: &Recipe) -> Option<usize> {
   let func = base.checked_add(recipe.runtime)?;
   let site = base.checked_add(recipe.timers)?;
   let (start, end) = image.function_bounds(site)?;
   if start != func
      || func.checked_add(recipe.runtime_head.len())? > end
      || site.checked_add(recipe.timers_stock.len())? > end
      || !image.is_code(func)
      || !image.is_code(site)
      || image.read(func, recipe.runtime_head.len())? != recipe.runtime_head
      || image.read(site, recipe.timers_stock.len())? != recipe.timers_stock
   {
      return None;
   }
   site.checked_add(PERSIST_DEBOUNCE_IMM_OFFSET)
}

fn sqlite_options_site(image: &Image<'_>, base: usize, recipe: &Recipe) -> Option<usize> {
   let func = base.checked_add(recipe.sqlite_options)?;
   let (start, end) = image.function_bounds(func)?;
   if start != func
      || end.checked_sub(start)? != recipe.sqlite_stock.len()
      || !image.is_code(func)
      || image.read(func, recipe.sqlite_stock.len())? != recipe.sqlite_stock
   {
      return None;
   }
   func.checked_add(SQLITE_CACHE_IMM_OFFSET)
}

#[cfg(test)]
mod tests {
   use super::*;

   const STOCK_WAL_AUTOCHECKPOINT_PAGES: u32 = 1_000;

   #[test]
   fn patched_debounce_keeps_timer_instruction_boundaries() {
      let secs_hex = format!("{DEFAULT_DEBOUNCE_SECS:X}h");
      for recipe in RECIPES {
         let mut code = recipe.timers_stock.to_vec();
         code[PERSIST_DEBOUNCE_IMM_OFFSET..PERSIST_DEBOUNCE_IMM_OFFSET + 4]
            .copy_from_slice(&DEFAULT_DEBOUNCE_SECS.to_le_bytes());

         let at = recipe.timers;
         let stock = phoenix_hook::x86::disasm(recipe.timers_stock, at, usize::MAX);
         let patched = phoenix_hook::x86::disasm(&code, at, usize::MAX);
         assert_eq!(stock.len(), 4);
         assert_eq!(patched.len(), 4);
         assert_eq!(patched[0].addr, stock[0].addr);
         assert_eq!(patched[0].len, stock[0].len);
         assert!(patched[0].text.starts_with("mov qword ptr [rsp+"));
         assert!(patched[0].text.ends_with(&format!(",{secs_hex}")));
         for i in 1..4 {
            assert_eq!(patched[i].addr, stock[i].addr);
            assert_eq!(patched[i].text, stock[i].text);
         }
      }
   }

   #[test]
   fn patched_sqlite_cache_keeps_autocheckpoint_and_adjacent_ops() {
      let packed = ((u64::from(STOCK_WAL_AUTOCHECKPOINT_PAGES)) << 32)
         | u64::from(DEFAULT_SQLITE_CACHE_KIB);
      for recipe in RECIPES {
         let mut code = recipe.sqlite_stock;
         code[SQLITE_CACHE_IMM_OFFSET..SQLITE_CACHE_IMM_OFFSET + 4]
            .copy_from_slice(&DEFAULT_SQLITE_CACHE_KIB.to_le_bytes());
         let stock = phoenix_hook::x86::disasm(&recipe.sqlite_stock, recipe.sqlite_options, usize::MAX);
         let patched = phoenix_hook::x86::disasm(&code, recipe.sqlite_options, usize::MAX);
         assert_eq!(stock.len(), patched.len());
         assert_eq!(stock[4].text, "mov rax,3E8000007D0h");
         assert_eq!(patched[4].text, format!("mov rax,{packed:X}h"));
         for (i, (a, b)) in stock.iter().zip(&patched).enumerate() {
            assert_eq!(b.addr, a.addr);
            assert_eq!(b.len, a.len);
            if i != 4 {
               assert_eq!(b.text, a.text);
            }
         }
      }
   }

   #[test]
   fn requires_both_a_known_build_id_and_unwind_table() {
      use phoenix_hook::image::Segment;

      let mut image = Image {
         path:          String::new(),
         build_id:      None,
         segments:      vec![Segment {
            addr:       0x1000,
            bytes:      RECIPES[0].sqlite_stock.as_slice().into(),
            executable: true,
            writable:   false,
         }],
         eh_frame_hdr:  Some(0x1000),
         arm_exidx:     None,
         pdata:         None,
         pointer_width: 8,
      };
      let unsupported = "no verified store persist sites for this build";
      for recipe in RECIPES {
         image.build_id = None;
         image.eh_frame_hdr = Some(0x1000);
         assert_eq!(store_persist(&image).unwrap_err(), unsupported);
         image.build_id = Some(BuildId::from_bytes(recipe.build_id).unwrap());
         image.eh_frame_hdr = None;
         assert_eq!(store_persist(&image).unwrap_err(), unsupported);
      }
   }
}
