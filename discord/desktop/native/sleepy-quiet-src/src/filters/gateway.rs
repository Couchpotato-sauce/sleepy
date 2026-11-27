//! Gateway payload filters: declutter, message privacy and message toasts.

use std::{
   collections::{HashMap, HashSet},
   sync::{LazyLock, Mutex, PoisonError},
};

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

static SELF_ID: Mutex<Option<String>> = Mutex::new(None);
static FRIENDS: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);
static BLOCKED: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);
static CHANNEL_TYPES: LazyLock<Mutex<HashMap<String, u8>>> = LazyLock::new(Mutex::default);

fn remember_relationship(entry: &Value) {
   let other = entry
      .get("user_id")
      .and_then(Value::as_str)
      .or_else(|| entry.get("id").and_then(Value::as_str))
      .or_else(|| {
         entry
            .get("user")
            .and_then(|user| user.get("id"))
            .and_then(Value::as_str)
      });
   let Some(other) = other else {
      return;
   };
   let kind = entry
      .get("type")
      .and_then(Value::as_u64)
      .unwrap_or_default();
   let mut friends = FRIENDS.lock().unwrap_or_else(PoisonError::into_inner);
   let mut blocked = BLOCKED.lock().unwrap_or_else(PoisonError::into_inner);
   match kind {
      1 => {
         friends.insert(other.to_owned());
         blocked.remove(other);
      },
      2 => {
         blocked.insert(other.to_owned());
         friends.remove(other);
      },
      _ => {
         friends.remove(other);
         blocked.remove(other);
      },
   }
}

fn remember_relationships(entries: &[Value]) {
   for entry in entries {
      remember_relationship(entry);
   }
}

/// Seeds the relationship and self caches from Discord's local store.
///
/// The native gateway does not receive READY through the hooked table and
/// does not request `/users/@me`; the store has both. This is one read-only
/// `sqlite3` call at startup, never a daemon or a network request.
pub fn load_store() {
   let store = crate::data_dir().join("store");
   let Ok(entries) = std::fs::read_dir(store) else {
      return;
   };
   for entry in entries.flatten() {
      let db = entry.path().join("cache.sqlite");
      if !db.is_file() {
         continue;
      }
      if let Some(entries) = sqlite_json(&db, "select v from relationships;")
         .as_ref()
         .and_then(Value::as_array)
      {
         let mut count = 0;
         for entry in entries {
            let Some(raw) = entry.get("v").and_then(Value::as_str) else {
               continue;
            };
            if let Ok(entry) = serde_json::from_str::<Value>(raw) {
               remember_relationship(&entry);
               count += 1;
            }
         }
         if count > 0 {
            log::info!("relationships: {count} store entries");
         }
      }
      if let Some(entry) = sqlite_json(&db, "select v from meta where k='me';")
         .as_ref()
         .and_then(Value::as_array)
         .and_then(|entries| entries.first())
         .and_then(|entry| entry.get("v"))
         .and_then(Value::as_str)
         .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
         && let Some(id) = entry.get("id").and_then(Value::as_str)
      {
         *SELF_ID.lock().unwrap_or_else(PoisonError::into_inner) = Some(id.to_owned());
      }
   }
}

fn sqlite_json(db: &std::path::Path, query: &str) -> Option<Value> {
   let output = std::process::Command::new("sqlite3")
      .args(["-readonly", "-json"])
      .arg(db)
      .arg(query)
      .output()
      .ok()?;
   if !output.status.success() {
      return None;
   }
   serde_json::from_slice(&output.stdout).ok()
}

/// The signed-in user id, once an account response or READY supplied it.
pub fn self_id() -> Option<String> {
   SELF_ID
      .lock()
      .unwrap_or_else(PoisonError::into_inner)
      .clone()
}

/// Records the signed-in user id seen in an account response.
pub fn remember_self_id(value: &Value) {
   if let Some(id) = value.get("id").and_then(Value::as_str) {
      log::info!("self id: {id}");
      *SELF_ID.lock().unwrap_or_else(PoisonError::into_inner) = Some(id.to_owned());
   }
}

/// Records relationship entries from an account response.
pub fn remember_relationship_list(value: &Value) {
   if let Some(entries) = value.as_array() {
      remember_relationships(entries);
      log::info!("relationships: {} entries", entries.len());
   }
}

/// Records private channel types from an account response.
pub fn remember_channel_list(value: &Value) {
   if let Some(channels) = value.as_array() {
      for channel in channels {
         remember_channel(channel);
      }
   }
}

fn remember_channel(channel: &Value) {
   let Some(id) = channel.get("id").and_then(Value::as_str) else {
      return;
   };
   let Some(kind) = channel.get("type").and_then(Value::as_u64) else {
      return;
   };
   CHANNEL_TYPES
      .lock()
      .unwrap_or_else(PoisonError::into_inner)
      .insert(id.to_owned(), kind as u8);
}

fn short_text(value: &str, max: usize) -> String {
   if value.chars().count() <= max {
      return value.to_owned();
   }
   let mut out = value
      .chars()
      .take(max.saturating_sub(1))
      .collect::<String>();
   out.push('…');
   out
}

fn toast(message: &Value, config: &config::Config) {
   if !config.extras.toast_notifications {
      return;
   }
   let author = message.get("author").unwrap_or(&Value::Null);
   let author_id = author
      .get("id")
      .and_then(Value::as_str)
      .unwrap_or_default()
      .to_owned();
   // Discord echoes a `nonce` on MESSAGE_CREATE for the sender's own
   // messages. Suppress it when the author is self, or when self is not known
   // yet; never record the author as self here, because a friend message can
   // carry a nonce and would poison every later friend toast.
   if message.get("nonce").is_some_and(|nonce| !nonce.is_null()) {
      let self_id = SELF_ID
         .lock()
         .unwrap_or_else(PoisonError::into_inner)
         .clone();
      if self_id.as_deref() == Some(author_id.as_str()) {
         return;
      }
   }
   if author_id.is_empty()
      || author.get("bot").and_then(Value::as_bool) == Some(true)
      || SELF_ID
         .lock()
         .unwrap_or_else(PoisonError::into_inner)
         .as_deref()
         == Some(author_id.as_str())
      || config.extras.toast_ignored().contains(&author_id)
   {
      return;
   }
   let guild = message.get("guild_id").and_then(Value::as_str);
   if let Some(_guild) = guild {
      if !config.extras.toast_friend_servers
         || !FRIENDS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(&author_id)
      {
         return;
      }
   } else {
      let kind = message
         .get("channel_type")
         .and_then(Value::as_u64)
         .map(|kind| kind as u8)
         .or_else(|| {
            message
               .get("channel_id")
               .and_then(Value::as_str)
               .and_then(|id| {
                  CHANNEL_TYPES
                     .lock()
                     .unwrap_or_else(PoisonError::into_inner)
                     .get(id)
                     .copied()
               })
         });
      match kind {
         Some(1) if !config.extras.toast_direct_messages => return,
         Some(3) if !config.extras.toast_group_messages => return,
         Some(1 | 3) => {},
         _ if !config.extras.toast_direct_messages && !config.extras.toast_group_messages => {
            return;
         },
         _ => {},
      }
   }
   let name = author
      .get("global_name")
      .and_then(Value::as_str)
      .or_else(|| author.get("username").and_then(Value::as_str))
      .unwrap_or("Someone");
   let content = message
      .get("content")
      .and_then(Value::as_str)
      .unwrap_or_default();
   let mut body = short_text(content, 140);
   if body.is_empty() {
      if message
         .get("attachments")
         .and_then(Value::as_array)
         .is_some_and(|items| !items.is_empty())
      {
         body = "[attachment]".to_owned();
      } else if message
         .get("sticker_items")
         .and_then(Value::as_array)
         .is_some_and(|items| !items.is_empty())
      {
         body = "[sticker]".to_owned();
      } else {
         body = "[message]".to_owned();
      }
   }
   log::info!(
      "toast: author {author_id}, self {}",
      SELF_ID
         .lock()
         .unwrap_or_else(PoisonError::into_inner)
         .as_deref()
         .unwrap_or("?")
   );
   match std::process::Command::new("notify-send")
      .args(["--app-name=Discord", "--", name, &body])
      .spawn()
   {
      Ok(mut child) => {
         std::thread::spawn(move || {
            let _ = child.wait();
         });
      },
      Err(err) => log::debug!("notify: {err}"),
   }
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
      removed_all = stickers.len() != before && stickers.is_empty();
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
   let mut changed = false;
   if config.clear_urls {
      if let Some(Value::String(content)) = object.get_mut("content") {
         let cleaned = urls::clean_links(content);
         if cleaned != *content {
            *content = cleaned;
            changed = true;
         }
      }
      if let Some(Value::Array(embeds)) = object.get_mut("embeds") {
         for embed in embeds {
            if let Some(Value::String(url)) = embed.get_mut("url") {
               let cleaned = urls::clean_links(url);
               if cleaned != *url {
                  *url = cleaned;
                  changed = true;
               }
            }
         }
      }
   }
   Some(changed)
}

fn replace_message(value: &mut Value, config: &config::Config) -> Action {
   if !value.is_object() {
      return Action::Keep;
   }
   // The filters report whether they changed anything, so there is no need to
   // clone the message to compare it afterwards. MESSAGE_CREATE is the hottest
   // event in a busy account, and the old three clones per message were pure
   // allocator churn.
   let object = value.as_object_mut().expect("checked above");
   let Some(changed) = filter_message(object, config) else {
      return Action::Drop;
   };
   let stripped = declutter::strip(value, config);
   if !changed && !stripped {
      Action::Keep
   } else {
      match serde_json::to_string(&value) {
         Ok(json) => Action::Replace(json),
         Err(_) => Action::Keep,
      }
   }
}

fn strip_only(value: &mut Value, config: &config::Config) -> Action {
   if declutter::strip(value, config) {
      match serde_json::to_string(value) {
         Ok(json) => Action::Replace(json),
         Err(_) => Action::Keep,
      }
   } else {
      Action::Keep
   }
}

/// Whether `run` changes anything for `name`. Every other event is forwarded
/// as received, without parsing it into a `Value`; typing and presence events
/// are the most frequent gateway traffic, so skipping them keeps both the
/// allocator and the CPU out of the hot path.
fn handled(name: &str) -> bool {
   matches!(
      name,
      "READY"
         | "READY_SUPPLEMENTAL"
         | "MESSAGE_CREATE"
         | "MESSAGE_UPDATE"
         | "RELATIONSHIP_ADD"
         | "RELATIONSHIP_UPDATE"
         | "CHANNEL_CREATE"
         | "CHANNEL_UPDATE"
         | "PRESENCE_UPDATE"
         | "PRESENCES_REPLACE"
         | "THREAD_MEMBERS_UPDATE"
         | "GUILD_CREATE"
         | "INITIAL_GUILD"
         | "GUILD_MEMBER_ADD"
         | "GUILD_MEMBER_UPDATE"
         | "GUILD_MEMBERS_CHUNK"
         | "GUILD_MEMBER_LIST_UPDATE"
         | "MESSAGE_CREATE_DECLUTTER"
         | "VOICE_STATE_UPDATE"
   )
}

/// Whether a payload can contain a field [`declutter::strip`] removes.
///
/// Presence, voice-state and member-list events arrive constantly in a voice
/// channel. Most carry none of the cosmetic fields, and parsing every one into
/// a `Value` was measurable allocator churn; a substring test over the raw
/// bytes is enough to skip the parse.
fn may_have_declutter(data: &str) -> bool {
   const MARKERS: [&str; 23] = [
      "decoration",
      "collectibles",
      "nameplate",
      "display_name_styles",
      "profile_effect",
      "theme_colors",
      "profile_frame",
      "staff_badge",
      "primary_guild",
      "guild_tag",
      "clan_tag",
      "premium_",
      "boost",
      "quest",
      "bount",
      "orb",
      "promotion",
      "outbound_promotion",
      "user_offers",
      "special_events",
      "trial",
      "upsell",
      "gift_promo",
   ];
   MARKERS.iter().any(|marker| data.contains(marker))
}

/// Events whose only filter is [`declutter::strip`]; they may skip the parse
/// when [`may_have_declutter`] answers no.
fn strip_only_event(name: &str) -> bool {
   matches!(
      name,
      "PRESENCE_UPDATE"
         | "PRESENCES_REPLACE"
         | "THREAD_MEMBERS_UPDATE"
         | "GUILD_MEMBER_ADD"
         | "GUILD_MEMBER_UPDATE"
         | "GUILD_MEMBERS_CHUNK"
         | "GUILD_MEMBER_LIST_UPDATE"
         | "MESSAGE_CREATE_DECLUTTER"
         | "VOICE_STATE_UPDATE"
   )
}

/// Runs the native gateway filters for `name` and `data`.
pub fn run(name: &str, data: &str) -> Action {
   log::debug!("gateway {name}");
   if !handled(name) {
      return Action::Keep;
   }
   if strip_only_event(name) && !may_have_declutter(data) {
      return Action::Keep;
   }
   let config = config::get();
   let Ok(mut value) = serde_json::from_str::<Value>(data) else {
      return Action::Keep;
   };

   match name {
      "READY" | "READY_SUPPLEMENTAL" => {
         if name == "READY"
            && let Some(id) = value
               .get("user")
               .and_then(|user| user.get("id"))
               .and_then(Value::as_str)
         {
            log::info!("self id: {id}");
            *SELF_ID.lock().unwrap_or_else(PoisonError::into_inner) = Some(id.to_owned());
         }
         if let Some(channels) = value.get("private_channels").and_then(Value::as_array) {
            for channel in channels {
               remember_channel(channel);
            }
         }
         if let Some(entries) = value.get("relationships").and_then(Value::as_array) {
            remember_relationships(entries);
            log::info!("relationships: {} entries", entries.len());
         }
         strip_only(&mut value, &config)
      },
      "MESSAGE_CREATE" | "MESSAGE_UPDATE" => {
         let action = replace_message(&mut value, &config);
         if name == "MESSAGE_CREATE" && !matches!(action, Action::Drop) {
            toast(&value, &config);
         }
         action
      },
      "RELATIONSHIP_ADD" | "RELATIONSHIP_UPDATE" => {
         remember_relationship(&value);
         strip_only(&mut value, &config)
      },
      "CHANNEL_CREATE" | "CHANNEL_UPDATE" => {
         remember_channel(&value);
         strip_only(&mut value, &config)
      },
      "PRESENCE_UPDATE" | "PRESENCES_REPLACE" | "THREAD_MEMBERS_UPDATE" => {
         strip_only(&mut value, &config)
      },
      "GUILD_CREATE"
      | "INITIAL_GUILD"
      | "GUILD_MEMBER_ADD"
      | "GUILD_MEMBER_UPDATE"
      | "GUILD_MEMBERS_CHUNK"
      | "GUILD_MEMBER_LIST_UPDATE"
      | "MESSAGE_CREATE_DECLUTTER"
      | "VOICE_STATE_UPDATE" => strip_only(&mut value, &config),
      _ => Action::Keep,
   }
}

#[cfg(test)]
mod prefilter_tests {
   use super::may_have_declutter;

   #[test]
   fn finds_every_declutter_family() {
      for data in [
         r#"{"boost_goal":1}"#,
         r#"{"premium_subscription_count":2}"#,
         r#"{"avatar_decoration_data":{}}"#,
         r#"{"clan_tag":"x"}"#,
         r#"{"quests":[]}"#,
         r#"{"orb_balance":0}"#,
         r#"{"promotions":[]}"#,
         r#"{"outbound_promotion":{}}"#,
         r#"{"trial_offer":{}}"#,
         r#"{"upsell_type":1}"#,
         r#"{"gift_promo":{}}"#,
      ] {
         assert!(may_have_declutter(data), "{data}");
      }
      assert!(!may_have_declutter(r#"{"status":"online"}"#));
   }
}
