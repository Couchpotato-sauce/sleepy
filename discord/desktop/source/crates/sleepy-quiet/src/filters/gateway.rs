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

/// Declutter, optionally followed by the guild channel order.
fn strip_and_maybe_sort(value: &mut Value, config: &config::Config, sort: bool) -> Action {
   let stripped = declutter::strip(value, config);
   let sorted = sort && sort_guild_channels(value);
   if stripped || sorted {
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
      let position = object.get("position").and_then(Value::as_i64).unwrap_or(i64::MAX);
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
fn may_have_declutter(data: &[u8]) -> bool {
   const MARKERS: &[&[u8]] = &[
      // Unicode escapes can spell any of the keys below.
      b"\\u",
      b"decoration",
      b"collectibles",
      b"nameplate",
      b"banner",
      b"display_name_styles",
      b"profile_effect",
      b"theme_colors",
      b"profile_frame",
      b"staff_badge",
      b"primary_guild",
      b"guild_tag",
      b"clan_tag",
      b"features",
      b"premium_",
      b"boost",
      b"quest",
      b"bount",
      b"orb",
      b"Orbs",
      b"promotion",
      b"outbound_promotion",
      b"user_offers",
      b"special_events",
      b"trial",
      b"upsell",
      b"gift_promo",
   ];
   const fn first_table(markers: &[&[u8]]) -> [bool; 256] {
      let mut table = [false; 256];
      let mut index = 0;
      while index < markers.len() {
         let marker = markers[index];
         if let Some(&first) = marker.first() {
            table[first as usize] = true;
         }
         index += 1;
      }
      table
   }
   const FIRST: [bool; 256] = first_table(MARKERS);
   // One pass over the bytes, with a compile-time first-byte table, instead
   // of one full `contains` scan per marker. Presence and voice events are
   // large and frequent; this is the hot skip path.
   let mut at = 0;
   while at < data.len() {
      if FIRST[data[at] as usize]
         && MARKERS
            .iter()
            .any(|marker| data[at..].starts_with(marker))
      {
         return true;
      }
      at += 1;
   }
   false
}

/// A gateway payload larger than this is forwarded without parsing. A
/// malformed server payload must not make the filter allocate without bound.
/// Large guild snapshots and member-list ranges exceed 16 MiB, so the bound
/// leaves room for them while still capping the parse.
pub(crate) const MAX_GATEWAY_BODY: usize = 64 << 20;

/// Runs the native gateway filters for `name` and `data`.
pub fn run(name: &str, data: &[u8]) -> Action {
   run_with_config(name, data, config::get)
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
   let message = matches!(name, "MESSAGE_CREATE" | "MESSAGE_UPDATE");
   // Any event can update the store. Skip parsing events that have no
   // message/order filter and don't name a removable field.
   let strip = sort || may_have_declutter(data);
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
      strip_and_maybe_sort(&mut value, &config, sort)
   }
}

#[cfg(test)]
mod prefilter_tests {
   use super::{Action, may_have_declutter, replace_message, run_with_config, sort_guild_channels};
   use crate::config::Config;
   use serde_json::Value;
   use std::sync::Arc;

   fn run(name: &str, body: &str) -> Action {
      run_with_config(name, body.as_bytes(), || Arc::new(Config::default()))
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
   fn strips_server_tags_from_store_updates_at_all_decodable_depths() {
      // A deeply nested tag reaches the same filter as one in the root.
      let data = format!(
         "{}{}{}",
         "[".repeat(20),
         r#"{"user":{"id":"1","primary_guild":{"tag":"x"}}}"#,
         "]".repeat(20),
      );
      for name in ["USER_UPDATE", "CHANNEL_RECIPIENT_ADD", "MESSAGE_SEARCH_RESULTS"] {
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
      assert!(matches!(run("USER_UPDATE", r#"{"primary_guild":null}"#), Action::Keep));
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
      let config: Config = serde_json::from_str(r#"{"extras":{"blockedStickers":"12345"}}"#).unwrap();
      let mut value = serde_json::json!({"sticker_items":[{"id":"12345"}, {"id":"67890"}]});
      let Action::Replace(json) = replace_message(&mut value, &config, false) else {
         panic!("the filtered message was not returned");
      };
      assert_eq!(serde_json::from_str::<Value>(&json).unwrap(), serde_json::json!({"sticker_items":[{"id":"67890"}]}));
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
         assert!(may_have_declutter(data.as_bytes()), "{data}");
      }
      assert!(!may_have_declutter(br#"{"status":"online"}"#));
   }
}
