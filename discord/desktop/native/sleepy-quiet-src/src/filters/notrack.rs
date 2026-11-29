//! Blocks Discord's science, analytics, metrics and crash-reporting routes.

use serde_json::Value;

use crate::{config::Config, net::RequestAction};

const BADGE_EVENTS: &[&str] = &["launch_game", "running_game_heartbeat"];
const STREAM_EVENTS: &[&str] = &[
   "media_session_joined",
   "video_stream_started",
   "video_stream_ended",
];

fn keep_event(event: &Value) -> bool {
   let Some(kind) = event.get("type").and_then(Value::as_str) else {
      return false;
   };
   if BADGE_EVENTS.contains(&kind) {
      return true;
   }
   if !STREAM_EVENTS.contains(&kind) {
      return false;
   }
   let Some(properties) = event.get("properties") else {
      return false;
   };
   properties.get("context").and_then(Value::as_str) == Some("stream")
      && properties.get("participant_type").and_then(Value::as_str) != Some("receiver")
}

fn filter_science(body: &[u8], allow_badges: bool) -> RequestAction {
   let Ok(mut value) = serde_json::from_slice::<Value>(body) else {
      return RequestAction::Drop;
   };
   if let Some(events) = value.as_array_mut() {
      if allow_badges {
         events.retain(keep_event);
      } else {
         events.clear();
      }
      return serde_json::to_vec(&value).map_or(RequestAction::Drop, RequestAction::Replace);
   }
   let Some(object) = value.as_object_mut() else {
      return RequestAction::Drop;
   };
   let Some(events) = object.get_mut("events").and_then(Value::as_array_mut) else {
      return RequestAction::Drop;
   };
   if allow_badges {
      events.retain(keep_event);
   } else {
      events.clear();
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

   if starts("/science") || includes("science") {
      return Some(filter_science(body, allow_badges));
   }
   if starts("/analytics") || starts("/metrics") || starts("/track") || starts("/telemetry") {
      return Some(RequestAction::Drop);
   }
   if includes("analytics") || includes("track") || includes("telemetry") || includes("sentry") {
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
      let Some(RequestAction::Replace(out)) = request("/science", body, &Config::default()) else {
         panic!("expected a replacement");
      };
      assert_eq!(
         serde_json::from_slice::<Value>(&out).unwrap()["events"],
         serde_json::json!([])
      );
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
      let Some(RequestAction::Replace(out)) = request("/science", body, &config) else {
         panic!("expected a replacement");
      };
      assert_eq!(
         serde_json::from_slice::<Value>(&out).unwrap()["events"],
         serde_json::json!([])
      );
   }
}
