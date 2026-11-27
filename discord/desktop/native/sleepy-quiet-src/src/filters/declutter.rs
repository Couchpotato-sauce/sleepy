//! Removes cosmetics, boost, quest, Orb and promotion data before Phoenix stores it.

use serde_json::{Map, Value};

use crate::config::{Config, Declutter};

const BOOST_KEYS: &[&str] = &[
   "premium_subscription_count",
   "premium_tier",
   "premium_progress_bar_enabled",
   "premium_guild_since",
   "premium_guild_badge",
   "premium_guild_badge_asset",
   "premium_guild_badge_sku",
   "boost_goal",
];
const QUEST_KEYS: &[&str] = &[
   "quests",
   "quest",
   "quest_home",
   "quest_id",
   "quest_ids",
   "bounties",
   "special_events",
];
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
const PROMO_KEYS: &[&str] = &[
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
];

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
      || (config.boost_info && BOOST_KEYS.contains(&key))
      || (config.quests && QUEST_KEYS.contains(&key))
      || (config.orbs && ORB_KEYS.contains(&key))
      || (config.promotions && PROMO_KEYS.contains(&key))
}

fn strip_object(object: &mut Map<String, Value>, config: &Declutter, depth: usize) -> bool {
   if depth > 12 {
      return false;
   }
   let mut changed = false;
   // Keep `global_name`: removing it turned people with a display name back
   // into their lowercase username in every user object. `retain` walks the
   // entries once; cloning every key first doubled the allocation cost on
   // every guild and channel payload.
   object.retain(|key, value| {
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
      assert!(value.get("premium_subscription_count").is_none());
      assert!(value["nested"][0].get("collectibles").is_none());
      assert_eq!(value["nested"][0]["id"], "1");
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
