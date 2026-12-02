//! Verified SQLite persist debounce and cache size sites for Linux Phoenix 0.1.0.2334.
//!
//! Phoenix's session persist actor flushes dirty in-memory tables every 2 seconds
//! with a 2,000 KiB (`-2000`) SQLite page cache on a ~45 MB incremental-vacuum
//! WAL database. Lengthening the dirty debounce interval lets rapid gateway
//! updates coalesce in RAM before touching `cache.sqlite-wal`, and a 16 MiB
//! SQLite page cache avoids spilling hot index and pointer-map pages during
//! commits. Clean shutdown (`PersistAndDetachStore`) and the >20,000-item
//! backlog guard still flush immediately without waiting on the timer.
//!
//! Both sites are gated on the exact Linux 2334 build ID, unwind bounds, and
//! surrounding opcode bytes so any other build fails closed.

use phoenix_hook::image::{
   BuildId,
   Image,
};

use super::LINUX_2334_BUILD_ID;
use crate::Found;

const PERSIST_RUNTIME_FN: usize = 0x179a_bbd0;
const PERSIST_TIMERS_SITE: usize = 0x179a_be5a;
const PERSIST_DEBOUNCE_IMM_OFFSET: usize = 5;

const SQLITE_OPTIONS_FN: usize = 0x1831_9db0;
const SQLITE_CACHE_IMM_OFFSET: usize = 0x13;

/// Default dirty-flush debounce interval in seconds when patched (stock is 2s).
pub const DEFAULT_DEBOUNCE_SECS: u32 = 120;
/// Stock dirty-flush debounce interval in seconds.
pub const STOCK_DEBOUNCE_SECS: u32 = 2;
/// Default SQLite page cache size in KiB (`PRAGMA cache_size = -16384`; stock is `-2000`).
pub const DEFAULT_SQLITE_CACHE_KIB: u32 = 16_384;
/// Stock SQLite page cache size in KiB (`PRAGMA cache_size = -2000`).
pub const STOCK_SQLITE_CACHE_KIB: u32 = 2_000;

// Prologue + first GOT call at `0x179a_bbd0`.
const PERSIST_RUNTIME_HEAD: [u8; 30] = [
   0x55, 0x41, 0x57, 0x41, 0x56, 0x53, 0x48, 0x81, 0xec, 0x98, 0x01, 0x00, 0x00, 0x48, 0x89, 0xf3,
   0x49, 0x89, 0xfe, 0x48, 0x8d, 0x7c, 0x24, 0x30, 0xff, 0x15, 0x6a, 0xca, 0x32, 0x03,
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

// Entire 77-byte `SqliteStore::default_options` helper (`0x1831_9db0..0x1831_9dfd`).
// Byte offsets 0x13..0x17 hold low u32 `cache_size` (0x7d0 = 2000 KiB), and
// 0x17..0x1b hold high u32 `wal_autocheckpoint` (0x3e8 = 1000 pages).
const SQLITE_OPTIONS_STOCK: [u8; 77] = [
   0x53, 0x48, 0x83, 0xec, 0x30, 0x48, 0x89, 0xfb, 0x48, 0xc7, 0x44, 0x24, 0x18, 0x00, 0x00, 0x00,
   0x40, 0x48, 0xb8, 0xd0, 0x07, 0x00, 0x00, 0xe8, 0x03, 0x00, 0x00, 0x48, 0x89, 0x44, 0x24, 0x20,
   0xc7, 0x44, 0x24, 0x28, 0x00, 0x20, 0x00, 0x00, 0x48, 0xc7, 0x44, 0x24, 0x08, 0x05, 0x00, 0x00,
   0x00, 0xc7, 0x44, 0x24, 0x10, 0x00, 0x00, 0x00, 0x00, 0x48, 0x8d, 0x4c, 0x24, 0x08, 0xff, 0x15,
   0x1c, 0x76, 0xcd, 0x02, 0x48, 0x89, 0xd8, 0x48, 0x83, 0xc4, 0x30, 0x5b, 0xc3,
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
   if image.build_id.as_ref().map(BuildId::as_bytes) != Some(&LINUX_2334_BUILD_ID)
      || image.eh_frame_hdr.is_none()
      || image.pointer_width != 8
   {
      return Err("no verified store persist sites for this build".to_owned());
   }
   let base = image
      .segments
      .iter()
      .map(|segment| segment.addr)
      .min()
      .ok_or("no image base")?;
   let debounce_imm = debounce_site(image, base).ok_or("persist runtime timer shape changed")?;
   let sqlite_cache_imm =
      sqlite_options_site(image, base).ok_or("sqlite default options shape changed")?;
   Ok(StorePersistPatch {
      debounce_imm,
      sqlite_cache_imm,
   })
}

fn debounce_site(image: &Image<'_>, base: usize) -> Option<usize> {
   let func = base.checked_add(PERSIST_RUNTIME_FN)?;
   let site = base.checked_add(PERSIST_TIMERS_SITE)?;
   let (start, end) = image.function_bounds(site)?;
   if start != func
      || func.checked_add(PERSIST_RUNTIME_HEAD.len())? > end
      || site.checked_add(PERSIST_TIMERS_STOCK.len())? > end
      || !image.is_code(func)
      || !image.is_code(site)
      || image.read(func, PERSIST_RUNTIME_HEAD.len())? != PERSIST_RUNTIME_HEAD
      || image.read(site, PERSIST_TIMERS_STOCK.len())? != PERSIST_TIMERS_STOCK
   {
      return None;
   }
   site.checked_add(PERSIST_DEBOUNCE_IMM_OFFSET)
}

fn sqlite_options_site(image: &Image<'_>, base: usize) -> Option<usize> {
   let func = base.checked_add(SQLITE_OPTIONS_FN)?;
   let (start, end) = image.function_bounds(func)?;
   if start != func
      || end.checked_sub(start)? != SQLITE_OPTIONS_STOCK.len()
      || !image.is_code(func)
      || image.read(func, SQLITE_OPTIONS_STOCK.len())? != SQLITE_OPTIONS_STOCK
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
      let mut code = PERSIST_TIMERS_STOCK;
      let secs_hex = format!("{DEFAULT_DEBOUNCE_SECS:X}h");
      code[PERSIST_DEBOUNCE_IMM_OFFSET..PERSIST_DEBOUNCE_IMM_OFFSET + 4]
         .copy_from_slice(&DEFAULT_DEBOUNCE_SECS.to_le_bytes());

      let stock = phoenix_hook::x86::disasm(&PERSIST_TIMERS_STOCK, PERSIST_TIMERS_SITE, usize::MAX);
      let patched = phoenix_hook::x86::disasm(&code, PERSIST_TIMERS_SITE, usize::MAX);
      assert_eq!(stock.len(), 4);
      assert_eq!(patched.len(), 4);
      assert_eq!(patched[0].addr, stock[0].addr);
      assert_eq!(patched[0].len, stock[0].len);
      assert_eq!(patched[0].text, format!("mov qword ptr [rsp+30h],{secs_hex}"));
      for i in 1..4 {
         assert_eq!(patched[i].addr, stock[i].addr);
         assert_eq!(patched[i].text, stock[i].text);
      }
   }

   #[test]
   fn patched_sqlite_cache_keeps_autocheckpoint_and_adjacent_ops() {
      let mut code = SQLITE_OPTIONS_STOCK;
      code[SQLITE_CACHE_IMM_OFFSET..SQLITE_CACHE_IMM_OFFSET + 4]
         .copy_from_slice(&DEFAULT_SQLITE_CACHE_KIB.to_le_bytes());

      let stock = phoenix_hook::x86::disasm(&SQLITE_OPTIONS_STOCK, SQLITE_OPTIONS_FN, usize::MAX);
      let patched = phoenix_hook::x86::disasm(&code, SQLITE_OPTIONS_FN, usize::MAX);
      assert_eq!(stock.len(), patched.len());
      let packed = ((u64::from(STOCK_WAL_AUTOCHECKPOINT_PAGES)) << 32)
         | u64::from(DEFAULT_SQLITE_CACHE_KIB);
      assert_eq!(stock[4].text, "mov rax,3E8000007D0h");
      assert_eq!(patched[4].addr, stock[4].addr);
      assert_eq!(patched[4].len, stock[4].len);
      assert_eq!(patched[4].text, format!("mov rax,{packed:X}h"));
      for (i, (a, b)) in stock.iter().zip(&patched).enumerate() {
         if i == 4 {
            continue;
         }
         assert_eq!(b.addr, a.addr);
         assert_eq!(b.text, a.text);
      }
   }

   #[test]
   fn rejects_unknown_build_without_eh_frame() {
      use phoenix_hook::image::Segment;

      let image = Image {
         path:          String::new(),
         build_id:      None,
         segments:      vec![Segment {
            addr:       0x1000,
            bytes:      SQLITE_OPTIONS_STOCK.as_slice().into(),
            executable: true,
            writable:   false,
         }],
         eh_frame_hdr:  None,
         arm_exidx:     None,
         pdata:         None,
         pointer_width: 8,
      };
      assert!(store_persist(&image).is_err());
   }
}
