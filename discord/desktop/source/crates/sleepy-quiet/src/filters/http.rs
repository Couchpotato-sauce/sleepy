//! REST request and response filters.

use serde_json::Value;

use crate::{
   config,
   filters::{declutter, notrack, urls},
   net::RequestAction,
   patterns::{Patterns, patterns},
};

/// A request body larger than this is passed through without parsing. A
/// hostile or broken server must not be able to make the filter copy and
/// parse an unbounded request.
pub(crate) const MAX_FILTER_BODY: usize = 16 << 20;
/// A response larger than this is passed through without parsing. Large
/// relationship and message-history responses can exceed 16 MiB.
pub(crate) const MAX_RESPONSE_BODY: usize = 64 << 20;
/// Message posts are a few kilobytes; this leaves room for attachment
/// metadata without copying a whole upload.
const MAX_MESSAGE_BODY: usize = 8 << 20;

fn rewrite_message_body(body: &[u8], config: &config::Config) -> RequestAction {
   if body.len() > MAX_MESSAGE_BODY || !(config.fix_embeds.enabled || config.clear_urls) {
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
      let mut next = urls::fix_embeds(content, &config.fix_embeds);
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

/// Match an entire hostname or a suffix starting after a dot.
const BLOCKED_DOMAINS: &Patterns = patterns!(
   "app.adjust.com",
   "api.spotify.com",
   "braintreegateway.com",
   "dealer.spotify.com",
   "sentry.io",
   "sentry-cdn.com",
   "appsflyer.com",
   "appsflyersdk.com",
   "onelink.me",
   "firebaseinstallations.googleapis.com",
   "firebaseremoteconfig.googleapis.com",
   "app-measurement.com",
   "google-analytics.com",
   "googletagmanager.com",
   "doubleclick.net",
   "googlesyndication.com",
   "datadog.discord.tools",
   "dads.discord.tools",
   "dads-stg.discord.tools",
   // PayPal's conversion beacon and FraudNet logger. Payment pages stay
   // reachable; only the analytics paths are blocked.
   "stats.paypal.com",
   "c.paypal.com",
   // Crash and product analytics SDKs.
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
);

/// These labels can occur anywhere inside a hostname.
const BLOCKED_FRAGMENTS: &Patterns =
   patterns!("firebaselogging", "firebasecrashlytics", "dc-telemetry");

fn blocked_host(host: &[u8]) -> bool {
   BLOCKED_DOMAINS.matches_ignore_ascii_case(host)
      || memchr::memchr_iter(b'.', host)
         .any(|dot| BLOCKED_DOMAINS.matches_ignore_ascii_case(&host[dot + 1..]))
      || BLOCKED_FRAGMENTS.occurs_ignore_ascii_case(host)
}

/// Prefixes checked at the start of the API path.
const BLOCKED_PATHS: &Patterns = patterns!(
   // Analytics, science and error reporting. These cover both the direct
   // routes and the hyphenated spellings used by the mobile bundle. The
   // `/science` route stays with `notrack`, which keeps the badge policy.
   "/track",
   "/affinit",
   "/analytics_sessions",
   "/beaker",
   "/reporting",
   "/attribution",
   "/sentry",
   "/crash-report",
   "/external-reports",
   "/debug/temporal",
   "/debug-logs",
   "/connections/spotify",
   "/connections/contacts",
   "/activities/statistics",
   "/users/@me/activities/statistics",
   "/users/@me/survey",
   "/users/@me/embedded-survey",
   "/ads/",
   // Promotion, quest, Orb, wishlist and shop surfaces.
   "/quest",
   "/shop",
   "/game-shop",
   "/collectibles",
   "/users/@me/claim-premium-collectibles-product",
   "/users/@me/valid-collectibles-gift-recipients-batch",
   "/orbs",
   "/orb-void",
   "/orb_void",
   "/orb-wallet",
   "/orb_wallet",
   "/virtual-currency",
   "/virtual_currency",
   "/promotion",
   "/bogo-promotions",
   "/premium",
   "/guilds/premium",
   "/boost",
   "/applied-boosts",
   "/guild_boosting",
   "/guild-role-subscription",
   "/guild_role_subscriptions",
   "/role-subscriptions",
   "/perks",
   "/reward",
   "/claim-reward",
   "/program-rewards",
   "/tenure-reward",
   "/creator-monetization",
   // Billing, checkout and entitlements.
   "/billing",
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
   "/users/@me/entitlements",
   "/entitlement",
);

/// Nested routes that escape the top-level prefixes above and, for the
/// channel-scoped surfaces, the `/channels/` exemption. These match anywhere
/// in the path, not only at its start.
const NESTED_BLOCKED_PATHS: &Patterns = patterns!(
   "/powerups",
   "/creator-monetization/",
   "/role-subscriptions/",
   "/game-shop/",
   "/storefront",
   "/collectibles-marketing",
   "/collectibles-purchases",
   "/virtual-currency/",
   "/outbound-promotions",
   "/partner-perks",
   "/wishlist",
   "/debug/store-country",
);

fn has_domain_suffix(hostname: &str, suffix: &str) -> bool {
   let host = hostname.as_bytes();
   let suffix = suffix.as_bytes();
   if host.len() <= suffix.len() {
      return false;
   }
   let at = host.len() - suffix.len();
   host[at - 1] == b'.' && host[at..].eq_ignore_ascii_case(suffix)
}

/// The host and URL gate before the API-only filters run.
pub fn on_request_url(method: &str, url: &str, body: &[u8]) -> RequestAction {
   let (rest, path) = url.split_once("://").map_or((url, url), |(_, rest)| {
      (rest, rest.find('/').map_or("", |at| &rest[at..]))
   });
   let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
   // Userinfo is not part of the host; a URL such as
   // `https://user@sentry.io/x` must still match the blocked host.
   let host = authority
      .rsplit_once('@')
      .map_or(authority, |(_, host)| host);
   let hostname = if let Some(rest) = host.strip_prefix('[') {
      rest.split_once(']').map_or(rest, |(inside, _)| inside)
   } else {
      host.split(':').next().unwrap_or(host)
   }
   .trim_end_matches('.');
   if blocked_host(hostname.as_bytes()) {
      return RequestAction::Drop;
   }
   // The Sentry proxy is not under /api, so api_path() would skip it. Gate it
   // on Discord's own hosts instead of matching the path globally.
   let discord_host = hostname.eq_ignore_ascii_case("discord.com")
      || has_domain_suffix(hostname, "discord.com")
      || hostname.eq_ignore_ascii_case("discordapp.com")
      || has_domain_suffix(hostname, "discordapp.com");
   let cdn = hostname.eq_ignore_ascii_case("cdn.discordapp.com")
      || hostname.eq_ignore_ascii_case("media.discordapp.net");
   let paypal = hostname.eq_ignore_ascii_case("www.paypal.com");
   if discord_host || cdn || paypal {
      let asset = clean_path(path);
      if (discord_host && asset.contains("/error-reporting-proxy"))
         || (paypal && asset.contains("/xoplatform/logger"))
      {
         return RequestAction::Drop;
      }
      if cdn {
         let flags = config::flags();
         let decoration = flags.profile_decorations
            && (asset.contains("/avatar-decoration-presets/")
               || asset.contains("/avatar_decorations/")
               || asset.contains("/collectibles/")
               || asset.contains("/banners/")
               || asset.contains("/banner/"));
         // Profile effect layers are videos or Rive documents under the shared
         // asset path; their static previews are covered by the collectible
         // path. Dropping the moving sources leaves the effect layer empty.
         let effect_asset = flags.profile_decorations
            && asset.contains("/assets/content/")
            && (asset.ends_with(".webm") || asset.ends_with(".mp4") || asset.ends_with(".riv"));
         let tag_asset = flags.server_tags && asset.contains("/clan-badges/");
         if decoration || effect_asset || tag_asset {
            return RequestAction::Drop;
         }
      }
   }
   match crate::net::api_path(url) {
      Some(path) => on_request(method, path, body),
      None => RequestAction::Pass,
   }
}

/// The native request filters for `(method, path, body)`.
fn on_request(method: &str, path: &str, body: &[u8]) -> RequestAction {
   let clean = clean_path(path);
   let path = clean.as_bytes();
   // Every nested rule starts with a slash. Check each segment once,
   // including the first and those under the channels exemption.
   if memchr::memchr_iter(b'/', path).any(|at| NESTED_BLOCKED_PATHS.matches_prefix(&path[at..]))
      || (!clean.starts_with("/channels/") && BLOCKED_PATHS.matches_prefix(path))
   {
      return RequestAction::Drop;
   }
   let config = config::get();
   if body.len() > MAX_FILTER_BODY {
      // A tracking request too large to inspect is still a tracking request;
      // drop or replace it from the path alone instead of passing it through.
      return notrack::request(&clean, b"", &config).unwrap_or(RequestAction::Pass);
   }
   if let Some(action) = notrack::request(&clean, body, &config) {
      return action;
   }
   if method.eq_ignore_ascii_case("POST") && clean.starts_with("/channels/") {
      if config.silent_typing && clean.ends_with("/typing") {
         return RequestAction::Drop;
      }
      if clean.ends_with("/messages") {
         return rewrite_message_body(body, &config);
      }
   }
   RequestAction::Pass
}

pub fn response_path<'a>(method: &str, path: &'a str) -> Option<std::borrow::Cow<'a, str>> {
   let clean = clean_path(path);
   let watch = if method.eq_ignore_ascii_case("GET") {
      ["/channels", "/guilds", "/messages", "/search"].contains(&clean.as_ref())
         || clean.starts_with("/channels/")
         || clean.starts_with("/messages/")
         || clean.starts_with("/guilds/")
         || clean.starts_with("/users/")
         || clean == "/relationships"
         || clean.starts_with("/relationships/")
         || clean == "/private-channels"
         || clean.starts_with("/private-channels/")
         || clean.starts_with("/quests")
         || clean.starts_with("/billing")
         || clean.starts_with("/shop")
         || clean.starts_with("/premium")
         || clean.starts_with("/orbs")
         || clean.starts_with("/promotions")
         || clean.starts_with("/content-inventory")
         || clean.contains("storefront")
         || clean.contains("collectibles")
         || clean.contains("entitlements")
   } else if method.eq_ignore_ascii_case("POST") || method.eq_ignore_ascii_case("PATCH") {
      // Search tabs and message writes return user data too. Keep other
      // writes and uploads off the response path.
      (clean.starts_with("/channels/")
         || clean.starts_with("/guilds/")
         || clean.starts_with("/users/@me/"))
         && (clean.ends_with("/messages") || clean.contains("/messages/"))
   } else {
      false
   };
   watch.then_some(clean)
}

/// A path without its query or fragment, percent-decoded and with dot
/// segments resolved, for endpoint matching. Plain paths borrow the input.
fn clean_path(path: &str) -> std::borrow::Cow<'_, str> {
   let path = path.split(['?', '#']).next().unwrap_or(path);
   let suspicious = path.contains('%')
      || path.contains("//")
      || path.contains("/./")
      || path.contains("/../")
      || path.ends_with("/.")
      || path.ends_with("/..");
   if !suspicious {
      if path.bytes().any(|byte| byte.is_ascii_uppercase()) {
         return std::borrow::Cow::Owned(path.to_ascii_lowercase());
      }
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
         "." | "" => {},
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
   normalized.make_ascii_lowercase();
   std::borrow::Cow::Owned(normalized)
}

/// Runs the native response filters on a borrowed body. Returns the new body
/// only when a filter changed it; `None` leaves the host's bytes untouched.
pub fn on_response(path: &str, status: u16, body: &[u8]) -> Option<Vec<u8>> {
   if !(200..300).contains(&status) || body.is_empty() || body.len() > MAX_RESPONSE_BODY {
      return None;
   }
   let config = config::get();
   let clean = path.split('?').next().unwrap_or(path);
   let settings = clean == "/users/@me/guilds/settings";
   // The channel-list fetch can arrive after READY; keep the Active Now
   // membership flags consistent with the gateway snapshots.
   let guild_channels = config.hide_active_now
      && clean.starts_with("/guilds/")
      && clean.trim_end_matches('/').ends_with("/channels");
   // Most watched bodies carry none of the fields the filters touch. The
   // gateway's byte marker scan keeps those out of a serde DOM; the two
   // special paths need their own keys parsed.
   if !settings && !guild_channels && !super::gateway::may_have_declutter(body) {
      return None;
   }
   let mut value = serde_json::from_slice::<Value>(body).ok()?;
   let mut changed = declutter::response(&mut value, path, &config);
   // The bulk user-guild-settings fetch can arrive after READY and would
   // otherwise restore the client's hoisting default for every guild.
   if settings {
      changed |= super::gateway::force_channel_hoisting(&mut value);
   }
   if guild_channels {
      changed |= super::gateway::mark_channel_array(&mut value);
      changed |= super::gateway::mark_active_channels_removed(&mut value);
   }
   changed.then(|| serde_json::to_vec(&value).ok()).flatten()
}

#[cfg(test)]
mod tests {
   use super::*;

   #[test]
   fn domain_suffixes_require_a_boundary_and_fragments_do_not() {
      for host in [
         "B.STATS.Paypal.com",
         "eu.sentry.io",
         "prefix-DC-TELEMETRY-x.test",
      ] {
         assert!(blocked_host(host.as_bytes()));
      }
      for host in [
         "notsentry.io",
         "sentry.io.example",
         "stats.paypal.company",
         "",
      ] {
         assert!(!blocked_host(host.as_bytes()));
      }
   }

   #[test]
   fn nested_blocks_apply_after_decoding_and_ignore_queries() {
      for path in [
         "/powerups",
         "/channels/1/%77ishlist",
         "/partner-sdk/storefront",
         "/guilds/1/debug/store-country",
      ] {
         assert!(matches!(on_request("GET", path, b""), RequestAction::Drop));
      }
      for path in [
         "/channels/1/shop",
         "/channels/1?next=/powerups",
         "/channels/1/mywishlist",
      ] {
         assert!(matches!(on_request("GET", path, b""), RequestAction::Pass));
      }
   }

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
   fn drops_sentry_proxy_regional_ingest_firebase_and_paypal_logger() {
      for url in [
         "https://discord.com/error-reporting-proxy/envelope",
         "https://ptb.discord.com/error-reporting-proxy/v1/batch",
         "https://o0.ingest.us.sentry.io/api/1/envelope/",
         "https://firebaseinstallations.googleapis.com/v1/projects/x/installations",
         "https://firebaseremoteconfig.googleapis.com/v1/projects/x/namespaces/firebase",
         "https://www.paypal.com/xoplatform/logger/api/logger",
      ] {
         assert!(
            matches!(on_request_url("POST", url, b""), RequestAction::Drop),
            "{url} was kept"
         );
      }
      for url in [
         "https://www.paypal.com/checkoutnow",
         "https://api-m.paypal.com/v1/payments",
         "https://discord.com/api/v9/users/@me",
      ] {
         assert!(
            matches!(on_request_url("GET", url, b""), RequestAction::Pass),
            "{url} was dropped"
         );
      }
   }

   #[test]
   fn blocks_cosmetic_cdn_assets() {
      for url in [
         "https://cdn.discordapp.com/avatar-decoration-presets/a.png",
         "https://cdn.discordapp.com/avatar_decorations/a.png",
         "https://cdn.discordapp.com/collectibles/a.png",
         "https://cdn.discordapp.com/banners/1/a.png",
         "https://cdn.discordapp.com/clan-badges/1/a.png",
         "https://cdn.discordapp.com/assets/content/a.webm?size=512",
         "https://cdn.discordapp.com/assets/content/a.mp4",
         "https://cdn.discordapp.com/assets/content/a.riv",
      ] {
         assert!(
            matches!(on_request_url("GET", url, b""), RequestAction::Drop),
            "{url} was kept"
         );
      }
      for url in [
         "https://cdn.discordapp.com/avatars/1/a.png",
         "https://cdn.discordapp.com/assets/content/a.png",
         "https://cdn.discordapp.com/emojis/1.webp",
      ] {
         assert!(
            matches!(on_request_url("GET", url, b""), RequestAction::Pass),
            "{url} was dropped"
         );
      }
   }

   #[test]
   fn blocks_promo_and_tracking_urls() {
      assert_eq!(clean_path("//track"), "/track");
      assert_eq!(clean_path("/a//b"), "/a/b");
      assert!(matches!(
         on_request_url("GET", "https://discord.com./api/v9/track", b""),
         RequestAction::Drop
      ));
      assert!(matches!(
         on_request_url("GET", "https://discord.com/api/v9/quests/@me", b""),
         RequestAction::Drop
      ));
      assert!(matches!(
         on_request_url(
            "POST",
            "https://discord.com/api/v9/guilds/1/creator-monetization/foo",
            b""
         ),
         RequestAction::Drop
      ));
      assert!(matches!(
         on_request_url("GET", "https://discord.com/api/v9/channels/1/messages", b""),
         RequestAction::Pass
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
         on_request_url("POST", "https://dc-telemetry.net/v1/events", b""),
         RequestAction::Drop
      ));
      assert!(matches!(
         on_request_url("GET", "https://dads.discord.tools/creative", b""),
         RequestAction::Drop
      ));
      assert!(matches!(
         on_request_url(
            "POST",
            "https://discord.com/error-reporting-proxy/envelope",
            b""
         ),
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
      assert_eq!(clean_path("/%54rack"), "/track");
      assert_eq!(clean_path("/Track"), "/track");
      assert_eq!(
         clean_path("/users/@me/%65ntitlements?x=1"),
         "/users/@me/entitlements"
      );
      assert_eq!(clean_path("/guilds/../quests"), "/quests");
   }

   #[test]
   fn response_prefilter_covers_every_http_only_shop_key() {
      for body in [
         br#"{"offers":[]}"#.as_slice(),
         br#"{"announcements":[]}"#.as_slice(),
         br#"{"categories":[]}"#.as_slice(),
         br#"{"products":[]}"#.as_slice(),
         br#"{"items":[]}"#.as_slice(),
         br#"{"skus":[]}"#.as_slice(),
         br#"{"collections":[]}"#.as_slice(),
         br#"{"purchases":[]}"#.as_slice(),
         br#"{"entitlements":[]}"#.as_slice(),
         br#"{"balance":0}"#.as_slice(),
         br#"{"storefront":{"x":1}}"#.as_slice(),
      ] {
         assert!(
            crate::filters::gateway::may_have_declutter(body),
            "{} was skipped",
            String::from_utf8_lossy(body)
         );
      }
   }

   #[test]
   fn marker_free_response_bodies_are_not_parsed() {
      assert!(on_response("/users/@me", 200, br#"{"id":"1","username":"x"}"#).is_none());
      assert!(on_response("/channels/1/messages", 200, br#"{"id":"2"}"#).is_none());
   }

   #[test]
   fn relationship_and_private_channel_responses_lose_server_tags() {
      let relationships = br#"[{"id":"1","type":1,"user":{"id":"2","username":"x","primary_guild":{"tag":"GRLY","badge":"x"}}}]"#;
      let out = on_response("/relationships", 200, relationships).expect("a replacement");
      let value: Value = serde_json::from_slice(&out).unwrap();
      assert!(value[0]["user"]["primary_guild"].is_null());

      let channels = br#"[{"id":"3","type":1,"recipients":[{"id":"4","username":"y","primary_guild":{"tag":"VALT","badge":"x"}}]}]"#;
      let out = on_response("/private-channels", 200, channels).expect("a replacement");
      let value: Value = serde_json::from_slice(&out).unwrap();
      assert!(value[0]["recipients"][0]["primary_guild"].is_null());
   }

   #[test]
   fn guild_channel_responses_mark_active_removed() {
      let body = br#"[{"id":"10","guild_id":"1","type":0,"flags":0},{"id":"11","guild_id":"1","type":2,"name":"voice"}]"#;
      let out = on_response("/guilds/1/channels", 200, body).expect("a replacement");
      let value: Value = serde_json::from_slice(&out).unwrap();
      assert_eq!(value[0]["flags"], 4);
      assert_eq!(value[1]["flags"], 4);
   }

   #[test]
   fn bare_guild_channel_array_marks_active_removed() {
      // The endpoint's channel objects need no `guild_id` for the bare-array
      // path; each entry still gets the flag without touching its other bits.
      let body = br#"[{"id":"10","type":0,"flags":0},{"id":"11","type":2,"flags":2}]"#;
      let out = on_response("/guilds/1/channels", 200, body).expect("a replacement");
      let value: Value = serde_json::from_slice(&out).unwrap();
      assert_eq!(value[0]["flags"], 4);
      assert_eq!(value[1]["flags"], 6);
   }

   #[test]
   fn guild_settings_responses_lose_channel_hoisting() {
      let settings = br#"[{"guild_id":"1","muted":false,"channel_hoisting":true},{"guild_id":"2","muted":true,"channel_hoisting":false}]"#;
      let out = on_response("/users/@me/guilds/settings", 200, settings).expect("a replacement");
      let value: Value = serde_json::from_slice(&out).unwrap();
      assert_eq!(value[0]["channel_hoisting"], false);
      assert_eq!(value[1]["channel_hoisting"], false);
   }

   #[test]
   fn response_filters_only_watch_known_paths() {
      for (method, path) in [
         ("GET", "/quests/@me"),
         ("GET", "/users/@me"),
         ("GET", "/channels"),
         ("GET", "/channels/42/messages"),
         ("POST", "/users/@me/messages/search/tabs"),
         ("PATCH", "/channels/42/messages/1"),
         ("GET", "/relationships"),
         ("GET", "/users/@me/relationships"),
         ("GET", "/private-channels"),
         ("GET", "/users/@me/guilds/settings"),
      ] {
         assert_eq!(response_path(method, path).as_deref(), Some(path));
      }
      assert!(response_path("POST", "/users/@me").is_none());
      assert!(response_path("POST", "/channels/42/attachments").is_none());
      assert_eq!(
         response_path("GET", "/channels/42/messages?limit=50").as_deref(),
         Some("/channels/42/messages"),
      );
   }
}
