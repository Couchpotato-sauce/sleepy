//! Gateway filters: ClearURLs, silenced users and blocked stickers.
//!
//! Phoenix gives each gateway event's JSON to the handler in its event
//! registry. The patcher wrote that table's anchor into the `sigs` block, so
//! the constructor can hook the table before the first event and answer
//! `Drop` or `Replace` from the store thread.

use hook::{
    info,
    module::Module,
    registry::{self, Action, Sink},
    warn,
};
use std::{
    borrow::Cow,
    collections::HashSet,
    sync::{LazyLock, Mutex, PoisonError},
};

use serde_json::Value;

use crate::{CONFIG, Config};

pub fn install() {
    let Some(cfg) = sigs::get() else {
        warn!("quiet: libplg has no sigs config; gateway filters off");
        return;
    };
    let Some(host) = Module::find("liblibdiscord_wasm_host.so") else {
        warn!("quiet: host library not loaded; gateway filters off");
        return;
    };
    if host.build_id() != Some(cfg.build_id.as_slice()) {
        warn!("quiet: host library is not the build this APK was patched for; gateway filters off");
        return;
    }
    let Some(anchor) = host.base.checked_add(cfg.registry_anchor as usize) else {
        warn!("quiet: gateway anchor overflows the host address space");
        return;
    };
    // SAFETY: the host build id matched the patched build, and the config
    // anchor is the registry table the patcher verified for that build.
    let n = unsafe { registry::install(&host, anchor) };
    if n == 0 {
        warn!("quiet: gateway registry not found; filters off");
        return;
    }
    let names = registry::names();
    let slots = |name: &str| {
        names
            .iter()
            .position(|event| event == name)
            .into_iter()
            .collect::<Vec<_>>()
    };
    let create = slots("MESSAGE_CREATE");
    let update = slots("MESSAGE_UPDATE");
    let mut ready = slots("READY");
    ready.extend(slots("READY_SUPPLEMENTAL"));
    let relationship = slots("RELATIONSHIP_ADD");
    let filtered = create.len() + update.len();
    registry::set_sink(Box::new(Filters {
        create,
        update,
        ready,
        relationship,
    }));
    for name in [
        "MESSAGE_CREATE",
        "MESSAGE_UPDATE",
        "READY",
        "READY_SUPPLEMENTAL",
        "RELATIONSHIP_ADD",
    ] {
        if !registry::listen(name, 0, 1) {
            warn!("quiet: {name} is not in this build's registry");
        }
    }
    info!("quiet: {n} gateway events hooked; {filtered} message slots filtered");
}

struct Filters {
    create: Vec<usize>,
    update: Vec<usize>,
    ready: Vec<usize>,
    relationship: Vec<usize>,
}

static FRIENDS: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);

fn remember_relationship(value: &Value) {
    let Some(other) = value
        .get("user_id")
        .and_then(Value::as_str)
        .or_else(|| value.get("id").and_then(Value::as_str))
        .or_else(|| {
            value
                .get("user")
                .and_then(|user| user.get("id"))
                .and_then(Value::as_str)
        })
    else {
        return;
    };
    let kind = value.get("type").and_then(Value::as_u64).unwrap_or_default();
    let mut friends = FRIENDS.lock().unwrap_or_else(PoisonError::into_inner);
    if kind == 1 {
        friends.insert(other.to_owned());
    } else {
        friends.remove(other);
    }
}

fn remember_ready(value: &Value) {
    if let Some(entries) = value.get("relationships").and_then(Value::as_array) {
        for entry in entries {
            remember_relationship(entry);
        }
    }
}

fn is_friend(id: &str) -> bool {
    FRIENDS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .contains(id)
}

impl Sink for Filters {
    fn sync(&self, slot: usize, data: &[u8]) -> Action {
        let Some(config) = CONFIG.get() else {
            return Action::Pass;
        };
        if self.create.contains(&slot) {
            filter_message(data, config, true)
        } else if self.update.contains(&slot) {
            filter_message(data, config, false)
        } else if self.ready.contains(&slot) {
            if let Ok(value) = serde_json::from_slice::<Value>(data) {
                remember_ready(&value);
            }
            Action::Pass
        } else if self.relationship.contains(&slot) {
            if let Ok(value) = serde_json::from_slice::<Value>(data) {
                remember_relationship(&value);
            }
            Action::Pass
        } else {
            Action::Pass
        }
    }

    fn observe(&self, _slot: usize, _data: &[u8]) {}
}

fn filter_message(data: &[u8], config: &Config, is_create: bool) -> Action {
    let Ok(mut value) = serde_json::from_slice::<Value>(data) else {
        return Action::Pass;
    };
    let changed = {
        let Some(object) = value.as_object_mut() else {
            return Action::Pass;
        };
        let author = object
            .get("author")
            .and_then(|author| author.get("id"))
            .and_then(Value::as_str);
        if author.is_some_and(|id| config.silenced.contains(id)) {
            return Action::Drop;
        }
        let mut changed = false;
        if config.hide_profile_decorations {
            changed |= strip_fields(
                object,
                &[
                    "avatar_decoration_data",
                    "collectibles",
                    "nameplate",
                    "profile_effect",
                    "theme_colors",
                    "profile_frame",
                    "display_name_styles",
                ],
                0,
            );
        }
        if config.hide_server_tags {
            changed |= strip_fields(
                object,
                &[
                    "primary_guild",
                    "guild_tag",
                    "clan_tag",
                    "clan_tag_update",
                ],
                0,
            );
        }
        if config.clear_urls {
            if let Some(Value::String(content)) = object.get_mut("content") {
                let clean = clean_text(content);
                if clean.as_ref() != content.as_str() {
                    *content = clean.into_owned();
                    changed = true;
                }
            }
            if let Some(Value::Array(embeds)) = object.get_mut("embeds") {
                for embed in embeds {
                    changed |= clean_urls(embed);
                }
            }
        }
        if !config.blocked_stickers.is_empty() {
            if let Some(Value::Array(stickers)) = object.get_mut("sticker_items") {
                let before = stickers.len();
                stickers.retain(|sticker| {
                    sticker
                        .get("id")
                        .and_then(Value::as_str)
                        .is_none_or(|id| !config.blocked_stickers.contains(id))
                });
                changed |= stickers.len() != before;
                if stickers.is_empty()
                    && object
                        .get("content")
                        .and_then(Value::as_str)
                        .is_none_or(str::is_empty)
                    && object
                        .get("attachments")
                        .and_then(Value::as_array)
                        .is_none_or(Vec::is_empty)
                    && object
                        .get("embeds")
                        .and_then(Value::as_array)
                        .is_none_or(Vec::is_empty)
                {
                    return Action::Drop;
                }
            }
        }
        changed
    };
    if is_create {
        maybe_toast(&value, config);
    }
    if !changed {
        return Action::Pass;
    }
    serde_json::to_vec(&value).map_or(Action::Pass, Action::Replace)
}

/// Shows an Android toast for a new direct or group message.
///
/// Friend-server messages need the relationship store, which the minimal sink
/// does not read, so they stay silent. Own messages carry a `nonce` and bot
/// messages are skipped, like the desktop port.
fn strip_fields(object: &mut serde_json::Map<String, Value>, keys: &[&str], depth: u8) -> bool {
    if depth > 6 {
        return false;
    }
    let mut changed = false;
    for key in keys {
        changed |= object.remove(*key).is_some();
    }
    for value in object.values_mut() {
        match value {
            Value::Object(child) => changed |= strip_fields(child, keys, depth + 1),
            Value::Array(items) => {
                for item in items {
                    if let Value::Object(child) = item {
                        changed |= strip_fields(child, keys, depth + 1);
                    }
                }
            }
            _ => {}
        }
    }
    changed
}

fn maybe_toast(value: &Value, config: &Config) {
    if !config.toast_messages || !hook::jni::ui_ready() {
        return;
    }
    let Some(object) = value.as_object() else {
        return;
    };
    if object
        .get("nonce")
        .is_some_and(|nonce| !nonce.is_null())
    {
        return;
    }
    let Some(author) = object.get("author") else {
        return;
    };
    if author.get("bot").and_then(Value::as_bool) == Some(true) {
        return;
    }
    let author_id = author
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if object
        .get("guild_id")
        .is_some_and(|guild| !guild.is_null())
        && (!config.toast_friend_servers || !is_friend(author_id))
    {
        return;
    }
    let name = author
        .get("global_name")
        .and_then(Value::as_str)
        .or_else(|| author.get("username").and_then(Value::as_str))
        .unwrap_or("Someone");
    let content = object
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let body = if content.is_empty() {
        if object
            .get("attachments")
            .and_then(Value::as_array)
            .is_some_and(|items| !items.is_empty())
        {
            "[attachment]"
        } else if object
            .get("sticker_items")
            .and_then(Value::as_array)
            .is_some_and(|items| !items.is_empty())
        {
            "[sticker]"
        } else {
            "[message]"
        }
    } else {
        content
    };
    let body = if body.chars().count() > 120 {
        let mut clipped = body.chars().take(119).collect::<String>();
        clipped.push('…');
        clipped
    } else {
        body.to_owned()
    };
    let text = format!("{name}: {body}");
    if let Err(err) = hook::jni::toast(&text, false) {
        info!("quiet: toast failed: {err}");
    }
}

/// Cleans every `url`-shaped string in an embed object, including the nested
/// thumbnail, image, video, author, provider and footer objects.
fn clean_urls(value: &mut Value) -> bool {
    match value {
        Value::Object(object) => {
            let mut changed = false;
            for (key, child) in object {
                if key.ends_with("url") {
                    if let Value::String(url) = child {
                        let clean = clean_url(url);
                        if clean.as_ref() != url.as_str() {
                            *url = clean.into_owned();
                            changed = true;
                        }
                        continue;
                    }
                }
                changed |= clean_urls(child);
            }
            changed
        }
        Value::Array(items) => {
            let mut changed = false;
            for item in items {
                changed |= clean_urls(item);
            }
            changed
        }
        _ => false,
    }
}

/// Cleans the links in a message body and leaves the rest of the text alone.
fn clean_text(text: &str) -> Cow<'_, str> {
    if !text.contains("http") {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = find_url(rest) {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        let end = tail
            .find(|c: char| {
                c.is_whitespace() || matches!(c, '>' | ')' | ']' | '"' | '\'' | '`')
            })
            .unwrap_or(tail.len());
        let (url, punctuation) = split_punctuation(&tail[..end]);
        out.push_str(&clean_url(url));
        out.push_str(punctuation);
        rest = &tail[end..];
    }
    out.push_str(rest);
    if out == text {
        Cow::Borrowed(text)
    } else {
        Cow::Owned(out)
    }
}

fn find_url(text: &str) -> Option<usize> {
    let mut found = None;
    for scheme in ["http://", "https://"] {
        let mut from = 0;
        while let Some(at) = text[from..].find(scheme) {
            let at = from + at;
            let boundary = at == 0
                || !text[..at]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_alphanumeric());
            if boundary {
                found = Some(found.map_or(at, |current: usize| current.min(at)));
                break;
            }
            from = at + scheme.len();
        }
    }
    found
}

fn split_punctuation(url: &str) -> (&str, &str) {
    let mut end = url.len();
    while let Some((at, _)) = url[..end].char_indices().next_back() {
        if matches!(url.as_bytes()[at], b'.' | b',' | b'!' | b'?' | b';' | b':') {
            end = at;
        } else {
            break;
        }
    }
    url.split_at(end)
}

fn clean_url(url: &str) -> Cow<'_, str> {
    let Some((base, query)) = url.split_once('?') else {
        return Cow::Borrowed(url);
    };
    let (query, fragment) = query
        .split_once('#')
        .map_or((query, ""), |(query, fragment)| (query, fragment));
    let host = base
        .split_once("://")
        .map_or("", |(_, rest)| rest.split('/').next().unwrap_or_default())
        .to_ascii_lowercase();
    let mut removed = false;
    let kept = query
        .split('&')
        .filter(|pair| {
            let key = pair
                .split('=')
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase();
            let keep = !is_tracking(&key, &host);
            if !keep {
                removed = true;
            }
            keep
        })
        .collect::<Vec<_>>();
    if !removed && fragment.is_empty() {
        return Cow::Borrowed(url);
    }
    let mut clean = base.to_owned();
    if !kept.is_empty() {
        clean.push('?');
        clean.push_str(&kept.join("&"));
    }
    if !fragment.is_empty() {
        clean.push('#');
        clean.push_str(fragment);
    }
    Cow::Owned(clean)
}

fn is_tracking(key: &str, host: &str) -> bool {
    if key.starts_with("utm_") {
        return true;
    }
    if matches!(
        key,
        "fbclid"
            | "gclid"
            | "dclid"
            | "gbraid"
            | "wbraid"
            | "msclkid"
            | "igshid"
            | "twclid"
            | "ttclid"
            | "yclid"
            | "srsltid"
            | "mc_cid"
            | "mc_eid"
            | "_hsenc"
            | "_hsmi"
            | "vero_id"
            | "oly_anon_id"
            | "oly_enc_id"
            | "wickedid"
            | "rb_clickid"
    ) {
        return true;
    }
    // `si`, `ref` and `source` are ordinary query keys on most sites; only
    // drop them where they are share-tracking parameters.
    matches!(key, "si" | "ref" | "ref_src" | "source")
        && (host == "youtu.be"
            || host.ends_with("youtube.com")
            || host.ends_with("instagram.com"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> Config {
        Config {
            clear_urls: true,
            ..Config::default()
        }
    }

    #[test]
    fn clears_tracking_parameters() {
        assert_eq!(
            clean_text("see https://example.com/a?utm_source=x&id=1 now"),
            "see https://example.com/a?id=1 now"
        );
        assert_eq!(
            clean_text("https://youtu.be/abc?si=share&t=4"),
            "https://youtu.be/abc?t=4"
        );
        assert_eq!(clean_text("no links"), "no links");
    }

    #[test]
    fn keeps_punctuation_outside_the_url() {
        assert_eq!(
            clean_text("link (https://example.com/a?utm_medium=mail)."),
            "link (https://example.com/a)."
        );
    }

    #[test]
    fn strips_decorations_and_server_tags() {
        let mut value = serde_json::json!({
            "author": {
                "id": "1",
                "avatar_decoration_data": {"asset": "x"},
                "primary_guild": {"tag": "x"},
                "guild_tag": "x"
            },
            "member": {"user": {"collectibles": {"nameplate": {}}}},
            "keep": true
        });
        let object = value.as_object_mut().unwrap();
        assert!(strip_fields(
            object,
            &["avatar_decoration_data", "collectibles", "primary_guild", "guild_tag"],
            0
        ));
        assert!(value["author"].get("avatar_decoration_data").is_none());
        assert!(value["author"].get("primary_guild").is_none());
        assert!(value["author"].get("guild_tag").is_none());
        assert!(value["member"]["user"].get("collectibles").is_none());
        assert_eq!(value["keep"], true);
    }

    #[test]
    fn drops_a_silenced_author() {
        let mut config = config();
        config.silenced.insert("123456789012345678".to_owned());
        let message = br#"{"author":{"id":"123456789012345678"},"content":"hi"}"#;
        assert!(matches!(filter_message(message, &config, false), Action::Drop));
    }

    #[test]
    fn removes_a_blocked_sticker() {
        let mut config = config();
        config.blocked_stickers.insert("999".to_owned());
        let message = br#"{"author":{"id":"1"},"content":"text","sticker_items":[{"id":"999"},{"id":"5"}]}"#;
        match filter_message(message, &config, false) {
            Action::Replace(bytes) => {
                let value: Value = serde_json::from_slice(&bytes).unwrap();
                let stickers = value["sticker_items"].as_array().unwrap();
                assert_eq!(stickers.len(), 1);
                assert_eq!(stickers[0]["id"], "5");
            }
            _ => panic!("expected a replacement"),
        }
    }

    #[test]
    fn drops_a_message_that_only_held_a_blocked_sticker() {
        let mut config = config();
        config.blocked_stickers.insert("999".to_owned());
        let message = br#"{"author":{"id":"1"},"content":"","sticker_items":[{"id":"999"}]}"#;
        assert!(matches!(filter_message(message, &config, false), Action::Drop));
    }

    #[test]
    fn ignores_malformed_json() {
        assert!(matches!(
            filter_message(b"not json", &config(), false),
            Action::Pass
        ));
    }
}
