//! The native filters' settings, stored as JSON and reloaded while Discord runs.
//!
//! `$XDG_CONFIG_HOME/discord-phoenix/quiet.json` (or
//! `~/.config/discord-phoenix/quiet.json`); `QUIET_CONFIG` overrides the path.

use std::{
   collections::HashSet,
   path::PathBuf,
   sync::{
      Arc, Mutex, OnceLock, PoisonError,
      atomic::{AtomicU16, Ordering},
   },
   time::{Duration, Instant, SystemTime},
};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
   pub declutter: Declutter,
   pub notrack: NoTrack,
   pub clear_urls: bool,
   /// Sort guild snapshot channel arrays by `(position, id)`. Default off:
   /// the rewrite caused the channel list to jump to the bottom.
   /// Turn it on only to test snapshot reorder handling.
   pub sort_guild_channels: bool,
   /// Set `ACTIVE_CHANNELS_REMOVED` on guild channels so the channel list
   /// does not build the Active Now section that pins a joined voice channel
   /// to the top.
   pub hide_active_now: bool,
   pub silent_typing: bool,
   pub fix_embeds: FixEmbeds,
   pub extras: Extras,
   pub fakenitro: FakeNitro,
   /// Hide the pending friend and message request counts while the requests
   /// stay listed.
   pub hide_counts: HideCounts,
   /// Draw Discord's text with the desktop's default font.
   pub system_font: bool,
}

impl Default for Config {
   fn default() -> Self {
      Self {
         declutter: Declutter::default(),
         notrack: NoTrack::default(),
         clear_urls: true,
         sort_guild_channels: false,
         hide_active_now: true,
         silent_typing: true,
         fix_embeds: FixEmbeds::default(),
         extras: Extras::default(),
         fakenitro: FakeNitro::default(),
         hide_counts: HideCounts::default(),
         system_font: true,
      }
   }
}

/// The settings the render hooks read on every element. A watcher publishes
/// them to atomics so `Div::id` and `TextBlock::new` never take the config
/// mutex or stat the file on a draw.
#[derive(Clone, Copy, Debug, Default)]
pub struct Flags {
   pub promo_rows: bool,
   pub composer_buttons: bool,
   pub server_boost: bool,
   pub server_shop: bool,
   pub staff_tag: bool,
   pub server_tags: bool,
   pub profile_decorations: bool,
   pub orbs: bool,
   pub voice_summary: bool,
   pub profile_dividers: bool,
   pub system_font: bool,
   pub hide_friend_requests: bool,
   pub hide_message_requests: bool,
}

const FLAG_PROMO_ROWS: u16 = 1 << 0;
const FLAG_COMPOSER_BUTTONS: u16 = 1 << 1;
const FLAG_SERVER_BOOST: u16 = 1 << 2;
const FLAG_SERVER_SHOP: u16 = 1 << 3;
const FLAG_STAFF_TAG: u16 = 1 << 4;
const FLAG_SYSTEM_FONT: u16 = 1 << 5;
const FLAG_PROFILE_DECORATIONS: u16 = 1 << 6;
const FLAG_HIDE_FRIEND_REQUESTS: u16 = 1 << 7;
const FLAG_HIDE_MESSAGE_REQUESTS: u16 = 1 << 8;
const FLAG_SERVER_TAGS: u16 = 1 << 9;
const FLAG_ORBS: u16 = 1 << 10;
const FLAG_VOICE_SUMMARY: u16 = 1 << 11;
const FLAG_PROFILE_DIVIDERS: u16 = 1 << 12;
const FLAGS_READY: u16 = 1 << 15;

static FLAGS: AtomicU16 = AtomicU16::new(0);

fn flag_bits(config: &Config) -> u16 {
   let mut bits = FLAGS_READY;
   if config.declutter.promo_rows {
      bits |= FLAG_PROMO_ROWS;
   }
   if config.declutter.composer_buttons {
      bits |= FLAG_COMPOSER_BUTTONS;
   }
   if config.declutter.server_boost {
      bits |= FLAG_SERVER_BOOST;
   }
   if config.declutter.server_shop {
      bits |= FLAG_SERVER_SHOP;
   }
   if config.declutter.staff_tag {
      bits |= FLAG_STAFF_TAG;
   }
   if config.declutter.hide_server_tags() {
      bits |= FLAG_SERVER_TAGS;
   }
   if config.declutter.profile_decorations {
      bits |= FLAG_PROFILE_DECORATIONS;
   }
   if config.declutter.orbs {
      bits |= FLAG_ORBS;
   }
   if config.declutter.voice_summary {
      bits |= FLAG_VOICE_SUMMARY;
   }
   if config.declutter.profile_dividers {
      bits |= FLAG_PROFILE_DIVIDERS;
   }
   if config.system_font {
      bits |= FLAG_SYSTEM_FONT;
   }
   if config.hide_counts.friend_requests {
      bits |= FLAG_HIDE_FRIEND_REQUESTS;
   }
   if config.hide_counts.message_requests {
      bits |= FLAG_HIDE_MESSAGE_REQUESTS;
   }
   bits
}

fn flags_from_bits(bits: u16) -> Flags {
   Flags {
      promo_rows: bits & FLAG_PROMO_ROWS != 0,
      composer_buttons: bits & FLAG_COMPOSER_BUTTONS != 0,
      server_boost: bits & FLAG_SERVER_BOOST != 0,
      server_shop: bits & FLAG_SERVER_SHOP != 0,
      staff_tag: bits & FLAG_STAFF_TAG != 0,
      server_tags: bits & FLAG_SERVER_TAGS != 0,
      profile_decorations: bits & FLAG_PROFILE_DECORATIONS != 0,
      orbs: bits & FLAG_ORBS != 0,
      voice_summary: bits & FLAG_VOICE_SUMMARY != 0,
      profile_dividers: bits & FLAG_PROFILE_DIVIDERS != 0,
      system_font: bits & FLAG_SYSTEM_FONT != 0,
      hide_friend_requests: bits & FLAG_HIDE_FRIEND_REQUESTS != 0,
      hide_message_requests: bits & FLAG_HIDE_MESSAGE_REQUESTS != 0,
   }
}

/// The hot-path snapshot. The config watcher refreshes it once a second.
pub fn flags() -> Flags {
   let bits = FLAGS.load(Ordering::Acquire);
   if bits & FLAGS_READY == 0 {
      return flags_from_bits(flag_bits(&get()));
   }
   flags_from_bits(bits)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Declutter {
   /// Master switch for avatar decorations, nameplates, profile effects,
   /// profile frames, display-name styles, profile banners and their animated
   /// variants.
   pub profile_decorations: bool,
   /// Hide server and clan tags. Read the old key only when this key is absent.
   #[serde(default, skip_serializing_if = "Option::is_none")]
   server_tags: Option<bool>,
   #[serde(skip_serializing)]
   clan_tags: Option<bool>,
   pub avatar_decorations: bool,
   pub nameplates: bool,
   pub profile_effects: bool,
   pub profile_frames: bool,
   pub display_name_styles: bool,
   pub boost_info: bool,
   pub quests: bool,
   pub orbs: bool,
   pub promotions: bool,
   /// Empty the storefront, shop and billing surfaces too.
   pub shop: bool,
   /// Remove the Nitro/Shop/Quests/Family Center rows from the DM sidebar
   /// layout, not just paint them out.
   pub promo_rows: bool,
   /// Hide the composer's gift and voice-message buttons.
   pub composer_buttons: bool,
   /// Hide the "Not Staff" header tag.
   pub staff_tag: bool,
   /// Hide server boost tabs, rows and marketing surfaces.
   pub server_boost: bool,
   /// Hide the Guild Shop tab and its rows.
   pub server_shop: bool,
   /// Hide the channel row's voice participant summary and the voice-category
   /// scroll anchors, whose geometry changes as people join and leave and
   /// shifts the channel list.
   pub voice_summary: bool,
   /// Hide the profile popout's section dividers and spacers.
   pub profile_dividers: bool,
}

impl Declutter {
   /// Use the legacy value only in settings written before `serverTags`.
   pub fn hide_server_tags(&self) -> bool {
      self.server_tags.or(self.clan_tags).unwrap_or(true)
   }
}

impl Default for Declutter {
   fn default() -> Self {
      Self {
         profile_decorations: true,
         server_tags: Some(true),
         clan_tags: None,
         avatar_decorations: true,
         nameplates: true,
         profile_effects: true,
         profile_frames: true,
         display_name_styles: true,
         boost_info: true,
         quests: true,
         orbs: true,
         promotions: true,
         shop: true,
         promo_rows: true,
         composer_buttons: true,
         staff_tag: true,
         server_boost: true,
         server_shop: true,
         voice_summary: true,
         profile_dividers: true,
      }
   }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HideCounts {
   pub friend_requests: bool,
   pub message_requests: bool,
}

impl Default for HideCounts {
   fn default() -> Self {
      Self {
         friend_requests: true,
         message_requests: true,
      }
   }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct NoTrack {
   pub disable_analytics: bool,
   pub allow_badge_tracking: bool,
}

impl Default for NoTrack {
   fn default() -> Self {
      Self {
         disable_analytics: true,
         allow_badge_tracking: false,
      }
   }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FixEmbeds {
   pub enabled: bool,
   pub twitter: bool,
   pub twitter_domain: String,
   pub instagram: bool,
   pub instagram_domain: String,
   pub tiktok: bool,
   pub tiktok_domain: String,
   /// Comma-separated `from=to` pairs.
   pub custom_rules: String,
   /// Parsed once per config load, not once per outgoing message.
   #[serde(skip)]
   rules_cache: OnceLock<Vec<(String, String)>>,
}

impl Default for FixEmbeds {
   fn default() -> Self {
      Self {
         enabled: true,
         twitter: true,
         twitter_domain: "fixupx.com".to_owned(),
         instagram: true,
         instagram_domain: "kkinstagram.com".to_owned(),
         tiktok: true,
         tiktok_domain: "tnktok.com".to_owned(),
         custom_rules: String::new(),
         rules_cache: OnceLock::new(),
      }
   }
}

impl FixEmbeds {
   pub fn rules(&self) -> &[(String, String)] {
      self
         .rules_cache
         .get_or_init(|| custom_rules(&self.custom_rules))
   }
}

pub(crate) fn clean_domain(value: &str) -> String {
   let domain = value
      .trim()
      .trim_start_matches("https://")
      .trim_start_matches("http://")
      .split('/')
      .next()
      .unwrap_or_default();
   if valid_domain(domain) {
      domain.to_owned()
   } else {
      String::new()
   }
}

/// A hostname with at least one label and no userinfo, port or path. The
/// rewrite inserts this value into a URL, so a stray `@` or `:` must not pass.
fn valid_domain(domain: &str) -> bool {
   domain.len() <= 253
      && domain.contains('.')
      && domain.split('.').all(|label| {
         !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
               .bytes()
               .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
      })
}

fn custom_rules(raw: &str) -> Vec<(String, String)> {
   let mut out = Vec::new();
   for part in raw.split(',') {
      let Some((from, to)) = part.split_once('=') else {
         continue;
      };
      let from = clean_domain(from).to_ascii_lowercase();
      let to = clean_domain(to);
      if !from.is_empty() && !to.is_empty() {
         out.push((from, to));
      }
   }
   out
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Extras {
   /// Space- or comma-separated user IDs whose messages are dropped.
   pub silenced_users: String,
   /// Space- or comma-separated sticker IDs removed from messages.
   pub blocked_stickers: String,
   /// Parsed once per config load; a message is not worth two new sets.
   #[serde(skip)]
   silenced_cache: OnceLock<HashSet<String>>,
   #[serde(skip)]
   stickers_cache: OnceLock<HashSet<String>>,
}

impl Default for Extras {
   fn default() -> Self {
      Self {
         silenced_users: String::new(),
         blocked_stickers: String::new(),
         silenced_cache: OnceLock::new(),
         stickers_cache: OnceLock::new(),
      }
   }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FakeNitro {
   /// Treat every Go Live resolution and frame rate as available.
   pub stream_quality_bypass: bool,
}

impl Default for FakeNitro {
   fn default() -> Self {
      Self {
         stream_quality_bypass: true,
      }
   }
}

impl Extras {
   pub fn silenced(&self) -> &HashSet<String> {
      self
         .silenced_cache
         .get_or_init(|| id_set(&self.silenced_users))
   }
   pub fn blocked_stickers(&self) -> &HashSet<String> {
      self
         .stickers_cache
         .get_or_init(|| id_set(&self.blocked_stickers))
   }
}

fn id_set(value: &str) -> HashSet<String> {
   let mut out = HashSet::new();
   let bytes = value.as_bytes();
   let mut start = None;
   for (at, byte) in bytes.iter().enumerate() {
      if byte.is_ascii_digit() {
         start.get_or_insert(at);
      } else if let Some(begin) = start.take()
         && at - begin >= 5
         && at - begin <= 25
      {
         out.insert(value[begin..at].to_owned());
      }
   }
   if let Some(begin) = start
      && value.len() - begin >= 5
      && value.len() - begin <= 25
   {
      out.insert(value[begin..].to_owned());
   }
   out
}

/// Identity and change time as well as mtime, so a same-mtime replacement or
/// a permission repair triggers a reload.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp {
   modified:   Option<SystemTime>,
   inode:      u64,
   ctime:      i64,
   ctime_nsec: i64,
}

fn stamp(path: &std::path::Path) -> Option<Stamp> {
   use std::os::unix::fs::MetadataExt;
   let meta = std::fs::symlink_metadata(path).ok()?;
   meta.file_type().is_file().then(|| Stamp {
      modified:   meta.modified().ok(),
      inode:      meta.ino(),
      ctime:      meta.ctime(),
      ctime_nsec: meta.ctime_nsec(),
   })
}

type CacheEntry = Option<(Option<Stamp>, Instant, Arc<Config>)>;

static CACHE: OnceLock<Mutex<CacheEntry>> = OnceLock::new();

/// Returns the `quiet.json` path, honoring an absolute `QUIET_CONFIG`
/// override.
pub fn path() -> PathBuf {
   if let Some(path) = std::env::var_os("QUIET_CONFIG").and_then(|value| crate::absolute(&value)) {
      return path;
   }
   crate::xdg_dir("XDG_CONFIG_HOME", ".config")
      .unwrap_or_else(crate::fallback_base)
      .join("discord-phoenix")
      .join("quiet.json")
}

/// Keeps a regular settings or log file readable only by its owner. A symlink
/// is left alone; the read path never follows one.
fn private(path: &std::path::Path) {
   use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
   if let Ok(file) = std::fs::OpenOptions::new()
      .read(true)
      .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
      .open(path)
      // SAFETY: geteuid has no preconditions.
      && file.metadata().is_ok_and(|meta| meta.is_file() && meta.uid() == unsafe { libc::geteuid() })
   {
      let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
   }
}

/// Creates the config with defaults on first run so it is easy to find and edit.
pub fn init() {
   let path = path();
   if std::fs::symlink_metadata(&path).is_err() {
      if let Some(parent) = path.parent() {
         crate::private_dir(parent);
      }
      if let Ok(mut text) = serde_json::to_string_pretty(&Config::default()) {
         text.push('\n');
         let write = || -> std::io::Result<()> {
            use std::{io::Write, os::unix::fs::OpenOptionsExt, os::unix::fs::PermissionsExt};
            let mut file = std::fs::OpenOptions::new()
               .write(true)
               .create_new(true)
               .mode(0o600)
               .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
               .open(&path)?;
            file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
            Ok(())
         };
         if let Err(err) = write() {
            log::warn!("quiet: could not write {}: {err}", path.display());
         }
      }
   }
   // Do not make a file that another user could have written look private:
   // the read path rejects group/other write bits and falls back to defaults.
   use std::os::unix::fs::MetadataExt;
   let writable = std::fs::symlink_metadata(&path)
      .is_ok_and(|meta| meta.file_type().is_symlink() || meta.mode() & 0o022 != 0);
   if writable {
      log::warn!(
         "quiet: {} is a symlink or writable by others; using defaults",
         path.display()
      );
   } else {
      private(&path);
   }
   // Publish before installing hooks. The watcher starts after every hook is
   // in place, so the client is still single-threaded while code is patched.
   let _ = get();
}

/// Refreshes the settings snapshot once a second after startup.
pub fn start_watcher() {
   let watcher = std::thread::Builder::new()
      .name("sleepy-config".to_owned())
      .spawn(|| {
         loop {
            let _ = get();
            std::thread::sleep(Duration::from_secs(1));
         }
      });
   if let Err(err) = watcher {
      log::warn!("quiet: settings watcher did not start: {err}");
   }
}

/// Holds the same sibling lock as the settings CLI from read to replace.
fn lock_settings(path: &std::path::Path) -> Option<std::fs::File> {
   use std::os::fd::AsRawFd as _;
   use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
   let parent = path.parent()?;
   let parent_meta = std::fs::symlink_metadata(parent).ok()?;
   if parent_meta.file_type().is_symlink() {
      return None;
   }
   let name = path.file_name()?.to_str()?;
   let file = std::fs::OpenOptions::new()
      .read(true)
      .write(true)
      .create(true)
      .mode(0o600)
      .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
      .open(path.with_file_name(format!("{name}.lock")))
      .ok()?;
   let meta = file.metadata().ok()?;
   // SAFETY: geteuid has no preconditions.
   if !meta.is_file() || meta.uid() != unsafe { libc::geteuid() } || meta.mode() & 0o022 != 0 {
      return None;
   }
   // SAFETY: flock receives this open regular file's descriptor.
   if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) } != 0 {
      return None;
   }
   Some(file)
}

/// Writes one boolean, preserving every other key in the file. The settings
/// page uses this so a toggle never rewrites or loses hand-edited values.
pub fn set_bool(key: &str, value: bool) -> bool {
   let path = path();
   let Some(_lock) = lock_settings(&path) else {
      return false;
   };
   // The constructor creates defaults when the file does not exist. Do not
   // replace an unreadable or invalid file with defaults from a UI toggle.
   let Some(mut root) = crate::read_private_file(&path, 1 << 20, true)
      .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
      .filter(serde_json::Value::is_object)
   else {
      return false;
   };
   let parts = key.split('.').collect::<Vec<_>>();
   let Some((last, parents)) = parts.split_last() else {
      return false;
   };
   let mut node = &mut root;
   for part in parents {
      let Some(map) = node.as_object_mut() else {
         return false;
      };
      node = map
         .entry((*part).to_owned())
         .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
   }
   let Some(map) = node.as_object_mut() else {
      return false;
   };
   if matches!(map.get(*last), Some(serde_json::Value::Bool(existing)) if *existing == value) {
      return true;
   }
   map.insert((*last).to_owned(), serde_json::Value::Bool(value));
   let Ok(text) = serde_json::to_string_pretty(&root) else {
      return false;
   };
   let nanos = std::time::SystemTime::now()
      .duration_since(std::time::UNIX_EPOCH)
      .map_or(0, |elapsed| elapsed.as_nanos());
   let tmp = path.with_extension(format!("tmp.{}.{nanos}", std::process::id()));
   let write = || -> std::io::Result<()> {
      use std::{io::Write, os::unix::fs::OpenOptionsExt, os::unix::fs::PermissionsExt};
      let mut file = std::fs::OpenOptions::new()
         .write(true)
         .create_new(true)
         .mode(0o600)
         .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
         .open(&tmp)?;
      file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
      file.write_all(text.as_bytes())?;
      file.write_all(b"\n")?;
      file.sync_all()?;
      Ok(())
   };
   if write().is_err() {
      let _ = std::fs::remove_file(&tmp);
      return false;
   }
   if std::fs::rename(&tmp, path).is_err() {
      let _ = std::fs::remove_file(&tmp);
      return false;
   }
   if let Some(cache) = CACHE.get() {
      *cache.lock().unwrap_or_else(PoisonError::into_inner) = None;
   }
   let _ = get();
   true
}

/// The current settings. A change on disk is picked up within a second.
pub fn get() -> Arc<Config> {
   let cache = CACHE.get_or_init(|| Mutex::new(None));
   let mut guard = cache.lock().unwrap_or_else(PoisonError::into_inner);
   let now = Instant::now();
   if let Some((_, checked, config)) = guard.as_ref()
      && now.duration_since(*checked) < Duration::from_millis(750)
   {
      return Arc::clone(config);
   }
   let path = path();
   let current = stamp(&path);
   if let Some((known, _, config)) = guard.as_ref()
      && *known == current
   {
      let config = Arc::clone(config);
      *guard = Some((current, now, Arc::clone(&config)));
      return config;
   }
   let config = match crate::read_private_file(&path, 1 << 20, true) {
      Some(bytes) => serde_json::from_slice::<Config>(&bytes).map_err(|err| {
         format!(
            "{:?} error at line {}, column {}",
            err.classify(),
            err.line(),
            err.column()
         )
      }),
      None => Err("not a readable regular file".to_owned()),
   };
   let config = match config {
      Ok(config) => Arc::new(config),
      Err(err) => {
         log::warn!("quiet: {}: {err}; using defaults", path.display());
         Arc::new(Config::default())
      },
   };
   FLAGS.store(flag_bits(&config), Ordering::Release);
   *guard = Some((current, now, Arc::clone(&config)));
   config
}

#[cfg(test)]
mod tests {
   use super::*;

   #[test]
   fn id_sets_ignore_short_numbers() {
      let set = id_set("12345, 999, some 6789012345 text");
      assert!(set.contains("12345"));
      assert!(set.contains("6789012345"));
      assert!(!set.contains("999"));
   }

   #[test]
   fn request_count_flags_follow_each_switch() {
      let mut config = Config::default();
      for (friends, messages) in [(true, true), (false, true), (true, false), (false, false)] {
         config.hide_counts.friend_requests = friends;
         config.hide_counts.message_requests = messages;
         let flags = flags_from_bits(flag_bits(&config));
         assert_eq!(flags.hide_friend_requests, friends);
         assert_eq!(flags.hide_message_requests, messages);
      }
   }

   #[test]
   fn orb_flag_follows_the_orbs_switch() {
      let mut config = Config::default();
      assert!(flags_from_bits(flag_bits(&config)).orbs);
      config.declutter.orbs = false;
      assert!(!flags_from_bits(flag_bits(&config)).orbs);
   }

   #[test]
   fn defaults_keep_the_privacy_filters_on() {
      let config = Config::default();
      assert!(config.notrack.disable_analytics);
      assert!(config.declutter.quests);
      assert!(config.silent_typing);
      assert!(config.clear_urls);
   }

   #[test]
   fn server_tag_flag_uses_the_canonical_switch_or_legacy_fallback() {
      assert!(flags_from_bits(flag_bits(&Config::default())).server_tags);
      for (declutter, expected) in [
         (r#"{"clanTags": false}"#, false),
         (r#"{"clanTags": false, "serverTags": true}"#, true),
         (r#"{"clanTags": true, "serverTags": false}"#, false),
         ("{}", true),
      ] {
         let config: Config = serde_json::from_str(&format!(r#"{{"declutter": {declutter}}}"#))
            .expect("parse tag settings");
         assert_eq!(flags_from_bits(flag_bits(&config)).server_tags, expected);
      }
   }

   #[test]
   fn hide_active_now_defaults_on_and_parses_off() {
      assert!(Config::default().hide_active_now);
      let config: Config = serde_json::from_str(r#"{"hideActiveNow":false}"#)
         .expect("parse the Active Now gate");
      assert!(!config.hide_active_now);
   }

   #[test]
   fn sort_guild_channels_gate_defaults_off_and_parses_on() {
      assert!(!Config::default().sort_guild_channels);
      let config: Config = serde_json::from_str(r#"{"sortGuildChannels":true}"#)
         .expect("parse the sort gate");
      assert!(config.sort_guild_channels);
   }
}
