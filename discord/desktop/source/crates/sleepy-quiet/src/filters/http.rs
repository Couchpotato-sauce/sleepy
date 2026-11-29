//! REST request and response filters.

use serde_json::Value;

use crate::{
   config,
   filters::{declutter, notrack, urls},
   net::RequestAction,
};

fn is_message_post(method: &str, path: &str) -> bool {
   method.eq_ignore_ascii_case("POST")
      && path.starts_with("/channels/")
      && clean_path(path).ends_with("/messages")
}

/// A body larger than this is passed through without parsing. A hostile or
/// broken server must not be able to make the filter copy and parse an
/// unbounded response.
const MAX_FILTER_BODY: usize = 16 << 20;
/// Message posts are a few kilobytes; this leaves room for attachment
/// metadata without copying a whole upload.
const MAX_MESSAGE_BODY: usize = 8 << 20;

fn rewrite_message_body(body: &[u8], config: &config::Config) -> RequestAction {
   if body.len() > MAX_MESSAGE_BODY {
      return RequestAction::Pass;
   }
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
         None
      };
      if config.clear_urls {
         let target = next.as_deref().unwrap_or(content);
         if let Some(cleaned) = urls::clean_links(target) {
            next = Some(cleaned);
         }
      }
      if let Some(next) = next
         && next != *content
      {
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
   "firebasecrashlytics",
   "app-measurement.com",
   "google-analytics.com",
   "googletagmanager.com",
   "doubleclick.net",
   "googlesyndication.com",
   "datadog.discord.tools",
   // PayPal's conversion beacon and FraudNet logger. Payment pages stay
   // reachable; only the analytics paths are blocked.
   "b.stats.paypal.com",
   "stats.paypal.com",
   "c.paypal.com",
   // Crash and product-analytics SDK hosts. The desktop build does not embed
   // these SDKs, but the list costs nothing and keeps a future shared bundle
   // or an embedded web surface from reaching them.
   "crashlytics.com",
   "bugsnag.com",
   "rollbar.com",
   "instabug.com",
   "embrace.io",
   "newrelic.com",
   "mixpanel.com",
   "hotjar.com",
   "fullstory.com",
   "smartlook.com",
   "heap.io",
   "braze.com",
   "iterable.com",
   "airship.com",
   "leanplum.com",
   "clevertap.com",
   "moengage.com",
   "singular.net",
   "kochava.com",
   "branch.io",
   "tenjin.io",
   "conviva.com",
   "mux.com",
   "quantserve.com",
   "scorecardresearch.com",
   // Phoenix's external-reports and errmon endpoints (staff diagnostics and
   // error batches). The errmon config embeds a credential, so never let
   // either host leave the process.
   "phoenix-external-reports.vibeyard.tools",
   "phoenix-errmon.vibeyard.tools",
   "litix.io",
   "amplitude.com",
   "segment.io",
   "qualtrics.com",
];

/// Paths that are pure promotion, quest, Orb or shop surfaces. Dropping the
/// request (rather than only emptying the reply) keeps them off the network
/// and stops retries from re-fetching them.
const BLOCKED_PATHS: &[&str] = &[
   // Analytics, science and error reporting. These cover both the direct
   // routes and the hyphenated spellings used by the mobile bundle.
   "/track",
   "/scienc0",
   "/affinit",
   "/analytics_sessions",
   "/beaker",
   "/reporting",
   "/attribution",
   "/sentry",
   "/crash-report",
   "/external-reports",
   "/debug/temporal",
   "/connections/spotify",
   "/activities/statistics",
   "/users/@me/activities/statistics",
   "/users/@me/survey",
   "/users/@me/embedded-survey",
   "/ads/",
   // Promotion, quest, Orb, wishlist and shop surfaces.
   "/quest",
   "/storefront",
   "/shop",
   "/game-shop",
   "/collectibles",
   "/users/@me/claim-premium-collectibles-product",
   "/users/@me/valid-collectibles-gift-recipients-batch",
   "/orbs",
   "/wishlist",
   "/virtual-currency",
   "/virtual_currency",
   "/promotion",
   "/bogo-promotions",
   "/outbound-promotions",
   "/premium",
   "/guilds/premium",
   "/boost",
   "/applied-boosts",
   "/powerups",
   "/guild_boosting",
   "/guild-role-subscription",
   "/guild_role_subscriptions",
   "/role-subscriptions",
   "/perks",
   "/partner-perks",
   "/reward",
   "/claim-reward",
   "/program-rewards",
   "/tenure-reward",
   "/creator-monetization",
   // Billing, checkout and entitlements.
   "/billing",
   "/billing/promotions",
   "/users/@me/billing",
   "/gift",
   "/subscription",
   "/skus",
   "/payment",
   "/purchase",
   "/checkout",
   "/store",
   "/application-storefront",
   "/authorize-payment",
   "/app-store-consent",
   "/reactivation-offers",
   "/activate-perk",
   "/google-play/",
   "/user-offer",
   "/referral",
   "/nitro",
   "/trial",
   "/upsell",
   "/iap",
   "/content-inventory",
   "/partner-sdk/storefront",
   "/users/@me/entitlements",
   "/entitlement",
];

/// The authority (`host[:port]`) of an absolute URL.
fn authority(url: &str) -> &str {
   let rest = url.split_once("://").map_or(url, |(_, after)| after);
   let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
   &rest[..end]
}

/// The host and URL gate before the API-only filters run.
pub fn on_request_url(method: &str, url: &str, body: &[u8]) -> RequestAction {
   let authority = authority(url);
   // Userinfo is not part of the host; a URL such as
   // `https://user@sentry.io/x` must still match the blocked host.
   let host = authority
      .rsplit_once('@')
      .map_or(authority, |(_, host)| host)
      .to_ascii_lowercase();
   let hostname = host.split(':').next().unwrap_or(&host);
   let path = clean_path(url);
   // Host rules see the authority only, and the one path rule its own host,
   // so a search query that contains a host name is not dropped. Dotted
   // entries match the exact host or a dot suffix; a bare token stays a
   // substring so the SDK family names still match.
   let paypal_logger = (host == "www.paypal.com" || host == "www.paypal.com:443")
      && path.contains("/xoplatform/logger");
   let blocked = BLOCKED_HOSTS.iter().any(|blocked| {
      if blocked.contains('.') {
         hostname == *blocked
            || hostname
               .strip_suffix(blocked)
               .is_some_and(|prefix| prefix.ends_with('.'))
      } else {
         hostname.contains(blocked)
      }
   });
   if paypal_logger || blocked {
      log::debug!("request blocked by host {path}");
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
   let clean = clean_path(path);
   if !clean.starts_with("/channels/")
      && (BLOCKED_PATHS
         .iter()
         .any(|blocked| clean.starts_with(blocked))
         || clean.contains("/powerups"))
   {
      log::debug!("request blocked {clean}");
      return RequestAction::Drop;
   }
   if body.len() > MAX_FILTER_BODY {
      return RequestAction::Pass;
   }
   if let Some(action) = notrack::request(&clean, body, &config) {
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
      && clean_path(path).ends_with("/typing")
   {
      return RequestAction::Drop;
   }
   if is_message_post(method, path) {
      return rewrite_message_body(body, &config);
   }
   RequestAction::Pass
}

pub fn wants_response(method: &str, path: &str) -> bool {
   if !method.eq_ignore_ascii_case("GET") {
      return false;
   }
   let clean = clean_path(path);
   // Every channel GET can carry the recipients' user objects, including
   // the clan tag the DM header draws next to the name.
   clean.starts_with("/channels/")
      || clean.ends_with("/users/@me")
      || clean.starts_with("/quests")
      || clean.starts_with("/storefront")
      || clean.starts_with("/billing")
      || clean.starts_with("/shop")
      || clean.starts_with("/collectibles")
      || clean.starts_with("/premium")
      || clean.starts_with("/entitlements")
      || clean.starts_with("/orbs")
      || clean.starts_with("/promotions")
      || clean.starts_with("/content-inventory")
      || clean.contains("storefront")
      || clean.contains("collectibles")
      || clean.contains("entitlements")
      || clean.starts_with("/guilds/")
      || clean.starts_with("/users/")
}

/// A path without its query or fragment, percent-decoded and with dot
/// segments resolved, for endpoint matching. Plain paths borrow the input.
fn clean_path(path: &str) -> std::borrow::Cow<'_, str> {
   let path = path.split(['?', '#']).next().unwrap_or(path);
   let suspicious = path.contains('%')
      || path.contains("/./")
      || path.contains("/../")
      || path.ends_with("/.")
      || path.ends_with("/..");
   if !suspicious {
      return std::borrow::Cow::Borrowed(path);
   }
   let mut bytes = Vec::with_capacity(path.len());
   let input = path.as_bytes();
   let mut at = 0;
   while at < input.len() {
      if input[at] == b'%'
         && at + 2 < input.len()
         && let (Some(high), Some(low)) = (
            char::from(input[at + 1]).to_digit(16),
            char::from(input[at + 2]).to_digit(16),
         )
      {
         bytes.push((high * 16 + low) as u8);
         at += 3;
      } else {
         bytes.push(input[at]);
         at += 1;
      }
   }
   let decoded = String::from_utf8_lossy(&bytes);
   let mut parts = Vec::new();
   for part in decoded.split('/') {
      match part {
         "." => {},
         ".." => {
            parts.pop();
         },
         _ => parts.push(part),
      }
   }
   let mut normalized = parts.join("/");
   if decoded.starts_with('/') && !normalized.starts_with('/') {
      normalized.insert(0, '/');
   }
   if decoded.ends_with('/') && !normalized.ends_with('/') {
      normalized.push('/');
   }
   std::borrow::Cow::Owned(normalized)
}

/// Runs the native response filters on a borrowed body. Returns the new body
/// only when a filter changed it; `None` leaves the host's bytes untouched.
pub fn on_response(path: &str, status: i32, body: &[u8]) -> (i32, Option<Vec<u8>>) {
   if body.len() > MAX_FILTER_BODY {
      return (status, None);
   }
   let clean = clean_path(path);
   if clean.contains("/users/@me") {
      log::debug!("response: {clean}");
   }
   if !(200..300).contains(&status) || body.is_empty() {
      return (status, None);
   }
   let config = config::get();
   let Ok(mut value) = serde_json::from_slice::<Value>(body) else {
      return (status, None);
   };
   let stripped = declutter::response(&mut value, &clean, &config);
   if !stripped {
      return (status, None);
   }
   log::debug!("response filtered {clean}");
   match serde_json::to_vec(&value) {
      Ok(body) => (status, Some(body)),
      Err(_) => (status, None),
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
   fn blocks_errmon_reports() {
      assert!(matches!(
         on_request_url(
            "POST",
            "https://phoenix-errmon.vibeyard.tools/v1/batch",
            b"{}"
         ),
         RequestAction::Drop
      ));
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
         "/%74rack",
         "/track",
         "/billing",
         "/gift",
         "/subscriptions",
         "/skus",
         "/payment",
         "/user-offer",
         "/nitro",
         "/connections/spotify",
         "/users/@me/activities/statistics",
         "/users/@me/survey",
         "/users/@me/embedded-survey",
         "/game-shop",
         "/wishlist",
         "/virtual_currency",
         "/perks",
         "/reward",
         "/purchase",
         "/store",
         "/authorize-payment",
         "/app-store-consent",
         "/google-play/",
         "/checkout",
         "/guild_boosting",
         "/role-subscriptions",
         "/orbs-arcade",
         "/partner-perks",
         "/applied-boosts",
         "/users/@me/claim-premium-collectibles-product",
         "/users/@me/valid-collectibles-gift-recipients-batch",
         "/guilds/42/powerups",
      ] {
         let url = format!("https://discord.com/api/v9{path}");
         assert!(
            matches!(on_request_url("GET", &url, b""), RequestAction::Drop),
            "{path} is not blocked"
         );
      }
      for host in [
         "client-analytics.braintreegateway.com",
         "b.stats.paypal.com",
         "www.paypal.com/xoplatform/logger",
         "user@sentry.io/x",
         "user@www.paypal.com/xoplatform/logger",
         "crashlytics.com",
         "bugsnag.com",
         "mixpanel.com",
         "branch.io",
         "quantserve.com",
      ] {
         let url = format!("https://{host}/x");
         assert!(
            matches!(on_request_url("GET", &url, b""), RequestAction::Drop),
            "{host} is not blocked"
         );
      }
   }

   #[test]
   fn relationship_paths_ignore_queries() {
      assert_eq!(
         clean_path("/users/@me/relationships?limit=200"),
         "/users/@me/relationships"
      );
      assert!(clean_path("/users/@me/channels?x=1").ends_with("/users/@me/channels"));
      assert_eq!(clean_path("/%73cience"), "/science");
      assert_eq!(
         clean_path("/users/@me/%65ntitlements?x=1"),
         "/users/@me/entitlements"
      );
      assert_eq!(clean_path("/guilds/../quests"), "/quests");
   }

   #[test]
   fn response_filters_only_watch_known_paths() {
      assert!(wants_response("GET", "/quests/@me"));
      assert!(wants_response("GET", "/users/@me"));
      assert!(wants_response("GET", "/channels/42/messages"));
      assert!(!wants_response("POST", "/users/@me"));
   }
}
