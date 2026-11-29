//! API path helpers and response tracking for the native hooks.

use std::{
   collections::HashMap,
   sync::{
      LazyLock, Mutex, PoisonError,
      atomic::{AtomicUsize, Ordering},
   },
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
static IN_FLIGHT_COUNT: AtomicUsize = AtomicUsize::new(0);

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
pub fn api_base(url: &str) -> Option<&str> {
   let rest = url.strip_prefix("https://")?;
   let slash = rest.find('/')?;
   let authority = rest[..slash].to_ascii_lowercase();
   if authority.contains('@') {
      return None;
   }
   let host = authority.strip_suffix(":443").unwrap_or(&authority);
   if !API_HOSTS.contains(&host) {
      return None;
   }
   let version = rest[slash..].strip_prefix("/api/v")?;
   let digits = version
      .find(|char: char| !char.is_ascii_digit())
      .unwrap_or(version.len());
   if digits == 0 || !version[digits..].starts_with('/') {
      return None;
   }
   Some(&url[.."https://".len() + slash + "/api/v".len() + digits])
}

/// Relative path under the API base (`https://discord.com/api/v9/foo` -> `/foo`).
pub fn api_path(url: &str) -> Option<&str> {
   let base = api_base(url)?;
   let rest = &url[base.len()..];
   rest.starts_with('/').then_some(rest)
}

/// Whether any response is being tracked.
pub fn responses_pending() -> bool {
   IN_FLIGHT_COUNT.load(Ordering::Relaxed) > 0
}

/// The filters' tracking record for the response to `method url`, if they want it.
pub fn watch_response(method: &str, url: &str) -> Option<InFlight> {
   let path = api_path(url)?;
   crate::filters::http::wants_response(method, path).then(|| InFlight {
      path: path.to_owned(),
   })
}

/// Holds `in_flight` until [`take_response`] asks for request `id`.
pub fn track_response(id: usize, in_flight: InFlight) {
   let mut tracked = IN_FLIGHT.lock().unwrap_or_else(PoisonError::into_inner);
   if tracked.len() >= 64 {
      tracked.retain(|_, (_, at)| at.elapsed() < Duration::from_secs(60));
      if tracked.len() >= 64 {
         return;
      }
   }
   tracked.insert(id, (in_flight, Instant::now()));
   IN_FLIGHT_COUNT.store(tracked.len(), Ordering::Relaxed);
}

/// The filters tracked for request `id`, once its response arrives.
pub fn take_response(id: usize) -> Option<InFlight> {
   if !responses_pending() {
      return None;
   }
   let mut tracked = IN_FLIGHT.lock().unwrap_or_else(PoisonError::into_inner);
   let in_flight = tracked.remove(&id).map(|(entry, _)| entry);
   IN_FLIGHT_COUNT.store(tracked.len(), Ordering::Relaxed);
   in_flight
}

#[cfg(test)]
mod tests {
   use super::api_base;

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
