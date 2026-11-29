//! Blocks the app's crash-handler child.
//!
//! The app re-execs its own binary with the `Discord Phoenix Crash Handler`
//! argv. That process maps the full client and costs about 78 MB; the
//! `CRASH_REPORTS` environment value does not stop it. Interpose only the
//! `posix_spawnp` call whose argv names the handler, and leave every media or
//! tool child alone.

use std::ffi::CStr;
use std::os::raw::{c_char, c_int, c_void};
use std::sync::OnceLock;

type SpawnP = unsafe extern "C" fn(
   *mut c_int,
   *const c_char,
   *const c_void,
   *const c_void,
   *const *mut c_char,
   *const *mut c_char,
) -> c_int;
type ExecVp = unsafe extern "C" fn(*const c_char, *const *mut c_char) -> c_int;

static NEXT: OnceLock<Option<SpawnP>> = OnceLock::new();
static EXEC_NEXT: OnceLock<Option<ExecVp>> = OnceLock::new();
const HANDLER: &[u8] = b"Discord Phoenix Crash Handler";

fn lookup_spawn() -> Option<SpawnP> {
   // SAFETY: RTLD_NEXT resolves the next definition of this symbol.
   let symbol = unsafe { libc::dlsym(libc::RTLD_NEXT, c"posix_spawnp".as_ptr()) };
   // SAFETY: glibc's `posix_spawnp` has this signature.
   (!symbol.is_null()).then(|| unsafe { std::mem::transmute::<*mut c_void, SpawnP>(symbol) })
}

fn lookup_exec() -> Option<ExecVp> {
   // SAFETY: RTLD_NEXT resolves the next definition of this symbol.
   let symbol = unsafe { libc::dlsym(libc::RTLD_NEXT, c"execvp".as_ptr()) };
   // SAFETY: glibc's `execvp` has this signature.
   (!symbol.is_null()).then(|| unsafe { std::mem::transmute::<*mut c_void, ExecVp>(symbol) })
}

/// Resolves the next symbols before the app starts any threads, so a
/// forked child never enters `dlsym`.
pub fn install() {
   let _ = NEXT.set(lookup_spawn());
   let _ = EXEC_NEXT.set(lookup_exec());
}

fn is_handler_name(name: &[u8]) -> bool {
   name == HANDLER
}

fn is_handler(argv: *const *mut c_char) -> bool {
   if argv.is_null() {
      return false;
   }
   for index in 0..4 {
      // SAFETY: libc passes a null-terminated argv; four entries stay inside
      // the terminator when the vector is shorter.
      let arg = unsafe { *argv.add(index) };
      if arg.is_null() {
         break;
      }
      // SAFETY: every non-null argv entry is a NUL-terminated string.
      let name = unsafe { CStr::from_ptr(arg) }.to_bytes();
      if is_handler_name(name) {
         return true;
      }
   }
   false
}

/// Interposes the spawn of the crash-handler child and returns `ENOENT`.
/// All other `posix_spawnp` calls go to glibc unchanged.
///
/// # Safety
///
/// Every pointer must follow the C library's `posix_spawnp` contract; `argv`
/// is a null-terminated array of NUL-terminated strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn posix_spawnp(
   pid: *mut c_int,
   file: *const c_char,
   file_actions: *const c_void,
   attrp: *const c_void,
   argv: *const *mut c_char,
   envp: *const *mut c_char,
) -> c_int {
   if crate::active() && is_handler(argv) {
      return libc::ENOENT;
   }
   let Some(next) = *NEXT.get_or_init(lookup_spawn) else {
      return libc::ENOSYS;
   };
   // SAFETY: forwards the caller's valid arguments.
   unsafe { next(pid, file, file_actions, attrp, argv, envp) }
}

/// Fallback for a spawn path that forks and then calls `execvp`.
///
/// # Safety
///
/// `file` must be a valid NUL-terminated C string and `argv` a null-terminated
/// array of NUL-terminated strings, as `execvp` requires.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn execvp(file: *const c_char, argv: *const *mut c_char) -> c_int {
   if crate::active() && is_handler(argv) {
      // SAFETY: errno is thread-local and writable.
      unsafe { *libc::__errno_location() = libc::ENOENT };
      return -1;
   }
   let next = EXEC_NEXT.get_or_init(lookup_exec);
   let Some(next) = *next else {
      // SAFETY: errno is thread-local and writable.
      unsafe { *libc::__errno_location() = libc::ENOSYS };
      return -1;
   };
   // SAFETY: forwards the caller's valid arguments.
   unsafe { next(file, argv) }
}

#[cfg(test)]
mod tests {
   use super::*;

   #[test]
   fn matches_only_the_crash_handler_name() {
      assert!(is_handler_name(b"Discord Phoenix Crash Handler"));
      assert!(!is_handler_name(b"discord-openh264-helper"));
      assert!(!is_handler_name(b"Discord Phoenix"));
   }
}
