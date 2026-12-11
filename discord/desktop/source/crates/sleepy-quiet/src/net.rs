//! API path helpers and response tracking for the native hooks.

use std::{
   collections::HashMap,
   sync::{LazyLock, Mutex, PoisonError},
   time::{Duration, Instant},
};

/// Outcome of the native request filters.
pub enum RequestAction {
   Pass,
   Drop,
   Replace(Vec<u8>),
}

/// A request whose response the native filters want to see.
pub struct InFlight {
   pub(crate) path: String,
}

static IN_FLIGHT: LazyLock<Mutex<HashMap<usize, (InFlight, Instant)>>> =
   LazyLock::new(Mutex::default);

/// Tracked responses are held long enough for the poll to take them. The cap
/// bounds memory if a cancelled future is never polled again; 256 is well
/// above the few interesting paths that run at once.
const CAP: usize = 256;

/// Discord API hosts whose responses and requests the filters may touch.
const API_HOSTS: [&str; 6] = [
   "discord.com",
   "ptb.discord.com",
   "canary.discord.com",
   "discordapp.com",
   "ptb.discordapp.com",
   "canary.discordapp.com",
];

/// `https://host/api/v9` out of a Discord API URL. The authority must be an
/// exact Discord host, so a third-party URL that contains `/api/v` is left
/// alone.
fn api_base(url: &str) -> Option<&str> {
   const SCHEME: &str = "https://";
   let scheme = url.get(..SCHEME.len())?;
   if !scheme.eq_ignore_ascii_case(SCHEME) {
      return None;
   }
   let rest = &url[SCHEME.len()..];
   let slash = rest.find('/')?;
   let authority = &rest[..slash];
   let host = authority
      .strip_suffix(":443")
      .unwrap_or(authority)
      .trim_end_matches('.');
   if !API_HOSTS
      .iter()
      .any(|allowed| allowed.eq_ignore_ascii_case(host))
   {
      return None;
   }
   let version = rest[slash..].strip_prefix("/api/v")?;
   let digits = version
      .find(|char: char| !char.is_ascii_digit())
      .unwrap_or(version.len());
   if digits == 0 || !version[digits..].starts_with('/') {
      return None;
   }
   Some(&url[..SCHEME.len() + slash + "/api/v".len() + digits])
}

/// Relative path under the API base (`https://discord.com/api/v9/foo` -> `/foo`).
pub fn api_path(url: &str) -> Option<&str> {
   let base = api_base(url)?;
   let rest = &url[base.len()..];
   rest.starts_with('/').then_some(rest)
}

/// The filters' tracking record for the response to `method url`, if they want it.
pub fn watch_response(method: &str, url: &str) -> Option<InFlight> {
   let path = crate::filters::http::response_path(method, api_path(url)?)?;
   Some(InFlight {
      path: path.into_owned(),
   })
}

/// Associates a new future with its filters, clearing any cancelled
/// future's record if the host reuses its address.
pub fn track_response(id: usize, in_flight: Option<InFlight>) {
   let mut tracked = IN_FLIGHT.lock().unwrap_or_else(PoisonError::into_inner);
   tracked.remove(&id);
   if let Some(in_flight) = in_flight {
      if tracked.len() >= CAP {
         tracked.retain(|_, (_, at)| at.elapsed() < Duration::from_secs(60));
      }
      if tracked.len() >= CAP
         && let Some(&oldest) = tracked
            .iter()
            .min_by_key(|(_, (_, at))| *at)
            .map(|(id, _)| id)
      {
         // A response filter must not fail open, so the oldest record gives
         // way to the new request instead of the new request going unwatched.
         tracked.remove(&oldest);
      }
      tracked.insert(id, (in_flight, Instant::now()));
   }
}

/// The filters tracked for request `id`, once its response arrives.
pub fn take_response(id: usize) -> Option<InFlight> {
   let mut tracked = IN_FLIGHT.lock().unwrap_or_else(PoisonError::into_inner);
   tracked.remove(&id).map(|(entry, _)| entry)
}

#[cfg(test)]
mod tests {
   use super::{api_base, take_response, track_response, watch_response};

   #[test]
   fn a_reused_future_address_does_not_keep_the_cancelled_request() {
      let id = 42;
      track_response(
         id,
         watch_response("GET", "https://discord.com/api/v9/users/@me"),
      );
      track_response(id, None);
      assert!(take_response(id).is_none());
      track_response(
         id,
         watch_response(
            "POST",
            "https://discord.com/api/v9/users/@me/messages/search/tabs?limit=50",
         ),
      );
      assert_eq!(
         take_response(id).unwrap().path,
         "/users/@me/messages/search/tabs"
      );
   }

   #[test]
   fn api_base_requires_an_exact_discord_host() {
      assert_eq!(
         api_base("https://discord.com/api/v9/users/@me"),
         Some("https://discord.com/api/v9")
      );
      assert_eq!(
         api_base("https://canary.discord.com:443/api/v10/x"),
         Some("https://canary.discord.com:443/api/v10")
      );
      assert!(api_base("https://evil.example/api/v9/x").is_none());
      assert!(api_base("https://discord.com.evil/api/v9").is_none());
      assert!(api_base("https://user@discord.com/api/v9").is_none());
      assert!(api_base("http://discord.com/api/v9").is_none());
      assert!(api_base("https://discord.com/api/v9evil").is_none());
      assert!(api_base("https://discord.com/api/v/9").is_none());
   }
}
