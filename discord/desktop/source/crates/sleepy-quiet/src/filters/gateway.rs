//! Gateway payload filters: declutter and message privacy.

use serde_json::Value;

use crate::{
   config,
   filters::{declutter, urls},
};

/// What to do with the gateway event.
pub enum Action {
   Keep,
   Drop,
   Replace(String),
}

fn filter_message(
   object: &mut serde_json::Map<String, Value>,
   config: &config::Config,
) -> Option<bool> {
   let author = object
      .get("author")
      .and_then(|author| author.get("id"))
      .and_then(Value::as_str)
      .unwrap_or_default();
   if !author.is_empty() && config.extras.silenced().contains(author) {
      return None;
   }
   let blocked = config.extras.blocked_stickers();
   let mut changed = false;
   let mut removed_all = false;
   if !blocked.is_empty()
      && let Some(Value::Array(stickers)) = object.get_mut("sticker_items")
   {
      let before = stickers.len();
      stickers.retain(|sticker| {
         sticker
            .get("id")
            .and_then(Value::as_str)
            .is_none_or(|id| !blocked.contains(id))
      });
      changed = stickers.len() != before;
      removed_all = changed && stickers.is_empty();
   }
   if removed_all {
      let has_content = object
         .get("content")
         .and_then(Value::as_str)
         .is_some_and(|text| !text.is_empty());
      let has_attachments = object
         .get("attachments")
         .and_then(Value::as_array)
         .is_some_and(|items| !items.is_empty());
      let has_embeds = object
         .get("embeds")
         .and_then(Value::as_array)
         .is_some_and(|items| !items.is_empty());
      if !has_content && !has_attachments && !has_embeds {
         return None;
      }
   }
   if config.clear_urls {
      if let Some(Value::String(content)) = object.get_mut("content")
         && let Some(cleaned) = urls::clean_links(content)
         && cleaned != *content
      {
         *content = cleaned;
         changed = true;
      }
      if let Some(Value::Array(embeds)) = object.get_mut("embeds") {
         for embed in embeds {
            if let Some(Value::String(url)) = embed.get_mut("url")
               && let Some(cleaned) = urls::clean_links(url)
               && cleaned != *url
            {
               *url = cleaned;
               changed = true;
            }
         }
      }
   }
   Some(changed)
}

fn replace_message(value: &mut Value, config: &config::Config, strip_declutter: bool) -> Action {
   if !value.is_object() {
      return Action::Keep;
   }
   // The filters report whether they changed anything, so there is no need to
   // clone the message to compare it afterwards. MESSAGE_CREATE is the hottest
   // event in a busy account, and the old three clones per message were pure
   // allocator churn.
   let Some(object) = value.as_object_mut() else {
      return Action::Keep;
   };
   let Some(changed) = filter_message(object, config) else {
      return Action::Drop;
   };
   let stripped = strip_declutter && declutter::strip(value, config);
   if !changed && !stripped {
      Action::Keep
   } else {
      match serde_json::to_string(&value) {
         Ok(json) => Action::Replace(json),
         Err(_) => Action::Keep,
      }
   }
}

/// Sets `channel_hoisting` false on every user-guild-settings object. The
/// client pins the joined voice channel to the top of the channel list unless
/// this per-guild setting is off. The key alone identifies a partial update;
/// otherwise the object is the one with `guild_id` plus `muted` or
/// `message_notifications`.
pub(crate) fn force_channel_hoisting(value: &mut Value) -> bool {
   match value {
      Value::Object(object) => {
         let settings = object.contains_key("channel_hoisting")
            || (object.contains_key("guild_id")
               && (object.contains_key("muted") || object.contains_key("message_notifications")));
         let mut changed = false;
         if settings && object.get("channel_hoisting") != Some(&Value::Bool(false)) {
            object.insert("channel_hoisting".to_owned(), Value::Bool(false));
            changed = true;
         }
         for child in object.values_mut() {
            changed |= force_channel_hoisting(child);
         }
         changed
      },
      Value::Array(items) => {
         let mut changed = false;
         for item in items {
            changed |= force_channel_hoisting(item);
         }
         changed
      },
      _ => false,
   }
}

/// The guild experiment that styles the hoisted row. Removing its assignment
/// leaves the experiment at its default, where neither the waveform icon nor
/// the highlight is on.
/// Discord's per-channel flag that excludes a channel from the guild's
/// active channels. The channel list builds its Active Now section from the
/// channels that do not carry it.
const ACTIVE_CHANNELS_REMOVED: u64 = 1 << 2;

/// Sets [`ACTIVE_CHANNELS_REMOVED`] on guild channel objects. It walks
/// `channels` arrays and standalone channel events, leaving guild, role,
/// member and user `flags` fields alone.
fn mark_channel_flags(object: &mut serde_json::Map<String, Value>) -> bool {
   let flags = object.get("flags").and_then(Value::as_u64).unwrap_or(0);
   if flags & ACTIVE_CHANNELS_REMOVED == 0 {
      object.insert(
         "flags".to_owned(),
         Value::from(flags | ACTIVE_CHANNELS_REMOVED),
      );
      true
   } else {
      false
   }
}

/// Marks a bare array of guild channel objects, as returned by
/// `GET /guilds/{id}/channels`. That payload has no `channels` wrapper, so the
/// recursive walk alone would miss entries without a `guild_id`.
pub(crate) fn mark_channel_array(value: &mut Value) -> bool {
   let Some(items) = value.as_array_mut() else {
      return false;
   };
   let mut changed = false;
   for item in items {
      if let Some(channel) = item.as_object_mut()
         && channel.contains_key("id")
         && channel.get("type").is_some_and(Value::is_number)
      {
         changed |= mark_channel_flags(channel);
      }
   }
   changed
}

pub(crate) fn mark_active_channels_removed(value: &mut Value) -> bool {
   fn is_channel(object: &serde_json::Map<String, Value>) -> bool {
      object.contains_key("id") && object.get("type").is_some_and(Value::is_number)
   }
   fn is_channel_event(object: &serde_json::Map<String, Value>) -> bool {
      object.contains_key("guild_id")
         && object.contains_key("id")
         && object.get("type").is_some_and(Value::is_number)
   }
   fn walk(value: &mut Value) -> bool {
      match value {
         Value::Object(object) => {
            let mut changed = false;
            if let Some(Value::Array(items)) = object.get_mut("channels") {
               for item in items {
                  if let Some(channel) = item.as_object_mut()
                     && is_channel(channel)
                  {
                     changed |= mark_channel_flags(channel);
                  }
               }
            }
            if is_channel_event(object) {
               changed |= mark_channel_flags(object);
            }
            for child in object.values_mut() {
               changed |= walk(child);
            }
            changed
         },
         Value::Array(items) => {
            let mut changed = false;
            for item in items {
               changed |= walk(item);
            }
            changed
         },
         _ => false,
      }
   }
   walk(value)
}

const VOICE_HOISTING_EXPERIMENT: &str = "2025-12_voice_channel_hoisting";
/// The guild-experiment wire shape uses the Murmur3 hash in tuple slot 0.
const VOICE_HOISTING_EXPERIMENT_HASH: u64 = 2_268_936_098;
const VOICE_HOISTING_EXPERIMENT_HASH_TEXT: &str = "2268936098";

fn is_voice_hoisting_assignment(entry: &Value) -> bool {
   entry
      .as_array()
      .and_then(|fields| {
         fields.first().and_then(|first| {
            first
               .as_str()
               .map(|name| name == VOICE_HOISTING_EXPERIMENT)
               .or_else(|| {
                  first
                     .as_u64()
                     .map(|hash| hash == VOICE_HOISTING_EXPERIMENT_HASH)
               })
         })
      })
      .unwrap_or(false)
      || entry
         .get("id")
         .and_then(|id| {
            id.as_str()
               .map(|name| name == VOICE_HOISTING_EXPERIMENT)
               .or_else(|| {
                  id.as_u64()
                     .map(|hash| hash == VOICE_HOISTING_EXPERIMENT_HASH)
               })
         })
         .unwrap_or(false)
      || entry
         .get("experiment_id")
         .and_then(|id| {
            id.as_str()
               .map(|name| name == VOICE_HOISTING_EXPERIMENT)
               .or_else(|| {
                  id.as_u64()
                     .map(|hash| hash == VOICE_HOISTING_EXPERIMENT_HASH)
               })
         })
         .unwrap_or(false)
}

fn strip_voice_hoisting(value: &mut Value) -> bool {
   fn walk(value: &mut Value, depth: u8) -> bool {
      if depth > 12 {
         return false;
      }
      match value {
         Value::Object(object) => {
            let mut changed = false;
            for (key, child) in object {
               if key == "guild_experiments" || key == "experiments" {
                  if let Some(items) = child.as_array_mut() {
                     let before = items.len();
                     items.retain(|entry| !is_voice_hoisting_assignment(entry));
                     changed |= items.len() != before;
                  } else if let Some(map) = child.as_object_mut() {
                     changed |= map.remove(VOICE_HOISTING_EXPERIMENT).is_some();
                     changed |= map.remove(VOICE_HOISTING_EXPERIMENT_HASH_TEXT).is_some();
                  }
               }
               changed |= walk(child, depth + 1);
            }
            changed
         },
         Value::Array(items) => {
            let mut changed = false;
            for item in items {
               changed |= walk(item, depth + 1);
            }
            changed
         },
         _ => false,
      }
   }
   walk(value, 0)
}

/// Declutter, the hoisting override and the guild channel order.
fn strip_and_maybe_sort(
   name: &str,
   value: &mut Value,
   config: &config::Config,
   sort: bool,
   hoisting: bool,
   active_now: bool,
) -> Action {
   let stripped = declutter::strip(value, config);
   let forced = hoisting && force_channel_hoisting(value);
   let experiment = hoisting && strip_voice_hoisting(value);
   let sorted = sort && config.sort_guild_channels && sort_guild_channels(value);
   let active = active_now && config.hide_active_now && mark_active_channels_removed(value);
   if forced {
      log::info!("gateway: {name} channel_hoisting forced off");
   }
   if experiment {
      log::info!("gateway: {name} voice hoisting experiment stripped");
   }
   if sorted {
      log::info!("gateway: {name} channel order rewritten");
   }
   if active {
      log::info!("gateway: {name} active channels marked removed");
   }
   if stripped || forced || experiment || sorted || active {
      match serde_json::to_string(value) {
         Ok(json) => Action::Replace(json),
         Err(_) => Action::Keep,
      }
   } else {
      Action::Keep
   }
}

/// The order the client shows is the order the server sends. A guild
/// snapshot can arrive with the channel array reordered even when the
/// `position` fields are unchanged, so sort the array by position with the
/// channel id as a stable tiebreak. Positions themselves are left alone.
fn sort_guild_channels(value: &mut Value) -> bool {
   fn key(channel: &Value) -> Option<(i64, u64)> {
      let object = channel.as_object()?;
      object.get("type")?.as_i64()?;
      let id = object.get("id")?.as_str()?.parse().ok()?;
      let position = object
         .get("position")
         .and_then(Value::as_i64)
         .unwrap_or(i64::MAX);
      Some((position, id))
   }

   match value {
      Value::Object(object) => {
         let mut changed = false;
         if let Some(Value::Array(items)) = object.get_mut("channels")
            && items.len() > 1
         {
            // Parse each channel id once. The old ordered check parsed every
            // adjacent pair and the sort parsed keys again O(n log n) times.
            let mut keys = Vec::with_capacity(items.len());
            let mut all = true;
            for channel in items.iter() {
               if let Some(key) = key(channel) {
                  keys.push(key);
               } else {
                  all = false;
                  break;
               }
            }
            if all && !keys.windows(2).all(|pair| pair[0] <= pair[1]) {
               let mut keyed = items
                  .drain(..)
                  .zip(keys)
                  .map(|(channel, key)| (key, channel))
                  .collect::<Vec<_>>();
               keyed.sort_by_key(|(key, _)| *key);
               items.extend(keyed.into_iter().map(|(_, channel)| channel));
               changed = true;
            }
         }
         for child in object.values_mut() {
            changed |= sort_guild_channels(child);
         }
         changed
      },
      Value::Array(items) => {
         let mut changed = false;
         for item in items {
            changed |= sort_guild_channels(item);
         }
         changed
      },
      _ => false,
   }
}

/// Whether a payload can contain a field [`declutter::strip`] removes.
///
/// Presence, voice-state and member-list events arrive constantly in a voice
/// channel. Most carry none of the cosmetic fields, and parsing every one into
/// a `Value` was measurable allocator churn; a substring test over the raw
/// bytes is enough to skip the parse.
const DECLUTTER_MARKERS: &[u8] = packed!(
   // Unicode escapes can spell any of the keys below.
   "\\u",
   "decoration",
   "collectibles",
   "nameplate",
   "banner",
   "accent_color",
   "display_name_styles",
   "display_name_style",
   "profile_effect",
   "theme_colors",
   "profile_frame",
   "staff_badge",
   "primary_guild",
   "guild_tag",
   "clan_tag",
   "features",
   "premium_",
   "boost",
   "quest",
   "bount",
   "orb",
   "Orbs",
   "virtual_currency",
   "virtualCurrency",
   "promotion",
   "user_offers",
   "special_events",
   "trial",
   "upsell",
   "gift_promo",
   "offers",
   "announcements",
   "categories",
   "products",
   "items",
   "skus",
   "collections",
   "purchases",
   "entitlements",
   "balance",
   "storefront",
)
.as_bytes();
/// The distinct first bytes of `DECLUTTER_MARKERS`, for the AVX-512 scan.
/// Derived at compile time, so a new marker cannot silently disappear from
/// the AVX path. The table grows with the marker set; unused slots stay zero,
/// which only adds byte 0 as an AVX candidate and the bytewise marker check
/// rejects it.
const fn declutter_first() -> [u8; 24] {
   let mut table = [0u8; 24];
   let mut seen = [false; 256];
   let mut count = 0;
   let mut at = 0;
   while at < DECLUTTER_MARKERS.len() {
      let byte = DECLUTTER_MARKERS[at];
      if !seen[byte as usize] {
         seen[byte as usize] = true;
         table[count] = byte;
         count += 1;
      }
      while at < DECLUTTER_MARKERS.len() && DECLUTTER_MARKERS[at] != b'\n' {
         at += 1;
      }
      at += 1;
   }
   table
}
const DECLUTTER_FIRST: [u8; 24] = declutter_first();

const fn second_table() -> [u32; 256] {
   let mut table = [0u32; 256];
   let mut at = 0;
   while at < DECLUTTER_MARKERS.len() {
      let mut end = at;
      while end < DECLUTTER_MARKERS.len() && DECLUTTER_MARKERS[end] != b'\n' {
         end += 1;
      }
      if end > at + 1 {
         table[DECLUTTER_MARKERS[at] as usize] |= 1 << (DECLUTTER_MARKERS[at + 1] & 31);
      }
      at = end + 1;
   }
   table
}
const DECLUTTER_SECOND: [u32; 256] = second_table();

fn starts_marker(data: &[u8], at: usize) -> bool {
   data
      .get(at + 1)
      .is_some_and(|second| DECLUTTER_SECOND[data[at] as usize] & (1 << (second & 31)) != 0)
      && DECLUTTER_MARKERS
         .split(|&byte| byte == b'\n')
         .any(|marker| !marker.is_empty() && data[at..].starts_with(marker))
}

fn may_have_declutter_scalar(data: &[u8]) -> bool {
   const fn first_table(markers: &[u8]) -> [bool; 256] {
      let mut table = [false; 256];
      let mut at = 0;
      while at < markers.len() {
         table[markers[at] as usize] = true;
         while at < markers.len() && markers[at] != b'\n' {
            at += 1;
         }
         at += 1;
      }
      table
   }
   const FIRST: [bool; 256] = first_table(DECLUTTER_MARKERS);
   let mut at = 0;
   while at < data.len() {
      if FIRST[data[at] as usize] && starts_marker(data, at) {
         return true;
      }
      at += 1;
   }
   false
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx512f,avx512bw,avx512vbmi")]
unsafe fn may_have_declutter_avx512(data: &[u8]) -> bool {
   use std::arch::x86_64::{
      __m512i, _mm512_cmpneq_epi8_mask, _mm512_loadu_si512, _mm512_permutex2var_epi8,
      _mm512_setzero_si512,
   };

   const fn first_table() -> [u8; 128] {
      let mut table = [0u8; 128];
      let mut index = 0;
      while index < DECLUTTER_FIRST.len() {
         table[DECLUTTER_FIRST[index] as usize] = 1;
         index += 1;
      }
      table
   }
   const FIRST_TABLE: [u8; 128] = first_table();
   // The first bytes are all below 128; VPERMI2B indexes the two 64-byte
   // halves with the low seven bits of each input byte. Bytes above 127 may
   // alias a low index, but that only adds a candidate for the bytewise
   // marker check below.
   // SAFETY: both 64-byte table halves are readable constants.
   let low = unsafe { _mm512_loadu_si512(FIRST_TABLE.as_ptr().cast()) };
   // SAFETY: the second half is inside the same 128-byte table.
   let high = unsafe { _mm512_loadu_si512(FIRST_TABLE.as_ptr().add(64).cast()) };
   let mut at = 0;
   while at + 64 <= data.len() {
      // SAFETY: 64 readable bytes start at `at`.
      let block: __m512i = unsafe { _mm512_loadu_si512(data.as_ptr().add(at).cast()) };
      let mut mask = _mm512_cmpneq_epi8_mask(
         _mm512_permutex2var_epi8(low, block, high),
         _mm512_setzero_si512(),
      );
      while mask != 0 {
         let bit = mask.trailing_zeros() as usize;
         let pos = at + bit;
         // SAFETY: `pos` is inside `data`, and the marker check is bytewise.
         if starts_marker(data, pos) {
            return true;
         }
         mask &= mask - 1;
      }
      at += 64;
   }
   may_have_declutter_scalar(&data[at..])
}

pub(crate) fn may_have_declutter(data: &[u8]) -> bool {
   #[cfg(target_arch = "x86_64")]
   if data.len() >= 256
      && std::arch::is_x86_feature_detected!("avx512f")
      && std::arch::is_x86_feature_detected!("avx512bw")
      && std::arch::is_x86_feature_detected!("avx512vbmi")
   {
      // SAFETY: the runtime check above covers every required feature.
      return unsafe { may_have_declutter_avx512(data) };
   }
   may_have_declutter_scalar(data)
}

/// A gateway payload larger than this is forwarded without parsing. A
/// malformed server payload must not make the filter allocate without bound.
/// Large guild snapshots and member-list ranges exceed 16 MiB, so the bound
/// leaves room for them while still capping the parse.
pub(crate) const MAX_GATEWAY_BODY: usize = 64 << 20;

/// A one-shot trim after the initial gateway snapshot. The loader's
/// constructor trims before Discord allocates its caches; this second call
/// returns free startup arenas once the client is up. It is not a thread and
/// runs at most one time. `SLEEPY_NO_READY_TRIM=1` opts out.
pub(crate) fn trim_after_ready_host(name: &str) {
   use std::sync::atomic::{AtomicBool, Ordering};
   static DONE: AtomicBool = AtomicBool::new(false);
   if !matches!(name, "READY" | "READY_SUPPLEMENTAL") || DONE.swap(true, Ordering::AcqRel) {
      return;
   }
   if std::env::var_os("SLEEPY_NO_READY_TRIM").is_some() {
      return;
   }
   let started = std::time::Instant::now();
   // SAFETY: `malloc_trim` is thread-safe and has no preconditions. It returns
   // nonzero when it released memory.
   let trimmed = unsafe { libc::malloc_trim(0) };
   log::info!(
      "memory: post-READY malloc_trim returned {trimmed} in {:?}",
      started.elapsed()
   );
}

const DEFAULT_TRIM_SECS: u64 = 600;
const MAX_TRIM_SECS: u64 = 86_400;

/// Parses `SLEEPY_TRIM_SECS`: `0` disables the periodic trim, an out-of-range
/// or malformed value keeps the ten-minute default.
fn trim_secs(raw: Option<&str>) -> u64 {
   let Some(raw) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
      return DEFAULT_TRIM_SECS;
   };
   match raw.parse::<u64>() {
      Ok(secs) if secs <= MAX_TRIM_SECS => secs,
      _ => DEFAULT_TRIM_SECS,
   }
}

/// Returns free pages from the arenas at most once per `SLEEPY_TRIM_SECS`
/// (default 600, `0` disables). This is not a thread; it runs inside the
/// gateway callback and never touches live file mappings.
fn trim_periodically() {
   use std::sync::{
      OnceLock,
      atomic::{AtomicU64, Ordering},
   };
   static SECS: OnceLock<u64> = OnceLock::new();
   static START: OnceLock<std::time::Instant> = OnceLock::new();
   static LAST: AtomicU64 = AtomicU64::new(0);
   let secs = *SECS.get_or_init(|| trim_secs(std::env::var("SLEEPY_TRIM_SECS").ok().as_deref()));
   if secs == 0 {
      return;
   }
   let now = START
      .get_or_init(std::time::Instant::now)
      .elapsed()
      .as_secs();
   let last = LAST.load(Ordering::Relaxed);
   if now < last.saturating_add(secs)
      || LAST
         .compare_exchange(last, now, Ordering::AcqRel, Ordering::Relaxed)
         .is_err()
   {
      return;
   }
   let started = std::time::Instant::now();
   // SAFETY: `malloc_trim` is thread-safe and has no preconditions.
   let trimmed = unsafe { libc::malloc_trim(0) };
   log::debug!(
      "memory: periodic malloc_trim returned {trimmed} in {:?}",
      started.elapsed()
   );
}

/// Trims free arena pages after a large filtered payload, at most once a
/// minute. The 600-second timer misses the burst that just built and freed a
/// large JSON DOM; this returns those pages while the event is still hot.
pub(crate) fn trim_after_large_payload(bytes: usize) {
   use std::sync::{
      OnceLock,
      atomic::{AtomicU64, Ordering},
   };
   const THRESHOLD: usize = 4 << 20;
   const MIN_INTERVAL: u64 = 60;
   if bytes < THRESHOLD {
      return;
   }
   static START: OnceLock<std::time::Instant> = OnceLock::new();
   static LAST: AtomicU64 = AtomicU64::new(0);
   let now = START
      .get_or_init(std::time::Instant::now)
      .elapsed()
      .as_secs();
   let last = LAST.load(Ordering::Relaxed);
   if last != 0 && now < last.saturating_add(MIN_INTERVAL) {
      return;
   }
   if LAST
      .compare_exchange(last, now.max(1), Ordering::AcqRel, Ordering::Relaxed)
      .is_err()
   {
      return;
   }
   let started = std::time::Instant::now();
   // SAFETY: `malloc_trim` is thread-safe and has no preconditions.
   let trimmed = unsafe { libc::malloc_trim(0) };
   log::debug!(
      "memory: large-payload malloc_trim returned {trimmed} in {:?}",
      started.elapsed()
   );
}

/// Runs the native gateway filters for `name` and `data`.
pub fn run(name: &str, data: &[u8]) -> Action {
   trim_periodically();
   let action = run_with_config(name, data, config::get);
   if matches!(action, Action::Replace(_)) {
      trim_after_large_payload(data.len());
   }
   action
}

fn run_with_config(
   name: &str,
   data: &[u8],
   get_config: impl FnOnce() -> std::sync::Arc<config::Config>,
) -> Action {
   if data.len() > MAX_GATEWAY_BODY {
      return Action::Keep;
   }
   let sort = matches!(
      name,
      "READY" | "READY_SUPPLEMENTAL" | "GUILD_CREATE" | "GUILD_UPDATE" | "INITIAL_GUILD"
   );
   let hoisting = matches!(
      name,
      "READY" | "READY_SUPPLEMENTAL" | "USER_GUILD_SETTINGS_UPDATE"
   );
   let active_now = matches!(
      name,
      "READY"
         | "READY_SUPPLEMENTAL"
         | "GUILD_CREATE"
         | "GUILD_UPDATE"
         | "INITIAL_GUILD"
         | "CHANNEL_CREATE"
         | "CHANNEL_UPDATE"
   );
   let message = matches!(name, "MESSAGE_CREATE" | "MESSAGE_UPDATE");
   // Any event can update the store. Skip parsing events that have no
   // message/order/hoisting/active filter and don't name a removable field.
   let strip = sort || hoisting || active_now || may_have_declutter(data);
   if !message && !strip {
      return Action::Keep;
   }
   let Ok(mut value) = serde_json::from_slice::<Value>(data) else {
      return Action::Keep;
   };
   let config = get_config();
   if message {
      replace_message(&mut value, &config, strip)
   } else {
      strip_and_maybe_sort(name, &mut value, &config, sort, hoisting, active_now)
   }
}

#[cfg(test)]
mod prefilter_tests {
   use super::{
      Action, force_channel_hoisting, may_have_declutter, replace_message, run_with_config,
      sort_guild_channels, strip_voice_hoisting,
   };
   use crate::config::Config;
   use serde_json::Value;
   use std::sync::Arc;

   fn run(name: &str, body: &str) -> Action {
      run_with_config(name, body.as_bytes(), || Arc::new(Config::default()))
   }

   #[test]
   fn marks_guild_channels_active_removed() {
      let body = r#"{"id":"1","channels":[
         {"id":"10","type":0,"flags":2},
         {"id":"11","type":2,"name":"voice"},
         {"id":"12","type":0,"name":"text"}
      ],"roles":[{"id":"3","flags":0}]}"#;
      let Action::Replace(out) = run("GUILD_CREATE", body) else {
         panic!("expected the Active Now flags to change");
      };
      let value: Value = serde_json::from_str(&out).unwrap();
      assert_eq!(value["channels"][0]["flags"], 6);
      assert_eq!(value["channels"][1]["flags"], 4);
      assert_eq!(value["channels"][2]["flags"], 4);
      assert_eq!(value["roles"][0]["flags"], 0);
   }

   #[test]
   fn marks_standalone_channel_events() {
      let body = r#"{"id":"11","type":2,"guild_id":"1","name":"voice","flags":1}"#;
      let Action::Replace(out) = run("CHANNEL_CREATE", body) else {
         panic!("expected the channel flag to change");
      };
      let value: Value = serde_json::from_str(&out).unwrap();
      assert_eq!(value["flags"], 5);
   }

   #[test]
   fn sorts_channel_snapshots_by_position() {
      let mut value = serde_json::json!({
         "guilds": [{
            "channels": [
               {"id": "30", "type": 2, "position": 2},
               {"id": "10", "type": 0, "position": 0},
               {"id": "20", "type": 2, "position": 1},
               {"id": "5", "type": 2, "position": 1}
            ]
         }]
      });
      assert!(sort_guild_channels(&mut value));
      let ids: Vec<_> = value["guilds"][0]["channels"]
         .as_array()
         .unwrap()
         .iter()
         .map(|channel| channel["id"].as_str().unwrap())
         .collect();
      assert_eq!(ids, ["10", "5", "20", "30"]);
      assert!(!sort_guild_channels(&mut value));
   }

   #[test]
   fn sort_gate_off_keeps_channel_order() {
      let data = r#"{"channels":[
         {"id":"30","type":2,"position":2},
         {"id":"10","type":0,"position":0}
      ]}"#;
      let config = Config {
         sort_guild_channels: false,
         hide_active_now: false,
         ..Config::default()
      };
      assert!(matches!(
         run_with_config("GUILD_CREATE", data.as_bytes(), || Arc::new(config.clone())),
         Action::Keep
      ));
   }

   #[test]
   fn forces_channel_hoisting_off() {
      let mut value = serde_json::json!({
         "user_guild_settings": [
            {"guild_id": "1", "muted": false},
            {"guild_id": "2", "muted": true, "channel_hoisting": true},
            {"guild_id": "4", "channel_hoisting": true},
            {"id": "3", "name": "a channel"}
         ]
      });
      assert!(force_channel_hoisting(&mut value));
      assert_eq!(value["user_guild_settings"][0]["channel_hoisting"], false);
      assert_eq!(value["user_guild_settings"][1]["channel_hoisting"], false);
      assert_eq!(value["user_guild_settings"][2]["channel_hoisting"], false);
      // A channel object is not a settings object.
      assert!(
         value["user_guild_settings"][3]
            .get("channel_hoisting")
            .is_none()
      );
      assert!(!force_channel_hoisting(&mut value));
   }

   #[test]
   fn rewrites_a_user_guild_settings_update() {
      let Action::Replace(json) = run(
         "USER_GUILD_SETTINGS_UPDATE",
         r#"{"guild_id":"2","channel_hoisting":true}"#,
      ) else {
         panic!("USER_GUILD_SETTINGS_UPDATE kept channel_hoisting on");
      };
      let value: Value = serde_json::from_str(&json).unwrap();
      assert_eq!(value["channel_hoisting"], false);
      assert!(
         matches!(
            run(
               "USER_GUILD_SETTINGS_UPDATE",
               r#"{"guild_id":"2","channel_hoisting":false}"#
            ),
            Action::Keep
         ),
         "an already forced update was rewritten"
      );
   }

   #[test]
   fn trim_override_keeps_the_default_unless_in_range() {
      assert_eq!(super::trim_secs(None), super::DEFAULT_TRIM_SECS);
      assert_eq!(super::trim_secs(Some("")), super::DEFAULT_TRIM_SECS);
      assert_eq!(super::trim_secs(Some("0")), 0);
      assert_eq!(super::trim_secs(Some("60")), 60);
      assert_eq!(super::trim_secs(Some("86400")), 86_400);
      assert_eq!(super::trim_secs(Some("86401")), super::DEFAULT_TRIM_SECS);
      assert_eq!(super::trim_secs(Some("abc")), super::DEFAULT_TRIM_SECS);
   }

   #[test]
   fn removes_the_voice_hoisting_experiment() {
      let mut value = serde_json::json!({
         "guild_experiments": [
            ["2025-12_voice_channel_hoisting", 123, 1, [], [], [], null, null, null, null],
            [2_268_936_098_u64, 1, 1, [], [], [], null, null, null, null],
            ["another_experiment", 456, 1, [], [], [], null, null, null, null]
         ],
         "experiments": [
            {"id": "2025-12_voice_channel_hoisting"},
            {"id": 2_268_936_098_u64}
         ]
      });
      assert!(strip_voice_hoisting(&mut value));
      let guild = value["guild_experiments"].as_array().unwrap();
      assert_eq!(guild.len(), 1);
      assert_eq!(guild[0][0], "another_experiment");
      assert!(value["experiments"].as_array().unwrap().is_empty());
      assert!(!strip_voice_hoisting(&mut value));
   }

   #[test]
   fn forces_hoisting_off_in_ready() {
      let data = r#"{"user_guild_settings":[{"guild_id":"1","muted":false,"channel_hoisting":true}],"guild_experiments":[[2268936098,1,1]]}"#;
      let Action::Replace(json) = run("READY", data) else {
         panic!("READY kept hoisting on");
      };
      let value: Value = serde_json::from_str(&json).unwrap();
      assert_eq!(value["user_guild_settings"][0]["channel_hoisting"], false);
      assert!(value["guild_experiments"].as_array().unwrap().is_empty());
   }

   #[test]
   fn strips_server_tags_from_store_updates_at_all_decodable_depths() {
      // A deeply nested tag reaches the same filter as one in the root.
      let data = format!(
         "{}{}{}",
         "[".repeat(20),
         r#"{"user":{"id":"1","primary_guild":{"tag":"x"}}}"#,
         "]".repeat(20),
      );
      for name in [
         "USER_UPDATE",
         "CHANNEL_RECIPIENT_ADD",
         "MESSAGE_SEARCH_RESULTS",
      ] {
         let Action::Replace(json) = run(name, &data) else {
            panic!("{name} kept its tag fields");
         };
         let value: Value = serde_json::from_str(&json).unwrap();
         let mut user = &value;
         for _ in 0..20 {
            user = &user[0];
         }
         assert_eq!(user["user"].get("primary_guild"), Some(&Value::Null));
         assert_eq!(user["user"]["id"], "1");
         assert!(user["user"].get("collectibles").is_none());
      }
      assert!(matches!(
         run("USER_UPDATE", r#"{"primary_guild":null}"#),
         Action::Keep
      ));
   }

   #[test]
   fn prefilter_accepts_a_unicode_escape_in_a_tag_key() {
      let escaped = concat!("{\"", "\\", "u0070rimary_guild\":{\"tag\":\"x\"}}");
      assert!(matches!(run("USER_UPDATE", escaped), Action::Replace(_)));
   }

   #[test]
   fn strips_tag_features_from_passive_updates() {
      let data = r#"{"guild":{"features":["GUILD_TAGS","COMMUNITY"]}}"#;
      match run("PASSIVE_UPDATE_V2", data) {
         Action::Replace(json) => {
            assert!(!json.contains("GUILD_TAGS"));
            assert!(json.contains("COMMUNITY"));
         },
         Action::Keep | Action::Drop => panic!("PASSIVE_UPDATE_V2 kept GUILD_TAGS"),
      }
   }

   #[test]
   fn reports_a_partial_sticker_removal_as_a_replacement() {
      let config: Config =
         serde_json::from_str(r#"{"extras":{"blockedStickers":"12345"}}"#).unwrap();
      let mut value = serde_json::json!({"sticker_items":[{"id":"12345"}, {"id":"67890"}]});
      let Action::Replace(json) = replace_message(&mut value, &config, false) else {
         panic!("the filtered message was not returned");
      };
      assert_eq!(
         serde_json::from_str::<Value>(&json).unwrap(),
         serde_json::json!({"sticker_items":[{"id":"67890"}]})
      );
   }

   #[test]
   fn avx512_prefilter_agrees_with_scalar() {
      #[cfg(target_arch = "x86_64")]
      if std::arch::is_x86_feature_detected!("avx512f")
         && std::arch::is_x86_feature_detected!("avx512bw")
         && std::arch::is_x86_feature_detected!("avx512vbmi")
      {
         let mut payload = vec![b'x'; 700];
         for (offset, marker) in [
            (0, &b"quests"[..]),
            (63, &b"orb_balance"[..]),
            (64, &b"clan_tag"[..]),
            (300, &b"virtual_currency"[..]),
            (690, &b"banner"[..]),
         ] {
            payload[offset..offset + marker.len()].copy_from_slice(marker);
            // SAFETY: the runtime check covers the required features.
            let vector = unsafe { super::may_have_declutter_avx512(&payload) };
            assert_eq!(vector, super::may_have_declutter_scalar(&payload));
            payload[offset..offset + marker.len()].fill(b'x');
         }
         let long = vec![b'x'; 4096 + 17];
         // SAFETY: the runtime check covers the required features.
         let vector = unsafe { super::may_have_declutter_avx512(&long) };
         assert_eq!(vector, super::may_have_declutter_scalar(&long));
         let high = vec![0xFF; 1024];
         // SAFETY: the runtime check covers the required features.
         let vector = unsafe { super::may_have_declutter_avx512(&high) };
         assert_eq!(vector, super::may_have_declutter_scalar(&high));
      }
   }

   #[test]
   #[ignore = "manual prefilter benchmark"]
   fn bench_prefilter() {
      #[cfg(target_arch = "x86_64")]
      if std::arch::is_x86_feature_detected!("avx512f")
         && std::arch::is_x86_feature_detected!("avx512bw")
         && std::arch::is_x86_feature_detected!("avx512vbmi")
      {
         let data = vec![b'x'; 2 << 20];
         let rounds = 200;
         let scalar = std::time::Instant::now();
         for _ in 0..rounds {
            std::hint::black_box(super::may_have_declutter_scalar(std::hint::black_box(
               &data,
            )));
         }
         let scalar = scalar.elapsed();
         let avx = std::time::Instant::now();
         for _ in 0..rounds {
            // SAFETY: the runtime check covers the required features.
            std::hint::black_box(unsafe {
               super::may_have_declutter_avx512(std::hint::black_box(&data))
            });
         }
         let avx = avx.elapsed();
         let payload =
            br#"{"status":"online","activities":[],"client_status":{"desktop":"online"}}"#;
         let mut realistic = Vec::with_capacity(payload.len() * 20_000);
         while realistic.len() < (2 << 20) {
            realistic.extend_from_slice(payload);
         }
         let scalar2 = std::time::Instant::now();
         for _ in 0..rounds {
            std::hint::black_box(super::may_have_declutter_scalar(std::hint::black_box(
               &realistic,
            )));
         }
         let scalar2 = scalar2.elapsed();
         let avx2 = std::time::Instant::now();
         for _ in 0..rounds {
            // SAFETY: the runtime check covers the required features.
            std::hint::black_box(unsafe {
               super::may_have_declutter_avx512(std::hint::black_box(&realistic))
            });
         }
         let avx2 = avx2.elapsed();
         eprintln!("prefilter nohit scalar={scalar:?} avx512={avx:?}");
         eprintln!("prefilter realistic scalar={scalar2:?} avx512={avx2:?}");
      }
   }

   #[test]
   fn avx_first_byte_table_covers_every_marker() {
      for marker in super::DECLUTTER_MARKERS.split(|&byte| byte == b'\n') {
         if let Some(&first) = marker.first() {
            assert!(
               super::DECLUTTER_FIRST.contains(&first),
               "marker {:?} is missing from the AVX table",
               String::from_utf8_lossy(marker)
            );
         }
      }
   }

   #[test]
   fn finds_every_declutter_family() {
      for data in [
         r#"{"boost_goal":1}"#,
         r#"{"premium_subscription_count":2}"#,
         r#"{"avatar_decoration_data":{}}"#,
         r#"{"clan_tag":"x"}"#,
         r#"{"quests":[]}"#,
         r#"{"orb_balance":0}"#,
         r#"{"virtual_currency":{"balance":4}}"#,
         r#"{"promotions":[]}"#,
         r#"{"outbound_promotion":{}}"#,
         r#"{"trial_offer":{}}"#,
         r#"{"upsell_type":1}"#,
         r#"{"gift_promo":{}}"#,
      ] {
         assert!(may_have_declutter(data.as_bytes()), "{data}");
      }
      assert!(!may_have_declutter(br#"{"status":"online"}"#));
   }
}
