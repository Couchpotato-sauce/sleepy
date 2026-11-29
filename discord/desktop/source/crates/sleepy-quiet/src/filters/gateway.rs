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
   let object = value.as_object_mut().expect("checked above");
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

/// Sets `channel_hoisting` false on every user-guild-settings object. The
/// client pins the joined voice channel to the top of the channel list unless
/// this per-guild setting is off; the setting object is the one with
/// `guild_id` plus `muted` (or `message_notifications`).
fn force_channel_hoisting(value: &mut Value) -> bool {
   match value {
      Value::Object(object) => {
         // The setting can arrive without the notification fields on a
         // partial update. The key itself is specific enough to force.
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

/// The guild experiment that hoists a connected custom voice channel to the
/// top of the channel list. Removing its assignment leaves the experiment at
/// its default, where neither the waveform icon nor the highlight is on.
const VOICE_HOISTING_EXPERIMENT: &str = "2025-12_voice_channel_hoisting";

fn is_voice_hoisting_assignment(entry: &Value) -> bool {
   entry.as_array().and_then(|fields| fields.first()).and_then(Value::as_str)
      == Some(VOICE_HOISTING_EXPERIMENT)
      || entry.get("id").and_then(Value::as_str) == Some(VOICE_HOISTING_EXPERIMENT)
      || entry.get("experiment_id").and_then(Value::as_str)
         == Some(VOICE_HOISTING_EXPERIMENT)
}

pub(crate) fn strip_voice_hoisting(value: &mut Value) -> bool {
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

/// Declutter plus the hoisting override; used for READY and the per-guild
/// settings update, the two payloads that carry the settings objects.
fn strip_and_force(value: &mut Value, config: &config::Config) -> Action {
   let stripped = declutter::strip(value, config);
   let forced = force_channel_hoisting(value);
   let hoisting = strip_voice_hoisting(value);
   if stripped || forced || hoisting {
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
pub(crate) fn handled(name: &str) -> bool {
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
         | "CHANNEL_RECIPIENT_ADD"
         | "CHANNEL_RECIPIENT_REMOVE"
         | "PRESENCE_UPDATE"
         | "PRESENCES_REPLACE"
         | "THREAD_MEMBERS_UPDATE"
         | "GUILD_CREATE"
         | "GUILD_UPDATE"
         | "INITIAL_GUILD"
         | "GUILD_MEMBER_ADD"
         | "GUILD_MEMBER_UPDATE"
         | "GUILD_MEMBERS_CHUNK"
         | "GUILD_MEMBER_LIST_UPDATE"
         | "MESSAGE_CREATE_DECLUTTER"
         | "VOICE_STATE_UPDATE"
         | "USER_GUILD_SETTINGS_UPDATE"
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
         | "CHANNEL_RECIPIENT_ADD"
         | "CHANNEL_RECIPIENT_REMOVE"
         | "THREAD_MEMBERS_UPDATE"
         | "GUILD_MEMBER_ADD"
         | "GUILD_MEMBER_UPDATE"
         | "GUILD_MEMBERS_CHUNK"
         | "GUILD_MEMBER_LIST_UPDATE"
         | "MESSAGE_CREATE_DECLUTTER"
         | "VOICE_STATE_UPDATE"
   )
}

/// A gateway payload larger than this is forwarded without parsing. A
/// malformed server payload must not make the filter allocate without bound.
const MAX_GATEWAY_BODY: usize = 16 << 20;

/// Runs the native gateway filters for `name` and `data`.
pub fn run(name: &str, data: &str) -> Action {
   log::debug!("gateway {name}");
   if !handled(name) {
      return Action::Keep;
   }
   if data.len() > MAX_GATEWAY_BODY {
      log::warn!("quiet: {name} is over {MAX_GATEWAY_BODY} bytes, forwarded unparsed");
      return Action::Keep;
   }
   if strip_only_event(name) && !may_have_declutter(data) {
      return Action::Keep;
   }
   let message = matches!(name, "MESSAGE_CREATE" | "MESSAGE_UPDATE");
   // Most messages carry no promo key; skip the recursive declutter walk for
   // them and only run the per-message filters.
   let strip_declutter = !message || may_have_declutter(data);
   let config = config::get();
   let Ok(mut value) = serde_json::from_str::<Value>(data) else {
      return Action::Keep;
   };

   match name {
      "READY" | "READY_SUPPLEMENTAL" | "USER_GUILD_SETTINGS_UPDATE" => {
         strip_and_force(&mut value, &config)
      },
      "MESSAGE_CREATE" | "MESSAGE_UPDATE" => replace_message(&mut value, &config, strip_declutter),
      "RELATIONSHIP_ADD"
      | "RELATIONSHIP_UPDATE"
      | "CHANNEL_CREATE"
      | "CHANNEL_UPDATE"
      | "CHANNEL_RECIPIENT_ADD"
      | "CHANNEL_RECIPIENT_REMOVE"
      | "PRESENCE_UPDATE"
      | "PRESENCES_REPLACE"
      | "THREAD_MEMBERS_UPDATE"
      | "GUILD_CREATE"
      | "GUILD_UPDATE"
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
   use super::{
      force_channel_hoisting, handled, may_have_declutter, strip_voice_hoisting,
   };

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
   }

   #[test]
   fn handles_guild_updates() {
      assert!(handled("GUILD_CREATE"));
      assert!(handled("GUILD_UPDATE"));
      assert!(handled("INITIAL_GUILD"));
   }

   #[test]
   fn handles_dm_recipient_updates() {
      assert!(handled("CHANNEL_RECIPIENT_ADD"));
      assert!(handled("CHANNEL_RECIPIENT_REMOVE"));
   }

   #[test]
   fn removes_the_voice_hoisting_experiment() {
      let mut value = serde_json::json!({
         "guild_experiments": [
            ["2025-12_voice_channel_hoisting", 123, 1, [], [], [], null, null, null, null],
            ["another_experiment", 456, 1, [], [], [], null, null, null, null]
         ],
         "experiments": [{"id": "2025-12_voice_channel_hoisting"}]
      });
      assert!(strip_voice_hoisting(&mut value));
      let guild = value["guild_experiments"].as_array().unwrap();
      assert_eq!(guild.len(), 1);
      assert_eq!(guild[0][0], "another_experiment");
      assert!(value["experiments"].as_array().unwrap().is_empty());
      assert!(!strip_voice_hoisting(&mut value));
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
