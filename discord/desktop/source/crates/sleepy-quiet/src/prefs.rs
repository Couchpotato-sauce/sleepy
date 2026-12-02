//! Stops the periodic device-preferences rewrite.
//!
//! Discord persists `device_prefs.json` through its settings store. During a
//! call, the analytics heartbeat updates `LAST_CLIENT_HEARTBEAT_SESSION` about
//! once a second, the store queues a dirty entry, and a 500 ms debounce
//! serializes the whole file: about 12 KB every cycle, or roughly 56 KiB/min.
//! The heartbeat is a session liveness value, not a user setting.
//!
//! The dedicated saver is the closure at vtable `0x1aa4ded0 + 0x18`. Its first
//! check upgrades the store weak reference and, when that fails, takes the
//! stock early return. Forcing that branch makes the saver a no-op: the
//! in-memory session still updates, the dirty queue stays empty (so no memory
//! grows), and the file is only written by the ~86 user-setting callers. The
//! startup read, the logout clear and every real setting are untouched.
//!
//! The site is anchored on the RIP-relative load of the heartbeat key and
//! checked against the function's own je and epilogue bytes before the
//! two-byte edit.

use phoenix_hook::image::Image;

/// `lea rsi, [rip + LAST_CLIENT_HEARTBEAT_SESSION]` in the heartbeat saver.
const HEARTBEAT_LEA: [u8; 7] = [0x48, 0x8D, 0x35, 0xD7, 0x9C, 0xB6, 0xEA];
const HEARTBEAT_KEY: &[u8; 29] = b"LAST_CLIENT_HEARTBEAT_SESSION";
/// Distance from the saver's entry to that load.
const FUNC_FROM_LEA: usize = 0x16C;
/// The `Weak::upgrade` check and the early return it guards.
const BRANCH_FROM_FUNC: usize = 0x11;
const EPILOGUE_FROM_FUNC: usize = 0x119;
const WEAK_JE: [u8; 6] = [0x0F, 0x84, 0x02, 0x01, 0x00, 0x00];
const EPILOGUE: [u8; 11] =
   [0x48, 0x81, 0xC4, 0x88, 0x00, 0x00, 0x00, 0x5B, 0x41, 0x5E, 0xC3];
/// `nop` plus the same near `jmp`, keeping the original `+0x102` displacement.
const SKIP: [u8; 2] = [0x90, 0xE9];

pub(crate) fn install(image: &Image<'static>) {
   if std::env::var_os("SLEEPY_KEEP_HEARTBEAT_PREFS").is_some() {
      return;
   }
   let hits = crate::locs::find_bytes(image, "scan:heartbeat-prefs", &HEARTBEAT_LEA);
   let [site] = hits.as_slice() else {
      log::warn!("prefs: heartbeat saver matched {} times", hits.len());
      return;
   };
   let site = *site;
   let Some(func) = site.checked_sub(FUNC_FROM_LEA) else {
      return;
   };
   let Some(disp) = image.read(site + 3, 4).and_then(|bytes| bytes.try_into().ok()) else {
      return;
   };
   let literal = (site + 7).wrapping_add_signed(i32::from_le_bytes(disp) as isize);
   if image.read(literal, HEARTBEAT_KEY.len()) != Some(&HEARTBEAT_KEY[..]) {
      return;
   }
   let branch = func + BRANCH_FROM_FUNC;
   if image.read(branch, WEAK_JE.len()) != Some(&WEAK_JE[..]) {
      log::warn!("prefs: heartbeat weak check moved");
      return;
   }
   if image.read(func + EPILOGUE_FROM_FUNC, EPILOGUE.len()) != Some(&EPILOGUE[..]) {
      log::warn!("prefs: heartbeat early return moved");
      return;
   }
   // SAFETY: the key load is unique, the branch and epilogue bytes are
   // verified, and the edit keeps the branch's own displacement. Constructor
   // time, before any host thread runs.
   match unsafe { image.write_code(branch, &SKIP) } {
      Ok(()) => log::info!("prefs: heartbeat setter skipped @ {branch:#x}"),
      Err(err) => log::warn!("prefs: heartbeat: {err}"),
   }
}
