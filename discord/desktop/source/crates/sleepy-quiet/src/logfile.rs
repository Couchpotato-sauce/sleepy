//! Discard the per-app log files.
//!
//! The media engine writes `libdiscord.log` at debug level, outside
//! `RUST_LOG`, and the app's own `discord-desktop.log` is a file sink as well.
//! The journal keeps errors and the voice-jitter warnings; these files only
//! fill the disk. Opens under `.../discord-phoenix/logs/`,
//! `.../discord-phoenix/voice-logs/`, the crash queue and `perf-run.json` are
//! redirected to `/dev/null`, so the app sees an ordinary empty file and the
//! record never reaches a real inode. The SQLite store, settings, login and
//! caches are not matched. The loader's own `quiet.log` lives in the data
//! directory and is not matched. The match is on the path string, so a
//! relative name opened through a directory descriptor is not redirected.

use std::ffi::CStr;
use std::os::raw::{c_char, c_int, c_void};
use std::sync::OnceLock;

type Fopen = unsafe extern "C" fn(*const c_char, *const c_char) -> *mut libc::FILE;
const RTLD_NEXT: *mut c_void = -1isize as *mut c_void;

unsafe extern "C" {
   fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

const DEV_NULL: &[u8] = b"/dev/null\0";

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
   !needle.is_empty() && memchr::memmem::find(haystack, needle).is_some()
}

fn is_log_path(path: &[u8]) -> bool {
   // Every redirect target lives under this directory. Gate the four
   // patterns on one SIMD search so ordinary media and cache opens are cheap.
   if !contains(path, b"/discord-phoenix/") {
      return false;
   }
   (contains(path, b"/discord-phoenix/logs/")
      && (path.ends_with(b".log") || contains(path, b".log.")))
      || contains(path, b"/discord-phoenix/voice-logs/")
      || contains(path, b"/discord-phoenix/crashes/")
      || is_perf_run(path)
}

/// The app writes `perf-run.json` and its atomic temp beside it; a file that
/// merely contains the name is not ours to redirect.
fn is_perf_run(path: &[u8]) -> bool {
   let name = path.rsplit(|&byte| byte == b'/').next().unwrap_or(path);
   name == b"perf-run.json" || name.starts_with(b".perf-run.json")
}

fn redirected(path: *const c_char, flags: c_int) -> Option<c_int> {
   if path.is_null() {
      return None;
   }
   // SAFETY: the host passes a NUL-terminated path. The match is a byte
   // scan, so a post-fork child cannot block on the allocator.
   let text = unsafe { CStr::from_ptr(path) }.to_bytes();
   if flags & (libc::O_DIRECTORY | libc::O_TMPFILE) != 0 || !is_log_path(text) {
      return None;
   }
   // `/dev/null` already exists; an exclusive create against it would fail.
   let flags = flags & !(libc::O_CREAT | libc::O_EXCL);
   // SAFETY: openat with a static path, the caller's flags and no create.
   let fd = unsafe {
      libc::syscall(
         libc::SYS_openat,
         libc::AT_FDCWD,
         DEV_NULL.as_ptr().cast::<c_char>(),
         flags,
         0,
      )
   };
   Some(fd as c_int)
}

fn passthrough(dirfd: c_int, path: *const c_char, flags: c_int, mode: libc::mode_t) -> c_int {
   // SAFETY: openat with the caller's valid path, flags and mode.
   unsafe { libc::syscall(libc::SYS_openat, dirfd, path, flags, mode) as c_int }
}

fn real_fopen(name: &'static [u8]) -> Option<Fopen> {
   static FOPEN: OnceLock<Option<Fopen>> = OnceLock::new();
   static FOPEN64: OnceLock<Option<Fopen>> = OnceLock::new();
   let slot = if name == b"fopen\0" { &FOPEN } else { &FOPEN64 };
   *slot.get_or_init(|| {
      // SAFETY: RTLD_NEXT resolves the libc symbol after this object.
      let ptr = unsafe { dlsym(RTLD_NEXT, name.as_ptr().cast::<c_char>()) };
      if ptr.is_null() {
         None
      } else {
         // SAFETY: dlopen/dlsym returned the real "fopen" symbol, whose C
         // signature is the `Fopen` type.
         Some(unsafe { std::mem::transmute::<*mut c_void, Fopen>(ptr) })
      }
   })
}

unsafe fn fopen_redirect(
   path: *const c_char,
   mode: *const c_char,
   name: &'static [u8],
) -> *mut libc::FILE {
   let Some(real) = real_fopen(name) else {
      return std::ptr::null_mut();
   };
   if !crate::active() || path.is_null() {
      // SAFETY: forwards the caller's valid fopen arguments.
      return unsafe { real(path, mode) };
   }
   // SAFETY: the host passes a NUL-terminated path.
   let text = unsafe { CStr::from_ptr(path) }.to_bytes();
   if is_log_path(text) {
      // SAFETY: /dev/null and the caller's mode are valid.
      unsafe { real(DEV_NULL.as_ptr().cast::<c_char>(), mode) }
   } else {
      // SAFETY: forwards the caller's valid fopen arguments.
      unsafe { real(path, mode) }
   }
}

/// # Safety
///
/// `path` must be null or a valid NUL-terminated C string, and `flags`/`mode`
/// must follow the C library's `open` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn open64(path: *const c_char, flags: c_int, mode: libc::mode_t) -> c_int {
   if !crate::active() {
      return passthrough(libc::AT_FDCWD, path, flags, mode);
   }
   if let Some(fd) = redirected(path, flags) {
      return fd;
   }
   passthrough(libc::AT_FDCWD, path, flags, mode)
}

/// # Safety
///
/// `dirfd`, `path`, `flags` and `mode` must follow the C library's `openat`
/// contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn openat64(
   dirfd: c_int,
   path: *const c_char,
   flags: c_int,
   mode: libc::mode_t,
) -> c_int {
   if !crate::active() {
      return passthrough(dirfd, path, flags, mode);
   }
   if let Some(fd) = redirected(path, flags) {
      return fd;
   }
   passthrough(dirfd, path, flags, mode)
}

/// # Safety
///
/// `path` and `mode` follow the C library's `fopen` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fopen(path: *const c_char, mode: *const c_char) -> *mut libc::FILE {
   // SAFETY: forwards the caller's valid fopen arguments.
   unsafe { fopen_redirect(path, mode, b"fopen\0") }
}

/// # Safety
///
/// Same contract as [`fopen`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fopen64(path: *const c_char, mode: *const c_char) -> *mut libc::FILE {
   // SAFETY: forwards the caller's valid fopen arguments.
   unsafe { fopen_redirect(path, mode, b"fopen64\0") }
}

#[cfg(test)]
mod tests {
   use super::is_log_path;

   #[test]
   fn matches_only_app_log_files() {
      assert!(is_log_path(
         b"/home/x/.local/state/discord-phoenix/logs/libdiscord.log"
      ));
      assert!(is_log_path(
         b"/home/x/.local/state/discord-phoenix/logs/libdiscord.1.log"
      ));
      assert!(is_log_path(
         b"/home/x/.local/state/discord-phoenix/logs/discord-desktop.log.1"
      ));
      assert!(is_log_path(
         b"/home/x/.local/share/discord-phoenix/voice-logs/voice.log"
      ));
      assert!(is_log_path(
         b"/home/x/.local/share/discord-phoenix/crashes/sentry-user"
      ));
      assert!(is_log_path(
         b"/home/x/.local/share/discord-phoenix/perf-run.json"
      ));
      assert!(is_log_path(
         b"/home/x/.local/share/discord-phoenix/.perf-run.json.tmp"
      ));
      assert!(!is_log_path(
         b"/home/x/.local/share/discord-phoenix/quiet.log"
      ));
      assert!(!is_log_path(
         b"/home/x/.local/share/discord-phoenix/my-perf-run.json"
      ));
      assert!(!is_log_path(
         b"/home/x/.local/share/discord-phoenix/device_prefs.json"
      ));
      assert!(!is_log_path(
         b"/home/x/.local/share/discord-phoenix/store/1/cache.sqlite"
      ));
      assert!(!is_log_path(b"/home/x/.local/state/discord-phoenix/logs"));
   }
}
