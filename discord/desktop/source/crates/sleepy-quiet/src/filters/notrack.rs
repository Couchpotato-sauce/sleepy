//! Blocks Discord's science, analytics, metrics and crash-reporting routes.

use serde_json::Value;

use crate::{config::Config, net::RequestAction};

const BADGE_EVENTS: &str = packed!("launch_game", "running_game_heartbeat");
const STREAM_EVENTS: &str = packed!(
   "media_session_joined",
   "video_stream_started",
   "video_stream_ended",
);

fn event_is_in(events: &str, event: &str) -> bool {
   events.split_terminator('\n').any(|known| known == event)
}

fn keep_event(event: &Value) -> bool {
   let Some(kind) = event.get("type").and_then(Value::as_str) else {
      return false;
   };
   if event_is_in(BADGE_EVENTS, kind) {
      return true;
   }
   if !event_is_in(STREAM_EVENTS, kind) {
      return false;
   }
   let Some(properties) = event.get("properties") else {
      return false;
   };
   properties.get("context").and_then(Value::as_str) == Some("stream")
      && properties.get("participant_type").and_then(Value::as_str) != Some("receiver")
}

fn filter_science(body: &[u8], allow_badges: bool) -> RequestAction {
   // With badge tracking off the whole science request is dropped, so there
   // is nothing to parse. This is the default and the common case.
   if !allow_badges {
      return RequestAction::Drop;
   }
   let Ok(mut value) = serde_json::from_slice::<Value>(body) else {
      return RequestAction::Drop;
   };
   if let Some(events) = value.as_array_mut() {
      events.retain(keep_event);
      if events.is_empty() {
         return RequestAction::Drop;
      }
      return serde_json::to_vec(&value).map_or(RequestAction::Drop, RequestAction::Replace);
   }
   let Some(object) = value.as_object_mut() else {
      return RequestAction::Drop;
   };
   let Some(events) = object.get_mut("events").and_then(Value::as_array_mut) else {
      return RequestAction::Drop;
   };
   events.retain(keep_event);
   if events.is_empty() {
      return RequestAction::Drop;
   }
   serde_json::to_vec(&value).map_or(RequestAction::Drop, RequestAction::Replace)
}

/// The `NoTrack` request filters, if this request matches one.
pub fn request(path: &str, body: &[u8], config: &Config) -> Option<RequestAction> {
   if !config.notrack.disable_analytics {
      return None;
   }
   let allow_badges = config.notrack.allow_badge_tracking;
   let starts = |prefix: &str| path.starts_with(prefix);
   let includes = |needle: &str| path.contains(needle);

   if starts("/science") {
      return Some(filter_science(body, allow_badges));
   }
   if starts("/analytics") || starts("/metrics") || starts("/track") || starts("/telemetry") {
      return Some(RequestAction::Drop);
   }
   // Keep the contains checks for the unambiguous names. "track" and
   // "science" appear inside ordinary words (soundtrack), so they are
   // anchored to the start of the API path above.
   if includes("analytics") || includes("telemetry") || includes("sentry") {
      return Some(RequestAction::Drop);
   }
   if includes("metrics") {
      return Some(RequestAction::Replace(b"{}".to_vec()));
   }
   None
}

#[cfg(test)]
mod tests {
   use super::*;

   fn config() -> Config {
      let mut config = Config::default();
      config.notrack.allow_badge_tracking = true;
      config
   }

   #[test]
   fn drops_analytics() {
      assert!(matches!(
         request("/analytics/events", b"{}", &config()),
         Some(RequestAction::Drop)
      ));
   }

   #[test]
   fn badge_events_are_off_by_default() {
      let body = br#"{"events":[{"type":"launch_game"}]}"#;
      assert!(matches!(
         request("/science", body, &Config::default()),
         Some(RequestAction::Drop)
      ));
   }

   #[test]
   fn keeps_badge_events_only() {
      let body = br#"{"events":[{"type":"launch_game"},{"type":"click"},{"type":"video_stream_started","properties":{"context":"stream","participant_type":"broadcaster"}},{"type":"video_stream_started","properties":{"context":"stream","participant_type":"receiver"}}]}"#;
      let Some(RequestAction::Replace(out)) = request("/science", body, &config()) else {
         panic!("expected a replacement");
      };
      let value: Value = serde_json::from_slice(&out).unwrap();
      let events = value["events"].as_array().unwrap();
      assert_eq!(events.len(), 2);
      assert_eq!(events[0]["type"], "launch_game");
      assert_eq!(events[1]["type"], "video_stream_started");
   }

   #[test]
   fn can_turn_badge_events_off() {
      let mut config = config();
      config.notrack.allow_badge_tracking = false;
      let body = br#"{"events":[{"type":"launch_game"}]}"#;
      assert!(matches!(
         request("/science", body, &config),
         Some(RequestAction::Drop)
      ));
   }
}
