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
    let mut slots = vec![SLOT_PASS; names.len()];
    let mut filtered = 0usize;
    let mut cosmetic_count = 0usize;
    if let Some(slot) = names.iter().position(|event| event == "MESSAGE_CREATE") {
        slots[slot] = SLOT_CREATE;
        filtered += 1;
    }
    if let Some(slot) = names.iter().position(|event| event == "MESSAGE_UPDATE") {
        slots[slot] = SLOT_UPDATE;
        filtered += 1;
    }
    // Cosmetics and guild tags also arrive outside messages: member lists,
    // guild, presence and voice events. Only events this build's registry
    // has are hooked; a missing name is normal across versions.
    for name in COSMETIC_EVENTS.split('\n') {
        if let Some(slot) = names.iter().position(|event| event == name) {
            if slots[slot] == SLOT_PASS {
                slots[slot] = if matches!(name, "USER_UPDATE" | "GUILD_MEMBER_UPDATE") {
                    SLOT_COSMETIC_DELTA
                } else {
                    SLOT_COSMETIC
                };
                cosmetic_count += 1;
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
         {cosmetic_count} cosmetic slots filtered"
    );
    registry::set_sink(Box::new(Filters { slots }));
}

const SLOT_PASS: u8 = 0;
const SLOT_CREATE: u8 = 1;
const SLOT_UPDATE: u8 = 2;
const SLOT_COSMETIC: u8 = 3;
const SLOT_COSMETIC_DELTA: u8 = 4;

/// Events that can carry decoration or guild-tag fields outside messages.
const COSMETIC_EVENTS: &str = "\
READY\n\
READY_SUPPLEMENTAL\n\
GUILD_CREATE\n\
GUILD_UPDATE\n\
INITIAL_GUILD\n\
GUILD_MEMBER_ADD\n\
GUILD_MEMBER_UPDATE\n\
GUILD_MEMBERS_CHUNK\n\
GUILD_MEMBER_LIST_UPDATE\n\
GUILD_MEMBER_PROFILE_UPDATE\n\
PRESENCE_UPDATE\n\
PRESENCES_REPLACE\n\
PASSIVE_UPDATE_V1\n\
PASSIVE_UPDATE_V2\n\
PASSIVE_UPDATE_V3\n\
THREAD_CREATE\n\
THREAD_UPDATE\n\
THREAD_LIST_SYNC\n\
THREAD_MEMBERS_UPDATE\n\
VOICE_STATE_UPDATE\n\
RELATIONSHIP_ADD\n\
RELATIONSHIP_UPDATE\n\
RELATIONSHIP_SYNC\n\
MESSAGE_REACTION_ADD\n\
CHANNEL_CREATE\n\
CHANNEL_UPDATE\n\
CHANNEL_RECIPIENT_ADD\n\
CHANNEL_RECIPIENT_REMOVE\n\
CALL_CREATE\n\
CALL_UPDATE\n\
STAGE_INSTANCE_CREATE\n\
STAGE_INSTANCE_UPDATE\n\
SESSIONS_REPLACE\n\
USER_UPDATE\n\
USER_PROFILE_UPDATE";

struct Filters {
    slots: Vec<u8>,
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
        match self.slots.get(slot).copied().unwrap_or(SLOT_PASS) {
            SLOT_CREATE => filter_message(data, config, false),
            SLOT_UPDATE => filter_message(data, config, true),
            SLOT_COSMETIC => filter_event(data, config, false),
            SLOT_COSMETIC_DELTA => filter_event(data, config, true),
            _ => Action::Pass,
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
                if let Cow::Owned(clean) = clean_text(content) {
                    *content = clean;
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

fn is_decoration_key(key: &str) -> bool {
    const ITEMS: &[&str] = &[
        "avatar_decoration",
        "avatar_decoration_data",
        "avatar_decoration_id",
        "avatar_decoration_sku_id",
        "avatar_decorations",
        "collectible",
        "collectibles",
        "display_name_styles",
        "nameplate",
        "nameplate_id",
        "nameplate_sku_id",
        "nameplates",
        "profile_effect",
        "profile_effect_id",
        "profile_effect_sku_id",
        "profile_effects",
        "profile_frame",
        "profile_frame_id",
        "profile_frame_sku_id",
        "profile_frames",
        "theme_colors",
    ];
    const PACKED: ([u8; crate::packed_len(ITEMS)], [u16; ITEMS.len() + 1]) =
        crate::pack_sorted(ITEMS);
    crate::packed_contains_lower(key.as_bytes(), &PACKED.0, &PACKED.1)
}

fn is_server_tag_key(key: &str) -> bool {
    matches!(
        key,
        "primary_guild" | "server_tag" | "guild_tag" | "clan_tag" | "clan_tag_update"
    )
}

fn is_nullable_delta_key(key: &str) -> bool {
    matches!(
        key,
        "primary_guild"
            | "avatar_decoration_data"
            | "collectibles"
            | "display_name_styles"
            | "clan"
    )
}

fn is_boost_remove_key(key: &str) -> bool {
    matches!(
        key,
        "premium_guild_badge"
            | "premium_guild_badge_asset"
            | "premium_guild_badge_sku"
            | "boost_goal"
    )
}

fn is_boost_feature(name: &str) -> bool {
    const BOOST_FEATURES: &str = "\
TIERLESS_BOOSTING\n\
TIERLESS_BOOSTING_SYSTEM_MESSAGE\n\
GUILD_BOOSTING\n\
GUILD_BOOSTS";
    BOOST_FEATURES
        .split('\n')
        .any(|boost| name.eq_ignore_ascii_case(boost))
}

fn is_shop_feature(name: &str) -> bool {
    const SHOP_FEATURES: &str = "\
GUILD_PRODUCTS\n\
GUILD_SHOP\n\
SERVER_SHOP\n\
CREATOR_STORE_PAGE\n\
ROLE_SUBSCRIPTIONS_ENABLED\n\
ROLE_SUBSCRIPTIONS_AVAILABLE_FOR_PURCHASE\n\
CREATOR_MONETIZATION\n\
CREATOR_MONETIZATION_ENABLED";
    SHOP_FEATURES
        .split('\n')
        .any(|shop| name.eq_ignore_ascii_case(shop))
}

fn has_any_marker(data: &[u8], packed: &[u8]) -> bool {
    packed
        .split(|&b| b == b'\n')
        .any(|needle| memchr::memmem::find(data, needle).is_some())
}

/// Strips cosmetics, guild boost data and shop features from a non-message
/// event in a single JSON tree walk. The raw bytes are checked for a marker
/// first: member-list, presence and voice events arrive constantly, and most
/// of them carry none of these fields, so the JSON parse only runs when there
/// is something to remove.
fn filter_event(data: &[u8], config: &Config, delta: bool) -> Action {
    if !config.hide_profile_decorations
        && !config.hide_server_tags
        && !config.server_boost
        && !config.declutter_ui
    {
        return Action::Pass;
    }
    if !may_have_cosmetics(data, config) {
        return Action::Pass;
    }
    let Ok(mut value) = serde_json::from_slice::<Value>(data) else {
        return Action::Pass;
    };
    let max_depth = if config.hide_profile_decorations || config.hide_server_tags {
        16
    } else {
        8
    };
    if !filter_value(
        &mut value,
        config,
        delta,
        0,
        max_depth,
        config.server_boost,
        config.declutter_ui,
    ) {
        return Action::Pass;
    }
    serde_json::to_vec(&value).map_or(Action::Pass, Action::Replace)
}

fn may_have_cosmetics(data: &[u8], config: &Config) -> bool {
    const DECO_MARKERS: &[u8] = b"\
decoration\n\
collectible\n\
nameplate\n\
display_name_styles\n\
profile_effect\n\
theme_colors\n\
profile_frame";
    const TAG_MARKERS: &[u8] = b"\
primary_guild\n\
server_tag\n\
guild_tag\n\
clan_tag\n\
\"clan\"";
    const BOOST_MARKERS: &[u8] = b"\
premium_\n\
GUILD_BOOST\n\
TIERLESS_BOOST\n\
boost_goal";
    const SHOP_MARKERS: &[u8] = b"\
ROLE_SUBSCRIPTION\n\
GUILD_PRODUCTS\n\
CREATOR_STORE\n\
CREATOR_MONETIZATION";
    (config.hide_profile_decorations && has_any_marker(data, DECO_MARKERS))
        || (config.hide_server_tags && has_any_marker(data, TAG_MARKERS))
        || (config.server_boost && has_any_marker(data, BOOST_MARKERS))
        || (config.declutter_ui && has_any_marker(data, SHOP_MARKERS))
}

fn filter_value(
    value: &mut Value,
    config: &Config,
    delta: bool,
    depth: u8,
    max_depth: u8,
    boost: bool,
    shop: bool,
) -> bool {
    if depth > max_depth {
        return false;
    }
    match value {
        Value::Object(object) => filter_object(object, config, delta, depth, max_depth, boost, shop),
        Value::Array(items) => {
            let mut changed = false;
            for item in items {
                changed |= filter_value(item, config, delta, depth + 1, max_depth, boost, shop);
            }
            changed
        }
        _ => false,
    }
}

/// Neutralizes guild boost state, strips shop/monetization features and removes
/// cosmetic fields in one pass over each JSON object.
fn filter_object(
    object: &mut serde_json::Map<String, Value>,
    config: &Config,
    delta: bool,
    depth: u8,
    max_depth: u8,
    boost: bool,
    shop: bool,
) -> bool {
    if object.is_empty() {
        return false;
    }
    let do_deco = config.hide_profile_decorations;
    let do_tags = config.hide_server_tags;
    let do_boost = depth <= 8 && boost;
    let do_shop = depth <= 8 && shop;
    let mut changed = false;
    let mut remove_any = false;

    for (key, val) in object.iter_mut() {
        let k = key.as_str();
        if (do_deco && is_decoration_key(k))
            || (do_tags && (is_server_tag_key(k) || (k == "clan" && is_clan_tag_value(val))))
        {
            // Missing optional fields in a user/member delta can mean "keep the
            // old value". Emit null for the nullable models, but never invent a
            // field or clear any field in an unrelated update without a match.
            if delta && is_nullable_delta_key(k) {
                if !val.is_null() {
                    *val = Value::Null;
                    changed = true;
                }
            } else {
                remove_any = true;
            }
            continue;
        }
        if do_boost {
            match k {
                "premium_tier" | "premium_subscription_count" => {
                    let zero = Value::from(0);
                    if *val != zero {
                        *val = zero;
                        changed = true;
                    }
                    continue;
                }
                "premium_progress_bar_enabled" => {
                    let off = Value::from(false);
                    if *val != off {
                        *val = off;
                        changed = true;
                    }
                    continue;
                }
                "premium_guild_since" => {
                    if !val.is_null() {
                        *val = Value::Null;
                        changed = true;
                    }
                    continue;
                }
                _ if is_boost_remove_key(k) => {
                    remove_any = true;
                    continue;
                }
                _ => {}
            }
        }
        if (do_boost || do_shop) && k == "features" {
            if let Value::Array(features) = val {
                let before = features.len();
                features.retain(|feature| {
                    feature.as_str().is_none_or(|name| {
                        !(do_boost && is_boost_feature(name))
                            && !(do_shop && is_shop_feature(name))
                    })
                });
                changed |= features.len() != before;
            }
        }
    }

    if remove_any {
        let before = object.len();
        object.retain(|key, val| {
            let k = key.as_str();
            if do_boost && is_boost_remove_key(k) {
                return false;
            }
            let cosmetic = (do_deco && is_decoration_key(k))
                || (do_tags && (is_server_tag_key(k) || (k == "clan" && is_clan_tag_value(val))));
            !cosmetic || (delta && is_nullable_delta_key(k))
        });
        changed |= object.len() != before;
    }

    for value in object.values_mut() {
        changed |= filter_value(value, config, delta, depth + 1, max_depth, boost, shop);
    }
    changed
}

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

fn strip_cosmetics(
    object: &mut serde_json::Map<String, Value>,
    config: &Config,
    delta: bool,
    depth: u8,
) -> bool {
    filter_object(object, config, delta, depth, 16, false, false)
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
                        if let Cow::Owned(clean) = clean_url(url) {
                            *url = clean;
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
    if !crate::has_ignore_ascii_case(text.as_bytes(), b"http") {
        return Cow::Borrowed(text);
    }
    let mut out: Option<String> = None;
    let mut copied_up_to = 0usize;
    let mut scan_from = 0usize;
    while let Some(rel) = find_url(&text[scan_from..]) {
        let start = scan_from + rel;
        let tail = &text[start..];
        let end_rel = tail
            .find(|c: char| {
                c.is_whitespace() || matches!(c, '>' | ')' | ']' | '"' | '\'' | '`')
            })
            .unwrap_or(tail.len());
        let (url, punctuation) = split_punctuation(&tail[..end_rel]);
        if let Cow::Owned(clean) = clean_url(url) {
            let buf = out.get_or_insert_with(|| String::with_capacity(text.len()));
            buf.push_str(&text[copied_up_to..start]);
            buf.push_str(&clean);
            buf.push_str(punctuation);
            copied_up_to = start + end_rel;
        }
        scan_from = start + end_rel;
    }
    match out {
        Some(mut buf) => {
            buf.push_str(&text[copied_up_to..]);
            Cow::Owned(buf)
        }
        None => Cow::Borrowed(text),
    }
}

fn find_url(text: &str) -> Option<usize> {
    let lower = text.to_ascii_lowercase();
    let mut found = None;
    for scheme in ["http://", "https://"] {
        let mut from = 0;
        while let Some(at) = lower[from..].find(scheme) {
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
    let bytes = url.as_bytes();
    let mut end = bytes.len();
    while end > 0 && matches!(bytes[end - 1], b'.' | b',' | b'!' | b'?' | b';' | b':') {
        end -= 1;
    }
    url.split_at(end)
}

fn clean_url(url: &str) -> Cow<'_, str> {
    let Some((base, rest)) = url.split_once('?') else {
        return Cow::Borrowed(url);
    };
    let (query, fragment) = rest.split_once('#').unwrap_or((rest, ""));
    let authority = base
        .split_once("://")
        .map_or("", |(_, tail)| tail.split('/').next().unwrap_or_default());
    let host = {
        let without_user = authority
            .rsplit_once('@')
            .map_or(authority, |(_, host)| host);
        let without_port = without_user
            .rsplit_once(':')
            .filter(|(_, port)| !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit()))
            .map_or(without_user, |(host, _)| host);
        without_port.trim_end_matches('.')
    };
    if !query.split('&').any(|pair| {
        let key = pair.split('=').next().unwrap_or_default();
        is_tracking(key, host)
    }) {
        return Cow::Borrowed(url);
    }
    let mut clean = String::with_capacity(url.len());
    clean.push_str(base);
    let mut sep = '?';
    for pair in query.split('&') {
        let key = pair.split('=').next().unwrap_or_default();
        if !is_tracking(key, host) {
            clean.push(sep);
            clean.push_str(pair);
            sep = '&';
        }
    }
    if !fragment.is_empty() {
        clean.push('#');
        clean.push_str(fragment);
    }
    Cow::Owned(clean)
}

fn is_tracking(key: &str, host: &str) -> bool {
    const TRACKING_ITEMS: &[&str] = &[
        "_hsenc",
        "_hsmi",
        "dclid",
        "fbclid",
        "gbraid",
        "gclid",
        "igshid",
        "mc_cid",
        "mc_eid",
        "msclkid",
        "oly_anon_id",
        "oly_enc_id",
        "rb_clickid",
        "srsltid",
        "ttclid",
        "twclid",
        "vero_id",
        "wbraid",
        "wickedid",
        "yclid",
    ];
    const TRACKING: (
        [u8; crate::packed_len(TRACKING_ITEMS)],
        [u16; TRACKING_ITEMS.len() + 1],
    ) = crate::pack_sorted(TRACKING_ITEMS);
    if crate::starts_with_ignore_ascii_case(key, "utm_") {
        return true;
    }
    if key.len() > 11 {
        return false;
    }
    let mut low = [0u8; 11];
    for (dst, &src) in low.iter_mut().zip(key.as_bytes()) {
        *dst = src.to_ascii_lowercase();
    }
    let key = &low[..key.len()];
    if crate::packed_contains_lower(key, &TRACKING.0, &TRACKING.1) {
        return true;
    }
    // `si`, `ref` and `source` are ordinary query keys on most sites; only
    // drop them where they are share-tracking parameters.
    matches!(key, b"si" | b"ref" | b"ref_src" | b"source")
        && (host.eq_ignore_ascii_case("youtu.be")
            || host_matches(host, "youtube.com")
            || host_matches(host, "instagram.com"))
}

fn host_matches(host: &str, domain: &str) -> bool {
    host.eq_ignore_ascii_case(domain)
        || host.len() > domain.len()
            && host.as_bytes()[host.len() - domain.len() - 1] == b'.'
            && host[host.len() - domain.len()..].eq_ignore_ascii_case(domain)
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
        assert_eq!(
            clean_text("https://YOUTU.BE/abc?UTM_Source=x&SI=share&FbClid=1&t=4#sec"),
            "https://YOUTU.BE/abc?t=4#sec"
        );
        assert!(matches!(
            clean_text("clean https://example.com/a?id=1#frag"),
            Cow::Borrowed(_)
        ));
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
