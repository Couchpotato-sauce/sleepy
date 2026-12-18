//! Removes cosmetics, boost, quest, Orb and promotion data before Phoenix stores it.

use serde_json::{Map, Value};

use crate::{
   config::{Config, Declutter},
   patterns::{Patterns, patterns},
};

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
      "premium_guild_since" | "premium_since" => Some(Value::Null),
      _ => None,
   }
}
fn is_quest_key(key: &str) -> bool {
   matches!(
      key,
      "quests" | "quest" | "quest_home" | "quest_id" | "quest_ids" | "bounties" | "special_events"
   )
}

const ORB_KEYS: &Patterns = patterns!(
   "orbs",
   "orb_balance",
   "orbs_balance",
   "orbBalance",
   "orb_void",
   "orbVoid",
   "orbs_arcade",
   "orbsArcade",
   "orb_wallet",
   "orbWallet",
   "orb_pending_balance",
   "pending_orb_balance",
   "orb_quantity",
   "premium_orb_quantity",
   "orb_reward",
   "orb_rewards",
   "totalOrbsRedeemed",
   "orbsRewardAmount",
   "orb_price",
   "premium_orbs",
   "virtual_currency",
   "virtual_currency_balance",
   "virtual_currency_config",
   "virtualCurrency",
   "virtualCurrencyBalance",
);

const PROMO_KEYS: &Patterns = patterns!(
   "premium_upsell",
   "premium_upsell_type",
   "premium_marketing",
   "promotions",
   "promotion",
   "outbound_promotion",
   "outbound_promotions",
   "billing_promotions",
   "user_offers",
   "trial",
   "trial_offer",
   "premium_trial",
   "upsell",
   "upsell_type",
   "gift_promo",
   "gift_promotion",
   "gift_promotions",
   "offers",
   "offer",
   "promo_popup",
   "promo_popups",
   "promo_banner",
   "promo_banners",
   "popup",
   "popups",
   "nagbar",
   "nagbars",
   "coachmark",
   "coachmarks",
   "marketing",
   "marketing_banner",
   "marketing_banners",
   "billing_banner",
   "billing_banners",
   "trial_offers",
   "premium_offers",
   "trials",
   "upsell_banner",
   "upsell_banners",
   "checkpoint",
   "checkpoints",
);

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

/// The cosmetic fields stripped from every payload, including the user's own
/// `/users/@me` response. The `_id`/`_sku_id` variants are what Phoenix
/// sends for decorations, nameplates, effects and frames; `banner` and
/// `banner_color` cover profile banners.
fn is_cosmetic_key(key: &str, config: &Declutter) -> bool {
   config.profile_decorations
      && ((matches!(
         key,
         "avatar_decoration_data" | "avatar_decoration_id" | "avatar_decoration_sku_id"
      ) && config.avatar_decorations)
         || (matches!(
            key,
            "collectibles" | "nameplate" | "nameplates" | "nameplate_id" | "nameplate_sku_id"
         ) && (config.nameplates || config.profile_frames))
         || (matches!(key, "display_name_styles" | "display_name_style")
            && config.display_name_styles)
         || (matches!(
            key,
            "profile_effect" | "profile_effect_id" | "profile_effect_sku_id" | "theme_colors"
         ) && config.profile_effects)
         || (matches!(
            key,
            "profile_frame" | "profile_frame_id" | "profile_frame_sku_id"
         ) && config.profile_frames)
         || matches!(
            key,
            "banner" | "banner_color" | "banner_url" | "accent_color"
         ))
}

fn should_delete_non_cosmetic(key: &str, config: &Declutter) -> bool {
   (config.staff_tag && (key == "staff_badge" || key == "staff_badge_tooltip"))
      || (config.boost_info && is_boost_key(key))
      || (config.quests && is_quest_key(key))
      // The old newline-delimited Orb list also matched an empty field name.
      || (config.orbs && (key.is_empty() || ORB_KEYS.matches(key.as_bytes())))
      || (config.promotions && PROMO_KEYS.matches(key.as_bytes()))
}

const SHOP_FEATURES: &[u8] = packed!(
   "GUILD_PRODUCTS",
   "GUILD_SHOP",
   "SERVER_SHOP",
   "CREATOR_STORE_PAGE",
   "ROLE_SUBSCRIPTIONS_ENABLED",
   "ROLE_SUBSCRIPTIONS_AVAILABLE_FOR_PURCHASE",
)
.as_bytes();
const BOOST_FEATURES: &[u8] = packed!(
   "TIERLESS_BOOSTING",
   "TIERLESS_BOOSTING_SYSTEM_MESSAGE",
   "GUILD_BOOSTING",
   "GUILD_BOOSTS",
)
.as_bytes();

fn feature_is_in(features: &[u8], feature: &str) -> bool {
   let feature = feature.as_bytes();
   features
      .split(|&byte| byte == b'\n')
      .any(|known| known.eq_ignore_ascii_case(feature))
}

/// `GUILD_TAGS` and its badge packs. The client reads these features to
/// decide whether the tag UI exists, so remove them with the tag data.
fn is_tag_feature(feature: &str) -> bool {
   const PREFIX: &[u8] = b"GUILD_TAGS";
   let feature = feature.as_bytes();
   feature
      .get(..PREFIX.len())
      .is_some_and(|start| start.eq_ignore_ascii_case(PREFIX))
      && matches!(feature.get(PREFIX.len()), None | Some(b'_'))
}

fn strip_guild_features(
   object: &mut Map<String, Value>,
   config: &Declutter,
   tags_only: bool,
   tags: bool,
) -> bool {
   let shop = !tags_only && config.server_shop;
   let boost = !tags_only && config.server_boost;
   if !shop && !boost && !tags {
      return false;
   }
   let Some(Value::Array(features)) = object.get_mut("features") else {
      return false;
   };
   let before = features.len();
   features.retain(|feature| {
      feature.as_str().is_none_or(|feature| {
         !(shop && feature_is_in(SHOP_FEATURES, feature)
            || boost && feature_is_in(BOOST_FEATURES, feature)
            || tags && is_tag_feature(feature))
      })
   });
   features.len() != before
}

fn strip_object(object: &mut Map<String, Value>, config: &Declutter, tags_only: bool) -> bool {
   let tags = config.hide_server_tags();
   let mut changed = strip_guild_features(object, config, tags_only, tags);
   object.retain(|key, value| {
      if tags {
         match key.as_str() {
            // An omitted field in a partial user update can keep the cached
            // value. Use the wire format for a user with no primary guild.
            "primary_guild" => {
               changed |= !value.is_null();
               *value = Value::Null;
               return true;
            },
            "guild_tag" | "clan_tag" | "clan_tag_update" => {
               changed = true;
               return false;
            },
            _ => {},
         }
      }
      // Cosmetics are stripped even on the `tags_only` paths (the user's own
      // account, quests, promos and shop), so the own profile cannot keep a
      // decoration, banner or animated effect. Null the field instead of
      // dropping it: a partial user update that omits the key keeps the cached
      // value, while an explicit null clears it. The rest of declutter stays
      // limited to the payloads that want it.
      if is_cosmetic_key(key, config) {
         if !value.is_null() {
            *value = Value::Null;
            changed = true;
         }
         return true;
      }
      if !tags_only {
         if should_delete_non_cosmetic(key, config) {
            changed = true;
            return false;
         }
         changed |= normalize_boost(key, value, config);
      }
      changed |= strip_value(value, config, tags_only);
      true
   });
   changed
}

// The bounded serde_json decoder limits nesting for both HTTP and gateway
// inputs. This walk only removes or clears data; it cannot deepen the tree.
fn strip_value(value: &mut Value, config: &Declutter, tags_only: bool) -> bool {
   match value {
      Value::Object(object) => strip_object(object, config, tags_only),
      Value::Array(items) => {
         let mut changed = false;
         for item in items {
            changed |= strip_value(item, config, tags_only);
         }
         changed
      },
      _ => false,
   }
}

/// Strips one gateway payload in place. Returns whether anything changed.
pub fn strip(value: &mut Value, config: &Config) -> bool {
   strip_value(value, &config.declutter, false)
}

fn empty_lists(body: &mut Map<String, Value>, keys: &str) -> bool {
   let mut changed = false;
   for key in keys.split_terminator('\n') {
      if let Some(Value::Array(items)) = body.get_mut(key)
         && !items.is_empty()
      {
         items.clear();
         changed = true;
      }
   }
   changed
}

/// The response filters from Declutter, applied to a parsed JSON body.
pub fn response(value: &mut Value, path: &str, config: &Config) -> bool {
   let declutter = &config.declutter;
   let is_quest = path.starts_with("/quests");
   let is_account = path.ends_with("/users/@me");
   let is_promo = path.starts_with("/promotions")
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

   let tags_only = is_quest || is_account || is_promo || is_shop;

   if let Value::Array(items) = value {
      if (is_quest && declutter.quests
         || is_promo && declutter.promotions
         || is_shop && declutter.shop)
         && !items.is_empty()
      {
         items.clear();
         return true;
      }
      return strip_value(value, declutter, false);
   }

   let mut changed = false;
   let Value::Object(body) = value else {
      return false;
   };
   if is_quest && declutter.quests {
      changed = empty_lists(
         body,
         packed!(
            "quests",
            "available",
            "claimed",
            "expired",
            "special_events",
            "bounties",
         ),
      ) || changed;
   }
   if (is_quest || is_account) && declutter.orbs {
      let before = body.len();
      body.retain(|key, _| !ORB_KEYS.matches(key.as_bytes()));
      changed |= body.len() != before;
   }
   if is_promo && declutter.promotions {
      changed = empty_lists(
         body,
         packed!(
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
            "popups",
            "promo_popups",
            "promo_banners",
            "nagbars",
            "coachmarks",
            "billing_banners",
            "trial_offers",
            "premium_offers",
            "gift_promotions",
            "upsell_banners",
            "checkpoints",
         ),
      ) || changed;
   }
   if is_shop && declutter.shop {
      for key in packed!(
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
      )
      .split_terminator('\n')
      {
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
   if !tags_only || declutter.hide_server_tags() || declutter.profile_decorations {
      changed |= strip_object(body, declutter, tags_only);
   }
   changed
}

#[cfg(test)]
mod tests {
   use super::*;

   #[test]
   fn exact_field_rules_preserve_case_and_empty_key_behavior() {
      let mut config = Config::default();
      for enabled in [false, true] {
         config.declutter.orbs = enabled;
         for key in ["", "orbWallet", "orb_wallet", "orbs"] {
            assert_eq!(should_delete_non_cosmetic(key, &config.declutter), enabled);
         }
         for key in ["OrbWallet", "orb_wallet_id", "o", "promo_popups_extra"] {
            assert!(!should_delete_non_cosmetic(key, &config.declutter));
         }
      }
      assert!(should_delete_non_cosmetic(
         "promo_popups",
         &config.declutter
      ));
   }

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
      assert_eq!(value.get("avatar_decoration_data"), Some(&Value::Null));
      assert_eq!(value.get("primary_guild"), Some(&Value::Null));
      assert!(value.get("guild_tag").is_none());
      assert!(value.get("clan_tag").is_none());
      assert!(value.get("staff_badge").is_none());
      assert_eq!(value["premium_subscription_count"], 0);
      assert_eq!(value["nested"][0].get("collectibles"), Some(&Value::Null));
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
         "avatar_decoration_id": "x",
         "avatar_decoration_sku_id": "x",
         "collectibles": {"nameplate": "x"},
         "nameplate_id": "x",
         "nameplate_sku_id": "x",
         "profile_effect": {"id": "x"},
         "profile_effect_id": "x",
         "profile_effect_sku_id": "x",
         "profile_frame": {"id": "x"},
         "profile_frame_sku_id": "x",
         "display_name_style": {"id": "x"},
         "banner": "hash",
         "banner_color": "#000000",
         "banner_url": "https://example.invalid/banner.png",
         "accent_color": "#000000",
         "primary_guild": {"tag": "x"},
         "guild_tag": "x",
         "clan_tag": "x"
      });
      assert!(strip(&mut value, &config));
      for key in [
         "avatar_decoration_data",
         "avatar_decoration_id",
         "avatar_decoration_sku_id",
         "collectibles",
         "nameplate_id",
         "nameplate_sku_id",
         "profile_effect",
         "profile_effect_id",
         "profile_effect_sku_id",
         "profile_frame",
         "profile_frame_sku_id",
         "display_name_style",
         "banner",
         "banner_color",
         "banner_url",
         "accent_color",
      ] {
         assert_eq!(value.get(key), Some(&Value::Null), "{key} was kept");
      }
      assert!(value.get("guild_tag").is_none());
      assert!(value.get("clan_tag").is_none());
      assert_eq!(value.get("primary_guild"), Some(&Value::Null));
      assert!(!strip(&mut value, &config));
   }

   #[test]
   fn own_account_strips_cosmetics_and_banners() {
      let config = Config::default();
      let mut value = serde_json::json!({
         "id": "1",
         "username": "sleepy",
         "avatar_decoration_id": "x",
         "nameplate_id": "x",
         "profile_effect_id": "x",
         "profile_frame_sku_id": "x",
         "banner": "hash",
         "banner_color": "#000000",
         "premium_subscription_count": 1
      });
      assert!(response(&mut value, "/users/@me", &config));
      for key in [
         "avatar_decoration_id",
         "nameplate_id",
         "profile_effect_id",
         "profile_frame_sku_id",
         "banner",
         "banner_color",
      ] {
         assert_eq!(value.get(key), Some(&Value::Null), "{key} was kept");
      }
      assert_eq!(value["username"], "sleepy");
   }

   #[test]
   fn decoration_masters_can_be_turned_off() {
      let config =
         serde_json::from_str(r#"{"declutter":{"profileDecorations":false,"serverTags":false}}"#)
            .expect("parse declutter settings");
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
      assert_eq!(value[0]["author"].get("primary_guild"), Some(&Value::Null));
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
         "user": {"primary_guild": {"tag": "x"}},
         "premium_tier": 2,
         "keep": true
      });
      assert!(response(&mut value, "/users/@me", &config));
      for key in ["guild_tag", "clan_tag"] {
         assert!(value.get(key).is_none(), "{key} was kept");
      }
      assert_eq!(value.get("primary_guild"), Some(&Value::Null));
      assert_eq!(value["user"].get("primary_guild"), Some(&Value::Null));
      assert_eq!(value["premium_tier"], 2);
      assert_eq!(value["keep"], true);
   }

   #[test]
   fn empties_quest_lists() {
      let config = Config::default();
      let mut value = serde_json::json!({
         "quests": [{"id": "1"}],
         "orbs": 4,
         "virtual_currency": {"balance": 4},
         "orb_void": {"stage": 1},
         "keep": true
      });
      assert!(response(&mut value, "/quests/@me", &config));
      assert_eq!(value["quests"], serde_json::json!([]));
      for key in ["orbs", "virtual_currency", "orb_void"] {
         assert!(value.get(key).is_none(), "{key} was kept");
      }
      assert_eq!(value["keep"], true);
   }

   #[test]
   fn strips_promo_popups_upsells_and_offers() {
      let config = Config::default();
      let mut value = serde_json::json!({
         "popup": {"title": "promo"},
         "promo_banner": {"title": "promo"},
         "nagbar": {"title": "promo"},
         "coachmark": {"title": "promo"},
         "marketing": {"title": "promo"},
         "offer": {"title": "promo"},
         "gift_promotion": {"title": "promo"},
         "trial_offers": [{"id": "1"}],
         "checkpoint": {"id": "1"},
         "username": "sleepy"
      });
      assert!(strip(&mut value, &config));
      for key in [
         "popup",
         "promo_banner",
         "nagbar",
         "coachmark",
         "marketing",
         "offer",
         "gift_promotion",
         "trial_offers",
         "checkpoint",
      ] {
         assert!(value.get(key).is_none(), "{key} was kept");
      }
      assert_eq!(value["username"], "sleepy");

      let mut body = serde_json::json!({
         "promotions": [{"id": "1"}],
         "popups": [{"id": "2"}],
         "promo_popups": [{"id": "3"}],
         "promo_banners": [{"id": "4"}],
         "nagbars": [{"id": "5"}],
         "coachmarks": [{"id": "6"}],
         "trial_offers": [{"id": "7"}],
         "premium_offers": [{"id": "8"}],
         "gift_promotions": [{"id": "9"}],
         "upsell_banners": [{"id": "10"}],
         "checkpoints": [{"id": "11"}],
         "keep": true
      });
      assert!(response(&mut body, "/promotions", &config));
      for key in [
         "promotions",
         "popups",
         "promo_popups",
         "promo_banners",
         "nagbars",
         "coachmarks",
         "trial_offers",
         "premium_offers",
         "gift_promotions",
         "upsell_banners",
         "checkpoints",
      ] {
         assert_eq!(body[key], serde_json::json!([]), "{key} was kept");
      }
      assert_eq!(body["keep"], true);
   }

   #[test]
   fn leaves_relationships_alone() {
      let config = Config::default();
      let mut value = serde_json::json!([{"id": "1", "type": 1, "user": {"id": "2"}}]);
      assert!(!response(&mut value, "/users/@me/relationships", &config));
      assert_eq!(value[0]["type"], 1);
   }
}
