//! Reuses the locators' results across starts.
//!
//! The locators read the whole Discord image and build a call/lea index; on
//! 2233 that is most of the time the loader adds to Discord's start. The
//! results, including misses, are saved in `$XDG_CACHE_HOME/discord-phoenix`
//! keyed to the Discord file and to [`VERSION`], and moved to the new image
//! base on load, since ASLR picks a fresh one each start.
//!
//! Set `SLEEPY_NO_LOCATOR_CACHE=1` to force a fresh scan.

use std::{
   fs,
   path::{Path, PathBuf},
   sync::{Mutex, PoisonError},
   time::Instant,
};

use phoenix_hook::image::Image;
use phoenix_sigs::{
   Found,
   desktop::{self, Gpui, PendingCounts, Section, SettingsLabel, SettingsLayout, StyleOffsets},
   http::DesktopHttpTransport,
};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};

/// Bumped when a locator's result or shape changes. The Discord file's size
/// and build id cover rebuilds of the target. Bump when a loader-local scan or
/// its validation changes, not only when a `phoenix_sigs` locator changes.
/// Local scan misses are cached too.
const VERSION: u32 = 10;
const FILE: &str = "quiet-locators.json";

#[derive(serde::Serialize, serde::Deserialize)]
struct Saved {
   key: String,
   base: u64,
   end: u64,
   results: Map<String, Value>,
}

struct Cache {
   path: PathBuf,
   saved: Saved,
   changed: bool,
   reused: usize,
   found: usize,
   started: Instant,
}

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

fn cache() -> std::sync::MutexGuard<'static, Option<Cache>> {
   CACHE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A saved result, deserialized from the cache without cloning it first.
fn cached<T: DeserializeOwned>(name: &str) -> Option<T> {
   cache()
      .as_ref()
      .and_then(|cache| cache.saved.results.get(name))
      .and_then(|value| T::deserialize(value).ok())
}

fn count_reused() {
   if let Some(cache) = cache().as_mut() {
      cache.reused += 1;
   }
}

/// Loads what was saved for `image` from the cache directory, moved to its
/// base. Does nothing when the cache is disabled or no file exists.
pub fn load(image: &Image<'_>) {
   if std::env::var_os("SLEEPY_NO_LOCATOR_CACHE").is_some() {
      return;
   }
   let Some(path) = cache_path() else {
      return;
   };
   let Some((base, end)) = span(image) else {
      return;
   };
   let key = key(image);
   let mut saved = read_saved(&path, &key);
   let mut from_seed = false;
   if saved.is_none()
      && let Some(seed) = seed_path().filter(|seed| *seed != path)
   {
      saved = read_saved(&seed, &key);
      from_seed = saved.is_some();
      if from_seed {
         log::info!("locators: using the packaged seed at {}", seed.display());
      }
   }
   let results = saved.map_or_else(Map::new, |mut saved| {
      let moved = base.wrapping_sub(saved.base);
      if moved != 0 {
         for value in saved.results.values_mut() {
            rebase(value, saved.base..saved.end, moved);
         }
      }
      saved.results
   });
   *cache() = Some(Cache {
      path,
      saved: Saved {
         key,
         base,
         end,
         results,
      },
      // Copy a seed into the user cache once, so later starts read the
      // writable path and do not depend on the package file.
      changed: from_seed,
      reused: 0,
      found: 0,
      started: Instant::now(),
   });
}

/// One cache file that matches this image and loader version.
fn read_saved(path: &Path, key: &str) -> Option<Saved> {
   crate::read_private_file(path, 1 << 20, true)
      .and_then(|bytes| serde_json::from_slice::<Saved>(&bytes).ok())
      .filter(|saved| {
         saved.key == key
            && saved.base <= saved.end
            // A live image always has a high base. A file image at base 0
            // must never enter this cache: its small offsets would be
            // treated as addresses and rebased.
            && (cfg!(feature = "file-bench") || saved.base >= 0x10000)
      })
}

/// `quiet-locators.json` next to the loaded `libphoenix.so`. The package ships
/// one so the first start after an install does not rescan the binary.
fn seed_path() -> Option<PathBuf> {
   let maps = fs::read_to_string("/proc/self/maps").ok()?;
   maps
      .lines()
      .filter_map(|line| line.split_whitespace().nth(5))
      .find(|path| path.ends_with("/libphoenix.so"))
      .map(Path::new)
      .and_then(Path::parent)
      .map(|dir| dir.join(FILE))
}

/// Addresses of `needle`, saved under `name`. The cached hits are checked
/// against the needle on load, so a stale entry falls back to a fresh scan.
pub fn find_bytes(image: &Image<'_>, name: &'static str, needle: &[u8]) -> Vec<usize> {
   if let Some(found) = cached::<Vec<usize>>(name)
      && found
         .iter()
         .all(|&addr| image.read(addr, needle.len()) == Some(needle))
   {
      count_reused();
      return found;
   }
   let found = image.find_bytes(needle);
   store(name, &found);
   found
}

fn store<T: Serialize>(name: &str, value: &T) {
   if let Ok(value) = serde_json::to_value(value)
      && let Some(cache) = cache().as_mut()
   {
      cache.saved.results.insert(name.to_owned(), value);
      cache.changed = true;
      cache.found += 1;
   }
}

/// The tag field-name literals that a decoder field table references. The
/// locator lives in `phoenix_sigs` so `sigscan check` can run it offline; the
/// cached result is revalidated against the known pairs and the image bytes.
pub fn tag_fields(image: &Image<'_>) -> Found<Vec<desktop::TagField>> {
   get_validated(
      "server tag fields",
      || desktop::tag_fields(image),
      |fields| {
         fields.iter().all(|field| {
            desktop::TAG_FIELDS.iter().any(|&(original, replacement)| {
               original == field.original.as_slice()
                  && replacement == field.replacement.as_slice()
                  && image.read(field.at, original.len()) == Some(original)
            })
         })
      },
   )
}

#[derive(serde::Serialize, serde::Deserialize)]
struct SavedVaScaler {
   at: usize,
   patch: Vec<u8>,
}

fn va_scaler_ok(image: &Image<'_>, saved: &SavedVaScaler) -> bool {
   if !image.is_code(saved.at) {
      return false;
   }
   // Only the two decoded forms may be written, and only over the branch the
   // locator read. A corrupt cache must not become an arbitrary code write.
   let original: &[u8] = match saved.patch.as_slice() {
      [0xEB] => &[0x75],
      [0x90, 0xE9] => &[0x0F, 0x85],
      _ => return false,
   };
   image.read(saved.at, original.len()) == Some(original)
}

pub fn va_scaler(image: &Image<'_>) -> Found<desktop::VaScalerSkip> {
   let saved = get_validated(
      "va_scaler",
      || {
         desktop::va_scaler_lookup(image).map(|skip| SavedVaScaler {
            at: skip.at,
            patch: skip.patch.to_vec(),
         })
      },
      |saved| va_scaler_ok(image, saved),
   )?;
   let patch: &'static [u8] = Box::leak(saved.patch.into_boxed_slice());
   Ok(desktop::VaScalerSkip {
      at: saved.at,
      patch,
   })
}

pub fn gateway_registry(image: &Image<'_>) -> Found<phoenix_sigs::registry::GatewayRegistry> {
   get_validated(
      "gateway_registry",
      || phoenix_sigs::registry::GatewayRegistry::locate(image).map_err(|err| err.to_string()),
      |registry| registry.validate(image).is_ok(),
   )
}

/// A saved result is reused when it still passes its `valid` check; otherwise
/// `locate` runs again and the saved value is replaced. A saved miss is a
/// real result for this build and is kept.
fn get_validated<T: Serialize + DeserializeOwned>(
   name: &'static str,
   locate: impl FnOnce() -> Found<T>,
   valid: impl Fn(&T) -> bool,
) -> Found<T> {
   if let Some(found) = cached::<Found<T>>(name) {
      match &found {
         Ok(value) if valid(value) => {
            count_reused();
            return found;
         },
         // A saved miss is a real result for this build.
         Err(_) => {
            count_reused();
            return found;
         },
         // A saved hit that no longer validates is stale; locate again.
         Ok(_) => {},
      }
   }
   let found = locate();
   if let Ok(value) = &found
      && !valid(value)
   {
      return Err(format!("{name}: the located value failed validation"));
   }
   if let Ok(value) = serde_json::to_value(&found)
      && let Some(cache) = cache().as_mut()
   {
      cache.saved.results.insert(name.to_owned(), value);
      cache.changed = true;
      cache.found += 1;
   }
   found
}

/// Writes what changed for the next start, and logs how many results were
/// reused.
pub fn save() {
   let Some(cache) = cache().take() else {
      return;
   };
   log::info!(
      "locators: {} reused, {} found in {:?}",
      cache.reused,
      cache.found,
      cache.started.elapsed()
   );
   if !cache.changed {
      return;
   }
   let Ok(bytes) = serde_json::to_vec(&cache.saved) else {
      return;
   };
   if let Some(parent) = cache.path.parent() {
      crate::private_dir(parent);
   }
   // Written aside and moved, so a crash mid-write never leaves half a file.
   let tmp = cache
      .path
      .with_extension(format!("json.tmp.{}", std::process::id()));
   let write = || -> std::io::Result<()> {
      use std::{
         io::Write,
         os::unix::fs::{OpenOptionsExt, PermissionsExt},
      };
      let mut file = fs::OpenOptions::new()
         .write(true)
         .create_new(true)
         .mode(0o600)
         .custom_flags(libc::O_NOFOLLOW)
         .open(&tmp)?;
      file.set_permissions(fs::Permissions::from_mode(0o600))?;
      file.write_all(&bytes)?;
      fs::rename(&tmp, &cache.path)
   };
   if let Err(err) = write() {
      log::warn!("locators: could not save {}: {err}", cache.path.display());
   }
}

fn cache_path() -> Option<PathBuf> {
   // The benchmark image is a file at its preferred base 0, so its small
   // offsets must never be written to the live cache. Keep its round-trip in
   // a separate file when the bench feature is on.
   #[cfg(feature = "file-bench")]
   {
      Some(std::env::temp_dir().join("quiet-locators-bench.json"))
   }
   #[cfg(not(feature = "file-bench"))]
   {
      crate::xdg_dir("XDG_CACHE_HOME", ".cache").map(|base| base.join("discord-phoenix").join(FILE))
   }
}

/// The image's address range.
fn span(image: &Image<'_>) -> Option<(u64, u64)> {
   let base = image.segments.iter().map(|segment| segment.addr).min()?;
   let end = image
      .segments
      .iter()
      .map(|segment| segment.addr + segment.bytes.len())
      .max()?;
   Some((u64::try_from(base).ok()?, u64::try_from(end).ok()?))
}

/// This Discord build and these locators: the file's size, its build id, the
/// sigs source hash and [`VERSION`]. The path and modification time are left
/// out so a packaged seed works after pacman installs the same build.
fn key(image: &Image<'_>) -> String {
   let size = fs::metadata(&image.path).map_or(0, |file| file.len());
   let build = image.build_id.as_ref().map_or(0, |id| fnv(id.as_bytes()));
   format!("{VERSION}:{}:{size}:{build}", phoenix_sigs::SOURCE)
}

fn fnv(bytes: &[u8]) -> u64 {
   bytes.iter().fold(0xCBF2_9CE4_8422_2325, |hash, &byte| {
      (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3)
   })
}

/// Moves every number in `value` that lies inside `old` by `moved`: the saved
/// addresses. Offsets and sizes are far smaller than any image address, so
/// none of them falls inside.
fn rebase(value: &mut Value, old: std::ops::Range<u64>, moved: u64) {
   match value {
      Value::Number(number) => {
         if let Some(addr) = number.as_u64()
            && addr >= 0x10000
            && old.contains(&addr)
         {
            *number = addr.wrapping_add(moved).into();
         }
      },
      Value::Array(items) => {
         for item in items {
            rebase(item, old.clone(), moved);
         }
      },
      Value::Object(fields) => {
         for field in fields.values_mut() {
            rebase(field, old.clone(), moved);
         }
      },
      Value::Null | Value::Bool(_) | Value::String(_) => {},
   }
}

/// Every builder in `Gpui` is a function in the image, and `caller_loc` is
/// its static `.rdata` location. A corrupt cache must not redirect a call.
fn gpui_ok(image: &Image<'_>, gpui: &Gpui) -> bool {
   let code = [
      gpui.div_new,
      gpui.div_flex,
      gpui.div_flex_col,
      gpui.div_style_mut,
      gpui.div_child_div,
      gpui.div_child_button,
      gpui.div_into_any,
      gpui.text_block,
      gpui.switch_new,
      gpui.switch_into_div,
      gpui.button_new,
      gpui.action_row,
      gpui.alloc_or_oom,
      gpui.switch_label,
      gpui.switch_desc,
      gpui.switch_on_change,
      gpui.button_on_click,
   ];
   code.into_iter().all(|addr| image.is_code(addr))
      && image.read(gpui.caller_loc, 1).is_some()
      && gpui.div_push_any.is_none_or(|addr| image.is_code(addr))
      && gpui.str_into_any.is_none_or(|addr| image.is_code(addr))
}

fn style_ok(style: &StyleOffsets) -> bool {
   let bytes = style.bytes;
   if !(64..=4096).contains(&bytes) {
      return false;
   }
   let scalars = [
      style.font_size,
      style.line_height,
      style.font_family,
      style.text_color,
      style.white_space,
      style.flex_shrink,
      style.background,
      style.border_color,
      style.overflow_x,
      style.position,
      style.flex_wrap,
      style.display,
      style.align_items,
      style.justify_content,
   ];
   let mut offsets = scalars.to_vec();
   offsets.extend(style.border_widths);
   offsets.extend(style.corner_radii);
   offsets.extend(style.padding);
   offsets.extend(style.inset);
   offsets.extend(style.gap);
   offsets.extend(style.size);
   offsets.extend(style.min_size);
   // Distinct fields never share an offset, and the fields the loader writes
   // must fit with their widest value.
   let mut sorted = offsets.clone();
   sorted.sort_unstable();
   sorted.windows(2).all(|pair| pair[0] != pair[1])
      && offsets.iter().all(|&offset| offset < bytes)
      && style.font_family.is_multiple_of(8)
      && style.font_family.saturating_add(24) <= bytes
      && style.text_color.saturating_add(20) <= bytes
      && style.background.saturating_add(0x48) <= bytes
}

fn switch_ok(switch: &desktop::SwitchLayout) -> bool {
   let size = switch.size;
   let mut fields = [(switch.label, 24), (switch.description, 24), (switch.on_change, 16)];
   fields.sort_unstable();
   (8..=desktop::layout::SCRATCH_CAP).contains(&size)
      && fields.iter().all(|&(offset, width)| {
         offset.is_multiple_of(8) && offset.saturating_add(width) <= size
      })
      && fields.windows(2).all(|pair| pair[0].0.saturating_add(pair[0].1) <= pair[1].0)
}

fn http_ok(image: &Image<'_>, http: &DesktopHttpTransport) -> bool {
   let small = |offset: usize| offset < 0x1000;
   // Two fields with these minimum widths cannot overlap.
   let disjoint = |a: usize, aw: usize, b: usize, bw: usize| {
      a.saturating_add(aw) <= b || b.saturating_add(bw) <= a
   };
   let responses = http.responses.as_ref().is_ok_and(|layout| {
      // `poll_detour` reads a `u16` status and a 0x28-byte body enum at these
      // offsets; both must fit, keep their alignment, and not overlap.
      small(layout.size)
         && small(layout.status)
         && small(layout.body)
         && layout.status.is_multiple_of(2)
         && layout.status.saturating_add(2) <= layout.size
         && layout.body.is_multiple_of(8)
         && layout.body.saturating_add(0x28) <= layout.size
         && disjoint(layout.status, 2, layout.body, 0x28)
   });
   image.is_code(http.send_fn)
      && image.is_code(http.poll_fn)
      && small(http.request.body)
      && small(http.request.url)
      && small(http.request.method)
      && http.request.body.is_multiple_of(8)
      && http.request.url.is_multiple_of(8)
      && http.request.method.is_multiple_of(8)
      && disjoint(http.request.body, 0x38, http.request.url, 0x18)
      && disjoint(http.request.body, 0x38, http.request.method, 0x18)
      && disjoint(http.request.url, 0x18, http.request.method, 0x18)
      && responses
      && http.host_alloc.is_none_or(|addr| image.is_code(addr))
      && http.host_dealloc.is_none_or(|addr| image.is_code(addr))
      && http
         .send_slots
         .iter()
         .chain(&http.poll_slots)
         .all(|&slot| slot % std::mem::size_of::<usize>() == 0 && image.read_usize(slot).is_some())
}

pub fn gpui(image: &Image<'_>) -> Found<Gpui> {
   get_validated("gpui", || desktop::gpui(image), |gpui| gpui_ok(image, gpui))
}

pub fn gpui_style(image: &Image<'_>, gpui: &Gpui) -> Found<StyleOffsets> {
   get_validated("gpui_style", || desktop::gpui_style(image, gpui), style_ok)
}

pub fn settings_layout(image: &Image<'_>, gpui: &Gpui) -> Found<SettingsLayout> {
   get_validated(
      "settings_layout",
      || desktop::gpui_settings_layout(image, gpui),
      |layout| style_ok(&layout.style) && switch_ok(&layout.switch),
   )
}

pub fn pending_counts(image: &Image<'_>) -> Found<PendingCounts> {
   get_validated(
      "pending_counts",
      || desktop::pending_counts(image),
      |counts| {
         !counts.badges.is_empty()
            && counts.badges.iter().all(|&badge| image.is_function(badge))
            && image.is_function(counts.friend_requests)
      },
   )
}

/// Relocate the entry when possible. Only the slot fallback needs a scan;
/// cache its pointers and displacement fields, then validate them on reuse.
pub fn count_hook_point(
   image: &Image<'_>,
   name: &'static str,
   func: usize,
) -> Found<desktop::HookPoint> {
   match desktop::entry_prologue(image, func) {
      Ok(prologue) => Ok(desktop::HookPoint::Entry(prologue)),
      Err(entry) => get_validated(
         name,
         || desktop::hook_slots(image, func),
         |slots| !slots.is_empty() && slots.iter().all(|slot| slot.matches(image, func)),
      )
      .map(desktop::HookPoint::Slots)
      .map_err(|err| format!("{entry}: {err}")),
   }
}

pub fn home_count(image: &Image<'_>, friend_requests: usize) -> Found<usize> {
   get_validated(
      "home_count",
      || desktop::home_count(image, friend_requests),
      |&func| image.is_function(func),
   )
}

pub fn home_badge(image: &Image<'_>, friend_requests: usize) -> Found<usize> {
   get_validated(
      "home_badge",
      || desktop::home_badge(image, friend_requests),
      |&func| image.is_function(func),
   )
}

pub fn relationship_counts(image: &Image<'_>) -> Found<usize> {
   get_validated(
      "relationship_counts",
      || desktop::relationship_counts(image),
      |&func| image.is_function(func),
   )
}

pub fn access_gate(image: &Image<'_>) -> Found<usize> {
   get_validated(
      "access_gate",
      || desktop::access_gate(image),
      |&func| image.is_function(func),
   )
}

pub fn build_expiry(image: &Image<'_>) -> Found<desktop::BuildExpiry> {
   get_validated(
      "build_expiry",
      || desktop::build_expiry(image),
      |found| desktop::build_expiry_ok(image, found),
   )
}

pub fn stream_quality(image: &Image<'_>) -> Found<usize> {
   get_validated(
      "stream_quality",
      || desktop::stream_quality(image),
      |&func| image.is_function(func),
   )
}

pub fn composer_gift(image: &Image<'_>) -> Found<usize> {
   get_validated(
      "composer_gift",
      || desktop::composer_gift(image),
      |&site| desktop::composer_gift_site_ok(image, site),
   )
}

pub fn settings_label_parts(image: &Image<'_>) -> Found<SettingsLabel> {
   get_validated(
      "settings_label_parts",
      || desktop::settings_label_parts(image),
      |label| image.read(label.name, 7).is_some() && image.read(label.id, 1).is_some(),
   )
}

pub fn settings_visibility(image: &Image<'_>) -> Found<usize> {
   get_validated(
      "settings_visibility",
      || desktop::settings_visibility(image),
      |&func| image.is_code(func),
   )
}

pub fn settings_section(image: &Image<'_>) -> Found<Section> {
   get_validated(
      "settings_section",
      || desktop::settings_section(image),
      |section| {
         // The cold locator found a `mov bl, [r15 + disp32]` in this function
         // and required 0x100..=0x2000. Re-read that instruction, so a
         // corrupt cache cannot point the detour at another host field.
         (0x100..=0x2000).contains(&section.page_offset)
            && image.is_function(section.func)
            && image.read(section.func, 0x160).is_some_and(|head| {
               let disp = u32::try_from(section.page_offset)
                  .unwrap_or(u32::MAX)
                  .to_le_bytes();
               head
                  .windows(7)
                  .any(|window| window[..3] == [0x41, 0x8A, 0x9F] && window[3..] == disp)
            })
      },
   )
}

pub fn http_transport(image: &Image<'_>) -> Found<DesktopHttpTransport> {
   get_validated(
      "http_transport",
      || DesktopHttpTransport::locate(image),
      |http| http_ok(image, http),
   )
}

#[cfg(test)]
mod tests {
   use super::rebase;

   #[test]
   fn rebase_moves_only_addresses() {
      let mut value = serde_json::json!({
         "Ok": { "func": 0x1_4000_1000_u64, "offset": 0x88, "list": [0x1_4000_2000_u64, 3] }
      });
      rebase(&mut value, 0x1_4000_0000..0x1_5000_0000, 0x10_0000);
      assert_eq!(
         value,
         serde_json::json!({
            "Ok": { "func": 0x1_4010_1000_u64, "offset": 0x88, "list": [0x1_4010_2000_u64, 3] }
         })
      );
   }

   #[test]
   fn rebase_never_moves_small_offsets() {
      // A file-image cache at base 0 must not turn `0x280` into an address.
      let mut value = serde_json::json!({
         "Ok": { "bytes": 0x280_u64, "font_size": 0x38_u64, "func": 0x1_4000_1000_u64 }
      });
      rebase(&mut value, 0..0x1_5000_0000, 0x10_0000);
      assert_eq!(
         value,
         serde_json::json!({
            "Ok": { "bytes": 0x280_u64, "font_size": 0x38_u64, "func": 0x1_4010_1000_u64 }
         })
      );
   }
}

#[cfg(all(test, feature = "file-bench"))]
mod bench {
   use super::*;

   fn run(image: &Image<'_>) -> serde_json::Value {
      let gpui = super::gpui(image);
      let style = gpui
         .as_ref()
         .ok()
         .map(|gpui| super::gpui_style(image, gpui));
      let layout = gpui
         .as_ref()
         .ok()
         .map(|gpui| super::settings_layout(image, gpui));
      let pending = super::pending_counts(image);
      let home = pending
         .as_ref()
         .ok()
         .map(|pending| super::home_count(image, pending.friend_requests));
      let badge = pending
         .as_ref()
         .ok()
         .map(|pending| super::home_badge(image, pending.friend_requests));
      let values = (
         gpui,
         style,
         layout,
         pending,
         home,
         badge,
         super::relationship_counts(image),
         super::access_gate(image),
         super::stream_quality(image),
         super::composer_gift(image),
         super::settings_label_parts(image),
         super::settings_visibility(image),
         super::settings_section(image),
         super::http_transport(image),
         super::find_bytes(image, "scan:boosts-row", b"boosts-row"),
         (super::tag_fields(image), super::build_expiry(image)),
      );
      serde_json::to_value(&values).expect("values serialize")
   }

   #[test]
   fn cache_round_trips_on_the_real_binary() {
      let Some(path) = std::env::var_os("SLEEPY_LOCATOR_BENCH") else {
         return;
      };
      let data = std::fs::read(&path).expect("read the benchmark binary");
      let path = std::path::PathBuf::from(path);
      let parsed = phoenix_sigs::file::BinaryFile::parse(path.to_str().expect("utf-8 path"), &data)
         .expect("parse the benchmark binary");
      let image = parsed.image();
      println!("server tag fields: {:?}", super::tag_fields(image));
      println!("build expiry: {:?}", super::build_expiry(image));

      // The validators must accept the values a cold scan produces.
      let gpui = super::gpui(image);
      assert!(gpui.is_ok(), "gpui: {:?}", gpui.err());
      let gpui = gpui.expect("gpui");
      assert!(super::gpui_style(image, &gpui).is_ok(), "style");
      assert!(super::settings_layout(image, &gpui).is_ok(), "layout");
      assert!(super::http_transport(image).is_ok(), "http");
      assert!(super::va_scaler(image).is_ok(), "va scaler");
      assert!(super::gateway_registry(image).is_ok(), "gateway");

      let started = Instant::now();
      super::load(image);
      let cold = run(image);
      super::save();
      let cold_time = started.elapsed();

      let started = Instant::now();
      super::load(image);
      let warm = run(image);
      super::save();
      let warm_time = started.elapsed();

      assert_eq!(cold, warm, "cached locator results differ");
      println!("locators bench: cold {cold_time:?}, warm {warm_time:?}");
      assert!(
         warm_time * 2 < cold_time,
         "the cache did not help: cold {cold_time:?}, warm {warm_time:?}"
      );

      // Rebase path: the cached access-gate address moves with the image.
      super::load(image);
      let gate = super::access_gate(image).expect("access gate");
      super::save();
      const SHIFT: usize = 0x10_0000_0000;
      let shifted = Image {
         path: image.path.clone(),
         build_id: image.build_id,
         segments: image
            .segments
            .iter()
            .map(|segment| phoenix_hook::image::Segment {
               addr: segment.addr + SHIFT,
               bytes: segment.bytes.clone(),
               executable: segment.executable,
               writable: segment.writable,
            })
            .collect(),
         eh_frame_hdr: image.eh_frame_hdr.map(|addr| addr + SHIFT),
         arm_exidx: image.arm_exidx.map(|(addr, len)| (addr + SHIFT, len)),
         pdata: image
            .pdata
            .map(|(base, addr, len)| (base, addr + SHIFT, len)),
         pointer_width: image.pointer_width,
      };
      super::load(&shifted);
      let moved = super::access_gate(&shifted).expect("rebased access gate");
      super::save();
      assert_eq!(moved, gate + SHIFT, "the cached address was not rebased");
   }
}
