//! Session capture, API path helpers and response tracking for the native hooks.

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
   method: String,
   path: String,
}

/// What Discord's own API requests carry, kept in memory only.
#[derive(Clone)]
struct Session {
   base: String,
   headers: Vec<(String, String)>,
}

static SESSION: Mutex<Option<Session>> = Mutex::new(None);
static IN_FLIGHT: LazyLock<Mutex<HashMap<usize, (InFlight, Instant)>>> =
   LazyLock::new(Mutex::default);
static IN_FLIGHT_COUNT: AtomicUsize = AtomicUsize::new(0);

/// `https://host/api/v9` out of an API URL.
pub fn api_base(url: &str) -> Option<&str> {
   let after = url.find("/api/v")? + "/api/v".len();
   let digits = url[after..]
      .find(|char: char| !char.is_ascii_digit())
      .unwrap_or(url.len() - after);
   (url.starts_with("https://") && digits > 0).then(|| &url[..after + digits])
}

/// Relative path under the API base (`https://discord.com/api/v9/foo` -> `/foo`).
pub fn api_path(url: &str) -> Option<&str> {
   let base = api_base(url)?;
   let rest = &url[base.len()..];
   rest.starts_with('/').then_some(rest)
}

/// Keeps the base and session headers of one of Discord's own API requests.
/// Never logs them.
pub fn record_session(url: &str, headers: &[(String, String)]) {
   let Some(base) = api_base(url) else {
      return;
   };
   let headers = headers
      .iter()
      .filter(|(name, _)| {
         !matches!(
            name.to_ascii_lowercase().as_str(),
            "accept-encoding"
               | "connection"
               | "content-length"
               | "content-type"
               | "host"
               | "transfer-encoding"
               | "x-audit-log-reason"
               | "x-context-properties"
         )
      })
      .cloned()
      .collect::<Vec<_>>();
   if !headers
      .iter()
      .any(|(name, _)| name.eq_ignore_ascii_case("authorization"))
   {
      return;
   }
   *SESSION.lock().unwrap_or_else(PoisonError::into_inner) = Some(Session {
      base: base.to_owned(),
      headers,
   });
}

/// The URL and headers of a request to `path`: Discord's session headers, any
/// of them replaced by `headers`.
pub fn session_request(
   path: &str,
   headers: Vec<(String, String)>,
) -> Result<(String, Vec<(String, String)>), String> {
   if !path.starts_with('/') {
      return Err(format!("{path}: not a path under the API base"));
   }
   let Session {
      base,
      headers: mut merged,
   } = SESSION
      .lock()
      .unwrap_or_else(PoisonError::into_inner)
      .clone()
      .ok_or_else(|| "Phoenix has not made an API request yet".to_owned())?;
   merged.retain(|(name, _)| {
      !headers
         .iter()
         .any(|(own, _)| own.eq_ignore_ascii_case(name))
   });
   merged.extend(headers);
   Ok((format!("{base}{path}"), merged))
}

/// Whether any response is being tracked.
pub fn responses_pending() -> bool {
   IN_FLIGHT_COUNT.load(Ordering::Relaxed) > 0
}

/// The filters' tracking record for the response to `method url`, if they want it.
pub fn watch_response(method: &str, url: &str) -> Option<InFlight> {
   let path = api_path(url)?;
   crate::filters::http::wants_response(method, path).then(|| InFlight {
      method: method.to_owned(),
      path: path.to_owned(),
   })
}

/// Holds `in_flight` until [`take_response`] asks for request `id`.
pub fn track_response(id: usize, in_flight: InFlight) {
   let mut tracked = IN_FLIGHT.lock().unwrap_or_else(PoisonError::into_inner);
   if tracked.len() >= 64 {
      tracked.retain(|_, (_, at)| at.elapsed() < Duration::from_secs(60));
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

/// Runs the native response filters and returns the status and body to deliver.
pub fn run_response_hooks(in_flight: InFlight, status: i32, body: Vec<u8>) -> (i32, Vec<u8>) {
   crate::filters::http::on_response(&in_flight.method, &in_flight.path, status, body)
}
