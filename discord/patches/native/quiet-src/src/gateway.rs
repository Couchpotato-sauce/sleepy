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
use std::borrow::Cow;

use serde_json::Value;
use std::panic::{AssertUnwindSafe, catch_unwind};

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
    if cfg.registry_anchor == 0 {
        warn!("quiet: no gateway anchor in this build; gateway filters off");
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
    let filtered = create.len() + update.len();
    let cosmetic_deltas = ["USER_UPDATE", "GUILD_MEMBER_UPDATE"]
        .into_iter()
        .flat_map(slots)
        .collect();
    // Cosmetics and guild tags also arrive outside messages: member lists,
    // guild, presence and voice events. Only events this build's registry
    // has are hooked; a missing name is normal across versions.
    let mut cosmetic = Vec::new();
    for name in COSMETIC_EVENTS {
        if let Some(slot) = names.iter().position(|event| event == name) {
            if !create.contains(&slot) && !update.contains(&slot) {
                cosmetic.push(slot);
            }
            if !registry::listen(name, 0, 1) {
                warn!("quiet: {name} is not in this build's registry");
            }
        }
    }
    // Message events are not cosmetic events, but they need their own listen
    // count or w_any never calls the sink for them.
    for name in ["MESSAGE_CREATE", "MESSAGE_UPDATE"] {
        if !registry::listen(name, 0, 1) {
            warn!("quiet: {name} is not in this build's registry");
        }
    }
    info!(
        "quiet: {n} gateway events hooked; {filtered} message slots, \
         {} cosmetic slots filtered",
        cosmetic.len()
    );
    registry::set_sink(Box::new(Filters {
        create,
        update,
        cosmetic,
        cosmetic_deltas,
    }));
}

/// Events that can carry decoration or guild-tag fields outside messages.
const COSMETIC_EVENTS: &[&str] = &[
    "READY",
    "READY_SUPPLEMENTAL",
    "GUILD_CREATE",
    "GUILD_UPDATE",
    "INITIAL_GUILD",
    "GUILD_MEMBER_ADD",
    "GUILD_MEMBER_UPDATE",
    "GUILD_MEMBERS_CHUNK",
    "GUILD_MEMBER_LIST_UPDATE",
    "GUILD_MEMBER_PROFILE_UPDATE",
    "PRESENCE_UPDATE",
    "PRESENCES_REPLACE",
    "PASSIVE_UPDATE_V1",
    "PASSIVE_UPDATE_V2",
    "PASSIVE_UPDATE_V3",
    "THREAD_CREATE",
    "THREAD_UPDATE",
    "THREAD_LIST_SYNC",
    "THREAD_MEMBERS_UPDATE",
    "VOICE_STATE_UPDATE",
    "RELATIONSHIP_ADD",
    "RELATIONSHIP_UPDATE",
    "RELATIONSHIP_SYNC",
    "MESSAGE_REACTION_ADD",
    "CHANNEL_CREATE",
    "CHANNEL_UPDATE",
    "CHANNEL_RECIPIENT_ADD",
    "CHANNEL_RECIPIENT_REMOVE",
    "CALL_CREATE",
    "CALL_UPDATE",
    "STAGE_INSTANCE_CREATE",
    "STAGE_INSTANCE_UPDATE",
    "SESSIONS_REPLACE",
    "USER_UPDATE",
    "USER_PROFILE_UPDATE",
];

struct Filters {
    create: Vec<usize>,
    update: Vec<usize>,
    cosmetic: Vec<usize>,
    cosmetic_deltas: Vec<usize>,
}

/// A gateway payload larger than this is forwarded without parsing; a
/// malformed server payload must not make the bridge allocate without bound.
const MAX_GATEWAY_BODY: usize = 16 << 20;

impl Filters {
    fn sync_inner(&self, slot: usize, data: &[u8]) -> Action {
        let Some(config) = CONFIG.get() else {
            return Action::Pass;
        };
        if data.len() > MAX_GATEWAY_BODY {
            return Action::Pass;
        }
        if self.create.contains(&slot) || self.update.contains(&slot) {
            filter_message(data, config, self.update.contains(&slot))
        } else if self.cosmetic.contains(&slot) {
            filter_event(data, config, self.cosmetic_deltas.contains(&slot))
        } else {
            Action::Pass
        }
    }
}

impl Sink for Filters {
    fn sync(&self, slot: usize, data: &[u8]) -> Action {
        // This runs inside the host's extern "C" handler; a panic must not
        // unwind across that boundary. Forward the frame unfiltered on panic.
        match catch_unwind(AssertUnwindSafe(|| self.sync_inner(slot, data))) {
            Ok(action) => action,
            Err(_) => {
                warn!("quiet: gateway filter panicked; frame forwarded");
                Action::Pass
            }
        }
    }

    fn observe(&self, _slot: usize, _data: &[u8]) {}
}

fn filter_message(data: &[u8], config: &Config, delta: bool) -> Action {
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
        if config.hide_profile_decorations || config.hide_server_tags {
            changed |= strip_cosmetics(object, config, delta, 0);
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
                    changed |= clean_urls(embed, 0);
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
    if !changed {
        return Action::Pass;
    }
    serde_json::to_vec(&value).map_or(Action::Pass, Action::Replace)
}

const DECORATION_KEYS: &[&str] = &[
    "avatar_decoration",
    "avatar_decoration_id",
    "avatar_decoration_sku_id",
    "avatar_decoration_data",
    "avatar_decorations",
    "collectible",
    "collectibles",
    "nameplate",
    "nameplates",
    "nameplate_id",
    "nameplate_sku_id",
    "profile_effect",
    "profile_effects",
    "profile_effect_id",
    "profile_effect_sku_id",
    "theme_colors",
    "profile_frame",
    "profile_frames",
    "profile_frame_id",
    "profile_frame_sku_id",
    "display_name_styles",
];
const SERVER_TAG_KEYS: &[&str] = &[
    "primary_guild",
    "server_tag",
    "guild_tag",
    "clan_tag",
    "clan_tag_update",
];

/// Strips cosmetics and guild tags from a non-message event. The raw bytes
/// are checked for a marker first: member-list, presence and voice events
/// arrive constantly, and most of them carry none of these fields, so the
/// JSON parse only runs when there is something to remove.
fn filter_event(data: &[u8], config: &Config, delta: bool) -> Action {
    if !config.hide_profile_decorations
        && !config.hide_server_tags
        && !config.server_boost
        && !config.declutter_ui
    {
        return Action::Pass;
    }
    if !may_have_cosmetics(data) {
        return Action::Pass;
    }
    let Ok(mut value) = serde_json::from_slice::<Value>(data) else {
        return Action::Pass;
    };
    let mut changed = false;
    if config.hide_profile_decorations || config.hide_server_tags {
        changed |= strip_cosmetics_in_value(&mut value, config, delta, 0);
    }
    if config.server_boost {
        changed |= neutralize_boost(&mut value, 0);
    }
    if config.declutter_ui {
        changed |= strip_shop_features(&mut value, 0);
    }
    if !changed {
        return Action::Pass;
    }
    serde_json::to_vec(&value).map_or(Action::Pass, Action::Replace)
}

fn may_have_cosmetics(data: &[u8]) -> bool {
    const MARKERS: &[&[u8]] = &[
        b"decoration",
        b"collectible",
        b"nameplate",
        b"display_name_styles",
        b"profile_effect",
        b"theme_colors",
        b"profile_frame",
        b"primary_guild",
        b"server_tag",
        b"guild_tag",
        b"clan_tag",
        b"\"clan\"",
        b"premium_",
        b"GUILD_BOOST",
        b"TIERLESS_BOOST",
        b"boost_goal",
        b"ROLE_SUBSCRIPTION",
        b"GUILD_PRODUCTS",
        b"CREATOR_STORE",
        b"CREATOR_MONETIZATION",
    ];
    MARKERS
        .iter()
        .any(|needle| memchr::memmem::find(data, needle).is_some())
}

/// The guild's boost state, set to what an unboosted server reports, and the
/// boost-only fields removed. The client renders the boost goal banner and the
/// boost rows from this data, so the surface is gone even when an id matcher
/// misses a new row.
fn neutralize_boost(value: &mut Value, depth: u8) -> bool {
    if depth > 8 {
        return false;
    }
    let mut changed = false;
    match value {
        Value::Object(object) => {
            for (key, zero) in [
                ("premium_tier", Value::from(0)),
                ("premium_subscription_count", Value::from(0)),
                ("premium_progress_bar_enabled", Value::from(false)),
                ("premium_guild_since", Value::Null),
            ] {
                if let Some(slot) = object.get_mut(key) {
                    if *slot != zero {
                        *slot = zero;
                        changed = true;
                    }
                }
            }
            for key in [
                "premium_guild_badge",
                "premium_guild_badge_asset",
                "premium_guild_badge_sku",
                "boost_goal",
            ] {
                changed |= object.remove(key).is_some();
            }
            if let Some(Value::Array(features)) = object.get_mut("features") {
                let before = features.len();
                features.retain(|feature| {
                    feature.as_str().is_none_or(|name| {
                        !BOOST_FEATURES
                            .iter()
                            .any(|boost| name.eq_ignore_ascii_case(boost))
                    })
                });
                changed |= features.len() != before;
            }
            for child in object.values_mut() {
                changed |= neutralize_boost(child, depth + 1);
            }
        }
        Value::Array(items) => {
            for item in items {
                changed |= neutralize_boost(item, depth + 1);
            }
        }
        _ => {}
    }
    changed
}

/// Removes the features that make the client advertise the shop, Server
/// Subscriptions and creator monetization entries (the rows next to Browse
/// Channels). Same list as the desktop loader's `SHOP_FEATURES`.
fn strip_shop_features(value: &mut Value, depth: u8) -> bool {
    if depth > 8 {
        return false;
    }
    let mut changed = false;
    match value {
        Value::Object(object) => {
            if let Some(Value::Array(features)) = object.get_mut("features") {
                let before = features.len();
                features.retain(|feature| {
                    feature.as_str().is_none_or(|name| {
                        !SHOP_FEATURES
                            .iter()
                            .any(|shop| name.eq_ignore_ascii_case(shop))
                    })
                });
                changed |= features.len() != before;
            }
            for child in object.values_mut() {
                changed |= strip_shop_features(child, depth + 1);
            }
        }
        Value::Array(items) => {
            for item in items {
                changed |= strip_shop_features(item, depth + 1);
            }
        }
        _ => {}
    }
    changed
}

const SHOP_FEATURES: &[&str] = &[
    "GUILD_PRODUCTS",
    "GUILD_SHOP",
    "SERVER_SHOP",
    "CREATOR_STORE_PAGE",
    "ROLE_SUBSCRIPTIONS_ENABLED",
    "ROLE_SUBSCRIPTIONS_AVAILABLE_FOR_PURCHASE",
    "CREATOR_MONETIZATION",
    "CREATOR_MONETIZATION_ENABLED",
];

const BOOST_FEATURES: &[&str] = &[
    "TIERLESS_BOOSTING",
    "TIERLESS_BOOSTING_SYSTEM_MESSAGE",
    "GUILD_BOOSTING",
    "GUILD_BOOSTS",
];

fn is_clan_tag_value(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Object(obj) => {
            obj.is_empty()
                || obj.contains_key("tag")
                || obj.contains_key("identity_guild_id")
                || obj.contains_key("identity_enabled")
                || obj.contains_key("badge")
        }
        _ => false,
    }
}

fn strip_cosmetics_in_value(value: &mut Value, config: &Config, delta: bool, depth: u8) -> bool {
    if depth > 16 {
        return false;
    }
    match value {
        Value::Object(object) => strip_cosmetics(object, config, delta, depth),
        Value::Array(items) => {
            let mut changed = false;
            for item in items {
                changed |= strip_cosmetics_in_value(item, config, delta, depth + 1);
            }
            changed
        }
        _ => false,
    }
}

fn strip_cosmetics(
    object: &mut serde_json::Map<String, Value>,
    config: &Config,
    delta: bool,
    depth: u8,
) -> bool {
    let mut changed = false;
    let has_clan_tag = config.hide_server_tags && object.get("clan").is_some_and(is_clan_tag_value);
    let mut clear = |key| {
        // Missing optional fields in a user/member delta can mean "keep the
        // old value". Emit null for the nullable models, but never invent a
        // field or clear any field in an unrelated update without a match.
        if delta && matches!(key, "primary_guild" | "avatar_decoration_data" | "collectibles"
            | "display_name_styles" | "clan")
        {
            if let Some(value) = object.get_mut(key).filter(|v| !v.is_null()) {
                *value = Value::Null;
                changed = true;
            }
        } else {
            changed |= object.remove(key).is_some();
        }
    };
    if config.hide_profile_decorations {
        for &key in DECORATION_KEYS {
            clear(key);
        }
    }
    if config.hide_server_tags {
        for &key in SERVER_TAG_KEYS {
            clear(key);
        }
        if has_clan_tag {
            clear("clan");
        }
    }
    for value in object.values_mut() {
        changed |= strip_cosmetics_in_value(value, config, delta, depth + 1);
    }
    changed
}

/// Cleans every `url`-shaped string in an embed object, including the nested
/// thumbnail, image, video, author, provider and footer objects.
fn clean_urls(value: &mut Value, depth: u8) -> bool {
    if depth > 8 {
        return false;
    }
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
                changed |= clean_urls(child, depth + 1);
            }
            changed
        }
        Value::Array(items) => {
            let mut changed = false;
            for item in items {
                changed |= clean_urls(item, depth + 1);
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
                "avatar_decorations": [{"asset": "y"}],
                "avatar_decoration_sku_id": "5",
                "primary_guild": {"tag": "x"},
                "server_tag": {"tag": "x"},
                "guild_tag": "x",
                "profile_effect_sku_id": "2",
                "profile_frame_sku_id": "3",
                "nameplate_sku_id": "4"
            },
            "member": {"user": {"collectibles": {"nameplate": {}}, "profile_frames": [], "profile_effects": []}},
            "keep": true
        });
        let object = value.as_object_mut().unwrap();
        assert!(strip_cosmetics(object, &config(), false, 0));
        assert!(value["author"].get("avatar_decoration_data").is_none());
        assert!(value["author"].get("avatar_decorations").is_none());
        assert!(value["author"].get("avatar_decoration_sku_id").is_none());
        assert!(value["author"].get("primary_guild").is_none());
        assert!(value["author"].get("server_tag").is_none());
        assert!(value["author"].get("guild_tag").is_none());
        assert!(value["author"].get("profile_effect_sku_id").is_none());
        assert!(value["author"].get("profile_frame_sku_id").is_none());
        assert!(value["author"].get("nameplate_sku_id").is_none());
        assert!(value["member"]["user"].get("collectibles").is_none());
        assert!(value["member"]["user"].get("profile_frames").is_none());
        assert!(value["member"]["user"].get("profile_effects").is_none());
        assert_eq!(value["keep"], true);
    }

    #[test]
    fn strips_cosmetics_from_a_member_list_event() {
        let data = br#"{"ops":[{"items":[{"member":{"user":{"id":"1","avatar_decoration_data":{"asset":"x"},"primary_guild":{"tag":"x"}}}}]}]}"#;
        match filter_event(data, &config(), false) {
            Action::Replace(bytes) => {
                let text = String::from_utf8(bytes).unwrap();
                assert!(!text.contains("avatar_decoration_data"));
                assert!(!text.contains("primary_guild"));
            }
            _ => panic!("expected a replacement"),
        }
        let server_tag_only = br#"{"member":{"user":{"id":"2","server_tag":{"tag":"ABC"}}}}"#;
        match filter_event(server_tag_only, &config(), false) {
            Action::Replace(bytes) => {
                let text = String::from_utf8(bytes).unwrap();
                assert!(!text.contains("server_tag"));
            }
            _ => panic!("expected a replacement for server_tag"),
        }
    }

    #[test]
    fn updates_clear_cached_cosmetics_without_clearing_missing_fields() {
        let update = br#"{"user":{"id":"7","avatar_decoration_data":{"asset":"synthetic"},"collectibles":{"nameplate":{}},"display_name_styles":{"effect_id":1},"primary_guild":{"tag":"DEV","identity_guild_id":"8"},"clan":{"tag":"DEV"},"avatar":"a_test","banner":"a_test","username":"Jo"},"activities":[{"type":0,"name":"game"}]}"#;
        let config = config();
        let Action::Replace(bytes) = filter_event(update, &config, true) else {
            panic!("expected sanitized member update");
        };
        let value: Value = serde_json::from_slice(&bytes).unwrap();
        let user = value["user"].as_object().unwrap();
        for key in ["avatar_decoration_data", "collectibles", "display_name_styles", "primary_guild", "clan"] {
            assert_eq!(user.get(key), Some(&Value::Null), "delta key {key}");
        }
        assert!(!user.contains_key("profile_effect"));
        assert_eq!(user["avatar"], "a_test");
        assert_eq!(user["banner"], "a_test");
        assert_eq!(user["username"], "Jo");
        assert_eq!(value["activities"][0]["name"], "game");
        assert!(matches!(filter_event(&bytes, &config, true), Action::Pass));
    }

    #[test]
    fn message_delta_keeps_content_and_honors_each_cosmetic_toggle() {
        let update = br#"{"author":{"id":"7","avatar_decoration_data":{"asset":"x"},"primary_guild":{"tag":"DEV"}},"content":"example"}"#;
        for (tags, decorations) in [(true, false), (false, true)] {
            let mut config = config();
            config.hide_server_tags = tags;
            config.hide_profile_decorations = decorations;
            let Action::Replace(bytes) = filter_message(update, &config, true) else {
                panic!("expected sanitized message update");
            };
            let value: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(value["author"]["primary_guild"].is_null(), tags);
            assert_eq!(value["author"]["avatar_decoration_data"].is_null(), decorations);
            assert_eq!(value["content"], "example");
        }
    }

    #[test]
    fn strips_nested_ready_supplemental_and_clan_tags() {
        let ready_supp = br#"{
            "merged_members": [[
                {"user":{"id":"1","avatar_decoration_data":{"asset":"x"},"primary_guild":{"tag":"CAT"}}},
                {"user":{"id":"2","clan":{"identity_guild_id":"9","tag":"DEV","badge":"abc"}}}
            ]],
            "merged_presences": {
                "guilds": [[
                    {"user":{"id":"3","collectibles":{"nameplate":{"asset":"n"}}}}
                ]]
            },
            "keep": {"clan": "unrelated-string"}
        }"#;
        match filter_event(ready_supp, &config(), false) {
            Action::Replace(bytes) => {
                let value: Value = serde_json::from_slice(&bytes).unwrap();
                let u1 = &value["merged_members"][0][0]["user"];
                let u2 = &value["merged_members"][0][1]["user"];
                let u3 = &value["merged_presences"]["guilds"][0][0]["user"];
                assert!(u1.get("avatar_decoration_data").is_none());
                assert!(u1.get("primary_guild").is_none());
                assert!(u2.get("clan").is_none());
                assert!(u3.get("collectibles").is_none());
                assert_eq!(value["keep"]["clan"], "unrelated-string");
            }
            _ => panic!("expected replacement for READY_SUPPLEMENTAL"),
        }
    }

    #[test]
    fn neutralizes_guild_boost_data() {
        let data = br#"{"premium_tier":2,"premium_subscription_count":7,"premium_progress_bar_enabled":true,"premium_guild_since":"x","premium_guild_badge":{},"boost_goal":{"a":1},"features":["GUILD_BOOSTING","COMMUNITY"]}"#;
        match filter_event(data, &config(), false) {
            Action::Replace(bytes) => {
                let value: Value = serde_json::from_slice(&bytes).unwrap();
                assert_eq!(value["premium_tier"], 0);
                assert_eq!(value["premium_subscription_count"], 0);
                assert_eq!(value["premium_progress_bar_enabled"], false);
                assert!(value["premium_guild_since"].is_null());
                assert!(value.get("premium_guild_badge").is_none());
                assert!(value.get("boost_goal").is_none());
                let features: Vec<_> = value["features"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|feature| feature.as_str().unwrap())
                    .collect();
                assert_eq!(features, ["COMMUNITY"]);
            }
            _ => panic!("expected a replacement"),
        }
    }

    #[test]
    fn strips_shop_and_subscription_features() {
        let data = br#"{"features":["ROLE_SUBSCRIPTIONS_ENABLED","GUILD_PRODUCTS","COMMUNITY"],"premium_tier":0}"#;
        match filter_event(data, &config(), false) {
            Action::Replace(bytes) => {
                let value: Value = serde_json::from_slice(&bytes).unwrap();
                let features: Vec<_> = value["features"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|feature| feature.as_str().unwrap())
                    .collect();
                assert_eq!(features, ["COMMUNITY"]);
            }
            _ => panic!("expected a replacement"),
        }
    }

    #[test]
    fn leaves_an_event_without_cosmetics_untouched() {
        assert!(matches!(
            filter_event(br#"{"status":"online"}"#, &config(), false),
            Action::Pass
        ));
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

    #[test]
    fn strips_clan_and_avatar_decoration_from_messages() {
        let message = br#"{"author":{"id":"1","avatar_decoration":{"asset":"x"},"clan":{"tag":"CAT","identity_guild_id":"2"}},"content":"hello"}"#;
        match filter_message(message, &config(), false) {
            Action::Replace(bytes) => {
                let value: Value = serde_json::from_slice(&bytes).unwrap();
                assert!(value["author"].get("avatar_decoration").is_none());
                assert!(value["author"].get("clan").is_none());
                assert_eq!(value["content"], "hello");
            }
            _ => panic!("expected replacement"),
        }
    }

    #[test]
    fn strips_top_level_array_events_and_channel_recipients() {
        let presences_replace = br#"[{"user":{"id":"1","avatar_decoration_data":{"asset":"x"},"primary_guild":{"tag":"DEV"}}}]"#;
        match filter_event(presences_replace, &config(), false) {
            Action::Replace(bytes) => {
                let value: Value = serde_json::from_slice(&bytes).unwrap();
                assert!(value[0]["user"].get("avatar_decoration_data").is_none());
                assert!(value[0]["user"].get("primary_guild").is_none());
            }
            _ => panic!("expected replacement for top-level array"),
        }
        let dm_channel = br#"{"id":"99","type":1,"recipients":[{"id":"2","clan":{"tag":"CAT","identity_guild_id":"5"},"collectibles":{"nameplate":{"asset":"n"}}}]}"#;
        match filter_event(dm_channel, &config(), false) {
            Action::Replace(bytes) => {
                let value: Value = serde_json::from_slice(&bytes).unwrap();
                assert!(value["recipients"][0].get("clan").is_none());
                assert!(value["recipients"][0].get("collectibles").is_none());
            }
            _ => panic!("expected replacement for DM channel recipients"),
        }
    }
}
