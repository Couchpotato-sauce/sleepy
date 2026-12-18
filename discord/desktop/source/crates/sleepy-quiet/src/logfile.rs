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
//! directory and is not matched. Absolute paths must stay under the app's
//! `discord-phoenix` directory; plain relative `crashes/...` and
//! `perf-run.json` names are also matched for dirfd opens.

use std::ffi::CStr;
use std::os::raw::{c_char, c_int, c_void};
use std::sync::atomic::{AtomicPtr, Ordering};

type Fopen = unsafe extern "C" fn(*const c_char, *const c_char) -> *mut libc::FILE;
const RTLD_NEXT: *mut c_void = -1isize as *mut c_void;

unsafe extern "C" {
   fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

const DEV_NULL: &[u8] = b"/dev/null\0";

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
   !needle.is_empty() && memchr::memmem::find(haystack, needle).is_some()
}

fn has_dotdot(path: &[u8]) -> bool {
   path.split(|&byte| byte == b'/').any(|part| part == b"..")
}

fn is_log_path(path: &[u8]) -> bool {
   if has_dotdot(path) {
      return false;
   }
   // App-data opens normally arrive absolute. The crash queue and perf marker
   // can also be opened relative to the data directory through a dirfd, so
   // match those two basenames on plain relative paths too.
   if !contains(path, b"/discord-phoenix/") {
      if path.starts_with(b"/") {
         return false;
      }
      let relative = path.strip_prefix(b"./").unwrap_or(path);
      return relative == b"crashes"
         || relative.starts_with(b"crashes/")
         || (!relative.contains(&b'/') && is_perf_run(relative));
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

static FOPEN_NEXT: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static FOPEN64_NEXT: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

/// Resolves the next `fopen`/`fopen64` symbols once, before any host thread
/// can fork or open a log file.
pub fn install() {
   for (name, slot) in [
      (b"fopen\0".as_slice(), &FOPEN_NEXT),
      (b"fopen64\0".as_slice(), &FOPEN64_NEXT),
   ] {
      // SAFETY: RTLD_NEXT resolves the libc symbol after this object.
      let ptr = unsafe { dlsym(RTLD_NEXT, name.as_ptr().cast::<c_char>()) };
      if !ptr.is_null() {
         let _ = slot.compare_exchange(
            std::ptr::null_mut(),
            ptr,
            Ordering::Release,
            Ordering::Relaxed,
         );
      }
   }
}

fn real_fopen(name: &'static [u8]) -> Option<Fopen> {
   let slot = if name == b"fopen\0" {
      &FOPEN_NEXT
   } else {
      &FOPEN64_NEXT
   };
   let ptr = slot.load(Ordering::Acquire);
   if ptr.is_null() {
      return None;
   }
   // SAFETY: `install` stored the result of resolving the real symbol.
   Some(unsafe { std::mem::transmute::<*mut c_void, Fopen>(ptr) })
}

unsafe fn fopen_redirect(
   path: *const c_char,
   mode: *const c_char,
   name: &'static [u8],
) -> *mut libc::FILE {
   let Some(real) = real_fopen(name) else {
      // SAFETY: errno is thread-local and writable.
      unsafe { *libc::__errno_location() = libc::ENOSYS };
      return std::ptr::null_mut();
   };
   if !crate::active() || path.is_null() {
      // SAFETY: forwards the caller's valid fopen arguments.
      return unsafe { real(path, mode) };
   }
   // SAFETY: the host passes a NUL-terminated path.
   let text = unsafe { CStr::from_ptr(path) }.to_bytes();
   if is_log_path(text) {
      // `/dev/null` already exists; drop C11 exclusive `x` from the mode.
      let mut clean = [0 as c_char; 8];
      if mode.is_null() {
         clean[0] = b'r'.cast_signed();
      } else {
         // SAFETY: the caller passes a NUL-terminated fopen mode string.
         let raw = unsafe { CStr::from_ptr(mode) }.to_bytes();
         let keep = raw
            .iter()
            .copied()
            .filter(|&byte| byte != b'x' && byte != b'X')
            .take(clean.len() - 1);
         for (slot, byte) in clean.iter_mut().zip(keep) {
            *slot = byte.cast_signed();
         }
      }
      // SAFETY: /dev/null and the sanitized mode are valid.
      unsafe { real(DEV_NULL.as_ptr().cast::<c_char>(), clean.as_ptr()) }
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
      assert!(is_log_path(b"crashes/sentry-user"));
      assert!(is_log_path(b"./perf-run.json"));
      assert!(is_log_path(b".perf-run.json.tmp"));
      assert!(!is_log_path(b"crashes.txt"));
      assert!(!is_log_path(b"/home/x/.local/state/discord-phoenix/logs"));
      assert!(!is_log_path(b"/tmp/perf-run.json"));
      assert!(!is_log_path(
         b"/home/x/.local/share/discord-phoenix/crashes/../device_prefs.json"
      ));
      assert!(!is_log_path(b"../crashes/sentry-user"));
   }
}
