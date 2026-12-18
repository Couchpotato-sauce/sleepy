//! Draws Discord's text with the desktop's default font.
//!
//! GPUI resolves a `SharedString` family name through the system font
//! database. The loader swaps Discord's families on entry to
//! `TextSystem::resolve_font`, before GPUI's caches and text shaping, so every
//! run of a title, description or embed measures and paints with the same
//! family. This is Sunbird's desktop design, and it leaves the `Div` and
//! `TextBlock` styles stock.

use std::{
   fs,
   panic::{AssertUnwindSafe, catch_unwind},
   path::PathBuf,
   process::{Child, Command, Stdio},
   sync::OnceLock,
};

use phoenix_hook::{image::Image, pattern::Pattern};

use crate::{config, shared_string};

/// `TextSystem::resolve_font`'s entry: six pushes and `sub rsp, 58h`.
const PROLOGUE: Pattern = Pattern::new("55 41 57 41 56 41 55 41 54 53 48 83 EC 58");
const PROLOGUE_LEN: usize = 14;

type ResolveFontFn = unsafe extern "C" fn(*mut u8, *mut u8) -> usize;

static ORIGINAL: OnceLock<ResolveFontFn> = OnceLock::new();

/// Detected once at startup; `SLEEPY_SYSTEM_FONT` overrides it.
static FAMILY: OnceLock<String> = OnceLock::new();
const CACHE_FILE: &str = "font-family";

/// The absolute fontconfig binary, so a writable `PATH` entry cannot supply
/// `fc-match`. `None` when fontconfig is absent; the generic family is then
/// used without spawning anything.
fn fc_match() -> Option<Command> {
   for path in ["/usr/bin/fc-match", "/bin/fc-match"] {
      if std::path::Path::new(path).is_file() {
         let mut command = Command::new(path);
         // The helper must not map this loader through the inherited preload.
         command
            .env_remove("LD_PRELOAD")
            .args(["-f", "%{family[0]}", "sans-serif"]);
         return Some(command);
      }
   }
   None
}

/// `SLEEPY_SYSTEM_FONT`, trimmed and ignored when empty.
fn override_family() -> Option<String> {
   std::env::var("SLEEPY_SYSTEM_FONT")
      .ok()
      .map(|value| value.trim().to_owned())
      .filter(|value| !value.is_empty())
}

/// A cached or overridden name needs no process and no second copy.
pub enum Pending {
   Ready(String),
   Lookup(Option<Child>),
}

/// Start fontconfig alongside the locator scan when a lookup is needed.
pub fn start() -> Pending {
   if let Some(family) = override_family().or_else(read_cache) {
      return Pending::Ready(family);
   }
   Pending::Lookup(fc_match().and_then(|mut cmd| cmd.stdout(Stdio::piped()).spawn().ok()))
}

/// Finish the lookup before any early return. Retry a failed lookup once,
/// leaving the generic fallback out of the cache.
pub fn install(image: &Image<'static>, pending: Pending) {
   let family = match pending {
      Pending::Ready(family) => family,
      Pending::Lookup(child) => {
         let family = child
            .and_then(|child| child.wait_with_output().ok())
            .as_ref()
            .and_then(family_name)
            .or_else(|| family_name(&fc_match()?.output().ok()?));
         if let Some(name) = &family
            && name != "sans-serif"
         {
            write_cache(name);
         }
         family.unwrap_or_else(|| "sans-serif".to_owned())
      },
   };
   let func = match crate::locs::resolve_font(image) {
      Ok(func) => func,
      Err(err) => {
         log::warn!("system font: {err}");
         return;
      },
   };
   let family = FAMILY.get_or_init(|| family);
   // SAFETY: constructor time, before Discord's render threads. The locator
   // proved a hookable function and `hook_entry_with` rechecks the prologue.
   let hooked = unsafe {
      image.hook_entry_with(
         func,
         PROLOGUE,
         PROLOGUE_LEN,
         detour as *const () as usize,
         |trampoline| {
            // SAFETY: the trampoline replays the displaced prologue.
            let original = std::mem::transmute::<usize, ResolveFontFn>(trampoline);
            let _ = ORIGINAL.set(original);
         },
      )
   };
   match hooked {
      Ok(_) => log::info!("system font: {family}, resolve_font @ {func:#x}"),
      Err(err) => log::warn!("system font: {err} @ {func:#x}"),
   }
}

/// Whether `family` is one of Discord's text families. The mono role keeps
/// its own family, as it does in Sunbird's font swap, so code blocks stay
/// monospaced; the display family follows the text switch.
fn is_discord_family(family: &[u8]) -> bool {
   (family.starts_with(b"gg sans") && !family.starts_with(b"gg sans mono"))
      || family.starts_with(b"ABC Ginto")
}

/// Rewrites `Font::family`, its first field, before GPUI resolves and caches
/// the face. The family is one `SharedString`; every text run reaches this
/// function before shaping, so all runs of an embed share one family.
unsafe extern "C" fn detour(this: *mut u8, font: *mut u8) -> usize {
   let _ = catch_unwind(AssertUnwindSafe(|| {
      if font.is_null() || !config::flags().system_font {
         return;
      }
      // SAFETY: `resolve_font` received a live `&Font` whose first field is
      // the family.
      let Some(family) = (unsafe { shared_string::bytes(font) }) else {
         return;
      };
      if !is_discord_family(family) {
         return;
      }
      let Some(to) = FAMILY.get() else {
         return;
      };
      // SAFETY: the caller's `Font` outlives the call, and a static family
      // needs no drop.
      unsafe { shared_string::replace_with_static(font, to) };
   }));
   // SAFETY: forwards `resolve_font`'s own arguments to the original.
   unsafe { ORIGINAL.wait()(this, font) }
}

fn family_name(output: &std::process::Output) -> Option<String> {
   output
      .status
      .success()
      .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
      .filter(|family| !family.is_empty())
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
   let text = format!("{family}\n{}\n", config_stamp());
   let _ = crate::write_private_file(&path, text.as_bytes(), crate::WriteMode::Replace);
}

#[cfg(test)]
mod tests {
   use super::{is_discord_family, parse_cache};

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
   fn only_discord_families_are_swapped() {
      assert!(is_discord_family(b"gg sans"));
      assert!(is_discord_family(b"ABC Ginto Nord"));
      assert!(!is_discord_family(b"gg sans mono"));
      assert!(!is_discord_family(b"Noto Color Emoji"));
      assert!(!is_discord_family(b"monospace"));
      assert!(!is_discord_family(b""));
   }
}
