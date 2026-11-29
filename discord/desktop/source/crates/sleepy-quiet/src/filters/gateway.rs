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
            && items.iter().all(|channel| key(channel).is_some())
         {
            let ordered = items.windows(2).all(|pair| {
               key(&pair[0]).zip(key(&pair[1])).is_none_or(|(left, right)| left <= right)
            });
            if !ordered {
               items.sort_by_key(key);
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
   const MARKERS: [&str; 25] = [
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
      "GUILD_TAGS",
      "features",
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
   if data.len() > MAX_GATEWAY_BODY {
      log::warn!("quiet: {name} is over {MAX_GATEWAY_BODY} bytes, forwarded unparsed");
      return Action::Keep;
   }
   if !handled(name) {
      // Unknown events can still update the user or message store: user
      // updates, passive guild batches, saved messages and typing events all
      // carry user objects. Parse only payloads that name a removable field.
      if !may_have_declutter(data) {
         return Action::Keep;
      }
      let config = config::get();
      let Ok(mut value) = serde_json::from_str::<Value>(data) else {
         return Action::Keep;
      };
      if declutter::strip(&mut value, &config) {
         return serde_json::to_string(&value).map_or(Action::Keep, Action::Replace);
      }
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
      "READY" | "READY_SUPPLEMENTAL" => strip_and_maybe_sort(&mut value, &config, true),
      "USER_GUILD_SETTINGS_UPDATE" => strip_and_maybe_sort(&mut value, &config, false),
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
      | "VOICE_STATE_UPDATE" => strip_and_maybe_sort(
         &mut value,
         &config,
         matches!(name, "GUILD_CREATE" | "GUILD_UPDATE" | "INITIAL_GUILD"),
      ),
      _ => Action::Keep,
   }
}

#[cfg(test)]
mod prefilter_tests {
   use super::{Action, handled, may_have_declutter, run, sort_guild_channels};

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
   fn strips_unknown_events_that_carry_user_objects() {
      let data = r#"{"user":{"id":"1","primary_guild":{"tag":"x"},"collectibles":{}}}"#;
      match run("USER_UPDATE", data) {
         Action::Replace(json) => {
            assert!(!json.contains("primary_guild"));
            assert!(!json.contains("collectibles"));
         },
         Action::Keep | Action::Drop => panic!("USER_UPDATE kept its tag fields"),
      }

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
