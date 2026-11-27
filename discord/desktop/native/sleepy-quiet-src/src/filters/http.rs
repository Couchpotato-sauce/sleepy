//! REST request and response filters.

use serde_json::Value;

use crate::{
   config,
   filters::{declutter, gateway, notrack, urls},
   net::RequestAction,
};

fn is_message_post(method: &str, path: &str) -> bool {
   method.eq_ignore_ascii_case("POST")
      && path.starts_with("/channels/")
      && path
         .split(['?', '#'])
         .next()
         .is_some_and(|path| path.ends_with("/messages"))
}

fn rewrite_message_body(body: &[u8], config: &config::Config) -> RequestAction {
   let Ok(mut value) = serde_json::from_slice::<Value>(body) else {
      return RequestAction::Pass;
   };
   let Some(object) = value.as_object_mut() else {
      return RequestAction::Pass;
   };
   let mut changed = false;
   if let Some(Value::String(content)) = object.get_mut("content") {
      let mut next = if config.fix_embeds.enabled {
         urls::fix_embeds(content, &config.fix_embeds)
      } else {
         content.clone()
      };
      if config.clear_urls {
         next = urls::clean_links(&next);
      }
      if next != *content {
         *content = next;
         changed = true;
      }
   }
   if changed {
      serde_json::to_vec(&value).map_or(RequestAction::Pass, RequestAction::Replace)
   } else {
      RequestAction::Pass
   }
}

/// Hosts that never need to be reached by a privacy build. These are checked
/// on the full URL because they are not Discord API paths.
const BLOCKED_HOSTS: &[&str] = &[
   "app.adjust.com",
   "api.spotify.com",
   "braintreegateway.com",
   "dealer.spotify.com",
   "sentry.io",
   "sentry-cdn.com",
   "appsflyer.com",
   "appsflyersdk.com",
   "onelink.me",
   "firebaselogging",
   "app-measurement.com",
   "google-analytics.com",
   "googletagmanager.com",
   "doubleclick.net",
   "googlesyndication.com",
   "datadog.discord.tools",
   "phoenix-external-reports",
   "litix.io",
   "amplitude.com",
   "segment.io",
   "qualtrics.com",
];

/// Paths that are pure promotion, quest, Orb or shop surfaces. Dropping the
/// request (rather than only emptying the reply) keeps them off the network
/// and stops retries from re-fetching them.
const BLOCKED_PATHS: &[&str] = &[
   "/track",
   "/quests",
   "/quest-home",
   "/storefront",
   "/shop",
   "/collectibles",
   "/orbs",
   "/premium",
   "/billing",
   "/billing/promotions",
   "/gift-codes",
   "/subscriptions",
   "/skus",
   "/payment-sources",
   "/user-offer",
   "/nitro",
   "/promotions",
   "/outbound-promotions",
   "/user-offer",
   "/trial",
   "/upsell",
   "/virtual-currency",
   "/iap",
   "/content-inventory",
   "/partner-sdk/storefront",
   "/users/@me/entitlements",
   "/entitlements",
   "/beaker",
   "/reporting",
   "/tracking",
   "/attribution",
   "/sentry",
   "/external-reports",
];

/// The host and URL gate before the API-only filters run.
pub fn on_request_url(method: &str, url: &str, body: &[u8]) -> RequestAction {
   let lower = url.to_ascii_lowercase();
   if BLOCKED_HOSTS.iter().any(|host| lower.contains(host)) {
      let clean = url.split(['?', '#']).next().unwrap_or(url);
      log::debug!("request blocked by host {clean}");
      return RequestAction::Drop;
   }
   match crate::net::api_path(url) {
      Some(path) => on_request(method, path, body),
      None => RequestAction::Pass,
   }
}

/// The native request filters for `(method, path, body)`.
pub fn on_request(method: &str, path: &str, body: &[u8]) -> RequestAction {
   let config = config::get();
   let clean = path.split(['?', '#']).next().unwrap_or(path);
   if !clean.starts_with("/channels/")
      && BLOCKED_PATHS
         .iter()
         .any(|blocked| clean.starts_with(blocked))
   {
      log::debug!("request blocked {clean}");
      return RequestAction::Drop;
   }
   if let Some(action) = notrack::request(path, body, &config) {
      match &action {
         RequestAction::Drop => log::debug!("request dropped {clean}"),
         RequestAction::Replace(_) => log::debug!("request filtered {clean}"),
         RequestAction::Pass => {},
      }
      return action;
   }
   if config.silent_typing
      && method.eq_ignore_ascii_case("POST")
      && path.starts_with("/channels/")
      && path
         .split(['?', '#'])
         .next()
         .is_some_and(|path| path.ends_with("/typing"))
   {
      return RequestAction::Drop;
   }
   if is_message_post(method, path) {
      return rewrite_message_body(body, &config);
   }
   RequestAction::Pass
}

/// Whether the response to `(method, path)` is worth parsing.
fn is_message_response(method: &str, path: &str) -> bool {
   let clean = path.split(['?', '#']).next().unwrap_or(path);
   let get = method.eq_ignore_ascii_case("GET");
   let post = method.eq_ignore_ascii_case("POST");
   let patch = method.eq_ignore_ascii_case("PATCH");
   (get || post)
      && clean.starts_with("/channels/")
      && (clean.ends_with("/messages")
         || clean.ends_with("/pins")
         || clean.ends_with("/messages/search"))
      || get && clean.starts_with("/guilds/") && clean.ends_with("/messages/search")
      || patch && clean.starts_with("/channels/") && clean.contains("/messages/")
}

pub fn wants_response(method: &str, path: &str) -> bool {
   if !method.eq_ignore_ascii_case("GET") {
      return false;
   }
   let clean = path.split(['?', '#']).next().unwrap_or(path);
   // Every channel GET can carry the recipients' user objects, including
   // the clan tag the DM header draws next to the name.
   is_message_response(method, path)
      || clean.starts_with("/channels/")
      || clean.ends_with("/users/@me")
      || path.starts_with("/quests")
      || path.starts_with("/storefront")
      || path.starts_with("/billing")
      || path.starts_with("/shop")
      || path.starts_with("/collectibles")
      || path.starts_with("/premium")
      || path.starts_with("/entitlements")
      || path.starts_with("/orbs")
      || path.starts_with("/promotions")
      || path.starts_with("/content-inventory")
      || path.contains("storefront")
      || path.contains("collectibles")
      || path.contains("entitlements")
      || path.starts_with("/guilds/")
      || path.starts_with("/users/")
}

/// A path without its query or fragment, for endpoint matching.
fn response_path(path: &str) -> &str {
   path.split(['?', '#']).next().unwrap_or(path)
}

/// Runs the native response filters. A non-JSON or non-2xx reply is untouched.
pub fn on_response(_method: &str, path: &str, status: i32, body: Vec<u8>) -> (i32, Vec<u8>) {
   if path.contains("/users/@me") {
      log::info!("response: {path}");
   }
   if !(200..300).contains(&status) || body.is_empty() {
      return (status, body);
   }
   let config = config::get();
   let Ok(mut value) = serde_json::from_slice::<Value>(&body) else {
      return (status, body);
   };
   let clean = response_path(path);
   if clean.contains("/users/@me") && !clean.contains("/users/@me/") {
      gateway::remember_self_id(&value);
   } else if clean.ends_with("/users/@me/relationships") {
      gateway::remember_relationship_list(&value);
   } else if clean.ends_with("/users/@me/channels") {
      gateway::remember_channel_list(&value);
   }
   let stripped = declutter::response(&mut value, path, &config);
   if !stripped {
      return (status, body);
   }
   log::debug!("response filtered {path}");
   match serde_json::to_vec(&value) {
      Ok(body) => (status, body),
      Err(_) => (status, body),
   }
}

#[cfg(test)]
mod tests {
   use super::*;

   #[test]
   fn silent_typing_drops_typing_posts() {
      let action = on_request("POST", "/channels/42/typing", b"");
      assert!(matches!(action, RequestAction::Drop));
   }

   #[test]
   fn blocks_promo_and_tracking_urls() {
      assert!(matches!(
         on_request_url("GET", "https://discord.com/api/v9/quests/@me", b""),
         RequestAction::Drop
      ));
      assert!(matches!(
         on_request_url("GET", "https://discord.com/api/v9/storefront", b""),
         RequestAction::Drop
      ));
      assert!(matches!(
         on_request_url("GET", "https://api.spotify.com/v1/me/player", b""),
         RequestAction::Drop
      ));
      assert!(matches!(
         on_request_url("GET", "https://discord.com/api/v9/users/@me", b""),
         RequestAction::Pass
      ));
      for path in [
         "/track",
         "/billing",
         "/gift-codes",
         "/subscriptions",
         "/skus",
         "/payment-sources",
         "/user-offer",
         "/nitro",
      ] {
         let url = format!("https://discord.com/api/v9{path}");
         assert!(
            matches!(on_request_url("GET", &url, b""), RequestAction::Drop),
            "{path} is not blocked"
         );
      }
      assert!(matches!(
         on_request_url(
            "GET",
            "https://client-analytics.braintreegateway.com/x",
            b""
         ),
         RequestAction::Drop
      ));
   }

   #[test]
   fn relationship_paths_ignore_queries() {
      assert_eq!(
         response_path("/users/@me/relationships?limit=200"),
         "/users/@me/relationships"
      );
      assert!(response_path("/users/@me/channels?x=1").ends_with("/users/@me/channels"));
   }

   #[test]
   fn response_filters_only_watch_known_paths() {
      assert!(wants_response("GET", "/quests/@me"));
      assert!(wants_response("GET", "/users/@me"));
      assert!(wants_response("GET", "/channels/42/messages"));
      assert!(!wants_response("POST", "/users/@me"));
   }
}
