//! Removes cosmetics, boost, quest, Orb and promotion data before Phoenix stores it.

use serde_json::{Map, Value};

use crate::config::{Config, Declutter};

fn is_boost_key(key: &str) -> bool {
   matches!(
      key,
      "premium_guild_badge"
         | "premium_guild_badge_asset"
         | "premium_guild_badge_sku"
         | "boost_goal"
   )
}
/// The guild's boost state, set to what an unboosted server reports. Deleting
/// these made Phoenix fall back to the cached boosted guild instead of
/// treating the guild as unboosted.
fn boost_off(key: &str) -> Option<Value> {
   match key {
      "premium_tier" | "premium_subscription_count" => Some(Value::from(0)),
      "premium_progress_bar_enabled" => Some(Value::from(false)),
      "premium_guild_since" => Some(Value::Null),
      _ => None,
   }
}
fn is_quest_key(key: &str) -> bool {
   matches!(
      key,
      "quests" | "quest" | "quest_home" | "quest_id" | "quest_ids" | "bounties" | "special_events"
   )
}
const ORB_KEYS: &[&str] = &[
   "orbs",
   "orb_balance",
   "orbs_balance",
   "orbBalance",
   "totalOrbsRedeemed",
   "orbsRewardAmount",
   "orb_price",
   "premium_orbs",
];
fn is_promo_key(key: &str) -> bool {
   matches!(
      key,
      "premium_upsell"
         | "premium_upsell_type"
         | "premium_marketing"
         | "promotions"
         | "promotion"
         | "outbound_promotion"
         | "outbound_promotions"
         | "billing_promotions"
         | "user_offers"
         | "trial"
         | "trial_offer"
         | "premium_trial"
         | "upsell"
         | "upsell_type"
         | "gift_promo"
   )
}

fn normalize_boost(key: &str, value: &mut Value, config: &Declutter) -> bool {
   if !config.server_boost || !key.starts_with("premium_") {
      return false;
   }
   let Some(off) = boost_off(key) else {
      return false;
   };
   if *value == off {
      return false;
   }
   *value = off;
   true
}

fn should_delete(key: &str, config: &Declutter) -> bool {
   let cosmetic = config.profile_decorations
      && ((key == "avatar_decoration_data" && config.avatar_decorations)
         || ((key == "collectibles" || key == "nameplate")
            && (config.nameplates || config.profile_frames))
         || (key == "display_name_styles" && config.display_name_styles)
         || ((key == "profile_effect" || key == "theme_colors") && config.profile_effects)
         || (key == "profile_frame" && config.profile_frames));
   cosmetic
      || (config.staff_tag && (key == "staff_badge" || key == "staff_badge_tooltip"))
      || (config.server_tags
         && config.clan_tags
         && (key == "primary_guild"
            || key == "guild_tag"
            || key == "clan_tag"
            || key == "clan_tag_update"))
      || (config.boost_info && is_boost_key(key))
      || (config.quests && is_quest_key(key))
      || (config.orbs && ORB_KEYS.contains(&key))
      || (config.promotions && is_promo_key(key))
}

const SHOP_FEATURES: &[&str] = &[
   "GUILD_PRODUCTS",
   "GUILD_SHOP",
   "SERVER_SHOP",
   "CREATOR_STORE_PAGE",
   "ROLE_SUBSCRIPTIONS_ENABLED",
   "ROLE_SUBSCRIPTIONS_AVAILABLE_FOR_PURCHASE",
];
const BOOST_FEATURES: &[&str] = &[
   "TIERLESS_BOOSTING",
   "TIERLESS_BOOSTING_SYSTEM_MESSAGE",
   "GUILD_BOOSTING",
   "GUILD_BOOSTS",
];

/// `GUILD_TAGS` and its badge packs. The client reads these features to
/// decide whether the tag UI exists, so remove them with the tag data.
fn is_tag_feature(feature: &str) -> bool {
   feature.len() >= 10 && feature.as_bytes()[..10].eq_ignore_ascii_case(b"GUILD_TAGS")
}

fn strip_guild_features(object: &mut Map<String, Value>, config: &Declutter) -> bool {
   let tags = config.server_tags && config.clan_tags;
   if !config.server_shop && !config.server_boost && !tags {
      return false;
   }
   let Some(Value::Array(features)) = object.get_mut("features") else {
      return false;
   };
   let before = features.len();
   features.retain(|feature| {
      feature.as_str().is_none_or(|feature| {
         !((config.server_shop
            && SHOP_FEATURES
               .iter()
               .any(|name| feature.eq_ignore_ascii_case(name)))
            || (config.server_boost
               && BOOST_FEATURES
                  .iter()
                  .any(|name| feature.eq_ignore_ascii_case(name)))
            || (tags && is_tag_feature(feature)))
      })
   });
   features.len() != before
}

fn strip_object(object: &mut Map<String, Value>, config: &Declutter, depth: usize) -> bool {
   if depth > 12 {
      return false;
   }
   let mut changed = strip_guild_features(object, config);
   // Keep `global_name`: removing it turned people with a display name back
   // into their lowercase username in every user object. `retain` walks the
   // entries once; cloning every key first doubled the allocation cost on
   // every guild and channel payload.
   object.retain(|key, value| {
      changed |= normalize_boost(key, value, config);
      if should_delete(key, config) {
         changed = true;
         return false;
      }
      changed |= strip_value(value, config, depth + 1);
      true
   });
   changed
}

fn strip_value(value: &mut Value, config: &Declutter, depth: usize) -> bool {
   match value {
      Value::Object(object) => strip_object(object, config, depth),
      Value::Array(items) => {
         let mut changed = false;
         for item in items {
            changed = strip_value(item, config, depth + 1) || changed;
         }
         changed
      },
      _ => false,
   }
}

/// Strips one gateway payload in place. Returns whether anything changed.
pub fn strip(value: &mut Value, config: &Config) -> bool {
   strip_value(value, &config.declutter, 0)
}

fn empty_lists(body: &mut Map<String, Value>, keys: &[&str]) -> bool {
   let mut changed = false;
   for key in keys {
      if let Some(Value::Array(items)) = body.get_mut(*key)
         && !items.is_empty()
      {
         items.clear();
         changed = true;
      }
   }
   changed
}

fn remove_keys(body: &mut Map<String, Value>, keys: &[&str]) -> bool {
   let mut changed = false;
   for key in keys {
      changed = body.remove(*key).is_some() || changed;
   }
   changed
}

/// The response filters from Declutter, applied to a parsed JSON body.
pub fn response(value: &mut Value, path: &str, config: &Config) -> bool {
   let declutter = &config.declutter;
   let is_quest = path.starts_with("/quests");
   let is_account = path.ends_with("/users/@me");
   let is_promo = path.starts_with("/storefront/promotions")
      || path.starts_with("/billing/promotions")
      || path.starts_with("/promotions")
      || path.starts_with("/outbound-promotions")
      || path.starts_with("/trial")
      || path.starts_with("/upsell")
      || path.starts_with("/storefront")
      || path.starts_with("/billing")
      || path.starts_with("/users/@me/billing")
      || path.contains("collectibles-marketing");
   let is_shop = path.starts_with("/shop")
      || path.starts_with("/collectibles")
      || path.starts_with("/premium")
      || path.starts_with("/entitlements")
      || path.starts_with("/orbs")
      || path.starts_with("/virtual-currency")
      || path.starts_with("/iap")
      || path.starts_with("/users/@me/entitlements")
      || path.ends_with("/entitlements")
      || path.contains("storefront")
      || path.starts_with("/content-inventory");

   let mut changed = false;
   let strip_only = !is_quest && !is_account && !is_promo && !is_shop;

   if let Value::Array(items) = value {
      if is_quest && declutter.quests {
         items.clear();
         return true;
      }
      if is_promo && declutter.promotions {
         items.clear();
         return true;
      }
      if is_shop && declutter.shop {
         items.clear();
         return true;
      }
      for item in items {
         changed = strip_value(item, declutter, 0) || changed;
      }
      return changed;
   }

   let Value::Object(body) = value else {
      return false;
   };
   if is_quest && declutter.quests {
      changed = empty_lists(
         body,
         &[
            "quests",
            "available",
            "claimed",
            "expired",
            "special_events",
            "bounties",
         ],
      ) || changed;
   }
   if (is_quest || is_account) && declutter.orbs {
      changed = remove_keys(body, ORB_KEYS) || changed;
   }
   // The account object is not run through `strip_object`; remove its own
   // server and clan tags here so `/users/@me` does not restore them.
   if is_account && declutter.server_tags && declutter.clan_tags {
      changed = remove_keys(
         body,
         &["primary_guild", "guild_tag", "clan_tag", "clan_tag_update"],
      ) || changed;
   }
   if is_promo && declutter.promotions {
      changed = empty_lists(
         body,
         &[
            "promotions",
            "promotion",
            "offers",
            "user_offers",
            "outbound_promotions",
            "trials",
            "upsells",
            "announcements",
            "marketing_banners",
            "banners",
         ],
      ) || changed;
   }
   if is_shop && declutter.shop {
      for key in [
         "categories",
         "products",
         "items",
         "skus",
         "collections",
         "collectibles",
         "purchases",
         "entitlements",
         "balance",
         "orbs",
      ] {
         if let Some(slot) = body.get_mut(key) {
            match slot {
               Value::Array(items) if !items.is_empty() => {
                  items.clear();
                  changed = true;
               },
               Value::Object(object) if !object.is_empty() => {
                  object.clear();
                  changed = true;
               },
               _ => {},
            }
         }
      }
   }
   if strip_only {
      changed = strip_object(body, declutter, 0) || changed;
   }
   changed
}

#[cfg(test)]
mod tests {
   use super::*;

   #[test]
   fn strips_cosmetics_and_boost_fields() {
      let config = Config::default();
      let mut value = serde_json::json!({
         "username": "sleepy",
         "global_name": "Sleepy",
         "avatar_decoration_data": {"asset": "x"},
         "primary_guild": {"tag": "x"},
         "guild_tag": {"tag": "NOT STAFF"},
         "clan_tag": {"tag": "NOT STAFF"},
         "staff_badge": "NOT STAFF",
         "premium_subscription_count": 12,
         "nested": [{"collectibles": {"nameplate": {"sku_id": "1"}}, "id": "1"}]
      });
      assert!(strip(&mut value, &config));
      assert_eq!(value["global_name"], "Sleepy");
      assert!(value.get("avatar_decoration_data").is_none());
      assert!(value.get("primary_guild").is_none());
      assert!(value.get("guild_tag").is_none());
      assert!(value.get("clan_tag").is_none());
      assert!(value.get("staff_badge").is_none());
      assert_eq!(value["premium_subscription_count"], 0);
      assert!(value["nested"][0].get("collectibles").is_none());
      assert_eq!(value["nested"][0]["id"], "1");
   }

   #[test]
   fn reports_boost_state_off() {
      let config = Config::default();
      let mut value = serde_json::json!({
         "name": "chillzone",
         "premium_tier": 3,
         "premium_subscription_count": 14,
         "premium_progress_bar_enabled": true,
         "premium_guild_since": "2024-01-01T00:00:00Z",
         "premium_guild_badge": {"asset": "x"},
         "boost_goal": 14
      });
      assert!(strip(&mut value, &config));
      assert_eq!(value["premium_tier"], 0);
      assert_eq!(value["premium_subscription_count"], 0);
      assert_eq!(value["premium_progress_bar_enabled"], false);
      assert!(value["premium_guild_since"].is_null());
      assert!(value.get("premium_guild_badge").is_none());
      assert!(value.get("boost_goal").is_none());
      assert_eq!(value["name"], "chillzone");

      let mut off = Config::default();
      off.declutter.server_boost = false;
      let mut untouched = serde_json::json!({
         "premium_tier": 3,
         "premium_subscription_count": 14,
         "premium_progress_bar_enabled": true
      });
      assert!(!strip(&mut untouched, &off));
      assert_eq!(untouched["premium_tier"], 3);
      assert_eq!(untouched["premium_subscription_count"], 14);
   }

   #[test]
   fn strips_shop_features_and_keeps_others() {
      let config = Config::default();
      let mut value = serde_json::json!({
         "features": [
            "GUILD_PRODUCTS", "COMMUNITY", "CREATOR_STORE_PAGE",
            "TIERLESS_BOOSTING"
         ],
         "premium_features": {"features": ["ROLE_SUBSCRIPTIONS_ENABLED", "BANNER"]}
      });
      assert!(strip(&mut value, &config));
      assert_eq!(value["features"], serde_json::json!(["COMMUNITY"]));
      assert_eq!(
         value["premium_features"]["features"],
         serde_json::json!(["BANNER"])
      );
   }

   #[test]
   fn strips_guild_tag_features_and_keeps_other_features() {
      let config = Config::default();
      let mut value = serde_json::json!({
         "features": [
            "GUILD_TAGS",
            "GUILD_TAGS_BADGE_PACK_FLEX",
            "STAGE_CHANNEL_VIEWERS_50",
            "COMMUNITY"
         ]
      });
      assert!(strip(&mut value, &config));
      assert_eq!(
         value["features"],
         serde_json::json!(["STAGE_CHANNEL_VIEWERS_50", "COMMUNITY"])
      );
   }

   #[test]
   fn default_options_strip_decorations_and_server_tags() {
      let config = Config::default();
      let mut value = serde_json::json!({
         "avatar_decoration_data": {"asset": "x"},
         "collectibles": {"nameplate": "x"},
         "profile_effect": {"id": "x"},
         "profile_frame": {"id": "x"},
         "primary_guild": {"tag": "x"},
         "guild_tag": "x",
         "clan_tag": "x"
      });
      assert!(strip(&mut value, &config));
      for key in [
         "avatar_decoration_data",
         "collectibles",
         "profile_effect",
         "profile_frame",
         "primary_guild",
         "guild_tag",
         "clan_tag",
      ] {
         assert!(value.get(key).is_none(), "{key} was kept");
      }
   }

   #[test]
   fn decoration_masters_can_be_turned_off() {
      let mut config = Config::default();
      config.declutter.profile_decorations = false;
      config.declutter.server_tags = false;
      let mut value = serde_json::json!({
         "avatar_decoration_data": {"asset": "x"},
         "primary_guild": {"tag": "x"},
         "guild_tag": "x"
      });
      assert!(!strip(&mut value, &config));
      assert!(value.get("avatar_decoration_data").is_some());
      assert!(value.get("primary_guild").is_some());
      assert!(value.get("guild_tag").is_some());
   }

   #[test]
   fn strips_tags_from_message_history_arrays() {
      let config = Config::default();
      let mut value = serde_json::json!([{
         "author": {
            "id": "1",
            "primary_guild": {"tag": "x"},
            "clan_tag": "x"
         },
         "content": "hello"
      }]);
      assert!(response(&mut value, "/channels/42/messages", &config));
      assert!(value[0]["author"].get("primary_guild").is_none());
      assert!(value[0]["author"].get("clan_tag").is_none());
      assert_eq!(value[0]["content"], "hello");
   }

   #[test]
   fn strips_account_server_tags() {
      let config = Config::default();
      let mut value = serde_json::json!({
         "id": "1",
         "primary_guild": {"tag": "x"},
         "guild_tag": "x",
         "clan_tag": "x",
         "keep": true
      });
      assert!(response(&mut value, "/users/@me", &config));
      for key in ["primary_guild", "guild_tag", "clan_tag"] {
         assert!(value.get(key).is_none(), "{key} was kept");
      }
      assert_eq!(value["keep"], true);
   }

   #[test]
   fn empties_quest_lists() {
      let config = Config::default();
      let mut value = serde_json::json!({"quests": [{"id": "1"}], "orbs": 4, "keep": true});
      assert!(response(&mut value, "/quests/@me", &config));
      assert_eq!(value["quests"], serde_json::json!([]));
      assert!(value.get("orbs").is_none());
      assert_eq!(value["keep"], true);
   }

   #[test]
   fn leaves_relationships_alone() {
      let config = Config::default();
      let mut value = serde_json::json!([{"id": "1", "type": 1, "user": {"id": "2"}}]);
      assert!(!response(&mut value, "/users/@me/relationships", &config));
      assert_eq!(value[0]["type"], 1);
   }
}
