// This is a low-level LD_PRELOAD hook: the casts mirror the target's pointer
// widths and the ABI structs, and some compatibility helpers are kept even
// when a build does not call them.
#![allow(dead_code, clippy::pedantic, clippy::nursery)]

//! Native desktop hooks for Phoenix: access gate, HTTP and gateway filters.
//!
//! This library is `LD_PRELOAD`ed into Desktop Phoenix. Its constructor runs
//! before Discord's own code, opens the access gate and swaps the HTTP and
//! gateway handlers for the native filters in [`filters`]. It does not embed
//! a JavaScript engine.

mod buttonprobe;
mod composer;
mod config;
mod counts;
mod curl;
mod divhide;
mod filters;
mod font;
mod gateway_hook;
mod http;
mod net;
mod settings;
mod staff;
mod stream;
mod textblock;

use std::{
   collections::HashSet,
   ffi::{CStr, OsStr, c_void},
   io::Write,
   os::unix::ffi::OsStrExt,
   panic::{self, AssertUnwindSafe},
   path::Path,
   sync::{Mutex, OnceLock, PoisonError},
};

use phoenix_hook::image::Image;
use phoenix_sigs::{LIBRARIES, registry::GatewayRegistry};

/// `mov al, 2; ret`
const ALLOWED: [u8; 3] = [0xB0, 0x02, 0xC3];

#[cfg(unix)]
#[used]
#[cfg_attr(not(target_vendor = "apple"), unsafe(link_section = ".init_array"))]
static CONSTRUCTOR: extern "C" fn() = init;

struct Logger {
   level: log::LevelFilter,
}

static LOG_FILE: OnceLock<Mutex<Option<std::fs::File>>> = OnceLock::new();
/// Pages this loader wrote into the target. They are private dirty pages and
/// must not be discarded by the clean-text release.
static PATCHED_PAGES: OnceLock<Mutex<HashSet<usize>>> = OnceLock::new();

pub(crate) fn mark_patched(address: usize) {
   mark_patched_range(address, 1);
}

/// Marks every page a write of `len` bytes at `address` can dirty. A hook
/// whose displaced prologue crosses a page boundary would otherwise lose its
/// second page to the clean-text release.
pub(crate) fn mark_patched_range(address: usize, len: usize) {
   let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as usize;
   let first = address & !(page - 1);
   let last = address.saturating_add(len.saturating_sub(1)) & !(page - 1);
   if let Some(set) = PATCHED_PAGES
      .get_or_init(|| Mutex::new(HashSet::new()))
      .lock()
      .ok()
      .as_mut()
   {
      let mut at = first;
      loop {
         set.insert(at);
         if at == last {
            break;
         }
         at += page;
      }
   }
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

fn data_dir() -> std::path::PathBuf {
   let data = std::env::var_os("LIBDISCORD_DATA_DIR")
      .filter(|dir| !dir.is_empty())
      .map(std::path::PathBuf::from)
      .or_else(|| {
         std::env::var_os("XDG_DATA_HOME")
            .filter(|dir| !dir.is_empty())
            .map(std::path::PathBuf::from)
            .or_else(|| {
               std::env::var_os("HOME")
                  .filter(|dir| !dir.is_empty())
                  .map(|home| std::path::PathBuf::from(home).join(".local/share"))
            })
      })
      .unwrap_or_else(std::env::temp_dir);
   data.join("discord-phoenix")
}

fn log_path() -> std::path::PathBuf {
   data_dir().join("quiet.log")
}

fn open_log() -> Option<std::fs::File> {
   let path = log_path();
   if let Some(parent) = path.parent() {
      let _ = std::fs::create_dir_all(parent);
   }
   std::fs::OpenOptions::new()
      .create(true)
      .append(true)
      .open(path)
      .ok()
}

fn logging() {
   static LOGGER: Logger = Logger {
      level: log::LevelFilter::Info,
   };
   let debug = std::env::var_os("QUIET_DEBUG").is_some();
   let logger: &'static Logger = if debug {
      Box::leak(Box::new(Logger {
         level: log::LevelFilter::Debug,
      }))
   } else {
      &LOGGER
   };
   let _ = log::set_logger(logger);
   log::set_max_level(logger.level);
}

const CLIENT: &str = "discord-phoenix";

/// Only the client process runs the hooks. `env`, `nohup`, the launcher shell
/// and the client's children inherit `LD_PRELOAD`; they load this library but
/// must not scan or patch anything.
fn claim() -> bool {
   std::fs::read_link("/proc/self/exe").is_ok_and(|exe| exe.file_name() == Some(OsStr::new(CLIENT)))
}

/// This library's path as the dynamic loader opened it.
fn library_path() -> Option<&'static CStr> {
   let mut info = libc::Dl_info {
      dli_fname: std::ptr::null(),
      dli_fbase: std::ptr::null_mut(),
      dli_sname: std::ptr::null(),
      dli_saddr: std::ptr::null_mut(),
   };
   // SAFETY: dladdr fills `info` for an address inside a loaded module.
   if unsafe { libc::dladdr(init as *const c_void, &raw mut info) } == 0 || info.dli_fname.is_null()
   {
      return None;
   }
   // SAFETY: dli_fname is NUL-terminated and lives as long as the module.
   Some(unsafe { CStr::from_ptr(info.dli_fname) })
}

/// Takes this library out of `LD_PRELOAD` so the client's children never load
/// it. The current process already has it.
fn unpreload() {
   let Some(ours) = library_path() else {
      return;
   };
   let ours = Path::new(OsStr::from_bytes(ours.to_bytes()));
   let Some(preload) = std::env::var_os("LD_PRELOAD") else {
      return;
   };
   let kept = preload
      .as_bytes()
      .split(|byte| matches!(byte, b':' | b' '))
      .filter(|entry| {
         !entry.is_empty() && Path::new(OsStr::from_bytes(entry)).file_name() != ours.file_name()
      })
      .collect::<Vec<_>>()
      .join(&b':');
   // SAFETY: called from `init` before this library starts any thread, while
   // the process still has one thread.
   unsafe {
      if kept.is_empty() {
         std::env::remove_var("LD_PRELOAD");
      } else {
         std::env::set_var("LD_PRELOAD", OsStr::from_bytes(&kept));
      }
   }
}

fn target() -> Result<Image<'static>, String> {
   // SAFETY: the target is the host app's own library, which stays mapped for
   // the life of the process, and scans run before the host's threads touch
   // its data.
   let images = unsafe { Image::loaded() };
   let names = images
      .iter()
      .map(|image| image.file_name().to_owned())
      .collect::<Vec<_>>();
   images
      .into_iter()
      .find(|image| LIBRARIES.contains(&image.file_name()))
      .ok_or_else(|| format!("no loaded library is one of {LIBRARIES:?}; loaded: {names:?}"))
}

fn open_access_gate(image: &Image<'static>) {
   let access = match phoenix_sigs::desktop::access_gate(image) {
      Ok(access) => access,
      Err(err) => {
         log::warn!("access gate: {err}, leaving it");
         return;
      },
   };
   // SAFETY: Discord's own code, written from the constructor before it runs.
   mark_patched_range(access, ALLOWED.len());
   match unsafe { image.write_code(access, &ALLOWED) } {
      Ok(()) => log::info!("access gate: open"),
      Err(err) => log::error!("access gate: {err}"),
   }
}

fn hook_gateway(image: &Image<'static>) {
   let registry = match GatewayRegistry::locate(image) {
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

fn prepare() -> Result<(), String> {
   let image = target()?;
   if std::env::var_os("SLEEPY_PROBE_GPUI").is_some() {
      match phoenix_sigs::desktop::gpui(&image) {
         Ok(gpui) => {
            log::info!("probe gpui: div_new {:#x}", gpui.div_new);
            match phoenix_sigs::desktop::gpui_layouts(&image, &gpui) {
               Ok(layout) => log::info!(
                  "probe gpui: style.display +{:#x}, div.size {:#x}, interactivity +{:#x}",
                  layout.style.display,
                  layout.div.size,
                  layout.div.interactivity,
               ),
               Err(err) => log::warn!("probe gpui layouts: {err}"),
            }
         },
         Err(err) => log::warn!("probe gpui: {err}"),
      }
   }
   if std::env::var_os("SLEEPY_PROBE_STREAM").is_some() {
      match phoenix_sigs::desktop::stream_quality(&image) {
         Ok(func) => {
            let bytes = image.read(func, 32).unwrap_or_default();
            log::info!("probe: stream quality @ {func:#x} bytes {bytes:02x?}");
         },
         Err(err) => log::info!("probe: stream quality: {err}"),
      }
   }
   open_access_gate(&image);
   if std::env::var_os("SLEEPY_NO_GATEWAY").is_none() {
      hook_gateway(&image);
   }
   staff::prepare(&image);
   stream::install(&image);
   match phoenix_sigs::desktop::va_scaler_lookup(&image) {
      Ok(skip) => {
         crate::mark_patched_range(skip.at, skip.patch.len());
         // SAFETY: the locator proves this branch is the `vapostproc` skip and
         // runs from the constructor.
         match unsafe { image.write_code(skip.at, skip.patch) } {
            Ok(()) => log::info!("va scaler: skipped the lookup @ {:#x}", skip.at),
            Err(err) => log::warn!("va scaler: {err}"),
         }
      },
      Err(err) => log::warn!("va scaler: {err}, clips keep the Mesa workaround"),
   }
   counts::install(&image);
   font::install(&image);
   divhide::install(&image);
   composer::install(&image);
   composer::install_gift(&image);
   textblock::install(&image);
   buttonprobe::install(&image);
   settings::install(&image);
   if std::env::var_os("SLEEPY_NO_HTTP").is_none() {
      http::install(&image);
   }
   // The signature locators build a call index for the whole binary; the
   // runtime keeps it for plugin symbol lookups, but the native loader has no
   // such lookups after install.
   phoenix_sigs::desktop::release_call_index();
   #[cfg(target_os = "linux")]
   // SAFETY: no preconditions; returns unused heap to the allocator's arenas.
   unsafe {
      libc::malloc_trim(0);
   }
   // Hook discovery reads every page of the binary; hand the clean, file-backed
   // pages back to the kernel so disk cache is not reported as resident. This
   // is upstream PR #52, not a leak fix.
   #[cfg(target_os = "linux")]
   {
      image.release_scanned();
      // `dl_iterate_phdr` reports an empty name for the main executable; the
      // smaps header carries the resolved path.
      let target = if image.path.is_empty() {
         std::fs::read_link("/proc/self/exe")
            .map_or_default(|path| path.to_string_lossy().into_owned())
      } else {
         image.path
      };
      let text_trim = std::env::var_os("SLEEPY_NO_TEXT_TRIM").is_none();
      if text_trim {
         release_clean_rodata(&target);
         release_clean_text(&target);
      }
      // Return heap pages freed by startup to the kernel, and repeat the text
      // trim after the app has faulted its working set back in. The heap and
      // file walks are cheap enough for a minute; the two text walks scan more
      // mappings, so they keep their own (longer) interval.
      let heap_trim = std::env::var_os("SLEEPY_NO_HEAP_TRIM").is_none();
      let file_trim = std::env::var_os("SLEEPY_NO_FILE_TRIM").is_none();
      if heap_trim || file_trim || text_trim {
         let target = target.clone();
         let heap_secs = std::env::var("SLEEPY_HEAP_TRIM_SECONDS")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|&seconds| seconds >= 10)
            .unwrap_or(60);
         let text_secs = std::env::var("SLEEPY_TEXT_TRIM_SECONDS")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|&seconds| seconds >= 10)
            .unwrap_or(120);
         std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(20));
            let mut since_text = 0u64;
            loop {
               if heap_trim {
                  // SAFETY: no preconditions; returns free arena pages.
                  unsafe { libc::malloc_trim(0) };
                  log_heap();
               }
               if file_trim {
                  release_clean_files();
                  if std::env::var_os("SLEEPY_NO_LIB_TRIM").is_none() {
                     release_clean_libraries();
                  }
               }
               since_text += heap_secs;
               if text_trim && since_text >= text_secs {
                  release_clean_rodata(&target);
                  release_clean_text(&target);
                  since_text = 0;
               }
               // Discord refaults code and fonts as it draws; a shorter
               // interval returns those clean pages before they accumulate.
               std::thread::sleep(std::time::Duration::from_secs(heap_secs));
            }
         });
      }
   }
   Ok(())
}

/// `/proc/self/smaps` entries as `(header, Private_Dirty kB)`. This kernel
/// writes no blank line between mappings, so the parser keys off header lines
/// instead of block separators.
#[cfg(target_os = "linux")]
fn smaps_mappings() -> Vec<(String, u64)> {
   let Ok(smaps) = std::fs::read_to_string("/proc/self/smaps") else {
      log::warn!("clean mappings: cannot read smaps");
      return Vec::new();
   };
   let mut entries = Vec::new();
   let mut current: Option<(String, u64)> = None;
   for line in smaps.lines() {
      let fields = line.split_whitespace().collect::<Vec<_>>();
      let header = fields.len() >= 5
         && fields[0].contains('-')
         && fields[1].len() == 4
         && fields[1].as_bytes()[0] == b'r';
      if header {
         if let Some(entry) = current.take() {
            entries.push(entry);
         }
         current = Some((line.to_owned(), 0));
      } else if let Some(entry) = current.as_mut()
         && let Some(value) = line.strip_prefix("Private_Dirty:")
      {
         entry.1 = value
            .split_whitespace()
            .next()
            .and_then(|value| value.parse().ok())
            .unwrap_or(0);
      }
   }
   if let Some(entry) = current {
      entries.push(entry);
   }
   entries
}

/// Drops one run of clean executable pages in a single `madvise`.
#[cfg(target_os = "linux")]
fn drop_clean_pages(from: usize, to: usize, page: usize, dropped: &mut usize, failed: &mut usize) {
   let len = to.saturating_sub(from);
   if len == 0 {
      return;
   }
   // SAFETY: every page in the range belongs to the target's executable file
   // mapping and is not in `PATCHED_PAGES`; a later access reloads it from the
   // file.
   if unsafe { libc::madvise(from as *mut libc::c_void, len, libc::MADV_DONTNEED) } == 0 {
      *dropped += len / page;
   } else {
      *failed += len / page;
   }
}

/// Drop clean executable pages except the ones this loader patched.
///
/// The text of a Rust PIE has no data relocations, so a private-dirty page in
/// an executable mapping means something wrote code. If a mapping reports
/// more dirty bytes than the loader's own [`PATCHED_PAGES`] explain, another
/// writer exists; the mapping is left alone rather than reverting that code
/// to the on-disk bytes.
#[cfg(target_os = "linux")]
fn release_clean_text(target: &str) {
   let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as usize;
   let patched = PATCHED_PAGES
      .get_or_init(|| Mutex::new(HashSet::new()))
      .lock()
      .map_or_else(|e| e.into_inner().clone(), |guard| guard.clone());
   let mut dropped = 0usize;
   let mut failed = 0usize;
   for (header, dirty_kb) in smaps_mappings() {
      let fields = header.split_whitespace().collect::<Vec<_>>();
      let (Some(range), Some(perms)) = (fields.first(), fields.get(1)) else {
         continue;
      };
      let path = fields.get(5).copied().unwrap_or_default();
      if !perms.starts_with("r-x") || path != target {
         continue;
      }
      let Some((start, end)) = range.split_once('-') else {
         continue;
      };
      let (Ok(start), Ok(end)) = (
         usize::from_str_radix(start, 16),
         usize::from_str_radix(end, 16),
      ) else {
         continue;
      };
      let patched_pages = (start..end)
         .step_by(page)
         .filter(|at| patched.contains(at))
         .count();
      let expected_dirty_kb = (patched_pages * page / 1024) as u64;
      if dirty_kb > expected_dirty_kb {
         log::warn!(
            "clean text: {dirty_kb} kB dirty, expected at most \
             {expected_dirty_kb} kB for {patched_pages} patched page(s); \
             leaving mapping"
         );
         continue;
      }
      let mut run_start: Option<usize> = None;
      let mut at = start;
      while at < end {
         if patched.contains(&at) {
            if let Some(from) = run_start.take() {
               drop_clean_pages(from, at, page, &mut dropped, &mut failed);
            }
         } else if run_start.is_none() {
            run_start = Some(at);
         }
         at += page;
      }
      if let Some(from) = run_start.take() {
         drop_clean_pages(from, end, page, &mut dropped, &mut failed);
      }
   }
   log::info!("clean text: dropped {dropped} pages, {failed} madvise failures");
}

/// Drop the clean read-only mappings (`.rodata`, unwind tables) that the
/// signature scan faulted in. `MADV_PAGEOUT` is not reclaiming executable
/// mappings on this kernel; `MADV_DONTNEED` is safe here because these ranges
/// are read-only, file-backed and have no dirty (relocated or patched) pages.
#[cfg(target_os = "linux")]
fn release_clean_rodata(target: &str) {
   let mut dropped = 0usize;
   let mut failed = 0usize;
   for (header, dirty) in smaps_mappings() {
      let fields = header.split_whitespace().collect::<Vec<_>>();
      let (Some(range), Some(perms)) = (fields.first(), fields.get(1)) else {
         continue;
      };
      let path = fields.get(5).copied().unwrap_or_default();
      if !perms.starts_with("r--") || path != target || dirty != 0 {
         continue;
      }
      let Some((start, end)) = range.split_once('-') else {
         continue;
      };
      let (Ok(start), Ok(end)) = (
         usize::from_str_radix(start, 16),
         usize::from_str_radix(end, 16),
      ) else {
         continue;
      };
      // SAFETY: the range is a clean read-only file mapping in this process;
      // a later access repopulates it from the file.
      if unsafe { libc::madvise(start as *mut libc::c_void, end - start, libc::MADV_DONTNEED) } == 0
      {
         dropped += 1;
      } else {
         failed += 1;
      }
   }
   log::info!("clean rodata: dropped {dropped} mappings, {failed} madvise failures");
}

/// The store, game-detection cache and font directories. All are file-backed
/// and read on demand.
#[cfg(target_os = "linux")]
fn releasable_dirs() -> Vec<std::path::PathBuf> {
   let mut dirs = vec![data_dir().join("store")];
   dirs.push(std::path::PathBuf::from("/usr/share/fonts"));
   if let Some(home) = std::env::var_os("HOME").filter(|home| !home.is_empty()) {
      dirs.push(std::path::PathBuf::from(home).join(".local/share/fonts"));
   }
   let cache = std::env::var_os("XDG_CACHE_HOME")
      .filter(|cache| !cache.is_empty())
      .map(std::path::PathBuf::from)
      .or_else(|| {
         std::env::var_os("HOME")
            .filter(|home| !home.is_empty())
            .map(|home| std::path::PathBuf::from(home).join(".cache"))
      });
   if let Some(cache) = cache {
      dirs.push(cache.join("discord-phoenix").join("games"));
   }
   dirs
}

/// Large graphics libraries Discord maps for rendering. Their clean pages are
/// file-backed, so dropping them costs a page fault and no correctness.
#[cfg(target_os = "linux")]
const CLEAN_LIBRARIES: [&str; 4] = ["libLLVM", "libgallium", "libvulkan_", "libdrm"];

/// Drop the clean pages of the large graphics libraries. They are the biggest
/// file-backed mappings after the client binary itself and are idle between
/// frames; `MADV_DONTNEED` repopulates them from the file on the next use.
#[cfg(target_os = "linux")]
fn release_clean_libraries() {
   let mut dropped = 0usize;
   let mut bytes = 0usize;
   let mut failed = 0usize;
   for (header, dirty) in smaps_mappings() {
      if dirty != 0 {
         continue;
      }
      let fields = header.split_whitespace().collect::<Vec<_>>();
      let (Some(range), Some(perms), Some(path)) = (fields.first(), fields.get(1), fields.get(5))
      else {
         continue;
      };
      if !(perms.starts_with("r--") || perms.starts_with("r-x"))
         || !CLEAN_LIBRARIES.iter().any(|name| path.contains(name))
      {
         continue;
      }
      let Some((start, end)) = range.split_once('-') else {
         continue;
      };
      let (Ok(start), Ok(end)) = (
         usize::from_str_radix(start, 16),
         usize::from_str_radix(end, 16),
      ) else {
         continue;
      };
      // SAFETY: a clean, read-only, file-backed mapping in this process; a
      // later access repopulates it from the file.
      if unsafe { libc::madvise(start as *mut libc::c_void, end - start, libc::MADV_DONTNEED) } == 0
      {
         dropped += 1;
         bytes += end - start;
      } else {
         failed += 1;
      }
   }
   log::info!(
      "clean libs: dropped {dropped} mappings ({} kB), {failed} madvise failures",
      bytes / 1024
   );
}

/// Logs the allocator's arena sizes around the trim.
///
/// `malloc_trim` only returns a free arena's top pages; if `free` stays high
/// after it, the heap is fragmented rather than free, and a different
/// allocator setting is the next lever.
#[cfg(target_os = "linux")]
fn log_heap() {
   #[repr(C)]
   struct Mallinfo2 {
      arena:    usize,
      ordblks:  usize,
      smblks:   usize,
      hblks:    usize,
      hblkhd:   usize,
      usmblks:  usize,
      fsmblks:  usize,
      uordblks: usize,
      fordblks: usize,
      keepcost: usize,
   }
   unsafe extern "C" {
      fn mallinfo2() -> Mallinfo2;
   }
   // SAFETY: `mallinfo2` takes no arguments and writes no external state.
   let info = unsafe { mallinfo2() };
   log::info!(
      "heap: arena {} kB, in use {} kB, free {} kB, mmap {} kB",
      info.arena / 1024,
      info.uordblks / 1024,
      info.fordblks / 1024,
      info.hblkhd / 1024
   );
}

/// Drop the clean file-backed pages of the message cache and font files.
/// `MADV_DONTNEED` never changes the file: the next read faults the page
/// back from disk, or from the page cache. The message-cache mapping is tens
/// of megabytes on a busy account and is read only when Discord opens it.
#[cfg(target_os = "linux")]
fn release_clean_files() {
   let dirs = releasable_dirs();
   let mut dropped = 0usize;
   let mut bytes = 0usize;
   let mut failed = 0usize;
   for (header, dirty) in smaps_mappings() {
      if dirty != 0 {
         continue;
      }
      let fields = header.split_whitespace().collect::<Vec<_>>();
      let (Some(range), Some(perms), Some(path)) = (fields.first(), fields.get(1), fields.get(5))
      else {
         continue;
      };
      if !(perms.starts_with("r--") || perms.starts_with("r-x"))
         || !dirs
            .iter()
            .any(|dir| path.starts_with(dir.to_string_lossy().as_ref()))
      {
         continue;
      }
      let Some((start, end)) = range.split_once('-') else {
         continue;
      };
      let (Ok(start), Ok(end)) = (
         usize::from_str_radix(start, 16),
         usize::from_str_radix(end, 16),
      ) else {
         continue;
      };
      // SAFETY: a clean, read-only, file-backed mapping in this process; a
      // later access repopulates it from the file.
      if unsafe { libc::madvise(start as *mut libc::c_void, end - start, libc::MADV_DONTNEED) } == 0
      {
         dropped += 1;
         bytes += end - start;
      } else {
         failed += 1;
      }
   }
   log::info!(
      "clean files: dropped {dropped} mappings ({} kB), {failed} madvise failures",
      bytes / 1024
   );
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
extern "C" fn init() {
   if !claim() {
      return;
   }
   // Run before anything starts a thread: Rust's environment mutation is only
   // sound while the process is single-threaded.
   unpreload();
   logging();
   config::init();
   match panic::catch_unwind(AssertUnwindSafe(prepare)) {
      Ok(Ok(())) => log::info!("quiet: native hooks installed"),
      Ok(Err(err)) => log::error!("quiet: {err}"),
      Err(_) => log::error!("quiet: prepare panicked"),
   }
}

#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
extern "C" fn init() {}

#[cfg(test)]
mod tests {
   use super::*;

   #[test]
   fn access_gate_stub_is_a_return() {
      assert_eq!(ALLOWED, [0xB0, 0x02, 0xC3]);
   }
}
