//! Draws Discord's text with the desktop's default font.
//!
//! GPUI resolves a `SharedString` family name through the system font
//! database. The loader rewrites the family field on the default
//! `StyleRefinement`, so every style starts with the desktop family before a
//! text layout copies it. The `Div` and `TextBlock` hooks keep the same
//! write as a fallback for styles built without the default constructor.

use std::{
   fs,
   panic::{AssertUnwindSafe, catch_unwind},
   path::PathBuf,
   process::{Child, Command, Stdio},
   sync::{
      OnceLock,
      atomic::{AtomicUsize, Ordering},
   },
};

use phoenix_hook::{image::Image, pattern::Pattern};

/// `StyleRefinement.text.font_family`, and the byte width of the refinement.
static FONT_OFFSET: AtomicUsize = AtomicUsize::new(0);
static STYLE_BYTES: AtomicUsize = AtomicUsize::new(0);

/// Detected once at startup; `SLEEPY_SYSTEM_FONT` overrides it.
static FAMILY: OnceLock<&'static str> = OnceLock::new();
/// A family reused from the font cache, so `start` can skip `fc-match`.
static CACHED: OnceLock<String> = OnceLock::new();
const CACHE_FILE: &str = "font-family";

/// `StyleRefinement::default` on 2498. The displaced bytes end on an
/// instruction boundary: `mov rax,rdi; xorps xmm0,xmm0;
/// movups xmm0,-0x10(rsp); movl $2,0x108(rdi)`.
const STYLE_DEFAULT_PROLOGUE: &str =
   "48 89 f8 0f 57 c0 0f 11 44 24 f0 c7 87 08 01 00 00 02 00 00 00";
const STYLE_DEFAULT_LEN: usize = 21;
const STYLE_DEFAULT_BYTES: [u8; STYLE_DEFAULT_LEN] = [
   0x48, 0x89, 0xf8, 0x0f, 0x57, 0xc0, 0x0f, 0x11, 0x44, 0x24, 0xf0, 0xc7, 0x87, 0x08, 0x01,
   0x00, 0x00, 0x02, 0x00, 0x00, 0x00,
];

type StyleDefaultFn = unsafe extern "C" fn(*mut u8) -> *mut u8;
static ORIGINAL_STYLE_DEFAULT: OnceLock<StyleDefaultFn> = OnceLock::new();

/// Uses an absolute fontconfig binary when one exists, so a writable `PATH`
/// entry cannot supply `fc-match`.
fn fc_match() -> Command {
   fn command(program: &str) -> Command {
      let mut command = Command::new(program);
      // The helper must not map this loader through the inherited preload.
      command.env_remove("LD_PRELOAD");
      command
   }
   for path in ["/usr/bin/fc-match", "/bin/fc-match"] {
      if std::path::Path::new(path).is_file() {
         return command(path);
      }
   }
   command("fc-match")
}

/// Starts the fontconfig lookup before the slow startup work, so its process
/// runs alongside the locator scan. `None` when the family is overridden or a
/// cached family is current.
pub fn start() -> Option<Child> {
   if std::env::var("SLEEPY_SYSTEM_FONT")
      .ok()
      .is_some_and(|value| !value.trim().is_empty())
   {
      return None;
   }
   if let Some(family) = read_cache() {
      let _ = CACHED.set(family);
      return None;
   }
   fc_match()
      .args(["-f", "%{family[0]}", "sans-serif"])
      .stdout(Stdio::piped())
      .spawn()
      .ok()
}

/// Installs the font hooks, using the lookup started by [`start`] when it is
/// still running.
pub fn install(image: &Image<'static>, pending: Option<Child>) {
   // Reap the lookup before any early return; it ran during the locator scan.
   let override_family = std::env::var("SLEEPY_SYSTEM_FONT")
      .ok()
      .map(|value| value.trim().to_owned())
      .filter(|value| !value.is_empty());
   let family = override_family
      .clone()
      .or_else(|| CACHED.get().cloned())
      .or_else(|| pending.and_then(finish))
      .unwrap_or_else(detect);
   // Keep a real answer for the next start. The generic fallback is not
   // cached, so a broken fontconfig is retried instead of stuck.
   if override_family.is_none() && CACHED.get().is_none() && family != "sans-serif" {
      write_cache(&family);
   }
   let gpui = match crate::locs::gpui(image) {
      Ok(gpui) => gpui,
      Err(err) => {
         log::warn!("system font: {err}");
         return;
      },
   };
   let style = match crate::locs::gpui_style(image, &gpui) {
      Ok(style) => style,
      Err(err) => {
         log::warn!("system font: {err}");
         return;
      },
   };
   FONT_OFFSET.store(style.font_family, Ordering::Release);
   STYLE_BYTES.store(style.bytes, Ordering::Release);
   let family: &'static str = Box::leak(family.into_boxed_str());
   let _ = FAMILY.set(family);
   log::info!("system font: {family}");
   install_style_default(image);
}

/// Puts the family into every default style before a text element copies it.
///
/// `Div::id` and `TextBlock::new` run after their styles (and sometimes their
/// text children) are built. Writing only those live styles leaves earlier
/// copies on the host family, so a wrapped run is measured with one family
/// and painted with another. The default constructor runs first for both
/// sides of that copy.
fn install_style_default(image: &Image<'static>) {
   let offset = FONT_OFFSET.load(Ordering::Acquire);
   if offset == 0 || offset > 0x7f {
      return;
   }
   let hits = crate::locs::find_bytes(
      image,
      "scan:font-style-default",
      &STYLE_DEFAULT_BYTES,
   );
   let mut candidates = hits.into_iter().filter(|&addr| {
      image.is_function(addr)
         && image.function_bounds(addr).is_some_and(|(start, _)| start == addr)
         && image.read(addr, 0x200).is_some_and(|code| {
            code.windows(4)
               .any(|window| window == [0xc6, 0x47, offset as u8, 0xff])
         })
   });
   let Some(addr) = candidates.next() else {
      log::warn!("system font: style default not found");
      return;
   };
   if candidates.next().is_some() {
      log::warn!("system font: style default is ambiguous");
      return;
   }
   // SAFETY: constructor time, before Discord's threads. The trampoline is
   // published before the entry patch.
   let hooked = unsafe {
      image.hook_entry_with(
         addr,
         Pattern::new(STYLE_DEFAULT_PROLOGUE),
         STYLE_DEFAULT_LEN,
         style_default_detour as *const () as usize,
         |trampoline| {
            // SAFETY: the trampoline replays the displaced prologue.
            let original = std::mem::transmute::<usize, StyleDefaultFn>(trampoline);
            let _ = ORIGINAL_STYLE_DEFAULT.set(original);
         },
      )
   };
   match hooked {
      Ok(_) => log::info!("system font: style default hooked @ {addr:#x}"),
      Err(err) => log::warn!("system font: style default: {err}"),
   }
}

unsafe extern "C" fn style_default_detour(out: *mut u8) -> *mut u8 {
   let original = *ORIGINAL_STYLE_DEFAULT.wait();
   // SAFETY: forwards `StyleRefinement::default`'s own argument.
   let ret = unsafe { original(out) };
   let _ = catch_unwind(AssertUnwindSafe(|| {
      if !ret.is_null() && crate::config::flags().system_font {
         // SAFETY: `ret` is the live refinement this call initialized.
         unsafe { apply(ret) };
      }
   }));
   ret
}

/// The family from a lookup already started by [`start`].
fn finish(child: Child) -> Option<String> {
   let output = child.wait_with_output().ok()?;
   output
      .status
      .success()
      .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
      .filter(|family| !family.is_empty())
}

/// The first family fontconfig answers for `sans-serif`, or a generic name
/// when fontconfig is unavailable.
fn detect() -> String {
   let output = fc_match()
      .args(["-f", "%{family[0]}", "sans-serif"])
      .output();
   output
      .ok()
      .filter(|output| output.status.success())
      .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
      .filter(|family| !family.is_empty())
      .unwrap_or_else(|| "sans-serif".to_owned())
}

/// Where the detected family is kept between starts.
fn cache_path() -> Option<PathBuf> {
   crate::xdg_dir("XDG_CACHE_HOME", ".cache")
      .map(|base| base.join("discord-phoenix").join(CACHE_FILE))
}

/// A stamp over the files that decide what `sans-serif` resolves to. A font
/// install or a fontconfig change updates one of them, so the next start
/// repeats the lookup.
fn config_stamp() -> u64 {
   let mut paths = vec![
      PathBuf::from("/etc/fonts/fonts.conf"),
      PathBuf::from("/etc/fonts/conf.d"),
      PathBuf::from("/var/cache/fontconfig"),
   ];
   if let Some(config) = crate::xdg_dir("XDG_CONFIG_HOME", ".config") {
      paths.push(config.join("fontconfig").join("fonts.conf"));
      paths.push(config.join("fontconfig").join("conf.d"));
   }
   if let Some(cache) = crate::xdg_dir("XDG_CACHE_HOME", ".cache") {
      paths.push(cache.join("fontconfig"));
   }
   paths.into_iter().fold(0u64, |stamp, path| {
      let Some(meta) = fs::metadata(path).ok() else {
         return stamp;
      };
      let modified = meta
         .modified()
         .ok()
         .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
         .map_or(0, |elapsed| elapsed.as_secs());
      stamp.wrapping_mul(31).wrapping_add(modified ^ meta.len())
   })
}

fn read_cache() -> Option<String> {
   let bytes = crate::read_private_file(&cache_path()?, 4096, false)?;
   parse_cache(&String::from_utf8(bytes).ok()?, config_stamp())
}

fn parse_cache(text: &str, stamp: u64) -> Option<String> {
   let mut lines = text.lines();
   let family = lines.next()?.trim();
   let saved: u64 = lines.next()?.trim().parse().ok()?;
   (!family.is_empty() && saved == stamp).then(|| family.to_owned())
}

fn write_cache(family: &str) {
   let Some(path) = cache_path() else {
      return;
   };
   if let Some(dir) = path.parent() {
      crate::private_dir(dir);
   }
   let nanos = std::time::SystemTime::now()
      .duration_since(std::time::UNIX_EPOCH)
      .map_or(0, |elapsed| elapsed.as_nanos());
   let tmp = path.with_extension(format!("tmp.{}.{nanos}", std::process::id()));
   let text = format!("{family}\n{}\n", config_stamp());
   let write = || -> std::io::Result<()> {
      use std::io::Write as _;
      use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
      let mut file = fs::OpenOptions::new()
         .write(true)
         .create_new(true)
         .mode(0o600)
         .custom_flags(libc::O_NOFOLLOW)
         .open(&tmp)?;
      file.set_permissions(fs::Permissions::from_mode(0o600))?;
      file.write_all(text.as_bytes())?;
      file.sync_all()
   };
   if write().is_ok() {
      if fs::rename(&tmp, &path).is_err() {
         let _ = fs::remove_file(&tmp);
      }
   } else {
      let _ = fs::remove_file(&tmp);
   }
}

/// Writes the system family into a live `StyleRefinement`.
///
/// # Safety
///
/// `style` must be the live, exclusively writable style from `Div::style_mut`
/// on the supported host build.
pub unsafe fn apply(style: *mut u8) {
   let offset = FONT_OFFSET.load(Ordering::Acquire);
   let bytes = STYLE_BYTES.load(Ordering::Acquire);
   if offset == 0 || offset.checked_add(24).is_none_or(|end| end > bytes) {
      return;
   }
   if let Some(&family) = FAMILY.get() {
      // SAFETY: the checked field is a live Option<SharedString>.
      unsafe { replace_family(style.add(offset), family) };
   }
}

/// Reads only the discriminant of a live, exclusively writable 2233 font
/// field. The inline and absent variants need not initialize a pointer.
unsafe fn replace_family(field: *mut u8, family: &'static str) {
   // SAFETY: every valid variant has an initialized tag byte.
   if !matches!(unsafe { field.read() }, 0..=0x18 | 0xFF) {
      // Heap strings are owned by the host. Do not overwrite them.
      return;
   }
   // SAFETY: the field holds 24 writable bytes. The new static variant has
   // no owned data and points at a family that outlives the host styles.
   unsafe {
      field
         .add(8)
         .cast::<*const u8>()
         .write_unaligned(family.as_ptr());
      field.add(16).cast::<usize>().write_unaligned(family.len());
      field.write(0x18);
   }
}

#[cfg(test)]
mod tests {
   use std::mem::MaybeUninit;

   use phoenix_hook::pattern::Pattern;

   use super::{
      STYLE_DEFAULT_BYTES, STYLE_DEFAULT_PROLOGUE, parse_cache, replace_family,
   };

   #[test]
   fn style_default_prologue_matches_its_search_bytes() {
      assert!(Pattern::new(STYLE_DEFAULT_PROLOGUE).matches_at(&STYLE_DEFAULT_BYTES));
   }

   #[test]
   fn cache_requires_the_current_stamp() {
      assert_eq!(
         parse_cache("Noto Sans\n7\n", 7).as_deref(),
         Some("Noto Sans")
      );
      assert_eq!(parse_cache("Noto Sans\n6\n", 7), None);
      assert_eq!(parse_cache("\n7\n", 7), None);
      assert_eq!(parse_cache("Noto Sans\n", 7), None);
   }

   #[test]
   fn replaces_absent_family_without_reading_its_payload() {
      let mut raw = MaybeUninit::<[u8; 24]>::uninit();
      let field = raw.as_mut_ptr().cast::<u8>();
      // SAFETY: only the absent tag is initialized. The replacement must
      // not read the uninitialized payload or padding.
      unsafe {
         field.write(0xFF);
         replace_family(field, "Sans");
         assert_eq!(field.read(), 0x18);
         assert_eq!(field.add(16).cast::<usize>().read_unaligned(), 4);
      }
   }
}
