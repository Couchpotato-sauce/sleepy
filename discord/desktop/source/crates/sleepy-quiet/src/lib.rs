// This is a low-level LD_PRELOAD hook: the casts mirror the target's pointer
// widths and the ABI structs. These are the style lints the ABI code trips;
// the rest of `pedantic` and `nursery` still applies, and the safety lints
// stay denied through the workspace and `unsafe_op_in_unsafe_fn`.
#![allow(
   clippy::assert_is_empty,
   clippy::cast_possible_truncation,
   clippy::cast_ptr_alignment,
   clippy::doc_markdown,
   clippy::items_after_statements,
   clippy::manual_is_variant_and,
   clippy::missing_const_for_fn,
   clippy::option_if_let_else,
   clippy::redundant_pub_crate,
   clippy::struct_excessive_bools,
   clippy::too_many_lines,
   clippy::unnecessary_wraps,
   clippy::useless_let_if_seq,
   clippy::wildcard_imports
)]

//! Native desktop hooks for Phoenix: access gate, HTTP and gateway filters.
//!
//! This library is `LD_PRELOAD`ed into Desktop Phoenix. Its constructor runs
//! before Discord's own code, opens the access gate and swaps the HTTP and
//! gateway handlers for the native filters in [`filters`]. It does not embed
//! a JavaScript engine.

#[cfg(not(feature = "desktop"))]
compile_error!("sleepy-quiet targets the desktop platform; enable `desktop`");

/// Joins string literals into one newline-delimited blob. A packed list ships
/// one separator byte per entry instead of a 16-byte slice header; the
/// helpers skip the empty line left by the trailing separator.
macro_rules! packed {
   ($($entry:literal),* $(,)?) => {
      concat!($($entry, "\n"),*)
   };
}

mod boost_badge;
mod boost_goal;
mod boost_header;
mod channel_fix;
mod composer;
mod config;
mod counts;
mod crash;
mod divhide;
mod expiry;
mod filters;
mod font;
mod gateway_hook;
mod http;
mod locs;
mod logfile;
mod mute_scroll;
mod net;
mod patterns;
mod profile_dividers;
mod server_menu;
mod settings;
mod shared_string;
mod store_persist;
mod stream;
mod tag_badges;
mod textblock;
mod ui_patch;

use std::{
   ffi::OsStr,
   io::Write,
   panic::{self, AssertUnwindSafe},
   sync::{
      Mutex, OnceLock, PoisonError,
      atomic::{AtomicBool, Ordering},
   },
   time::Instant,
};

use phoenix_hook::image::Image;

/// `mov al, 2; ret`
const ALLOWED: [u8; 3] = [0xB0, 0x02, 0xC3];

#[used]
#[unsafe(link_section = ".init_array")]
static CONSTRUCTOR: extern "C" fn() = init;

struct Logger {
   level: log::LevelFilter,
}

static LOG_FILE: OnceLock<Mutex<Option<std::fs::File>>> = OnceLock::new();

/// Set only in the client process. The exported interposers stay inert in the
/// launcher, `env`, and every child that inherits `LD_PRELOAD`.
static ACTIVE: AtomicBool = AtomicBool::new(false);

pub(crate) fn active() -> bool {
   ACTIVE.load(Ordering::Relaxed)
}

impl log::Log for Logger {
   fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
      metadata.level() <= self.level
   }

   fn log(&self, record: &log::Record<'_>) {
      if !self.enabled(record.metadata()) {
         return;
      }
      let line = format!(
         "[quiet {} {}] {}\n",
         record.level(),
         record.target(),
         record.args()
      );
      if std::env::var_os("QUIET_STDERR").is_some() {
         let _ = std::io::stderr().write_all(line.as_bytes());
      }
      if let Some(file) = LOG_FILE
         .get_or_init(|| Mutex::new(open_log()))
         .lock()
         .unwrap_or_else(PoisonError::into_inner)
         .as_mut()
      {
         let _ = file.write_all(line.as_bytes());
      }
   }

   fn flush(&self) {
      if let Some(file) = LOG_FILE
         .get_or_init(|| Mutex::new(open_log()))
         .lock()
         .unwrap_or_else(PoisonError::into_inner)
         .as_mut()
      {
         let _ = file.flush();
      }
   }
}

/// A per-user directory when `HOME` and the XDG variables are unset. The
/// world-writable temp directory is never used: another user could plant a
/// config, cache or log symlink there.
pub(crate) fn fallback_base() -> std::path::PathBuf {
   if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR").and_then(|dir| absolute(&dir)) {
      return dir;
   }
   // SAFETY: `geteuid` has no preconditions.
   std::path::PathBuf::from(format!("/run/user/{}", unsafe { libc::geteuid() }))
}

/// Returns whether `haystack` contains `needle`, ignoring ASCII case.
pub(crate) fn contains_ignore_ascii_case(haystack: &[u8], needle: &[u8]) -> bool {
   if needle.is_empty() || haystack.len() < needle.len() {
      return false;
   }
   haystack
      .windows(needle.len())
      .any(|window| window.eq_ignore_ascii_case(needle))
}

/// An environment path only when it is absolute. A relative value would let
/// a planted working directory supply config, cache or logs.
pub(crate) fn absolute(value: &OsStr) -> Option<std::path::PathBuf> {
   let path = std::path::PathBuf::from(value);
   path.is_absolute().then_some(path)
}

/// A per-user XDG directory, or its `$HOME` fallback. Empty and relative
/// variables are ignored.
pub(crate) fn xdg_dir(variable: &str, home_suffix: &str) -> Option<std::path::PathBuf> {
   std::env::var_os(variable)
      .and_then(|dir| absolute(&dir))
      .or_else(|| {
         std::env::var_os("HOME")
            .and_then(|dir| absolute(&dir))
            .map(|base| base.join(home_suffix))
      })
}

pub(crate) fn data_dir() -> std::path::PathBuf {
   std::env::var_os("LIBDISCORD_DATA_DIR")
      .and_then(|dir| absolute(&dir))
      .unwrap_or_else(|| {
         xdg_dir("XDG_DATA_HOME", ".local/share")
            .unwrap_or_else(fallback_base)
            .join("discord-phoenix")
      })
}

fn log_path() -> std::path::PathBuf {
   // The launcher defaults to /dev/null. Explicit log files are opened
   // without following a symlink.
   std::env::var_os("SLEEPY_LOG_PATH")
      .and_then(|path| absolute(&path))
      .unwrap_or_else(|| data_dir().join("quiet.log"))
}

/// Creates a private directory only when it is new; chmodding an existing
/// directory named by an environment variable could change `$HOME` or a
/// shared path.
pub(crate) fn private_dir(dir: &std::path::Path) {
   if std::fs::symlink_metadata(dir).is_ok() {
      // Never chmod or create through a symlink; an existing directory is
      // left at its current mode.
      return;
   }
   if std::fs::create_dir_all(dir).is_err() {
      return;
   }
   use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
   // `fchmod` on a descriptor opened with `O_NOFOLLOW | O_DIRECTORY` cannot
   // follow a symlink planted between the create and the mode change.
   if let Ok(directory) = std::fs::OpenOptions::new()
      .read(true)
      .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
      .open(dir)
   {
      let _ = directory.set_permissions(std::fs::Permissions::from_mode(0o700));
   }
}

#[derive(Clone, Copy)]
pub(crate) enum WriteMode {
   Create,
   Replace,
}

/// Create defaults exclusively or publish an update by renaming a sibling.
/// Only remove a temporary file after our own exclusive open succeeded.
pub(crate) fn write_private_file(
   path: &std::path::Path,
   bytes: &[u8],
   mode: WriteMode,
) -> std::io::Result<()> {
   use std::{
      fs,
      os::unix::fs::{OpenOptionsExt, PermissionsExt},
   };
   let tmp = match mode {
      WriteMode::Create => None,
      WriteMode::Replace => {
         let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
         Some(path.with_extension(format!("tmp.{}.{nanos}", std::process::id())))
      },
   };
   let mut file = fs::OpenOptions::new()
      .write(true)
      .create_new(true)
      .mode(0o600)
      .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
      .open(tmp.as_deref().unwrap_or(path))?;
   let result = file
      .set_permissions(fs::Permissions::from_mode(0o600))
      .and_then(|()| file.write_all(bytes))
      .and_then(|()| file.sync_all());
   if let Some(tmp) = tmp {
      let result = result.and_then(|()| fs::rename(&tmp, path));
      if result.is_err() {
         let _ = fs::remove_file(tmp);
      }
      result
   } else {
      result
   }
}

/// Reads a regular file owned by this user without following a symlink and
/// with a hard size cap. `require_private` also rejects group/other access.
pub(crate) fn read_private_file(
   path: &std::path::Path,
   max: u64,
   require_private: bool,
) -> Option<Vec<u8>> {
   use std::{
      io::Read as _,
      os::unix::fs::{MetadataExt, OpenOptionsExt},
   };
   let mut file = std::fs::OpenOptions::new()
      .read(true)
      .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
      .open(path)
      .ok()?;
   let meta = file.metadata().ok()?;
   // SAFETY: `geteuid` has no preconditions.
   if !meta.is_file() || meta.len() > max || meta.uid() != unsafe { libc::geteuid() } {
      return None;
   }
   let rejected = if require_private { 0o077 } else { 0o022 };
   if meta.mode() & rejected != 0 {
      return None;
   }
   let mut bytes = Vec::with_capacity(meta.len() as usize + 1);
   std::io::Read::by_ref(&mut file)
      .take(max + 1)
      .read_to_end(&mut bytes)
      .ok()?;
   (bytes.len() as u64 <= max).then_some(bytes)
}

fn open_log() -> Option<std::fs::File> {
   let path = log_path();
   // `/dev/null` means no log at all; opening it only to chmod it would be
   // both pointless and unsafe for the device.
   if path == std::path::Path::new("/dev/null") {
      return None;
   }
   if let Some(parent) = path.parent() {
      private_dir(parent);
   }
   use std::os::unix::fs::OpenOptionsExt;
   let file = std::fs::OpenOptions::new()
      .create(true)
      .append(true)
      .mode(0o600)
      .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
      .open(path)
      .ok()?;
   // The log can name paths and settings; accept only a regular file owned
   // by this user, never a FIFO, device or another user's file.
   use std::os::unix::fs::{MetadataExt, PermissionsExt};
   let metadata = file.metadata().ok()?;
   // SAFETY: geteuid has no preconditions and returns the process's uid.
   let uid = unsafe { libc::geteuid() };
   if !metadata.is_file() || metadata.uid() != uid {
      return None;
   }
   let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
   Some(file)
}

fn logging() {
   static LOGGER: Logger = Logger {
      level: log::LevelFilter::Info,
   };
   let _ = log::set_logger(&LOGGER);
   // With no file sink, leave the level off so every `log::info!` is skipped
   // before its arguments are formatted. `QUIET_STDERR` still opts in.
   let silent =
      log_path() == std::path::Path::new("/dev/null") && std::env::var_os("QUIET_STDERR").is_none();
   log::set_max_level(if silent {
      log::LevelFilter::Off
   } else {
      LOGGER.level
   });
}

const CLIENT: &str = "discord-phoenix";

/// Only the client process runs the hooks. `env`, `nohup`, the launcher shell
/// and the client's children inherit `LD_PRELOAD`; they load this library but
/// must not scan, patch, or interpose.
fn claim() -> Option<String> {
   let exe = std::fs::read_link("/proc/self/exe").ok()?;
   (exe.file_name() == Some(OsStr::new(CLIENT))).then(|| exe.to_string_lossy().into_owned())
}

fn open_access_gate(image: &Image<'static>) {
   let access = match locs::access_gate(image) {
      Ok(access) => access,
      Err(err) => {
         log::warn!("access gate: {err}, leaving it");
         return;
      },
   };
   let Some(head) = image.read(access, ALLOWED.len()) else {
      log::warn!("access gate: @ {access:#x} is not readable; leaving it");
      return;
   };
   if head == ALLOWED {
      return;
   }
   // The cached value must be a function entry, not just any mapped code
   // address; the 3-byte write otherwise lands mid-function.
   if !image.is_function(access) {
      log::warn!("access gate: @ {access:#x} is not a function entry; leaving it");
      return;
   }
   // SAFETY: `access` is a checked code address in this image, written from
   // the constructor before Discord runs it.
   match unsafe { image.write_code(access, &ALLOWED) } {
      Ok(()) => log::info!("access gate: open"),
      Err(err) => log::error!("access gate: {err}"),
   }
}

fn hook_gateway(image: &Image<'static>) {
   let registry = match locs::gateway_registry(image) {
      Ok(registry) => registry,
      Err(err) => {
         log::error!("gateway registry: {err}");
         return;
      },
   };
   log::info!("gateway registry: {} events", registry.iter().count());
   let leaked = Box::leak(Box::new(registry));
   if let Err(err) = gateway_hook::swap(image, leaked) {
      log::error!("gateway: {err}");
   }
}

/// `SLEEPY_PROFILE=1` logs each prepare stage and the resident set it costs.
fn profiling() -> bool {
   std::env::var_os("SLEEPY_PROFILE").is_some()
}

fn profile_stage(name: &str, started: Instant, verbose: bool) {
   let elapsed = started.elapsed();
   if verbose || elapsed >= std::time::Duration::from_millis(5) {
      log::info!("profile: {name} {elapsed:?}");
   }
}

fn rss_kb() -> Option<u64> {
   let status = std::fs::read_to_string("/proc/self/status").ok()?;
   status
      .lines()
      .find_map(|line| line.strip_prefix("VmRSS:"))?
      .split_ascii_whitespace()
      .next()?
      .parse()
      .ok()
}

fn prepare(path: String) -> Result<(), String> {
   let started = Instant::now();
   let profile = profiling();
   let rss_before = profile.then(rss_kb).flatten();
   macro_rules! timed {
      ($name:literal, $body:expr) => {{
         let started = Instant::now();
         let value = $body;
         profile_stage($name, started, profile);
         value
      }};
   }
   // SAFETY: this is the main executable. It stays mapped, and the
   // constructor scans and patches it before any host thread accesses it.
   let image = unsafe { Image::main_executable(path) }.ok_or("no readable main executable")?;
   // The ElementId Div detour reads ids through this descriptor after
   // `prepare` returns. Leak the descriptor, not the mapping: the segments
   // point into the process executable, which lives for the whole process.
   let image = &*Box::leak(Box::new(image));
   // The locator recipes are verified per build. A wrong-build mix would
   // corrupt the client, so any other image stays untouched.
   if !phoenix_sigs::desktop::is_target(image) {
      log::warn!("quiet: unsupported Phoenix build; the loader targets the desktop build in target.conf");
      return Ok(());
   }
   ACTIVE.store(true, Ordering::Release);
   let pending_font = font::start();
   log::info!("quiet: desktop target ready");
   timed!("locators", locs::load(image));
   timed!("build expiry", expiry::install(image));
   timed!("channel list", channel_fix::SIDEBAR.install(image));
   timed!("mute scroll", mute_scroll::MENU.install(image));
   timed!("server menu", server_menu::install(image));
   timed!("store persist", store_persist::install(image));
   timed!("boost header", boost_header::install(image));
   timed!("boost badge", boost_badge::install(image));
   timed!("boost goal", boost_goal::install(image));
   timed!("profile dividers", profile_dividers::install(image));
   timed!("server tags", tag_badges::install(image));
   timed!("access gate", open_access_gate(image));
   if std::env::var_os("SLEEPY_NO_GATEWAY").is_none() {
      timed!("gateway", hook_gateway(image));
   }
   timed!("stream", stream::install(image));
   timed!(
      "va scaler",
      match locs::va_scaler(image) {
         Ok(skip) => {
            // SAFETY: the locator proves this branch is the `vapostproc` skip and
            // runs from the constructor.
            match unsafe { image.write_code(skip.at, skip.patch) } {
               Ok(()) => log::info!("va scaler: skipped the lookup @ {:#x}", skip.at),
               Err(err) => log::warn!("va scaler: {err}"),
            }
         },
         Err(err) => log::warn!("va scaler: {err}, clips keep the Mesa workaround"),
      }
   );
   timed!("counts", counts::install(image));
   timed!("font", font::install(image, pending_font));
   timed!("div rows", divhide::install(image));
   timed!("composer gift", composer::install(image));
   timed!("text block", textblock::install(image));
   timed!("settings", settings::install(image));
   if std::env::var_os("SLEEPY_NO_HTTP").is_none() {
      timed!("http", http::install(image));
   }
   // Every hook is installed now; the watcher may run on its own thread.
   timed!("config watcher", config::start_watcher());
   // The signature locators build a call index for the whole binary; the
   // runtime keeps it for plugin symbol lookups, but the native loader has no
   // such lookups after install.
   timed!("cache save", locs::save());
   timed!("release index", phoenix_sigs::desktop::release_call_index());
   // SAFETY: no preconditions; returns unused heap to the allocator's arenas.
   unsafe {
      libc::malloc_trim(0);
   }
   log::info!("quiet: prepare took {:?}", started.elapsed());
   if let Some(before) = rss_before
      && let Some(after) = rss_kb()
   {
      log::info!("profile: rss {before} -> {after} kB");
   }
   Ok(())
}

extern "C" fn init() {
   // Resolve the process-spawn symbols for every process that loads this
   // library, before any host thread can fork, so the interposers never call
   // `dlsym` from a forked child.
   crash::install();
   logfile::install();
   let Some(path) = claim() else {
      return;
   };
   logging();
   match panic::catch_unwind(AssertUnwindSafe(|| {
      config::init();
      prepare(path)
   })) {
      Ok(Ok(())) => log::info!("quiet: native hooks installed"),
      Ok(Err(err)) => log::error!("quiet: {err}"),
      Err(_) => log::error!("quiet: initialization panicked"),
   }
}

#[cfg(test)]
mod tests {
   use super::*;

   #[test]
   fn access_gate_stub_is_a_return() {
      assert_eq!(ALLOWED, [0xB0, 0x02, 0xC3]);
   }

   #[test]
   fn private_files_create_exclusively_and_replace_by_rename() {
      use std::os::unix::fs::MetadataExt;
      let dir = std::env::temp_dir().join(format!("sleepy-write-{}", std::process::id()));
      std::fs::create_dir(&dir).unwrap();
      let path = dir.join("settings.json");
      write_private_file(&path, b"old", WriteMode::Create).unwrap();
      let old = std::fs::metadata(&path).unwrap();
      assert_eq!(old.mode() & 0o777, 0o600);
      assert!(write_private_file(&path, b"other", WriteMode::Create).is_err());
      assert_eq!(std::fs::read(&path).unwrap(), b"old");
      write_private_file(&path, b"new", WriteMode::Replace).unwrap();
      let new = std::fs::metadata(&path).unwrap();
      assert_eq!(new.mode() & 0o777, 0o600);
      assert_ne!(old.ino(), new.ino());
      assert_eq!(read_private_file(&path, 3, true).unwrap(), b"new");
      let link = dir.join("link");
      std::os::unix::fs::symlink(&path, &link).unwrap();
      assert!(write_private_file(&link, b"other", WriteMode::Create).is_err());
      write_private_file(&link, b"separate", WriteMode::Replace).unwrap();
      assert_eq!(std::fs::read(&path).unwrap(), b"new");
      assert_eq!(std::fs::read(&link).unwrap(), b"separate");
      assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
      std::fs::remove_dir_all(dir).unwrap();
   }

   #[test]
   fn private_file_reads_regular_files_only() {
      let dir = std::env::temp_dir().join(format!("sleepy-read-{}", std::process::id()));
      let file = dir.join("quiet.json");
      std::fs::create_dir_all(&dir).unwrap();
      std::fs::write(&file, b"{}").unwrap();
      assert_eq!(
         read_private_file(&file, 10, false).as_deref(),
         Some(&b"{}"[..])
      );
      let link = dir.join("link");
      std::os::unix::fs::symlink(&file, &link).unwrap();
      assert!(read_private_file(&link, 10, false).is_none());
      assert!(read_private_file(&file, 1, false).is_none());
      std::fs::remove_dir_all(&dir).unwrap();
   }
}
