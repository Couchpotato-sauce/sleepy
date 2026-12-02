//! Reduces SQLite store churn by coalescing persist flushes and sizing the cache.
//!
//! Phoenix's persist actor wakes every 2 seconds after any gateway or message
//! update and commits small scattered batches into `cache.sqlite-wal` using a
//! 2,000 KiB SQLite page cache. Coalescing flushes to 120 seconds (overridable
//! via `SLEEPY_STORE_PERSIST_SECS`) and raising `cache_size` to 16 MiB
//! (`-16384`) collapses repeated B-tree leaf, `sqlite_schema`, and pointer-map
//! rewrites without disabling ACID durability, changing WAL semantics, or
//! dropping clean-shutdown flushes.
//!
//! Set `SLEEPY_NO_STORE_COALESCE=1` to keep Phoenix's stock 2s timer and
//! 2,000 KiB cache.

use phoenix_hook::image::Image;
use phoenix_sigs::desktop::{
   DEFAULT_DEBOUNCE_SECS,
   DEFAULT_SQLITE_CACHE_KIB,
   STOCK_DEBOUNCE_SECS,
   STOCK_SQLITE_CACHE_KIB,
   store_persist,
};

const MAX_DEBOUNCE_SECS: u32 = 3_600;

fn parse_debounce_secs(raw: Option<&str>) -> u32 {
   let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
      return DEFAULT_DEBOUNCE_SECS;
   };
   match raw.parse::<u32>() {
      Ok(secs) if (1..=MAX_DEBOUNCE_SECS).contains(&secs) => secs,
      _ => {
         log::warn!(
            "store persist: ignoring out-of-range SLEEPY_STORE_PERSIST_SECS={raw:?}, using {DEFAULT_DEBOUNCE_SECS}s"
         );
         DEFAULT_DEBOUNCE_SECS
      },
   }
}

pub fn install(image: &Image<'static>) {
   if std::env::var_os("SLEEPY_NO_STORE_COALESCE").is_some() {
      return;
   }
   let secs = parse_debounce_secs(std::env::var("SLEEPY_STORE_PERSIST_SECS").ok().as_deref());
   let found = match store_persist(image) {
      Ok(found) => found,
      Err(err) => {
         log::warn!("store persist: {err}; leaving stock timers and cache size");
         return;
      },
   };
   let stock_debounce = STOCK_DEBOUNCE_SECS.to_le_bytes();
   let stock_cache = STOCK_SQLITE_CACHE_KIB.to_le_bytes();
   if image.read(found.debounce_imm, 4) != Some(&stock_debounce)
      || image.read(found.sqlite_cache_imm, 4) != Some(&stock_cache)
   {
      log::warn!("store persist: unexpected immediate bytes; leaving stock settings");
      return;
   }
   let debounce_bytes = secs.to_le_bytes();
   let cache_bytes = DEFAULT_SQLITE_CACHE_KIB.to_le_bytes();
   let writes = [
      (found.debounce_imm, debounce_bytes.as_slice()),
      (found.sqlite_cache_imm, cache_bytes.as_slice()),
   ];
   // SAFETY: both immediates are verified inside single-instruction signed/packed
   // 32-bit immediate slots of Linux 2334 functions (`PersistRuntime` setup and
   // `SqliteOptions::default`), instruction lengths are unchanged, and this runs
   // from the single-threaded constructor before Discord threads start.
   match unsafe { image.write_code_batch(&writes) } {
      Ok(()) => log::info!(
         "store persist: debounce {}s (was {}s) @ {:#x}, sqlite cache {} KiB (was {} KiB) @ {:#x}",
         secs,
         STOCK_DEBOUNCE_SECS,
         found.debounce_imm,
         DEFAULT_SQLITE_CACHE_KIB,
         STOCK_SQLITE_CACHE_KIB,
         found.sqlite_cache_imm
      ),
      Err(err) => log::warn!("store persist: {err}"),
   }
}

#[cfg(test)]
mod tests {
   use super::*;

   #[test]
   fn debounce_override_rejects_zero_overflow_and_non_numeric() {
      assert_eq!(parse_debounce_secs(None), DEFAULT_DEBOUNCE_SECS);
      assert_eq!(parse_debounce_secs(Some("")), DEFAULT_DEBOUNCE_SECS);
      assert_eq!(parse_debounce_secs(Some("   ")), DEFAULT_DEBOUNCE_SECS);
      assert_eq!(parse_debounce_secs(Some("1")), 1);
      assert_eq!(parse_debounce_secs(Some("60")), 60);
      assert_eq!(parse_debounce_secs(Some("3600")), 3600);
      assert_eq!(parse_debounce_secs(Some("0")), DEFAULT_DEBOUNCE_SECS);
      assert_eq!(parse_debounce_secs(Some("3601")), DEFAULT_DEBOUNCE_SECS);
      assert_eq!(parse_debounce_secs(Some("-5")), DEFAULT_DEBOUNCE_SECS);
      assert_eq!(parse_debounce_secs(Some("abc")), DEFAULT_DEBOUNCE_SECS);
   }
}
