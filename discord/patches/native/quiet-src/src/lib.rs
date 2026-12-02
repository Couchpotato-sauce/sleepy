//! Native Android quiet hooks: host-call, gateway and UI filters with no
//! QuickJS.
//!
//! This is a `libplg.so` replacement. The patcher renames the host library's
//! `liblog.so` DT_NEEDED entry to `libplg.so` and fills the `sigs` config
//! block with the gateway registry anchor, so our constructor can hook the
//! event table before Phoenix handles its first event. `hook::jni` patches
//! ART's JNI table for UI batches and host calls, exactly as the JavaScript
//! host did, but the filtering here is Rust.

mod gateway;

use std::{
    collections::{HashMap, HashSet},
    sync::{
        LazyLock, Mutex, OnceLock, PoisonError,
        atomic::{AtomicI32, Ordering},
    },
};

use hook::{info, registry::Action, warn};

// UI-op prop ids from plugin/ui/uiops.js (855-entry table).
const ACCESSIBILITY_HIDDEN: u16 = 7;
const ACCESSIBILITY_HINT: u16 = 8;
const ACCESSIBILITY_ID: u16 = 9;
const ACCESSIBILITY_LABEL: u16 = 11;
const ACCESSIBILITY_TAP_LABEL: u16 = 14;
const ACCESSIBILITY_TEXT: u16 = 15;
const ACTIVE_HIDDEN: u16 = 39;
const ACTIVE_HEIGHT: u16 = 38;
const ACTIVE_WIDTH: u16 = 60;
const ARTBOARD: u16 = 77;
const BACKGROUND: u16 = 90;
const BACKGROUND_GRADIENT: u16 = 91;
const CACHE_KEY: u16 = 113;
const FLEX: u16 = 198;
const FLEX_BASIS: u16 = 199;
const FRAME_NAME: u16 = 211;
const HEIGHT: u16 = 235;
const HIDDEN: u16 = 236;
const ID_PROP: u16 = 246;
const MARGIN: u16 = 287;
const MAX_HEIGHT: u16 = 292;
const MAX_WIDTH: u16 = 296;
const MIN_HEIGHT: u16 = 299;
const MIN_WIDTH: u16 = 301;
const ON: u16 = 320;
const PADDING: u16 = 332;
const PARITY_EXPLICIT_LABEL: u16 = 342;
const PARITY_LABEL: u16 = 343;
const POSTER: u16 = 372;
const REFERENCED_ASSETS: u16 = 396;
const ROLE: u16 = 414;
const SRC: u16 = 471;
const STATE_MACHINE: u16 = 478;
const TEXT: u16 = 499;
const URI: u16 = 542;
const VISIBLE: u16 = 550;
const WIDTH: u16 = 553;
const ACCESSIBILITY_ROLE_DESC: u16 = 695;
const NATIVE_ID: u16 = 721;

// Haptic props from the 855-entry UI table. They may appear on a press or a
// scroll, so removing them before the host sees the batch is what makes the
// "Disable haptics" switch real.
const HAPTIC: [u16; 6] = [232, 233, 283, 475, 480, 581];

/// The event key for a press, from the UI prop/event table.
const PRESS_EVENT: u16 = 614;
/// The native settings row that opens Phoenix's Early Access page; the minimal
/// build has no Phoenix plugins, so it becomes the Sleepy settings entry.
const SLEEPY_LABEL: &str = "Sleepy settings";
const SLEEPY_ID: &str = "sleepy.settings";

struct Config {
    declutter_ui: bool,
    block_analytics: bool,
    no_haptics: bool,
    hide_pending_counts: bool,
    silent_typing: bool,
    hide_server_tags: bool,
    hide_profile_decorations: bool,
    server_boost: bool,
    clear_urls: bool,
    silenced: HashSet<String>,
    blocked_stickers: HashSet<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            declutter_ui: true,
            block_analytics: true,
            no_haptics: false,
            hide_pending_counts: true,
            silent_typing: true,
            hide_server_tags: true,
            hide_profile_decorations: true,
            server_boost: true,
            clear_urls: true,
            silenced: HashSet::new(),
            blocked_stickers: HashSet::new(),
        }
    }
}

static CONFIG: OnceLock<Config> = OnceLock::new();

/// The subset of `quiet.json` the Android filters read. Missing keys keep the
/// defaults, so the file can grow without a migration.
#[derive(Default, serde::Deserialize)]
#[serde(default)]
struct FileConfig {
    #[serde(rename = "declutterUi")]
    declutter_ui: Option<bool>,
    #[serde(rename = "blockAnalytics")]
    block_analytics: Option<bool>,
    #[serde(rename = "noHaptics")]
    no_haptics: Option<bool>,
    #[serde(rename = "hidePendingCounts")]
    hide_pending_counts: Option<bool>,
    #[serde(rename = "silentTyping")]
    silent_typing: Option<bool>,
    #[serde(rename = "hideServerTags")]
    hide_server_tags: Option<bool>,
    #[serde(rename = "hideProfileDecorations")]
    hide_profile_decorations: Option<bool>,
    #[serde(rename = "serverBoost")]
    server_boost: Option<bool>,
    #[serde(rename = "clearUrls")]
    clear_urls: Option<bool>,
    #[serde(rename = "silenceUsers")]
    silence_users: String,
    #[serde(rename = "blockStickers")]
    block_stickers: String,
}

/// Splits a list setting into snowflake ids. Anything shorter than 15 digits
/// is not a Discord id, so a stray number in the text is ignored.
fn ids(text: &str) -> HashSet<String> {
    text.split(|c: char| !c.is_ascii_digit())
        .filter(|id| id.len() >= 15)
        .map(str::to_owned)
        .collect()
}

fn load_config() -> Config {
    let defaults = Config::default();
    for path in [
        "/data/user/0/com.discord/files/quiet.json",
        "/data/data/com.discord/files/quiet.json",
    ] {
        let Ok(meta) = std::fs::metadata(path) else {
            continue;
        };
        if meta.len() > 1 << 20 {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        let file = serde_json::from_str::<FileConfig>(&text).unwrap_or_default();
        return Config {
            declutter_ui: file.declutter_ui.unwrap_or(defaults.declutter_ui),
            block_analytics: file.block_analytics.unwrap_or(defaults.block_analytics),
            no_haptics: file.no_haptics.unwrap_or(defaults.no_haptics),
            hide_pending_counts: file
                .hide_pending_counts
                .unwrap_or(defaults.hide_pending_counts),
            silent_typing: file.silent_typing.unwrap_or(defaults.silent_typing),
            hide_server_tags: file
                .hide_server_tags
                .unwrap_or(defaults.hide_server_tags),
            hide_profile_decorations: file
                .hide_profile_decorations
                .unwrap_or(defaults.hide_profile_decorations),
            server_boost: file.server_boost.unwrap_or(defaults.server_boost),
            clear_urls: file.clear_urls.unwrap_or(defaults.clear_urls),
            silenced: ids(&file.silence_users),
            blocked_stickers: ids(&file.block_stickers),
        };
    }
    defaults
}

#[used]
#[link_section = ".init_array"]
static INIT: extern "C" fn() = init;

extern "C" fn init() {
    // Note on cache.sqlite: this sink cannot safely clean persisted rows at
    // startup because quiet depends only on hook/serde/sigs (no sqlite3 crate),
    // phx.Db is read-only and requires GUEST_HOST after Phoenix's store starts,
    // system libsqlite.so is private outside the NDK ABI, and calling Java's
    // SQLiteDatabase inside .init_array runs under Bionic's dlopen lock with no
    // schema/WAL/serde guarantees. Instead, gateway.rs strips incoming events
    // (including nested arrays) and filter_ops hides rendered cosmetic nodes by
    // id, asset URI/props, accessibility hints and container structure.
    let _ = CONFIG.set(load_config());
    hook::jni::attach();
    hook::jni::listen(hook::jni::OPS, 1);
    hook::jni::listen(hook::jni::INVOKE, 1);
    hook::jni::set_sink(sink);
    gateway::install();
    if let Some(config) = CONFIG.get() {
        info!(
            "quiet: config declutter={} tags={} decorations={} pending={} haptics={}",
            config.declutter_ui,
            config.hide_server_tags,
            config.hide_profile_decorations,
            config.hide_pending_counts,
            config.no_haptics
        );
    }
    info!("quiet: native UI, host-call and gateway filters installed");
}

fn sink(kind: usize, a: &[u8], _b: Option<&[u8]>) -> Action {
    // This runs on ART's UI or host-call threads. A panic must not unwind
    // across the JNI boundary (that aborts the process), so a filter failure
    // forwards the frame unchanged instead.
    let run = || match kind {
        hook::jni::OPS => filter_ops(a),
        hook::jni::INVOKE => filter_invoke(a),
        hook::jni::DISPATCH => filter_dispatch(a),
        _ => Action::Pass,
    };
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)) {
        Ok(action) => action,
        Err(_) => {
            warn!("quiet: a filter panicked; frame forwarded unfiltered");
            Action::Pass
        }
    }
}

// ---------------------------------------------------------------------------
// Host calls: endpoint blocklist
// ---------------------------------------------------------------------------

fn has(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || haystack.len() < needle.len() {
        return false;
    }
    haystack.windows(needle.len()).any(|w| w == needle)
}

fn has_ignore_ascii_case(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || haystack.len() < needle.len() {
        return false;
    }
    haystack
        .windows(needle.len())
        .any(|w| w.eq_ignore_ascii_case(needle))
}

fn filter_invoke(frame: &[u8]) -> Action {
    // The 16-byte invoke header carries the args length at offset 12. Scan
    // only the header and args, never a message/upload body that happens to
    // contain "/premium" or a host name.
    let frame = if frame.len() >= 16 {
        let args = u32::from_le_bytes(frame[12..16].try_into().unwrap_or([0; 4])) as usize;
        args.checked_add(16)
            .filter(|&end| end <= frame.len())
            .map_or(frame, |end| &frame[..end])
    } else {
        frame
    };
    // Path rules only apply to a frame that looks like a Discord API call;
    // otherwise a message body or attachment name containing "/premium"
    // would match. Host rules below are independent.
    let api = has(frame, b"discord.com") || has(frame, b"/api/");
    if CONFIG.get().is_some_and(|config| config.silent_typing)
        && api
        && has(frame, b"/typing")
    {
        info!("quiet: blocked /typing");
        return Action::Drop;
    }
    if !CONFIG.get().is_none_or(|config| config.block_analytics) {
        return Action::Pass;
    }
    // Every path that exists to sell, upsell or promote something. The
    // settings, profile and message endpoints are deliberately absent.
    const ALWAYS: &[&[u8]] = &[
        b"/science",
        b"/scienc0",
        b"/analytics",
        b"/analytics_sessions",
        b"/affinit",
        b"/metrics",
        b"/telemetry",
        b"/beaker",
        b"/reporting",
        b"/tracking",
        b"/attribution",
        b"/sentry",
        b"/crash-report",
        b"/external-reports",
        b"/debug/temporal",
        b"/connections/spotify",
        b"/activities/statistics",
        b"/users/@me/activities/statistics",
        b"/users/@me/survey",
        b"/users/@me/embedded-survey",
        b"/ads/",
        b"/quests",
        b"/quest-home",
        b"/storefront",
        b"/collectibles",
        b"/claim-premium-collectibles",
        b"/valid-collectibles",
        b"/orbs",
        b"/orbs-arcade",
        b"/wishlist",
        b"/premium",
        b"/guilds/premium",
        b"/billing",
        b"/users/@me/billing",
        b"/perks",
        b"/reward",
        b"/promotions",
        b"/promotion",
        b"/bogo-promotions",
        b"/outbound-promotions",
        b"/partner-perks",
        b"/program-rewards",
        b"/tenure-reward",
        b"/claim-reward",
        b"/creator-monetization",
        b"/entitlements",
        b"/entitlement",
        b"/content-inventory",
        b"/partner-sdk/storefront",
        b"/guild-role-subscription",
        b"/guild_role_subscriptions",
        b"/role-subscriptions",
        b"/skus",
        b"/authorize-payment",
        b"/app-store-consent",
        b"/reactivation-offers",
        b"/activate-perk",
        b"/google-play/",
        b"/user-offer",
        b"/referral",
        b"/nitro",
        b"/trial",
        b"/upsell",
        b"/virtual-currency",
        b"/virtual_currency",
        b"/iap",
        b"/boost",
        b"/applied-boosts",
        b"/powerups",
        b"/guild_boosting",
    ];
    for needle in ALWAYS {
        if api && has(frame, needle) {
            info!("quiet: blocked {}", String::from_utf8_lossy(needle));
            return Action::Drop;
        }
    }
    // These are short enough to appear in a message body. Only an API URL
    // may match them.
    const API_PATHS: &[&[u8]] = &[
        b"/track",
        b"/shop",
        b"/game-shop",
        b"/gift",
        b"/store",
        b"/store-listing",
        b"/subscription",
        b"/purchase",
        b"/checkout",
        b"/payment",
    ];
    if api && API_PATHS.iter().any(|needle| has(frame, needle)) {
        info!("quiet: blocked API path");
        return Action::Drop;
    }
    const HOSTS: &[&[u8]] = &[
        b"app.adjust.com",
        b"api.spotify.com",
        b"braintreegateway.com",
        b"dealer.spotify.com",
        b"appsflyer",
        b"onelink.me",
        b"firebaselogging",
        b"firebasecrashlytics",
        b"crashlytics.com",
        b"app-measurement.com",
        b"google-analytics.com",
        b"googletagmanager.com",
        b"doubleclick.net",
        b"googlesyndication.com",
        b"sentry.io",
        b"sentry-cdn.com",
        b"litix.io",
        b"amplitude",
        b"segment.io",
        b"qualtrics.com",
        b"datadog.discord.tools",
        b"b.stats.paypal.com",
        b"stats.paypal.com",
        b"c.paypal.com",
        b"paypal.com/xoplatform/logger",
        b"bugsnag.com",
        b"rollbar.com",
        b"instabug.com",
        b"embrace.io",
        b"newrelic.com",
        b"mixpanel.com",
        b"hotjar.com",
        b"fullstory.com",
        b"smartlook.com",
        b"heap.io",
        b"braze.com",
        b"iterable.com",
        b"airship.com",
        b"leanplum.com",
        b"clevertap.com",
        b"moengage.com",
        b"singular.net",
        b"kochava.com",
        b"branch.io",
        b"tenjin.io",
        b"conviva.com",
        b"mux.com",
        b"quantserve.com",
        b"scorecardresearch.com",
        b"phoenix-external-reports",
    ];
    for host in HOSTS {
        if has_ignore_ascii_case(frame, host) {
            info!("quiet: blocked host {}", String::from_utf8_lossy(host));
            return Action::Drop;
        }
    }
    Action::Pass
}

// ---------------------------------------------------------------------------
// UI ops: decoder, promotion matcher and encoder
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
enum Value {
    Null,
    Bool(bool),
    I32(i32),
    I64(i64),
    F64(f64),
    Str(String),
    Arr(Vec<Value>),
    Obj(Vec<(u16, Value)>),
    Rect([f32; 4]),
    Map(Vec<(String, Value)>),
    Words(Vec<i32>),
    WPatch { list: i32, set: Vec<(u16, i32)> },
}

#[derive(Clone, Debug)]
enum Op {
    Create {
        id: i32,
        kind: String,
        props: Vec<(u16, Value)>,
    },
    Update {
        id: i32,
        props: Vec<(u16, Value)>,
    },
    Children {
        id: i32,
        ids: Vec<i32>,
    },
    Delete {
        ids: Vec<i32>,
    },
    Root {
        id: i32,
    },
    Focus {
        id: Option<i32>,
    },
    ScrollTo {
        id: i32,
        value: Value,
    },
    RequestFrame,
    Motion {
        words: Vec<i32>,
    },
    ChildEdits {
        id: i32,
        edits: Vec<(i32, i32, Vec<i32>)>,
    },
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
    depth: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            at: 0,
            depth: 0,
        }
    }
    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.at)
    }
    fn need(&self, n: usize) -> Result<(), &'static str> {
        if self.at.checked_add(n).is_none_or(|end| end > self.data.len()) {
            Err("ui-op frame underflow")
        } else {
            Ok(())
        }
    }
    fn u8(&mut self) -> Result<u8, &'static str> {
        self.need(1)?;
        let v = self.data[self.at];
        self.at += 1;
        Ok(v)
    }
    fn u16(&mut self) -> Result<u16, &'static str> {
        self.need(2)?;
        let v = u16::from_le_bytes(self.data[self.at..self.at + 2].try_into().unwrap());
        self.at += 2;
        Ok(v)
    }
    fn i32(&mut self) -> Result<i32, &'static str> {
        self.need(4)?;
        let v = i32::from_le_bytes(self.data[self.at..self.at + 4].try_into().unwrap());
        self.at += 4;
        Ok(v)
    }
    fn i64(&mut self) -> Result<i64, &'static str> {
        self.need(8)?;
        let v = i64::from_le_bytes(self.data[self.at..self.at + 8].try_into().unwrap());
        self.at += 8;
        Ok(v)
    }
    fn f32(&mut self) -> Result<f32, &'static str> {
        self.need(4)?;
        let v = f32::from_le_bytes(self.data[self.at..self.at + 4].try_into().unwrap());
        self.at += 4;
        Ok(v)
    }
    fn f64(&mut self) -> Result<f64, &'static str> {
        self.need(8)?;
        let v = f64::from_le_bytes(self.data[self.at..self.at + 8].try_into().unwrap());
        self.at += 8;
        Ok(v)
    }
    fn str(&mut self, len: usize) -> Result<String, &'static str> {
        self.need(len)?;
        let bytes = &self.data[self.at..self.at + len];
        let v = std::str::from_utf8(bytes)
            .map_err(|_| "ui-op string is not UTF-8")?
            .to_owned();
        self.at += len;
        Ok(v)
    }
    fn value(&mut self, tag: u8) -> Result<Value, &'static str> {
        if self.depth >= 32 {
            return Err("ui-op nesting too deep");
        }
        self.depth += 1;
        let out = self.value_at(tag);
        self.depth -= 1;
        out
    }

    fn value_at(&mut self, tag: u8) -> Result<Value, &'static str> {
        Ok(match tag {
            0 => Value::Null,
            1 => Value::Bool(false),
            2 => Value::Bool(true),
            3 => Value::I32(self.i32()?),
            4 => Value::I64(self.i64()?),
            5 => Value::F64(self.f64()?),
            6 => {
                let n = self.i32()?;
                if !(0..=1 << 20).contains(&n) {
                    return Err("bad string length");
                }
                Value::Str(self.str(n as usize)?)
            }
            7 => {
                let n = self.i32()?;
                if !(0..=1 << 16).contains(&n) {
                    return Err("bad array length");
                }
                let mut items = Vec::with_capacity((n as usize).min(self.remaining()));
                for _ in 0..n {
                    let tag = self.u8()?;
                    items.push(self.value(tag)?);
                }
                Value::Arr(items)
            }
            8 => {
                let n = self.i32()?;
                if !(0..=1 << 16).contains(&n) {
                    return Err("bad object length");
                }
                let mut items =
                    Vec::with_capacity((n as usize).min(self.remaining() / 3));
                for _ in 0..n {
                    let key = self.u16()?;
                    let tag = self.u8()?;
                    items.push((key, self.value(tag)?));
                }
                Value::Obj(items)
            }
            9 => Value::Rect([self.f32()?, self.f32()?, self.f32()?, self.f32()?]),
            10 => {
                let n = self.i32()?;
                if !(0..=1 << 16).contains(&n) {
                    return Err("bad map length");
                }
                let mut items =
                    Vec::with_capacity((n as usize).min(self.remaining() / 6));
                for _ in 0..n {
                    let len = self.i32()?;
                    if !(0..=1 << 20).contains(&len) {
                        return Err("bad map key length");
                    }
                    let key = self.str(len as usize)?;
                    let tag = self.u8()?;
                    items.push((key, self.value(tag)?));
                }
                Value::Map(items)
            }
            11 => {
                let n = self.i32()?;
                if !(0..=1 << 20).contains(&n) {
                    return Err("bad words length");
                }
                let mut words = Vec::with_capacity((n as usize).min(self.remaining() / 4));
                for _ in 0..n {
                    words.push(self.i32()?);
                }
                Value::Words(words)
            }
            12 => {
                let list = self.i32()?;
                let n = self.u16()?;
                let mut set = Vec::with_capacity((n as usize).min(self.remaining() / 6));
                for _ in 0..n {
                    set.push((self.u16()?, self.i32()?));
                }
                Value::WPatch { list, set }
            }
            _ => return Err("unknown value tag"),
        })
    }
    fn props(&mut self) -> Result<Vec<(u16, Value)>, &'static str> {
        let n = self.u16()?;
        let mut props = Vec::with_capacity((n as usize).min(self.remaining() / 3));
        for _ in 0..n {
            let key = self.u16()?;
            let tag = self.u8()?;
            props.push((key, self.value(tag)?));
        }
        Ok(props)
    }
}

fn w_u8(out: &mut Vec<u8>, v: u8) {
    out.push(v);
}
fn w_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn w_i32(out: &mut Vec<u8>, v: i32) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn w_i64(out: &mut Vec<u8>, v: i64) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn w_f32(out: &mut Vec<u8>, v: f32) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn w_f64(out: &mut Vec<u8>, v: f64) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn w_str(out: &mut Vec<u8>, v: &str) {
    w_i32(out, v.len() as i32);
    out.extend_from_slice(v.as_bytes());
}

fn w_value(out: &mut Vec<u8>, value: &Value) {
    match value {
        Value::Null => w_u8(out, 0),
        Value::Bool(false) => w_u8(out, 1),
        Value::Bool(true) => w_u8(out, 2),
        Value::I32(v) => {
            w_u8(out, 3);
            w_i32(out, *v);
        }
        Value::I64(v) => {
            w_u8(out, 4);
            w_i64(out, *v);
        }
        Value::F64(v) => {
            w_u8(out, 5);
            w_f64(out, *v);
        }
        Value::Str(v) => {
            w_u8(out, 6);
            w_str(out, v);
        }
        Value::Arr(items) => {
            w_u8(out, 7);
            w_i32(out, items.len() as i32);
            for item in items {
                w_value(out, item);
            }
        }
        Value::Obj(items) => {
            w_u8(out, 8);
            w_i32(out, items.len() as i32);
            for (key, value) in items {
                w_u16(out, *key);
                w_value(out, value);
            }
        }
        Value::Rect(v) => {
            w_u8(out, 9);
            for part in v {
                w_f32(out, *part);
            }
        }
        Value::Map(items) => {
            w_u8(out, 10);
            w_i32(out, items.len() as i32);
            for (key, value) in items {
                w_str(out, key);
                w_value(out, value);
            }
        }
        Value::Words(words) => {
            w_u8(out, 11);
            w_i32(out, words.len() as i32);
            for word in words {
                w_i32(out, *word);
            }
        }
        Value::WPatch { list, set } => {
            w_u8(out, 12);
            w_i32(out, *list);
            w_u16(out, set.len() as u16);
            for (idx, word) in set {
                w_u16(out, *idx);
                w_i32(out, *word);
            }
        }
    }
}

fn w_props(out: &mut Vec<u8>, props: &[(u16, Value)]) {
    w_u16(out, props.len() as u16);
    for (key, value) in props {
        w_u16(out, *key);
        w_value(out, value);
    }
}

fn decode_ops(batch: &[u8]) -> Result<Vec<Op>, &'static str> {
    let mut r = Reader::new(batch);
    if r.u8()? != 1 {
        return Err("view wire version");
    }
    let mut ops = Vec::new();
    while r.at < batch.len() {
        let code = r.u8()?;
        ops.push(match code {
            1 => {
                let id = r.i32()?;
                let len = r.u16()? as usize;
                let kind = r.str(len)?;
                Op::Create {
                    id,
                    kind,
                    props: r.props()?,
                }
            }
            2 => Op::Update {
                id: r.i32()?,
                props: r.props()?,
            },
            3 => {
                let id = r.i32()?;
                let n = r.i32()?;
                if !(0..=1 << 20).contains(&n) {
                    return Err("bad children count");
                }
                let mut ids = Vec::with_capacity((n as usize).min(r.remaining() / 4));
                for _ in 0..n {
                    ids.push(r.i32()?);
                }
                Op::Children { id, ids }
            }
            4 => {
                let n = r.i32()?;
                if !(0..=1 << 20).contains(&n) {
                    return Err("bad delete count");
                }
                let mut ids = Vec::with_capacity((n as usize).min(r.remaining() / 4));
                for _ in 0..n {
                    ids.push(r.i32()?);
                }
                Op::Delete { ids }
            }
            5 => Op::Root { id: r.i32()? },
            6 => Op::Focus {
                id: if r.u8()? != 0 { Some(r.i32()?) } else { None },
            },
            7 => {
                let id = r.i32()?;
                let tag = r.u8()?;
                Op::ScrollTo {
                    id,
                    value: r.value(tag)?,
                }
            }
            8 => Op::RequestFrame,
            9 => {
                let n = r.i32()?;
                if !(0..=1 << 20).contains(&n) {
                    return Err("bad motion count");
                }
                let mut words = Vec::with_capacity((n as usize).min(r.remaining() / 4));
                for _ in 0..n {
                    words.push(r.i32()?);
                }
                Op::Motion { words }
            }
            10 => {
                let id = r.i32()?;
                let n = r.i32()?;
                if !(0..=1 << 16).contains(&n) {
                    return Err("bad edit count");
                }
                let mut edits = Vec::with_capacity((n as usize).min(r.remaining() / 12));
                for _ in 0..n {
                    let keep = r.i32()?;
                    let del = r.i32()?;
                    let m = r.i32()?;
                    if !(0..=1 << 16).contains(&m) {
                        return Err("bad insert count");
                    }
                    let mut ins = Vec::with_capacity((m as usize).min(r.remaining() / 4));
                    for _ in 0..m {
                        ins.push(r.i32()?);
                    }
                    edits.push((keep, del, ins));
                }
                Op::ChildEdits { id, edits }
            }
            _ => return Err("unknown op"),
        });
    }
    Ok(ops)
}

fn encode_ops(ops: &[Op]) -> Vec<u8> {
    let mut out = Vec::with_capacity(ops.len().saturating_mul(16).saturating_add(1));
    w_u8(&mut out, 1);
    for op in ops {
        match op {
            Op::Create { id, kind, props } => {
                w_u8(&mut out, 1);
                w_i32(&mut out, *id);
                w_u16(&mut out, kind.len() as u16);
                out.extend_from_slice(kind.as_bytes());
                w_props(&mut out, props);
            }
            Op::Update { id, props } => {
                w_u8(&mut out, 2);
                w_i32(&mut out, *id);
                w_props(&mut out, props);
            }
            Op::Children { id, ids } => {
                w_u8(&mut out, 3);
                w_i32(&mut out, *id);
                w_i32(&mut out, ids.len() as i32);
                for child in ids {
                    w_i32(&mut out, *child);
                }
            }
            Op::Delete { ids } => {
                w_u8(&mut out, 4);
                w_i32(&mut out, ids.len() as i32);
                for child in ids {
                    w_i32(&mut out, *child);
                }
            }
            Op::Root { id } => {
                w_u8(&mut out, 5);
                w_i32(&mut out, *id);
            }
            Op::Focus { id } => {
                w_u8(&mut out, 6);
                match id {
                    Some(id) => {
                        w_u8(&mut out, 1);
                        w_i32(&mut out, *id);
                    }
                    None => w_u8(&mut out, 0),
                }
            }
            Op::ScrollTo { id, value } => {
                w_u8(&mut out, 7);
                w_i32(&mut out, *id);
                w_value(&mut out, value);
            }
            Op::RequestFrame => w_u8(&mut out, 8),
            Op::Motion { words } => {
                w_u8(&mut out, 9);
                w_i32(&mut out, words.len() as i32);
                for word in words {
                    w_i32(&mut out, *word);
                }
            }
            Op::ChildEdits { id, edits } => {
                w_u8(&mut out, 10);
                w_i32(&mut out, *id);
                w_i32(&mut out, edits.len() as i32);
                for (keep, del, ins) in edits {
                    w_i32(&mut out, *keep);
                    w_i32(&mut out, *del);
                    w_i32(&mut out, ins.len() as i32);
                    for child in ins {
                        w_i32(&mut out, *child);
                    }
                }
            }
        }
    }
    out
}

/// The native settings row repurposed as the Sleepy settings entry. Atomic
/// because the dispatch sink reads it while a UI batch is being filtered.
static SLEEPY_ROW: AtomicI32 = AtomicI32::new(-1);

/// Maximum tracked UI nodes before clearing to avoid unbounded growth if a
/// Delete is missed; a new Root clears the tree anyway.
const MAX_TRACKED_NODES: usize = 16_384;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum NodeKind {
    View,
    Image,
    Anim,
    Text,
    #[default]
    Other,
}

impl NodeKind {
    fn from_wire(kind: &str) -> Self {
        match kind {
            "view" | "stack" | "flow" => Self::View,
            "image" => Self::Image,
            "lottie" | "rive" | "player" | "video" | "vector_anim" | "swipeFill" => Self::Anim,
            "text" => Self::Text,
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Default)]
struct NodeInfo {
    kind: NodeKind,
    excluded_surface: bool,
    protected: bool,
    banner_container: bool,
    has_visual_bg: bool,
    is_avatar: bool,
    is_banner: bool,
    short_tag_text: bool,
    non_cosmetic_leaf: bool,
    id_deco: bool,
    asset_deco: bool,
    hint_deco: bool,
    id_tag: bool,
    asset_tag: bool,
    hint_tag: bool,
    is_promo: bool,
    is_pending: bool,
    has_non_cosmetic_id: bool,
    parent: Option<i32>,
    children: Vec<i32>,
}

impl NodeInfo {
    fn direct_decoration(&self) -> bool {
        self.id_deco || self.asset_deco || self.hint_deco
    }

    fn direct_tag(&self) -> bool {
        self.id_tag || self.asset_tag || self.hint_tag
    }
}

/// Process-wide mirror of the active UI-op tree and collapsed node set. A promo
/// or cosmetic node can be created in one batch and updated or parented in a
/// later one, so decisions persist until Delete or Root.
#[derive(Default)]
struct UiTree {
    nodes: HashMap<i32, NodeInfo>,
    hidden: HashSet<i32>,
}

static UI_TREE: LazyLock<Mutex<UiTree>> = LazyLock::new(Mutex::default);

fn prop_str(props: &[(u16, Value)], key: u16) -> Option<&str> {
    props
        .iter()
        .find(|(k, _)| *k == key)
        .and_then(|(_, value)| match value {
            Value::Str(s) => Some(s.as_str()),
            _ => None,
        })
}

fn has_prop(props: &[(u16, Value)], key: u16) -> bool {
    props.iter().any(|(k, _)| *k == key)
}

fn pressable(props: &[(u16, Value)]) -> bool {
    let from_on = props
        .iter()
        .find(|(k, _)| *k == ON)
        .is_some_and(|(_, value)| match value {
            Value::Arr(items) => items.iter().any(|item| match item {
                Value::Str(event) => ["press", "navigate", "longpress"]
                    .iter()
                    .any(|needle| contains_ignore_ascii_case(event, needle)),
                _ => false,
            }),
            _ => false,
        });
    let role = prop_str(props, ROLE).unwrap_or_default();
    from_on
        || contains_ignore_ascii_case(role, "button")
        || contains_ignore_ascii_case(role, "link")
}

fn contains_ignore_ascii_case(haystack: &str, needle: &str) -> bool {
    let needle = needle.as_bytes();
    !needle.is_empty()
        && haystack.len() >= needle.len()
        && haystack
            .as_bytes()
            .windows(needle.len())
            .any(|part| part.eq_ignore_ascii_case(needle))
}

fn starts_with_ignore_ascii_case(value: &str, prefix: &str) -> bool {
    value.len() >= prefix.len()
        && value.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
}

fn ends_with_ignore_ascii_case(value: &str, suffix: &str) -> bool {
    value.len() >= suffix.len()
        && value.as_bytes()[value.len() - suffix.len()..].eq_ignore_ascii_case(suffix.as_bytes())
}

fn promo_strings(props: &[(u16, Value)]) -> (&str, &str, &str, &str) {
    (
        prop_str(props, ACCESSIBILITY_ID).unwrap_or_default(),
        prop_str(props, ACCESSIBILITY_LABEL).unwrap_or_default(),
        prop_str(props, TEXT).unwrap_or_default(),
        prop_str(props, URI).unwrap_or_default(),
    )
}

fn in_message(aid: &str, label: &str) -> bool {
    starts_with_ignore_ascii_case(aid, "message.")
        || starts_with_ignore_ascii_case(aid, "message_")
        || starts_with_ignore_ascii_case(aid, "message-")
        || contains_ignore_ascii_case(aid, "message.content")
        || contains_ignore_ascii_case(label, "message")
}

fn matches_promo(props: &[(u16, Value)], is_pressable: bool) -> bool {
    let (aid, label, text, _uri) = promo_strings(props);
    if in_message(aid, label) {
        return false;
    }
    // Exact view ids and explicit marketing ids come first. They are
    // unambiguous even when the id mentions a profile, as the profile upsell
    // CTAs do.
    // A broad word match hid channels, settings rows and people's names on
    // 357.4.
    const IDS: &[&str] = &[
        "dm-nitro-row",
        "dm-shop-row",
        "dm-quests",
        "dm-orbs",
        "dm-premium-row",
        "dm-store-row",
        "dm-wishlist-row",
        "dm-family-center",
        // The Settings overview rows use the visible label as their id.
        "shop",
        "quests",
        "nitro",
        "premium",
        "orbs",
        "wishlist",
        "boost",
        "boosts",
        "server boost",
        "server boosts",
        "orbs-balance",
        "orb-balance",
        "wishlist-tab",
        "shop-tab",
        "store-tab",
        "nitro-tab",
        "premium-tab",
        "quests-tab",
        "gift-tab",
        "collectibles-tab",
        "promo-card",
        "promo-banner",
        "upsell-banner",
        "nitro-home",
        "nitro-upsell",
        "premium-upsell",
        "boost-upsell",
        "shop-upsell",
        "gift-upsell",
        "server-tag-upsell",
        "profile-upsell",
        "guild-profile-cta",
        "you-expiring-trial-card",
        "you-expiring-trial-copy",
        "you-expiring-trial-close",
        "you-expiring-trial-claim",
        "trial-card",
        "premium-plan-select",
        "plan-select",
        "bundle-banner",
        "gift-promo",
        "gift-promo-claim-title",
        "gift-promo-copy",
        "gift-promo-more",
        "gift-promo-button-box",
        "gift-subscriptions",
        "gift-tier-0",
        "gift-tier-2",
        "collectibles-shop",
        "storefront-product-details",
        "storefront-gift-modal",
        "social-layer-storefront",
        "quest-home",
        "guild.action:server_boosts",
        "guild.action:role_subscriptions",
        "guild.action:server_subscriptions",
        "guild.action:subscriptions",
        "guild.action:creator_monetization",
        "guild.action:premium_progress_bar",
        "guild.action:premium_progress",
        "guild.action:boost_goal",
        "tab-boost",
        "tab-shop",
        "applied-boosts",
        "boost-goal-menu",
        "channel-list-boost-goal",
        "channel-list-shop",
        "channel-list-store",
        "boost-goal",
        "boost-row",
        "boost-banner",
        "boost-progress",
        "guild-boost",
        "gb-applied-card",
        "gb-applied-row",
        "guild-shop",
        "server-shop",
        "game-shop-row",
        "server_shop",
        "guild_shop",
        "game_server_shop",
        "guild-subscriptions",
        "role-subscriptions",
        "subscriptions",
        "server subscriptions",
        "server subscription",
        "manage_subscriptions",
        "premium_guild_subscriptions_sidebar_item",
        "premium_guild_subscriptions_category",
        "premium_guild_subscriptions_settings",
        "premium_guild_subscriptions_panel",
        "server-subscriptions",
        "server_store",
        "guild_store",
        "server shop",
        "server store",
        "dm-header-staff-tag",
        "member-group-staff-tag",
        "staff-tag",
    ];
    if IDS.iter().any(|id| aid.eq_ignore_ascii_case(id)) {
        return true;
    }
    // Server boost, shop and marketing surfaces carry family prefixes; each
    // child (hero, tab, row, checkout) belongs to the same surface.
    const PREFIXES: &[&str] = &[
        "guild-shop",
        "server-shop",
        "game-server-shop",
        "game-shop-",
        "game_shop-",
        "guild-powerups",
        "guild-boosting",
        "guild.action:server_boosts",
        "guild.action:role_subscriptions",
        "guild.action:server_subscriptions",
        "guild.action:creator_monetization",
        "guild.action:premium_progress",
        "guild.action:boost_goal",
        "channel-list-boost",
        "channel_list_boost",
        "channel-list-header-boost",
        "guild-header-boost",
        "guild-header-boost-goal",
        "boost-goal-",
        "boost-goal",
        "boost_goal",
        "boost-row",
        "boost_row",
        "boost-banner",
        "boost_banner",
        "boost-progress",
        "boost_progress",
        "guild-boost",
        "guild_boost",
        "server_shop",
        "guild_shop",
        "game_server_shop",
        "guild-role-subscriptions",
        "server-subscriptions",
        "server subscriptions",
        "server subscription",
        "role-subscriptions",
        "guild-subscriptions",
        "premium_guild_subscriptions",
        "server_store",
        "guild_store",
        "nitro",
        "premium",
        "promo-",
        "upsell",
        "upgrade",
        "premium-",
        "premium_",
        "upsell-",
        "trial-",
        "bundle-",
        "gift-promo",
        "server-tag-upsell",
        "profile-upsell",
        "guild-profile-cta",
        "collectibles-shop",
        "storefront-",
        "plan-select",
        "orbs-",
        "quest-home",
        "dm-header-staff-tag",
        "member-group-staff-tag",
        "staff-tag",
        "not-staff",
        "non-staff",
    ];
    if PREFIXES
        .iter()
        .any(|prefix| starts_with_ignore_ascii_case(aid, prefix))
    {
        return true;
    }
    // Catch a shop or boost surface whose id has a longer family name. A
    // channel, DM or member row keeps its own id so a channel named Shop or
    // Boosters still renders.
    const ROW_PREFIXES: &[&str] = &["channel-", "dm-", "member-", "user-", "guild-member-"];
    let row = ROW_PREFIXES
        .iter()
        .any(|prefix| starts_with_ignore_ascii_case(aid, prefix))
        || starts_with_ignore_ascii_case(aid, "voice")
        || starts_with_ignore_ascii_case(aid, "stage")
        || starts_with_ignore_ascii_case(aid, "thread")
        || starts_with_ignore_ascii_case(aid, "guild.action:")
        || starts_with_ignore_ascii_case(aid, "guild-");
    if !row && (contains_ignore_ascii_case(aid, "shop") || contains_ignore_ascii_case(aid, "boost"))
    {
        return true;
    }
    // Exact short row labels, matched on the label or text, never a substring.
    // Settings, profiles, avatars, channels, DMs and servers are never
    // promotion surfaces by label: a channel, person or server can be named
    // Shop, Quests or Nitro.
    if [
        "settings",
        "profile",
        "member",
        "user",
        "avatar",
        "channel",
        "dm-row",
        "guild",
        "voice",
        "stage",
        "thread",
        "call",
    ]
    .iter()
    .any(|part| contains_ignore_ascii_case(aid, part))
    {
        return false;
    }
    // A phrase label is only a promotion row when the node is pressable; a
    // message body can contain the same words.
    if !is_pressable {
        return false;
    }
    // Phrases only. A single word like "shop" can be a channel name, and a
    // broad label match once hid real channels on 357.4.
    const EXACT: &[&str] = &[
        "shop",
        "quests",
        "nitro",
        "wishlist",
        "orbs",
        "orbs balance",
        "server boost",
        "server boosts",
        "server shop",
        "server store",
        "try nitro",
        "get nitro",
        "get boosts",
        "gift nitro",
        "nitro gift",
    ];
    let exact = |value: &str| {
        let value = value.trim();
        !value.is_empty()
            && value.len() <= 24
            && EXACT.iter().any(|phrase| value.eq_ignore_ascii_case(phrase))
    };
    exact(label)
        || exact(text)
        || starts_with_ignore_ascii_case(label, "quests,")
        || starts_with_ignore_ascii_case(label, "shop,")
        || starts_with_ignore_ascii_case(label, "nitro,")
}

/// Splits an accessibility id on non-alphanumeric separators and camelCase or
/// letter-digit boundaries into lowercase tokens so hyphen, underscore and
/// camelCase ids match uniformly.
fn tokenize_id(aid: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut prev: Option<char> = None;
    let mut chars = aid.chars().peekable();
    while let Some(ch) = chars.next() {
        if !ch.is_alphanumeric() {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
            prev = Some(ch);
            continue;
        }
        let next = chars.peek().copied();
        let camel_split = ch.is_ascii_uppercase()
            && (prev.is_some_and(|p| p.is_ascii_lowercase() || p.is_ascii_digit())
                || (prev.is_some_and(|p| p.is_ascii_uppercase())
                    && next.is_some_and(|n| n.is_ascii_lowercase())));
        let digit_split = ch.is_ascii_digit() && prev.is_some_and(|p| p.is_ascii_alphabetic());
        if !current.is_empty() && (camel_split || digit_split) {
            tokens.push(std::mem::take(&mut current));
        }
        current.push(ch.to_ascii_lowercase());
        prev = Some(ch);
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

fn eq_or_plural(token: &str, base: &str) -> bool {
    token == base || token.strip_suffix('s') == Some(base)
}

fn has_token_seq(tokens: &[String], seq: &[&str], plural_last: bool) -> bool {
    let Some((&last, prefix)) = seq.split_last() else {
        return false;
    };
    tokens.windows(seq.len()).any(|window| {
        let (head, tail) = window.split_at(prefix.len());
        head.iter().zip(prefix).all(|(t, s)| t == s)
            && if plural_last {
                eq_or_plural(&tail[0], last)
            } else {
                tail[0] == last
            }
    })
}

/// Excludes ordinary chat, channel, topic, forum, settings and unsaved
/// surfaces so decoration and server-tag rules cannot hide real navigation or
/// editing UI.
fn is_excluded_cosmetic_surface(tokens: &[String]) -> bool {
    tokens.iter().any(|t| {
        matches!(
            t.as_str(),
            "channel" | "topic" | "forum" | "chat" | "settings" | "unsaved"
        )
    }) || has_token_seq(tokens, &["message", "content"], false)
        || has_token_seq(tokens, &["message", "body"], false)
        || has_token_seq(tokens, &["message", "text"], false)
}

fn id_props(props: &[(u16, Value)]) -> impl Iterator<Item = &str> {
    [ACCESSIBILITY_ID, NATIVE_ID, ID_PROP]
        .into_iter()
        .filter_map(|key| prop_str(props, key))
        .filter(|s| !s.is_empty())
}

fn is_excluded_id(aid: &str) -> bool {
    let tokens = tokenize_id(aid);
    is_excluded_cosmetic_surface(&tokens)
}

fn is_banner_container_id(aid: &str) -> bool {
    starts_with_ignore_ascii_case(aid, "you-banner-")
        || starts_with_ignore_ascii_case(aid, "profile-banner-")
        || starts_with_ignore_ascii_case(aid, "you_banner_")
        || starts_with_ignore_ascii_case(aid, "profile_banner_")
}

fn is_protected_container_id(aid: &str) -> bool {
    if [
        "you-root",
        "you-scroll",
        "you-tab-pages",
        "you-bar",
        "you-nav",
        "you_tab_settings_button",
        "profile-scroll",
        "profile-tab-pages",
        "profile-name",
        "profile-avatar",
        "profile-stage",
        "profile-header",
        "profile-body",
        "main-tabs-dock-frame",
        "composer-controls-frame",
    ]
    .iter()
    .any(|exact| aid.eq_ignore_ascii_case(exact))
        || starts_with_ignore_ascii_case(aid, "you.status_")
        || starts_with_ignore_ascii_case(aid, "dm-row")
        || starts_with_ignore_ascii_case(aid, "navigation.")
        || starts_with_ignore_ascii_case(aid, "guild.")
        || starts_with_ignore_ascii_case(aid, "member-row")
        || starts_with_ignore_ascii_case(aid, "user-row")
        || starts_with_ignore_ascii_case(aid, "message.")
    {
        return true;
    }
    let tokens = tokenize_id(aid);
    tokens.iter().any(|t| {
        matches!(
            t.as_str(),
            "avatar"
                | "root"
                | "scroll"
                | "tab"
                | "tabs"
                | "nav"
                | "dock"
                | "composer"
                | "input"
                | "sheet"
                | "modal"
                | "stage"
                | "status"
        )
    })
}

fn is_avatar_id(aid: &str) -> bool {
    starts_with_ignore_ascii_case(aid, "you.status_")
        || (contains_ignore_ascii_case(aid, "avatar") && !matches_decoration_id(aid))
}

fn is_non_cosmetic_media_uri(value: &str) -> bool {
    [
        "/attachments/",
        "/ephemeral-attachments/",
        "/external/",
        "/emojis/",
        "/stickers/",
        "/avatars/",
        "/embed/avatars/",
        "/banners/",
        "/icons/",
        "/splashes/",
        "/discovery-splashes/",
        "/app-icons/",
        "/app-assets/",
    ]
    .iter()
    .any(|seg| contains_ignore_ascii_case(value, seg))
}

fn is_avatar_media_uri(value: &str) -> bool {
    contains_ignore_ascii_case(value, "/avatars/")
        || contains_ignore_ascii_case(value, "/embed/avatars/")
}

fn is_banner_media_uri(value: &str) -> bool {
    contains_ignore_ascii_case(value, "/banners/")
}

fn is_discord_or_local_asset(value: &str) -> bool {
    !value.contains("://")
        || starts_with_ignore_ascii_case(value, "res://")
        || starts_with_ignore_ascii_case(value, "asset://")
        || starts_with_ignore_ascii_case(value, "file://")
        || contains_ignore_ascii_case(value, "discordapp.com")
        || contains_ignore_ascii_case(value, "discordapp.net")
        || contains_ignore_ascii_case(value, "discord.com")
        || contains_ignore_ascii_case(value, "discord.media")
}

fn matches_decoration_asset_str(value: &str) -> bool {
    if value.is_empty() || is_non_cosmetic_media_uri(value) || !is_discord_or_local_asset(value) {
        return false;
    }
    [
        "avatar-decoration-presets",
        "avatar-decorations",
        "avatar_decorations",
        "avatar-decoration",
        "avatar_decoration",
        "profile_effects",
        "profile-effects",
        "profile_effect",
        "profile-effect",
        "profile_frames",
        "profile-frames",
        "profile_frame",
        "profile-frame",
        "nameplate",
        "/assets/collectibles/",
        "/collectibles/",
    ]
    .iter()
    .any(|needle| contains_ignore_ascii_case(value, needle))
}

fn matches_server_tag_asset_str(value: &str) -> bool {
    if value.is_empty() || is_non_cosmetic_media_uri(value) || !is_discord_or_local_asset(value) {
        return false;
    }
    [
        "/clan-badges/",
        "/clan_badges/",
        "clan-badge",
        "clan_badge",
        "/guild-tag-badges/",
        "/guild_tag_badges/",
        "/guild-tags/",
        "/guild_tags/",
        "/server-tags/",
        "/server_tags/",
        "/clan-tags/",
        "/clan_tags/",
        "guild_tag",
        "guild-tag",
        "server_tag",
        "server-tag",
        "clan_tag",
        "clan-tag",
    ]
    .iter()
    .any(|needle| contains_ignore_ascii_case(value, needle))
}

fn visit_value_strings(value: &Value, depth: u8, pred: fn(&str) -> bool) -> bool {
    if depth > 4 {
        return false;
    }
    match value {
        Value::Str(s) => pred(s),
        Value::Arr(items) => items
            .iter()
            .any(|item| visit_value_strings(item, depth + 1, pred)),
        Value::Obj(entries) => entries
            .iter()
            .any(|(_, val)| visit_value_strings(val, depth + 1, pred)),
        Value::Map(entries) => entries
            .iter()
            .any(|(k, val)| pred(k) || visit_value_strings(val, depth + 1, pred)),
        _ => false,
    }
}

const ASSET_KEYS: [u16; 8] = [
    URI,
    SRC,
    POSTER,
    CACHE_KEY,
    ARTBOARD,
    STATE_MACHINE,
    FRAME_NAME,
    REFERENCED_ASSETS,
];

fn props_match_asset(props: &[(u16, Value)], pred: fn(&str) -> bool) -> bool {
    props.iter().any(|(key, val)| {
        ASSET_KEYS.contains(key) && visit_value_strings(val, 0, pred)
    })
}

fn has_media_uri_prop(props: &[(u16, Value)]) -> bool {
    props.iter().any(|(key, val)| {
        matches!(*key, URI | SRC | POSTER) && matches!(val, Value::Str(s) if !s.is_empty())
    })
}

fn is_non_zero_visual_prop(val: &Value) -> bool {
    !matches!(val, Value::Null | Value::Bool(false) | Value::I32(0) | Value::I64(0))
}

fn matches_label_phrase(raw: &str, phrase: &str) -> bool {
    let s = raw.trim();
    if s.is_empty() || s.len() > 48 {
        return false;
    }
    if [
        "channel",
        "unread",
        "mentions",
        "settings",
        "message",
        ", online",
        ", offline",
        ", idle",
        ", do not disturb",
        ", dnd",
        ", streaming",
        ", typing",
    ]
    .iter()
    .any(|excl| contains_ignore_ascii_case(s, excl))
    {
        return false;
    }
    if s.eq_ignore_ascii_case(phrase) {
        return true;
    }
    let after_prefix = s.len() > phrase.len()
        && starts_with_ignore_ascii_case(s, phrase)
        && matches!(s.as_bytes()[phrase.len()], b':' | b',' | b' ' | b'-');
    let before_suffix = s.len() > phrase.len() + 1
        && ends_with_ignore_ascii_case(s, phrase)
        && matches!(
            s.as_bytes()[s.len() - phrase.len() - 1],
            b' ' | b':' | b',' | b'-'
        );
    after_prefix || before_suffix
}

fn matches_cosmetic_hint(props: &[(u16, Value)], phrases: &[&str], strict_nameplate: bool) -> bool {
    let hint_hit = [ACCESSIBILITY_HINT, ACCESSIBILITY_ROLE_DESC, ACCESSIBILITY_TAP_LABEL]
        .into_iter()
        .filter_map(|k| prop_str(props, k))
        .any(|s| {
            !contains_ignore_ascii_case(s, "message")
                && !contains_ignore_ascii_case(s, "settings")
                && !contains_ignore_ascii_case(s, "channel")
                && phrases.iter().any(|p| contains_ignore_ascii_case(s, p))
        });
    if hint_hit {
        return true;
    }
    [
        ACCESSIBILITY_LABEL,
        PARITY_LABEL,
        PARITY_EXPLICIT_LABEL,
        ACCESSIBILITY_TEXT,
    ]
    .into_iter()
    .filter_map(|k| prop_str(props, k))
    .any(|s| {
        phrases.iter().any(|p| {
            if strict_nameplate && *p == "nameplate" {
                let trimmed = s.trim();
                trimmed.len() <= 48
                    && (starts_with_ignore_ascii_case(trimmed, "nameplate:")
                        || ends_with_ignore_ascii_case(trimmed, ", nameplate")
                        || ends_with_ignore_ascii_case(trimmed, ": nameplate"))
            } else {
                matches_label_phrase(s, p)
            }
        })
    })
}

fn matches_decoration_hint(props: &[(u16, Value)]) -> bool {
    const PHRASES: &[&str] = &[
        "avatar decoration",
        "profile decoration",
        "profile effect",
        "profile frame",
        "nameplate",
    ];
    matches_cosmetic_hint(props, PHRASES, true)
}

fn matches_server_tag_hint(props: &[(u16, Value)]) -> bool {
    const PHRASES: &[&str] = &["server tag", "guild tag", "clan tag"];
    matches_cosmetic_hint(props, PHRASES, false)
}

fn matches_decoration_id(aid: &str) -> bool {
    if aid.is_empty()
        || !["decoration", "nameplate", "frame", "effect", "collectible"]
            .iter()
            .any(|hint| contains_ignore_ascii_case(aid, hint))
    {
        return false;
    }
    let tokens = tokenize_id(aid);
    if is_excluded_cosmetic_surface(&tokens) {
        return false;
    }
    tokens.iter().any(|t| eq_or_plural(t, "nameplate"))
        || has_token_seq(&tokens, &["avatar", "decoration"], true)
        || has_token_seq(&tokens, &["profile", "decoration"], true)
        || has_token_seq(&tokens, &["you", "decoration"], true)
        || has_token_seq(&tokens, &["member", "decoration"], true)
        || has_token_seq(&tokens, &["user", "decoration"], true)
        || has_token_seq(&tokens, &["banner", "decoration"], true)
        || has_token_seq(&tokens, &["collectible", "decoration"], true)
        || has_token_seq(&tokens, &["profile", "frame"], true)
        || has_token_seq(&tokens, &["profile", "preview", "frame"], true)
        || has_token_seq(&tokens, &["preview", "profile", "frame"], true)
        || has_token_seq(&tokens, &["you", "frame"], true)
        || has_token_seq(&tokens, &["banner", "frame"], true)
        || has_token_seq(&tokens, &["avatar", "frame"], true)
        || has_token_seq(&tokens, &["collectible", "frame"], true)
        || has_token_seq(&tokens, &["profile", "effect"], true)
        || has_token_seq(&tokens, &["profile", "preview", "effect"], true)
        || has_token_seq(&tokens, &["preview", "profile", "effect"], true)
        || has_token_seq(&tokens, &["you", "effect"], true)
        || has_token_seq(&tokens, &["banner", "effect"], true)
        || has_token_seq(&tokens, &["avatar", "effect"], true)
        || has_token_seq(&tokens, &["collectible", "effect"], true)
        || has_token_seq(&tokens, &["profile", "collectible"], true)
        || has_token_seq(&tokens, &["you", "collectible"], true)
}

fn matches_server_tag_id(aid: &str) -> bool {
    if aid.is_empty()
        || (!contains_ignore_ascii_case(aid, "tag")
            && !contains_ignore_ascii_case(aid, "primary")
            && !contains_ignore_ascii_case(aid, "clan"))
    {
        return false;
    }
    let tokens = tokenize_id(aid);
    if is_excluded_cosmetic_surface(&tokens) {
        return false;
    }
    if has_token_seq(&tokens, &["server", "tag"], true)
        || has_token_seq(&tokens, &["guild", "tag"], true)
        || has_token_seq(&tokens, &["clan", "tag"], true)
        || has_token_seq(&tokens, &["clan", "badge"], true)
        || has_token_seq(&tokens, &["primary", "guild"], false)
        || has_token_seq(&tokens, &["tag", "after", "text"], false)
        || has_token_seq(&tokens, &["message", "header", "tag"], true)
    {
        return true;
    }
    // Any profile, member, DM, author, you or user container carrying a `-tag` segment.
    let surface_idx = tokens.iter().position(|t| {
        matches!(
            t.as_str(),
            "profile" | "member" | "dm" | "author" | "you" | "user" | "username" | "identity"
        )
    });
    surface_idx.is_some_and(|idx| tokens[idx + 1..].iter().any(|t| eq_or_plural(t, "tag")))
}

/// Profile decoration surfaces (avatar decorations, nameplates, frames and
/// effects) across profile, guild-profile, preview and participant views.
#[cfg(test)]
fn matches_decoration(props: &[(u16, Value)]) -> bool {
    let mut tree = UiTree::default();
    tree.upsert_props(0, Some(NodeKind::View), props, false);
    tree.nodes
        .get(&0)
        .is_some_and(|info| !info.excluded_surface && info.direct_decoration())
}

/// Server/guild/clan tag surfaces across profile, member, DM and
/// message-author views.
#[cfg(test)]
fn matches_server_tag(props: &[(u16, Value)]) -> bool {
    let mut tree = UiTree::default();
    tree.upsert_props(0, Some(NodeKind::View), props, false);
    tree.nodes
        .get(&0)
        .is_some_and(|info| !info.excluded_surface && info.direct_tag())
}

/// Exact accessibility ids of the pending-request badges. The request rows and
/// the Pending tab stay; only the number disappears.
fn matches_pending_count(props: &[(u16, Value)]) -> bool {
    let aid = prop_str(props, ACCESSIBILITY_ID).unwrap_or_default();
    ["dm-friends-badge", "dm-message-requests-badge", "dm-premium-offers-badge"]
        .iter()
        .any(|id| aid.eq_ignore_ascii_case(id))
}

fn strip_haptics(props: &mut Vec<(u16, Value)>) -> bool {
    let before = props.len();
    props.retain(|(key, _)| !HAPTIC.contains(key));
    props.len() != before
}

fn set_string_prop(props: &mut Vec<(u16, Value)>, key: u16, value: &str) {
    if let Some(slot) = props.iter_mut().find(|(candidate, _)| *candidate == key) {
        slot.1 = Value::Str(value.to_owned());
    } else {
        props.push((key, Value::Str(value.to_owned())));
    }
}

/// The native Settings row that opens Phoenix's Early Access page. The
/// minimal build has no Phoenix plugins, so this row becomes the Sleepy
/// settings entry; its press is intercepted in the dispatch sink.
fn matches_sleepy_row(props: &[(u16, Value)], is_pressable: bool) -> bool {
    if !is_pressable {
        return false;
    }
    let (aid, label, text, _) = promo_strings(props);
    if in_message(aid, label)
        || ["channel", "user", "profile", "member", "avatar", "guild"]
            .iter()
            .any(|part| contains_ignore_ascii_case(aid, part))
    {
        return false;
    }
    // The Settings row is "Phoenix, Early Access" (label) with the visible
    // text "Phoenix". The comma form is unambiguous. A bare "Phoenix" also
    // needs a Settings/Phoenix accessibility id so a DM named Phoenix is not
    // repurposed.
    if starts_with_ignore_ascii_case(label, "phoenix,") {
        return true;
    }
    let settings = contains_ignore_ascii_case(aid, "settings")
        || contains_ignore_ascii_case(aid, "phoenix");
    settings && (label.eq_ignore_ascii_case("phoenix") || text.eq_ignore_ascii_case("phoenix"))
}

fn rewrite_sleepy_row(props: &mut Vec<(u16, Value)>) -> bool {
    let mut changed = prop_str(props, ACCESSIBILITY_LABEL) != Some(SLEEPY_LABEL)
        || prop_str(props, ACCESSIBILITY_ID) != Some(SLEEPY_ID);
    set_string_prop(props, ACCESSIBILITY_LABEL, SLEEPY_LABEL);
    set_string_prop(props, ACCESSIBILITY_ID, SLEEPY_ID);
    if let Some(Value::Str(text)) = props
        .iter_mut()
        .find(|(key, _)| *key == TEXT)
        .map(|(_, value)| value)
    {
        if text.eq_ignore_ascii_case("phoenix") {
            *text = SLEEPY_LABEL.to_owned();
            changed = true;
        }
    }
    changed
}

/// The row's visible label and "EARLY ACCESS" child are separate nodes; rename
/// them in the same batch and in later updates while the row exists.
fn rename_sleepy_text(props: &mut [(u16, Value)]) -> bool {
    let aid = prop_str(props, ACCESSIBILITY_ID).unwrap_or_default();
    let label = prop_str(props, ACCESSIBILITY_LABEL).unwrap_or_default();
    // While Settings is open, message bodies, channel names and profile text
    // can also contain "phoenix" or "early access"; only the settings row's
    // copy is renamed.
    if in_message(aid, label)
        || ["channel", "user", "profile", "member", "avatar", "guild"]
            .iter()
            .any(|part| contains_ignore_ascii_case(aid, part))
    {
        return false;
    }
    let mut changed = false;
    for (key, value) in props {
        if !matches!(*key, TEXT | ACCESSIBILITY_LABEL) {
            continue;
        }
        let Value::Str(text) = value else {
            continue;
        };
        if text.eq_ignore_ascii_case("phoenix")
            || starts_with_ignore_ascii_case(text, "phoenix,")
        {
            *text = SLEEPY_LABEL.to_owned();
            changed = true;
        } else if text.eq_ignore_ascii_case("early access") {
            *text = "Native filters".to_owned();
            changed = true;
        }
    }
    changed
}

fn hide_props() -> Vec<(u16, Value)> {
    vec![
        (HIDDEN, Value::Bool(true)),
        (VISIBLE, Value::Bool(false)),
        (ACCESSIBILITY_HIDDEN, Value::Bool(true)),
        (ACTIVE_HIDDEN, Value::Bool(true)),
        (WIDTH, Value::F64(0.0)),
        (HEIGHT, Value::F64(0.0)),
        (ACTIVE_WIDTH, Value::F64(0.0)),
        (ACTIVE_HEIGHT, Value::F64(0.0)),
        (FLEX, Value::F64(0.0)),
        (FLEX_BASIS, Value::F64(0.0)),
        (MIN_WIDTH, Value::F64(0.0)),
        (MIN_HEIGHT, Value::F64(0.0)),
        (MAX_WIDTH, Value::F64(0.0)),
        (MAX_HEIGHT, Value::F64(0.0)),
        (MARGIN, Value::Rect([0.0; 4])),
        (PADDING, Value::Rect([0.0; 4])),
        (ON, Value::Arr(Vec::new())),
    ]
}

fn apply_hide(props: &mut Vec<(u16, Value)>) {
    for (key, value) in hide_props() {
        if let Some(slot) = props.iter_mut().find(|(k, _)| *k == key) {
            slot.1 = value;
        } else {
            props.push((key, value));
        }
    }
}

impl UiTree {
    fn clear(&mut self) {
        self.nodes.clear();
        self.hidden.clear();
    }

    fn upsert_props(
        &mut self,
        id: i32,
        kind: Option<NodeKind>,
        props: &[(u16, Value)],
        is_pressable: bool,
    ) {
        if let Some(node_kind) = kind {
            let prev_parent = self.nodes.get(&id).and_then(|n| n.parent);
            let mut info = NodeInfo {
                kind: node_kind,
                parent: prev_parent,
                ..NodeInfo::default()
            };
            if node_kind == NodeKind::Other {
                info.non_cosmetic_leaf = true;
            }
            self.nodes.insert(id, info);
        }
        let info = self.nodes.entry(id).or_default();
        if matches_promo(props, is_pressable) {
            info.is_promo = true;
        }
        if matches_pending_count(props) {
            info.is_pending = true;
        }
        let has_id = id_props(props).next().is_some();
        if has_id {
            info.excluded_surface = id_props(props).any(|a| {
                is_excluded_id(a)
                    || starts_with_ignore_ascii_case(a, "message.content")
                    || contains_ignore_ascii_case(a, "message.content")
            });
            info.id_deco = !info.excluded_surface && id_props(props).any(matches_decoration_id);
            info.id_tag = !info.excluded_surface && id_props(props).any(matches_server_tag_id);
            info.banner_container = !info.excluded_surface
                && !info.id_deco
                && !info.id_tag
                && id_props(props).any(is_banner_container_id);
            info.protected = !info.id_deco
                && !info.id_tag
                && !info.is_promo
                && !info.is_pending
                && id_props(props).any(is_protected_container_id);
            if id_props(props).any(is_avatar_id) {
                info.is_avatar = true;
            }
            info.has_non_cosmetic_id = id_props(props).any(|a| {
                !["tag", "decorat", "nameplate", "frame", "effect", "collectible", "clan", "guild", "badge", "chiplet"]
                    .iter()
                    .any(|h| contains_ignore_ascii_case(a, h))
            });
            if info.excluded_surface {
                info.asset_deco = false;
                info.asset_tag = false;
                info.hint_deco = false;
                info.hint_tag = false;
            }
        }
        if props.iter().any(|(k, _)| ASSET_KEYS.contains(k)) {
            if props_match_asset(props, is_avatar_media_uri) {
                info.is_avatar = true;
            }
            if props_match_asset(props, is_banner_media_uri) {
                info.is_banner = true;
            }
            info.asset_deco =
                !info.excluded_surface && props_match_asset(props, matches_decoration_asset_str);
            info.asset_tag =
                !info.excluded_surface && props_match_asset(props, matches_server_tag_asset_str);
            if matches!(info.kind, NodeKind::Image | NodeKind::Anim) && has_media_uri_prop(props)
            {
                info.non_cosmetic_leaf =
                    !info.asset_deco && !info.asset_tag && !info.id_deco && !info.id_tag;
            }
        }
        if let Some(text) = prop_str(props, TEXT) {
            let trimmed = text.trim();
            if !trimmed.is_empty()
                && trimmed.chars().count() <= 6
                && !trimmed.chars().any(char::is_whitespace)
            {
                info.short_tag_text = true;
                info.non_cosmetic_leaf = false;
            } else {
                info.short_tag_text = false;
                info.non_cosmetic_leaf = true;
            }
        }
        if has_prop(props, BACKGROUND) || has_prop(props, BACKGROUND_GRADIENT) {
            info.has_visual_bg = props.iter().any(|(k, v)| {
                (*k == BACKGROUND || *k == BACKGROUND_GRADIENT) && is_non_zero_visual_prop(v)
            });
        }
        if [
            ACCESSIBILITY_HINT,
            ACCESSIBILITY_ROLE_DESC,
            ACCESSIBILITY_TAP_LABEL,
            ACCESSIBILITY_LABEL,
            PARITY_LABEL,
            PARITY_EXPLICIT_LABEL,
            ACCESSIBILITY_TEXT,
        ]
        .into_iter()
        .any(|k| has_prop(props, k))
        {
            let allow_hint = !info.excluded_surface
                && !info.protected
                && !info.banner_container
                && !info.has_non_cosmetic_id;
            info.hint_deco = allow_hint && matches_decoration_hint(props);
            info.hint_tag = allow_hint && matches_server_tag_hint(props);
        }
    }

    fn set_children(&mut self, parent_id: i32, ids: &[i32]) {
        if let Some(old) = self.nodes.get(&parent_id).map(|n| n.children.clone()) {
            for child in old {
                if let Some(node) = self.nodes.get_mut(&child) {
                    if node.parent == Some(parent_id) {
                        node.parent = None;
                    }
                }
            }
        }
        for &child in ids {
            self.nodes.entry(child).or_default().parent = Some(parent_id);
        }
        self.nodes.entry(parent_id).or_default().children = ids.to_vec();
    }

    fn apply_child_edits(&mut self, parent_id: i32, edits: &[(i32, i32, Vec<i32>)]) {
        let old = self
            .nodes
            .get(&parent_id)
            .map(|n| n.children.clone())
            .unwrap_or_default();
        let mut new_list = Vec::with_capacity(old.len());
        let mut cur = 0usize;
        for (keep, del, ins) in edits {
            let keep = ((*keep).max(0) as usize).min(old.len().saturating_sub(cur));
            new_list.extend_from_slice(&old[cur..cur + keep]);
            let del = ((*del).max(0) as usize).min(old.len().saturating_sub(cur + keep));
            cur += keep + del;
            new_list.extend_from_slice(ins);
        }
        if cur < old.len() {
            new_list.extend_from_slice(&old[cur..]);
        }
        self.set_children(parent_id, &new_list);
    }

    fn remove(&mut self, id: i32) {
        self.hidden.remove(&id);
        if let Some(removed) = self.nodes.remove(&id) {
            if let Some(parent_id) = removed.parent {
                if let Some(parent) = self.nodes.get_mut(&parent_id) {
                    parent.children.retain(|&c| c != id);
                }
            }
            for child in removed.children {
                if let Some(node) = self.nodes.get_mut(&child) {
                    if node.parent == Some(id) {
                        node.parent = None;
                    }
                }
            }
        }
    }

    fn is_in_excluded_context(&self, id: i32) -> bool {
        let mut cur = Some(id);
        for _ in 0..16 {
            let Some(node_id) = cur else {
                break;
            };
            let Some(info) = self.nodes.get(&node_id) else {
                break;
            };
            if info.excluded_surface {
                return true;
            }
            cur = info.parent;
        }
        false
    }

    fn subtree_has_protected_or_real_content(
        &self,
        root: i32,
        ignore_short_tag_text: bool,
    ) -> bool {
        fn walk(
            tree: &UiTree,
            id: i32,
            is_root: bool,
            ignore_short_tag_text: bool,
            depth: u8,
            seen: &mut Vec<i32>,
        ) -> bool {
            if depth > 8 || seen.contains(&id) {
                return false;
            }
            seen.push(id);
            let Some(info) = tree.nodes.get(&id) else {
                return false;
            };
            if info.protected || info.is_avatar || info.is_banner || info.excluded_surface {
                return true;
            }
            let unhidden = !tree.hidden.contains(&id);
            let cosmetic = info.direct_decoration() || info.direct_tag();
            if !is_root {
                if (info.has_visual_bg || info.banner_container) && !cosmetic && unhidden {
                    return true;
                }
                if info.non_cosmetic_leaf && !cosmetic && unhidden {
                    return true;
                }
                if info.short_tag_text && !ignore_short_tag_text && unhidden {
                    return true;
                }
            }
            info.children
                .iter()
                .any(|&c| walk(tree, c, false, ignore_short_tag_text, depth + 1, seen))
        }
        let mut seen = Vec::new();
        walk(self, root, true, ignore_short_tag_text, 0, &mut seen)
    }

    fn has_shallow_cosmetic_descendant(
        &self,
        root: i32,
        decorations: bool,
        server_tags: bool,
        max_depth: u8,
    ) -> bool {
        fn walk(
            tree: &UiTree,
            id: i32,
            is_root: bool,
            decorations: bool,
            server_tags: bool,
            depth: u8,
            seen: &mut Vec<i32>,
        ) -> bool {
            if depth == 0 || seen.contains(&id) {
                return false;
            }
            seen.push(id);
            let Some(info) = tree.nodes.get(&id) else {
                return false;
            };
            if !is_root
                && ((decorations && info.direct_decoration())
                    || (server_tags && info.direct_tag()))
            {
                return true;
            }
            info.children.iter().any(|&c| {
                walk(
                    tree,
                    c,
                    false,
                    decorations,
                    server_tags,
                    depth - 1,
                    seen,
                )
            })
        }
        let mut seen = Vec::new();
        walk(self, root, true, decorations, server_tags, max_depth, &mut seen)
    }

    fn is_cosmetic_hidden(&self, id: i32, decorations: bool, server_tags: bool) -> bool {
        if !self.hidden.contains(&id) {
            return false;
        }
        let Some(info) = self.nodes.get(&id) else {
            return false;
        };
        if (decorations && info.direct_decoration()) || (server_tags && info.direct_tag()) {
            return true;
        }
        info.kind == NodeKind::View
            && !info.protected
            && !info.banner_container
            && info.children.len() == 1
            && self.has_shallow_cosmetic_descendant(id, decorations, server_tags, 4)
    }

    fn is_leaf_tag_icon(&self, id: i32) -> bool {
        let Some(info) = self.nodes.get(&id) else {
            return false;
        };
        if matches!(info.kind, NodeKind::Image | NodeKind::Anim) {
            return info.direct_tag() && info.children.is_empty();
        }
        if info.kind == NodeKind::View
            && !info.protected
            && !info.banner_container
            && info.children.len() == 1
        {
            let child_id = info.children[0];
            return self.nodes.get(&child_id).is_some_and(|c| {
                matches!(c.kind, NodeKind::Image | NodeKind::Anim)
                    && (c.direct_tag() || info.direct_tag())
                    && c.children.is_empty()
            });
        }
        false
    }

    fn is_tag_pill_container(&self, id: i32) -> bool {
        let Some(info) = self.nodes.get(&id) else {
            return false;
        };
        if info.kind != NodeKind::View
            || info.protected
            || info.banner_container
            || self.is_in_excluded_context(id)
            || !(1..=3).contains(&info.children.len())
            || self.subtree_has_protected_or_real_content(id, true)
        {
            return false;
        }
        let mut icon_count = 0usize;
        let mut text_count = 0usize;
        for &child_id in &info.children {
            if self.is_leaf_tag_icon(child_id) {
                icon_count += 1;
                continue;
            }
            let Some(child) = self.nodes.get(&child_id) else {
                return false;
            };
            if child.kind == NodeKind::Text
                && child.short_tag_text
                && child.children.is_empty()
                && !child.protected
            {
                text_count += 1;
            } else if child.kind == NodeKind::View
                && child.children.is_empty()
                && !child.has_visual_bg
                && !child.protected
                && !child.non_cosmetic_leaf
            {
                continue;
            } else {
                return false;
            }
        }
        icon_count >= 1 && text_count <= 1
    }

    fn resolve_hidden(&mut self, touched: &[i32], flags: FilterFlags) -> HashSet<i32> {
        let mut candidates = Vec::new();
        let mut seen = HashSet::new();
        for &id in touched {
            let mut cur = Some(id);
            for _ in 0..4 {
                let Some(node_id) = cur else {
                    break;
                };
                if seen.insert(node_id) {
                    candidates.push(node_id);
                }
                cur = self.nodes.get(&node_id).and_then(|n| n.parent);
            }
        }

        let mut newly_hidden = HashSet::new();
        let mut mark_hidden = |hidden: &mut HashSet<i32>, id: i32| {
            if hidden.insert(id) {
                newly_hidden.insert(id);
            }
        };

        for &id in &candidates {
            let Some(info) = self.nodes.get(&id) else {
                continue;
            };
            let allow_deco = info.id_deco
                || info.asset_deco
                || (info.hint_deco && !self.subtree_has_protected_or_real_content(id, false));
            let allow_tag = info.id_tag
                || info.asset_tag
                || (info.hint_tag && !self.subtree_has_protected_or_real_content(id, true));
            let matched = (flags.declutter && info.is_promo)
                || (flags.pending && info.is_pending)
                || (!self.is_in_excluded_context(id)
                    && ((flags.decorations && allow_deco)
                        || (flags.server_tags && allow_tag)));
            if matched {
                mark_hidden(&mut self.hidden, id);
            }
        }

        for _ in 0..3 {
            let mut changed_round = false;
            for &id in &candidates {
                if self.hidden.contains(&id) || self.is_in_excluded_context(id) {
                    continue;
                }
                let Some(info) = self.nodes.get(&id) else {
                    continue;
                };
                if info.kind == NodeKind::View
                    && !info.protected
                    && !info.banner_container
                    && !info.has_visual_bg
                    && info.children.len() == 1
                    && self.is_cosmetic_hidden(
                        info.children[0],
                        flags.decorations,
                        flags.server_tags,
                    )
                    && !self.subtree_has_protected_or_real_content(id, false)
                {
                    mark_hidden(&mut self.hidden, id);
                    changed_round = true;
                }
            }
            if !changed_round {
                break;
            }
        }

        if flags.server_tags {
            for &id in &candidates {
                if !self.is_tag_pill_container(id) {
                    continue;
                }
                let children = self
                    .nodes
                    .get(&id)
                    .map(|n| n.children.clone())
                    .unwrap_or_default();
                mark_hidden(&mut self.hidden, id);
                for child in children {
                    mark_hidden(&mut self.hidden, child);
                    if let Some(grandchildren) =
                        self.nodes.get(&child).map(|n| n.children.clone())
                    {
                        for gc in grandchildren {
                            mark_hidden(&mut self.hidden, gc);
                        }
                    }
                }
            }
        }

        for &id in &candidates {
            if self.hidden.contains(&id) || self.is_in_excluded_context(id) {
                continue;
            }
            let Some(info) = self.nodes.get(&id) else {
                continue;
            };
            if info.banner_container
                && !info.has_visual_bg
                && !self.subtree_has_protected_or_real_content(id, false)
                && self.has_shallow_cosmetic_descendant(
                    id,
                    flags.decorations,
                    flags.server_tags,
                    3,
                )
            {
                mark_hidden(&mut self.hidden, id);
            }
        }

        newly_hidden
    }
}

#[derive(Clone, Copy)]
struct FilterFlags {
    declutter: bool,
    pending: bool,
    haptics: bool,
    decorations: bool,
    server_tags: bool,
}

fn filter_segment(
    segment: &mut [Op],
    tree: &mut UiTree,
    flags: FilterFlags,
    changed: &mut bool,
    collapsed: &mut usize,
) -> Vec<Op> {
    let mut created_or_updated = HashSet::new();
    let mut deleted = HashSet::new();
    let mut touched = Vec::new();

    for op in segment.iter_mut() {
        match op {
            Op::Create { id, kind, props } => {
                created_or_updated.insert(*id);
                deleted.remove(id);
                let is_pressable = pressable(props);
                tree.upsert_props(*id, Some(NodeKind::from_wire(kind)), props, is_pressable);
                touched.push(*id);
                process_node_props(*id, props, is_pressable, flags.haptics, changed);
            }
            Op::Update { id, props } => {
                created_or_updated.insert(*id);
                deleted.remove(id);
                let is_pressable = pressable(props);
                tree.upsert_props(*id, None, props, is_pressable);
                touched.push(*id);
                process_node_props(*id, props, is_pressable, flags.haptics, changed);
            }
            Op::Children { id, ids } => {
                tree.set_children(*id, ids);
                touched.push(*id);
                touched.extend(ids.iter().copied());
            }
            Op::ChildEdits { id, edits } => {
                tree.apply_child_edits(*id, edits);
                touched.push(*id);
                for (_, _, ins) in edits {
                    touched.extend(ins.iter().copied());
                }
            }
            Op::Delete { ids } => {
                for id in ids {
                    if SLEEPY_ROW
                        .compare_exchange(*id, -1, Ordering::AcqRel, Ordering::Acquire)
                        .is_ok()
                    {
                        hook::jni::listen(hook::jni::DISPATCH, -1);
                    }
                    tree.remove(*id);
                    deleted.insert(*id);
                }
            }
            _ => {}
        }
    }

    let newly_hidden = tree.resolve_hidden(&touched, flags);

    for op in segment.iter_mut() {
        if let Op::Create { id, props, .. } | Op::Update { id, props } = op {
            if tree.hidden.contains(id) {
                apply_hide(props);
                *collapsed += 1;
                *changed = true;
            }
        }
    }

    let mut extra_updates = Vec::new();
    let mut synthetic_ids: Vec<i32> = newly_hidden
        .into_iter()
        .filter(|id| {
            !created_or_updated.contains(id)
                && !deleted.contains(id)
                && tree.nodes.contains_key(id)
        })
        .collect();
    synthetic_ids.sort_unstable();
    for id in synthetic_ids {
        extra_updates.push(Op::Update {
            id,
            props: hide_props(),
        });
        *collapsed += 1;
        *changed = true;
    }

    if SLEEPY_ROW.load(Ordering::Acquire) != -1 {
        for op in segment.iter_mut() {
            if let Op::Create { props, .. } | Op::Update { props, .. } = op {
                *changed |= rename_sleepy_text(props);
            }
        }
    }

    extra_updates
}

fn process_node_props(
    id: i32,
    props: &mut Vec<(u16, Value)>,
    is_pressable: bool,
    haptics: bool,
    changed: &mut bool,
) {
    if haptics {
        *changed |= strip_haptics(props);
    }
    if SLEEPY_ROW.load(Ordering::Acquire) == -1
        && matches_sleepy_row(props, is_pressable)
        && SLEEPY_ROW
            .compare_exchange(-1, id, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    {
        // Only parse dispatch frames while the settings row is in the tree;
        // outside it every press would pay for a lookup.
        hook::jni::listen(hook::jni::DISPATCH, 1);
    }
    if SLEEPY_ROW.load(Ordering::Acquire) == id {
        *changed |= rewrite_sleepy_row(props);
    }
}

fn filter_ops_with_flags(batch: &[u8], flags: FilterFlags) -> Action {
    let sleepy_row = SLEEPY_ROW.load(Ordering::Acquire);
    if !flags.declutter
        && !flags.pending
        && !flags.haptics
        && !flags.decorations
        && !flags.server_tags
        && sleepy_row == -1
        && !has(batch, b"Phoenix")
        && !has(batch, b"phoenix")
    {
        return Action::Pass;
    }
    let mut ops = match decode_ops(batch) {
        Ok(ops) => ops,
        Err(err) => {
            warn!("quiet: {err}");
            return Action::Pass;
        }
    };
    let mut changed = false;
    let mut collapsed = 0usize;
    let mut tree = UI_TREE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut out_ops = Vec::with_capacity(ops.len());
    let mut start = 0usize;

    while start < ops.len() {
        let root_at = ops[start..]
            .iter()
            .position(|op| matches!(op, Op::Root { .. }))
            .map(|offset| start + offset);
        let end = root_at.unwrap_or(ops.len());
        if end > start {
            let extra = filter_segment(
                &mut ops[start..end],
                &mut tree,
                flags,
                &mut changed,
                &mut collapsed,
            );
            out_ops.extend(ops[start..end].iter().cloned());
            out_ops.extend(extra);
        }
        if let Some(at) = root_at {
            // A new tree can reuse ids; stale tree and collapse decisions must go.
            tree.clear();
            if SLEEPY_ROW.swap(-1, Ordering::AcqRel) != -1 {
                hook::jni::listen(hook::jni::DISPATCH, -1);
            }
            out_ops.push(ops[at].clone());
            start = at + 1;
        } else {
            break;
        }
    }

    // A missed Delete must not let the tracked tree grow without bound; a new
    // root clears it anyway.
    if tree.nodes.len() > MAX_TRACKED_NODES || tree.hidden.len() > 8192 {
        tree.clear();
    }

    if !changed {
        Action::Pass
    } else {
        if collapsed > 0 {
            info!("quiet: collapsed {collapsed} promotion node(s)");
        }
        Action::Replace(encode_ops(&out_ops))
    }
}

fn filter_ops(batch: &[u8]) -> Action {
    let cfg = CONFIG.get();
    let flags = FilterFlags {
        declutter: cfg.is_none_or(|config| config.declutter_ui),
        pending: cfg.is_some_and(|config| config.hide_pending_counts),
        haptics: cfg.is_some_and(|config| config.no_haptics),
        decorations: cfg.is_none_or(|config| config.hide_profile_decorations),
        server_tags: cfg.is_none_or(|config| config.hide_server_tags),
    };
    filter_ops_with_flags(batch, flags)
}

/// The node id a view-event frame presses, if it is a press.
///
/// A single frame is `00000000 0101 i32 node u16 event u8 tag value`, with the
/// press event key 614 and an empty-object payload.
fn press_node(frame: &[u8]) -> Option<i32> {
    if frame.len() < 12 || !frame.starts_with(&[0, 0, 0, 0, 1, 1]) {
        return None;
    }
    let node = i32::from_le_bytes(frame[6..10].try_into().ok()?);
    let event = u16::from_le_bytes(frame[10..12].try_into().ok()?);
    (event == PRESS_EVENT).then_some(node)
}

/// The Sleepy settings row, read without holding the UI lock longer than the
/// copy.
fn sleepy_row() -> Option<i32> {
    let id = SLEEPY_ROW.load(Ordering::Acquire);
    (id >= 0).then_some(id)
}

fn launch_sleepy_settings() {
    match hook::jni::open_sleepy_settings() {
        Ok(()) => info!("quiet: opened Sleepy settings"),
        Err(err) => warn!("quiet: could not open Sleepy settings: {err}"),
    }
}

/// Swallows a press on the repurposed Settings row and opens the activity.
///
/// A single view event is dropped whole. A kind-4 batch is rebuilt without the
/// matching inner frame, so the other events reach Phoenix unchanged.
fn filter_dispatch(batch: &[u8]) -> Action {
    let Some(row) = sleepy_row() else {
        return Action::Pass;
    };
    if press_node(batch) == Some(row) {
        launch_sleepy_settings();
        return Action::Drop;
    }
    if batch.len() < 16 || batch[0] != 4 {
        return Action::Pass;
    }
    let header = u32::from_le_bytes(batch[12..16].try_into().unwrap_or([0; 4])) as usize;
    let mut at = 16usize.saturating_add(header);
    if at > batch.len() {
        return Action::Pass;
    }
    let mut out = Vec::with_capacity(batch.len());
    out.extend_from_slice(&batch[..at]);
    let mut removed = false;
    while at + 4 <= batch.len() {
        let len = u32::from_le_bytes(batch[at..at + 4].try_into().unwrap_or([0; 4])) as usize;
        let start = at + 4;
        let Some(end) = start.checked_add(len).filter(|&end| end <= batch.len()) else {
            return Action::Pass;
        };
        if press_node(&batch[start..end]) == Some(row) {
            removed = true;
        } else {
            out.extend_from_slice(&batch[at..end]);
        }
        at = end;
    }
    if at != batch.len() || !removed {
        return Action::Pass;
    }
    let header_len = 16 + header;
    if out.len() == header_len {
        launch_sleepy_settings();
        return Action::Drop;
    }
    launch_sleepy_settings();
    Action::Replace(out)
}

#[cfg(test)]
fn prop_bool(props: &[(u16, Value)], key: u16) -> Option<bool> {
    props.iter().find_map(|&(candidate, ref value)| {
        if candidate == key {
            if let Value::Bool(flag) = value {
                return Some(*flag);
            }
        }
        None
    })
}

#[cfg(test)]
fn prop_f64(props: &[(u16, Value)], key: u16) -> Option<f64> {
    props.iter().find_map(|&(candidate, ref value)| {
        if candidate == key {
            if let Value::F64(number) = value {
                return Some(*number);
            }
        }
        None
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The collapse set is process-wide production state. Tests that clear it
    /// take this lock, so a parallel test cannot wipe a decision between the
    /// two calls of the persistence test.
    static TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn decoration_and_server_tag_matchers_cover_profile_ids() {
        let with_id = |id: &str| vec![(ACCESSIBILITY_ID, Value::Str(id.to_owned()))];
        for id in [
            "profile-avatar-decoration",
            "avatar-decorationsContainer",
            "avatar-decoration-presets",
            "avatar_decorations",
            "avatarDecoration",
            "previewAvatarDecoration",
            "nameplateContainer",
            "nameplateStripe",
            "nameplateText",
            "nameplatePreviewContainer",
            "nameplatePreviewWrapper",
            "previewNameplate",
            "profile-nameplate",
            "guild-profile-nameplate",
            "profile-frames",
            "profile-frame",
            "profile_frames",
            "guild-profile-frame",
            "profile-preview-frame",
            "profile-effects",
            "profileEffectLayer",
            "profile-effect",
            "profile_effects",
            "guild-profile-effect",
        ] {
            assert!(matches_decoration(&with_id(id)), "decoration missed: {id}");
        }
        for id in [
            "profile-server-tag",
            "guild-profile-server-tag",
            "profile-primary-guild",
            "profile-guild-tag",
            "shell-profile-server-tag",
            "guild-tag-badge",
            "guild_tag",
            "guildTag",
            "clan-tag-1",
            "clan_tag",
            "clanTag",
            "server_tag",
            "server-tag",
            "serverTagContainer",
            "member-guild-tag",
            "member-server-tag",
            "member-tag-container",
            "memberTag",
            "profile-tag",
            "profileTagContainer",
            "dm-guild-tag",
            "dm-tag",
            "dmTagContainer",
            "message-author-tag",
            "messageAuthorServerTag",
            "tag-after-text",
            "tagAfterText",
        ] {
            assert!(matches_server_tag(&with_id(id)), "server tag missed: {id}");
        }
        for id in [
            "channel-row",
            "channel-topic-tag",
            "channel-topic-tags",
            "topic-tag",
            "forum-tag",
            "forum-tags",
            "forum-post-tag",
            "pillTagsContainer",
            "chat-input",
            "chat-message-nameplate",
            "channel-nameplate",
            "settings.profile",
            "settings-profile-effects",
            "settings-tag-row",
            "message-content-1",
            "message-content-server-tag",
            "profile-name",
            "profile-avatar",
            "profile-stage",
            "server-tag-unsaved",
        ] {
            assert!(!matches_decoration(&with_id(id)), "decoration hit: {id}");
            assert!(!matches_server_tag(&with_id(id)), "server tag hit: {id}");
        }
        let settings_with_tag_text = vec![
            (ACCESSIBILITY_ID, Value::Str("settings.notifications".to_owned())),
            (ACCESSIBILITY_LABEL, Value::Str("Mention and tag alerts".to_owned())),
            (TEXT, Value::Str("Notify on server tag mentions".to_owned())),
        ];
        assert!(!matches_decoration(&settings_with_tag_text));
        assert!(!matches_server_tag(&settings_with_tag_text));
    }

    fn serial() -> std::sync::MutexGuard<'static, ()> {
        TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Each test starts with an empty collapse set; the persistent set is a
    /// production feature, not shared test state.
    fn filter_ops(batch: &[u8]) -> Action {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        super::filter_ops(batch)
    }

    #[cfg(test)]
    #[unsafe(no_mangle)]
    extern "C" fn __android_log_write(_prio: i32, _tag: *const u8, _text: *const u8) -> i32 {
        0
    }

    fn batch(ops: &[Op]) -> Vec<u8> {
        encode_ops(ops)
    }

    fn create(id: i32, label: &str) -> Op {
        Op::Create {
            id,
            kind: "view".to_owned(),
            props: vec![
                (ACCESSIBILITY_LABEL, Value::Str(label.to_owned())),
                (ON, Value::Arr(vec![Value::Str("press".to_owned())])),
                (HEIGHT, Value::F64(40.0)),
            ],
        }
    }

    #[test]
    fn collapses_a_quest_row_and_keeps_friends() {
        let quest = Op::Create {
            id: 2,
            kind: "view".to_owned(),
            props: vec![
                (
                    ACCESSIBILITY_ID,
                    Value::Str("dm-quests".to_owned()),
                ),
                (ACCESSIBILITY_LABEL, Value::Str("Quests".to_owned())),
                (ON, Value::Arr(vec![Value::Str("press".to_owned())])),
                (HEIGHT, Value::F64(40.0)),
            ],
        };
        let data = batch(&[
            create(1, "Friends"),
            quest,
            Op::Children {
                id: 0,
                ids: vec![1, 2],
            },
        ]);
        let Action::Replace(out) = filter_ops(&data) else {
            panic!("expected a replacement");
        };
        let ops = decode_ops(&out).unwrap();
        let row = ops
            .iter()
            .find_map(|op| match op {
                Op::Create { id: 2, props, .. } => Some(props),
                _ => None,
            })
            .unwrap();
        assert_eq!(prop_bool(row, HIDDEN), Some(true));
        assert_eq!(prop_bool(row, VISIBLE), Some(false));
        let friends = ops
            .iter()
            .find_map(|op| match op {
                Op::Create { id: 1, props, .. } => Some(props),
                _ => None,
            })
            .unwrap();
        assert_eq!(prop_bool(friends, HIDDEN), None);
    }

    #[test]
    fn keeps_a_collapsed_node_hidden_across_partial_updates() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        let quest = Op::Create {
            id: 2,
            kind: "view".to_owned(),
            props: vec![
                (
                    ACCESSIBILITY_ID,
                    Value::Str("dm-quests".to_owned()),
                ),
                (ACCESSIBILITY_LABEL, Value::Str("Quests".to_owned())),
            ],
        };
        assert!(matches!(
            super::filter_ops(&batch(&[quest])),
            Action::Replace(_)
        ));
        let update = Op::Update {
            id: 2,
            props: vec![(HEIGHT, Value::F64(40.0))],
        };
        let Action::Replace(out) = super::filter_ops(&batch(&[update])) else {
            panic!("the update was not hidden again");
        };
        let ops = decode_ops(&out).unwrap();
        let props = ops
            .iter()
            .find_map(|op| match op {
                Op::Update { id: 2, props } => Some(props),
                _ => None,
            })
            .unwrap();
        assert_eq!(prop_bool(props, HIDDEN), Some(true));
        assert_eq!(prop_f64(props, HEIGHT), Some(0.0));
    }

    #[test]
    fn keeps_cosmetic_parent_containers_hidden_across_partial_updates() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        let deco = Op::Create {
            id: 10,
            kind: "view".to_owned(),
            props: vec![(
                ACCESSIBILITY_ID,
                Value::Str("avatar-decorationsContainer".to_owned()),
            )],
        };
        let tag = Op::Create {
            id: 11,
            kind: "view".to_owned(),
            props: vec![(ACCESSIBILITY_ID, Value::Str("server_tag".to_owned()))],
        };
        assert!(matches!(
            super::filter_ops(&batch(&[deco, tag])),
            Action::Replace(_)
        ));
        let updates = batch(&[
            Op::Update {
                id: 10,
                props: vec![(HEIGHT, Value::F64(48.0))],
            },
            Op::Update {
                id: 11,
                props: vec![(WIDTH, Value::F64(64.0))],
            },
        ]);
        let Action::Replace(out) = super::filter_ops(&updates) else {
            panic!("the cosmetic updates were not hidden again");
        };
        let ops = decode_ops(&out).unwrap();
        for id in [10, 11] {
            let props = ops
                .iter()
                .find_map(|op| match op {
                    Op::Update { id: node, props } if *node == id => Some(props),
                    _ => None,
                })
                .unwrap();
            assert_eq!(prop_bool(props, HIDDEN), Some(true));
            assert_eq!(prop_bool(props, VISIBLE), Some(false));
            assert_eq!(prop_f64(props, HEIGHT), Some(0.0));
            assert_eq!(prop_f64(props, WIDTH), Some(0.0));
        }
    }

    #[test]
    fn leaves_a_non_promo_batch_alone() {
        let data = batch(&[create(1, "Friends")]);
        assert!(matches!(filter_ops(&data), Action::Pass));
    }

    #[test]
    fn keeps_gift_and_billing_settings_rows() {
        let rows = [
            ("settings.gift_inventory", "Gift Inventory"),
            ("settings.billing", "Billing"),
            ("settings.subscriptions", "Subscriptions"),
        ];
        for (at, (aid, label)) in rows.into_iter().enumerate() {
            let data = batch(&[Op::Create {
                id: at as i32 + 1,
                kind: "view".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str(aid.to_owned())),
                    (ACCESSIBILITY_LABEL, Value::Str(label.to_owned())),
                    (ON, Value::Arr(vec![Value::Str("press".to_owned())])),
                ],
            }]);
            assert!(
                matches!(filter_ops(&data), Action::Pass),
                "{label} was hidden"
            );
        }
    }

    #[test]
    fn blocks_analytics_host_calls() {
        assert!(matches!(
            filter_invoke(b"https://discord.com/api/v9/science"),
            Action::Drop
        ));
        assert!(matches!(
            filter_invoke(b"https://api.spotify.com/v1/me/player"),
            Action::Drop
        ));
        assert!(matches!(
            filter_invoke(b"https://CRASHLYTICS.COM/x"),
            Action::Drop
        ));
        for host in [
            "crashlytics.com",
            "bugsnag.com",
            "mixpanel.com",
            "branch.io",
            "quantserve.com",
            "b.stats.paypal.com",
        ] {
            let frame = format!("https://{host}/x");
            assert!(
                matches!(filter_invoke(frame.as_bytes()), Action::Drop),
                "{host} was kept"
            );
        }
        assert!(matches!(
            filter_invoke(b"https://discord.com/api/v9/users/@me"),
            Action::Pass
        ));
        for path in [
            "/outbound-promotions",
            "/premium",
            "/billing",
            "/subscriptions",
            "/skus",
            "/payment-sources",
            "/user-offer",
            "/trial",
            "/upsell",
            "/virtual-currency",
            "/connections/spotify",
            "/users/@me/activities/statistics",
            "/users/@me/survey",
            "/game-shop",
            "/wishlist",
            "/users/@me/claim-premium-collectibles-product",
        ] {
            let frame = format!("https://discord.com/api/v9/users/@me{path}");
            assert!(
                matches!(filter_invoke(frame.as_bytes()), Action::Drop),
                "{path} was kept"
            );
        }
        assert!(matches!(
            filter_invoke(b"https://discord.com/api/v9/users/@me/gifts"),
            Action::Drop
        ));
        // A body after the args never participates in the URL filter.
        let mut body = vec![0u8; 16];
        body[0] = 1;
        body.extend_from_slice(b"/premium /shop /typing");
        assert!(matches!(filter_invoke(&body), Action::Pass));
        let args = b"https://discord.com/api/v9/premium";
        let mut frame = vec![0u8; 16];
        frame[0] = 1;
        frame[12..16].copy_from_slice(&(args.len() as u32).to_le_bytes());
        frame.extend_from_slice(args);
        frame.extend_from_slice(b"/premium in a body");
        assert!(matches!(filter_invoke(&frame), Action::Drop));
    }

    #[test]
    fn roundtrips_every_value_tag() {
        let ops = vec![Op::Update {
            id: 7,
            props: vec![
                (1, Value::Null),
                (2, Value::Bool(true)),
                (3, Value::I32(-5)),
                (4, Value::I64(9)),
                (5, Value::F64(1.5)),
                (6, Value::Str("x".to_owned())),
                (7, Value::Arr(vec![Value::I32(1)])),
                (8, Value::Obj(vec![(1, Value::Bool(false))])),
                (9, Value::Rect([1.0, 2.0, 3.0, 4.0])),
                (10, Value::Map(vec![("k".to_owned(), Value::Null)])),
                (11, Value::Words(vec![1, 2])),
                (
                    12,
                    Value::WPatch {
                        list: 0,
                        set: vec![(1, 2)],
                    },
                ),
            ],
        }];
        let data = batch(&ops);
        let decoded = decode_ops(&data).unwrap();
        assert_eq!(encode_ops(&decoded), data);
    }

    #[test]
    fn matches_only_the_pending_badges() {
        let badge = |id: &str| {
            vec![(
                ACCESSIBILITY_ID,
                Value::Str(id.to_owned()),
            )]
        };
        assert!(matches_pending_count(&badge("dm-friends-badge")));
        assert!(matches_pending_count(&badge(
            "dm-message-requests-badge"
        )));
        assert!(!matches_pending_count(&badge("dm-friends-badge-extra")));
        assert!(!matches_pending_count(&badge("dm.row:1")));
    }

    #[test]
    fn hides_profile_decorations_and_server_tags() {
        let with_id = |id: &str| vec![(ACCESSIBILITY_ID, Value::Str(id.to_owned()))];
        assert!(matches_decoration(&with_id("profile-avatar-decoration")));
        assert!(matches_decoration(&with_id("profile-effect-layer")));
        assert!(matches_decoration(&with_id("guild-profile-nameplate")));
        assert!(!matches_decoration(&with_id("profile-name")));
        assert!(matches_server_tag(&with_id("profile-server-tag")));
        assert!(matches_server_tag(&with_id("guild-profile-server-tag")));
        assert!(!matches_server_tag(&with_id("server-tag-unsaved")));
    }

    #[test]
    fn strips_every_haptic_prop() {
        let mut props = HAPTIC
            .iter()
            .map(|&key| (key, Value::Bool(true)))
            .collect::<Vec<_>>();
        props.push((TEXT, Value::Str("keep".to_owned())));
        strip_haptics(&mut props);
        assert_eq!(props.len(), 1);
        assert_eq!(props[0].0, TEXT);
        assert!(matches!(props[0].1, Value::Str(_)));
    }

    #[test]
    fn hides_server_boost_and_shop_surfaces() {
        let with_id = |id: &str| vec![(ACCESSIBILITY_ID, Value::Str(id.to_owned()))];
        for id in [
            "guild.action:server_boosts",
            "guild.action:role_subscriptions",
            "guild.action:server_subscriptions",
            "guild.action:premium_progress_bar",
            "tab-boost",
            "tab-shop",
            "guild-shop",
            "guild-shop-tab-container",
            "guild-powerups-row",
            "guild-boosting-marketing",
            "server-shop",
            "game-server-shop-card-x",
            "boost-goal-menu",
            "applied-boosts",
            "channel-list-boost-goal",
            "boost-goal",
            "boost-row",
            "boost-banner",
            "boost-progress",
            "guild-boost",
            "profile-upsell",
            "guild-profile-cta",
            "nitro-upsell",
            "premium-plan-select",
            "upgrade-banner",
            "premiumtier-card",
            "upsell-card",
            "gift-promo-button-box",
            "you-expiring-trial-claim",
            "collectibles-shop",
            "storefront-gift-modal",
            "dm-header-staff-tag",
            "guild-shop-settings-xyz",
            "game-shop-row",
            "server-boost-page-xyz",
        ] {
            assert!(matches_promo(&with_id(id), false), "{id} was kept");
        }
        for id in ["channel-shop-123", "channel-boosters"] {
            assert!(!matches_promo(&with_id(id), false), "{id} was hidden");
        }
        for id in ["Shop", "Quests", "Nitro", "Boosts", "My Subscriptions"] {
            let settings_row = vec![(ACCESSIBILITY_ID, Value::Str(id.to_owned()))];
            if id == "My Subscriptions" {
                assert!(!matches_promo(&settings_row, false), "{id} was hidden");
            } else {
                assert!(matches_promo(&settings_row, false), "{id} was kept");
            }
        }
        let row = vec![
            (ACCESSIBILITY_LABEL, Value::Str("Server Boosts".to_owned())),
            (ON, Value::Arr(vec![Value::Str("press".to_owned())])),
        ];
        assert!(matches_promo(&row, true));
        // Message text and non-pressable text can contain the same phrase.
        let message = vec![
            (
                ACCESSIBILITY_ID,
                Value::Str("message-content-1".to_owned()),
            ),
            (TEXT, Value::Str("server boosts".to_owned())),
        ];
        assert!(!matches_promo(&message, false));
        let plain = vec![(TEXT, Value::Str("try nitro".to_owned()))];
        assert!(!matches_promo(&plain, false));
        assert!(!matches_promo(&with_id("navigation.channel:1"), false));
        // A channel can be named Shop or Store; only the explicit promo ids
        // and multi-word labels may match.
        for name in ["Store", "Boostly"] {
            let channel = vec![(ACCESSIBILITY_LABEL, Value::Str(name.to_owned()))];
            assert!(!matches_promo(&channel, true), "{name} channel was hidden");
        }
        for name in ["Shop", "Quests, new", "Nitro", "Wishlist"] {
            let nav = vec![
                (ACCESSIBILITY_LABEL, Value::Str(name.to_owned())),
                (ON, Value::Arr(vec![Value::Str("press".to_owned())])),
            ];
            assert!(matches_promo(&nav, true), "{name} nav button was kept");
        }
        // A channel, DM or server named after a promo row keeps rendering:
        // its row id says what it is, so the label never hides it.
        for (aid, kind) in [
            ("navigation.channel:1", "channel"),
            ("dm-row:123", "DM"),
            ("guild.123", "server"),
        ] {
            for name in ["Shop", "Quests, new", "Nitro", "Wishlist"] {
                let row = vec![
                    (ACCESSIBILITY_ID, Value::Str(aid.to_owned())),
                    (ACCESSIBILITY_LABEL, Value::Str(name.to_owned())),
                    (ON, Value::Arr(vec![Value::Str("press".to_owned())])),
                ];
                assert!(
                    !matches_promo(&row, true),
                    "{name} {kind} was hidden"
                );
            }
        }
    }

    #[test]
    fn repurposes_the_phoenix_settings_row() {
        let mut row = vec![
            (
                ACCESSIBILITY_LABEL,
                Value::Str("Phoenix, Early Access".to_owned()),
            ),
            (ON, Value::Arr(vec![Value::Str("press".to_owned())])),
        ];
        assert!(matches_sleepy_row(&row, true));
        let developer = vec![
            (
                ACCESSIBILITY_LABEL,
                Value::Str("Phoenix Build Active".to_owned()),
            ),
            (ON, Value::Arr(vec![Value::Str("press".to_owned())])),
        ];
        assert!(!matches_sleepy_row(&developer, true));
        let dm = vec![
            (
                ACCESSIBILITY_ID,
                Value::Str("dm-row:123".to_owned()),
            ),
            (ACCESSIBILITY_LABEL, Value::Str("Phoenix".to_owned())),
            (ON, Value::Arr(vec![Value::Str("press".to_owned())])),
        ];
        assert!(!matches_sleepy_row(&dm, true));
        rewrite_sleepy_row(&mut row);
        assert_eq!(prop_str(&row, ACCESSIBILITY_LABEL), Some("Sleepy settings"));
        assert_eq!(prop_str(&row, ACCESSIBILITY_ID), Some("sleepy.settings"));
        let mut child = vec![(TEXT, Value::Str("EARLY ACCESS".to_owned()))];
        assert!(rename_sleepy_text(&mut child));
        assert_eq!(prop_str(&child, TEXT), Some("Native filters"));
        let mut message = vec![
            (
                ACCESSIBILITY_ID,
                Value::Str("message-content-1".to_owned()),
            ),
            (TEXT, Value::Str("Phoenix".to_owned())),
        ];
        assert!(!rename_sleepy_text(&mut message));
        assert_eq!(prop_str(&message, TEXT), Some("Phoenix"));
    }

    #[test]
    fn recognizes_the_press_frame() {
        let mut frame = vec![0, 0, 0, 0, 1, 1];
        frame.extend_from_slice(&0x5000_0000i32.to_le_bytes());
        frame.extend_from_slice(&PRESS_EVENT.to_le_bytes());
        frame.extend_from_slice(&[8, 0, 0, 0, 0]);
        assert_eq!(press_node(&frame), Some(0x5000_0000));
        let mut other = frame.clone();
        other[10..12].copy_from_slice(&(PRESS_EVENT + 1).to_le_bytes());
        assert_eq!(press_node(&other), None);
    }

    fn is_node_hidden(ops: &[Op], target_id: i32) -> bool {
        ops.iter().rev().any(|op| match op {
            Op::Create { id, props, .. } | Op::Update { id, props } if *id == target_id => {
                prop_bool(props, HIDDEN) == Some(true)
                    && prop_bool(props, VISIBLE) == Some(false)
            }
            _ => false,
        })
    }

    #[test]
    fn matches_cosmetic_assets_and_hints_without_accessibility_id() {
        let img = |uri: &str| vec![(URI, Value::Str(uri.to_owned()))];
        for uri in [
            "https://cdn.discordapp.com/avatar-decoration-presets/a_1234.png?size=160",
            "https://cdn.discordapp.com/avatar-decorations/123/abc.png",
            "https://cdn.discordapp.com/assets/profile_effects/effects/2024/sakura.json",
            "https://cdn.discordapp.com/assets/collectibles/nameplates/nameplates/abc/static.png",
            "https://cdn.discordapp.com/assets/collectibles/profile_frames/abc/frame.png",
            "https://media.discordapp.net/avatar-decoration-presets/a_555.png",
            "res://avatar_decoration_preview",
        ] {
            assert!(matches_decoration(&img(uri)), "decoration uri missed: {uri}");
        }
        assert!(matches_decoration(&vec![(
            SRC,
            Value::Str(
                "https://cdn.discordapp.com/assets/collectibles/nameplates/nameplates/1/asset.webm"
                    .to_owned()
            )
        )]));
        assert!(matches_decoration(&vec![(
            ARTBOARD,
            Value::Str("profile_frame_1".to_owned())
        )]));
        assert!(matches_decoration(&vec![(
            REFERENCED_ASSETS,
            Value::Map(vec![(
                "fx".to_owned(),
                Value::Str("https://cdn.discordapp.com/assets/profile_effects/a.png".to_owned())
            )])
        )]));
        for uri in [
            "https://cdn.discordapp.com/clan-badges/987654321/abcdef.png",
            "https://cdn.discordapp.com/guild-tag-badges/987654321/abcdef.webp",
            "res://guild_tag_badge_icon",
        ] {
            assert!(matches_server_tag(&img(uri)), "tag uri missed: {uri}");
        }
        assert!(matches_server_tag(&vec![(
            ACCESSIBILITY_LABEL,
            Value::Str("Server Tag: CAT".to_owned())
        )]));
        assert!(matches_server_tag(&vec![(
            ACCESSIBILITY_HINT,
            Value::Str("Tap to inspect guild tag".to_owned())
        )]));
        assert!(matches_decoration(&vec![(
            ACCESSIBILITY_LABEL,
            Value::Str("Avatar decoration: Sakura".to_owned())
        )]));

        // Negative cases: avatars, banners, icons, chat attachments, third-party URLs, dock/composer frames.
        for uri in [
            "https://cdn.discordapp.com/avatars/123/abc.png",
            "https://cdn.discordapp.com/guilds/1/users/2/avatars/3.png",
            "https://cdn.discordapp.com/embed/avatars/0.png",
            "https://cdn.discordapp.com/banners/123/banner.gif",
            "https://cdn.discordapp.com/icons/123/icon.png",
            "https://cdn.discordapp.com/attachments/1/2/avatar-decoration-presets.png",
            "https://cdn.discordapp.com/attachments/1/2/clan-badges.png",
            "https://images-ext-1.discordapp.net/external/xyz/https/example.com/nameplate.png",
            "https://example.com/assets/profile_effects/demo.png",
        ] {
            assert!(!matches_decoration(&img(uri)), "decoration false hit: {uri}");
            assert!(!matches_server_tag(&img(uri)), "tag false hit: {uri}");
        }
        for id in [
            "main-tabs-dock-frame",
            "composer-controls-frame",
            "you-root",
            "you-scroll",
            "you-banner-zoom",
            "you-banner-color",
            "you.status_small_circle",
            "you.status_large_circle",
            "you-tab-pages",
            "you-bar",
            "you-nav",
            "you_tab_settings_button",
            "profile-scroll",
            "profile-banner-color",
            "profile-banner-zoom",
            "profile-tab-pages",
        ] {
            let props = vec![(ACCESSIBILITY_ID, Value::Str(id.to_owned()))];
            assert!(!matches_decoration(&props), "decoration hit native id: {id}");
            assert!(!matches_server_tag(&props), "tag hit native id: {id}");
        }
        // Plain chat text or DM presence labels must never match.
        assert!(!matches_server_tag(&vec![(
            TEXT,
            Value::Str("Server Tag: CAT".to_owned())
        )]));
        assert!(!matches_decoration(&vec![(
            ACCESSIBILITY_LABEL,
            Value::Str("Nameplate, Online".to_owned())
        )]));
    }

    #[test]
    fn hides_unnamed_tag_pill_without_hiding_short_username() {
        let data = batch(&[
            Op::Create {
                id: 100,
                kind: "view".to_owned(),
                props: vec![],
            },
            Op::Create {
                id: 101,
                kind: "text".to_owned(),
                props: vec![(TEXT, Value::Str("Al".to_owned()))],
            },
            Op::Create {
                id: 200,
                kind: "view".to_owned(),
                props: vec![
                    (BACKGROUND, Value::I32(0x22ffffff)),
                    (ON, Value::Arr(vec![Value::Str("press".to_owned())])),
                ],
            },
            Op::Create {
                id: 201,
                kind: "image".to_owned(),
                props: vec![(
                    URI,
                    Value::Str("https://cdn.discordapp.com/clan-badges/999/hash.png".to_owned()),
                )],
            },
            Op::Create {
                id: 202,
                kind: "text".to_owned(),
                props: vec![(TEXT, Value::Str("CAT".to_owned()))],
            },
            Op::Children {
                id: 200,
                ids: vec![201, 202],
            },
            Op::Children {
                id: 100,
                ids: vec![101, 200],
            },
        ]);
        let Action::Replace(out) = filter_ops(&data) else {
            panic!("expected tag pill to be replaced");
        };
        let ops = decode_ops(&out).unwrap();
        assert!(is_node_hidden(&ops, 200));
        assert!(is_node_hidden(&ops, 201));
        assert!(is_node_hidden(&ops, 202));
        assert!(!is_node_hidden(&ops, 100));
        assert!(!is_node_hidden(&ops, 101));
    }

    #[test]
    fn hides_you_and_profile_cosmetics_while_preserving_profile_banner_and_avatar() {
        let clean_profile = batch(&[
            Op::Create {
                id: 1,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("you-root".to_owned()))],
            },
            Op::Create {
                id: 2,
                kind: "scroll".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("you-scroll".to_owned()))],
            },
            Op::Create {
                id: 3,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("you-banner-zoom".to_owned()))],
            },
            Op::Create {
                id: 4,
                kind: "view".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("you-banner-color".to_owned())),
                    (BACKGROUND, Value::I32(0x123456)),
                ],
            },
            Op::Create {
                id: 5,
                kind: "image".to_owned(),
                props: vec![(
                    URI,
                    Value::Str("https://cdn.discordapp.com/banners/1/banner.png".to_owned()),
                )],
            },
            Op::Create {
                id: 6,
                kind: "image".to_owned(),
                props: vec![(
                    URI,
                    Value::Str("https://cdn.discordapp.com/avatars/1/avatar.png".to_owned()),
                )],
            },
            Op::Create {
                id: 7,
                kind: "view".to_owned(),
                props: vec![(
                    ACCESSIBILITY_ID,
                    Value::Str("you.status_small_circle".to_owned()),
                )],
            },
            Op::Create {
                id: 8,
                kind: "view".to_owned(),
                props: vec![(
                    ACCESSIBILITY_ID,
                    Value::Str("main-tabs-dock-frame".to_owned()),
                )],
            },
            Op::Children {
                id: 3,
                ids: vec![4, 5],
            },
            Op::Children {
                id: 2,
                ids: vec![3, 6, 7],
            },
            Op::Children {
                id: 1,
                ids: vec![2, 8],
            },
        ]);
        assert!(
            matches!(filter_ops(&clean_profile), Action::Pass),
            "clean You/profile surface must not be modified"
        );

        // Now add an avatar decoration and a profile effect inside you-banner-zoom (with real banner).
        let with_cosmetics = batch(&[
            Op::Create {
                id: 10,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("profile-scroll".to_owned()))],
            },
            Op::Create {
                id: 11,
                kind: "view".to_owned(),
                props: vec![(
                    ACCESSIBILITY_ID,
                    Value::Str("profile-banner-zoom".to_owned()),
                )],
            },
            Op::Create {
                id: 12,
                kind: "image".to_owned(),
                props: vec![(
                    URI,
                    Value::Str("https://cdn.discordapp.com/banners/1/real.png".to_owned()),
                )],
            },
            Op::Create {
                id: 13,
                kind: "lottie".to_owned(),
                props: vec![(
                    URI,
                    Value::Str(
                        "https://cdn.discordapp.com/assets/profile_effects/effects/1.json"
                            .to_owned(),
                    ),
                )],
            },
            Op::Create {
                id: 14,
                kind: "view".to_owned(),
                props: vec![],
            },
            Op::Create {
                id: 15,
                kind: "image".to_owned(),
                props: vec![(
                    URI,
                    Value::Str("https://cdn.discordapp.com/avatars/1/avatar.png".to_owned()),
                )],
            },
            Op::Create {
                id: 16,
                kind: "image".to_owned(),
                props: vec![(
                    URI,
                    Value::Str(
                        "https://cdn.discordapp.com/avatar-decoration-presets/a_deco.png"
                            .to_owned(),
                    ),
                )],
            },
            Op::Children {
                id: 11,
                ids: vec![12, 13],
            },
            Op::Children {
                id: 14,
                ids: vec![15, 16],
            },
            Op::Children {
                id: 10,
                ids: vec![11, 14],
            },
        ]);
        let Action::Replace(out) = filter_ops(&with_cosmetics) else {
            panic!("expected cosmetic children to be hidden");
        };
        let ops = decode_ops(&out).unwrap();
        assert!(is_node_hidden(&ops, 13));
        assert!(is_node_hidden(&ops, 16));
        assert!(!is_node_hidden(&ops, 10));
        assert!(!is_node_hidden(&ops, 11));
        assert!(!is_node_hidden(&ops, 12));
        assert!(!is_node_hidden(&ops, 14));
        assert!(!is_node_hidden(&ops, 15));
    }

    #[test]
    fn hides_banner_container_only_when_it_only_holds_cosmetics_across_batches() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();

        let b1 = batch(&[Op::Create {
            id: 50,
            kind: "view".to_owned(),
            props: vec![(
                ACCESSIBILITY_ID,
                Value::Str("profile-banner-zoom".to_owned()),
            )],
        }]);
        assert!(matches!(super::filter_ops(&b1), Action::Pass));

        let b2 = batch(&[
            Op::Create {
                id: 51,
                kind: "image".to_owned(),
                props: vec![(
                    URI,
                    Value::Str(
                        "https://cdn.discordapp.com/assets/collectibles/profile_frames/1/f.png"
                            .to_owned(),
                    ),
                )],
            },
            Op::Children {
                id: 50,
                ids: vec![51],
            },
        ]);
        let Action::Replace(out) = super::filter_ops(&b2) else {
            panic!("expected child and banner container to be hidden");
        };
        let ops = decode_ops(&out).unwrap();
        assert!(is_node_hidden(&ops, 51));
        assert!(is_node_hidden(&ops, 50));
    }

    #[test]
    fn protects_cosmetic_urls_inside_message_content_and_respects_config_flags() {
        let in_msg = batch(&[
            Op::Create {
                id: 70,
                kind: "view".to_owned(),
                props: vec![(
                    ACCESSIBILITY_ID,
                    Value::Str("message.content:123456".to_owned()),
                )],
            },
            Op::Create {
                id: 71,
                kind: "image".to_owned(),
                props: vec![(
                    URI,
                    Value::Str(
                        "https://cdn.discordapp.com/avatar-decoration-presets/a_demo.png"
                            .to_owned(),
                    ),
                )],
            },
            Op::Children {
                id: 70,
                ids: vec![71],
            },
        ]);
        assert!(
            matches!(filter_ops(&in_msg), Action::Pass),
            "assets inside message.content must not be hidden"
        );

        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        let deco_only = batch(&[Op::Create {
            id: 80,
            kind: "image".to_owned(),
            props: vec![(
                URI,
                Value::Str(
                    "https://cdn.discordapp.com/avatar-decoration-presets/a_demo.png".to_owned(),
                ),
            )],
        }]);
        let tags_only_flags = FilterFlags {
            declutter: false,
            pending: false,
            haptics: false,
            decorations: false,
            server_tags: true,
        };
        assert!(matches!(
            filter_ops_with_flags(&deco_only, tags_only_flags),
            Action::Pass
        ));
    }

    #[test]
    fn hides_pill_when_badge_uri_arrives_on_later_update_and_guards_hint_with_avatar() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();

        let b1 = batch(&[
            Op::Create {
                id: 300,
                kind: "view".to_owned(),
                props: vec![],
            },
            Op::Create {
                id: 301,
                kind: "image".to_owned(),
                props: vec![],
            },
            Op::Create {
                id: 302,
                kind: "text".to_owned(),
                props: vec![(TEXT, Value::Str("DEV".to_owned()))],
            },
            Op::Children {
                id: 300,
                ids: vec![301, 302],
            },
        ]);
        assert!(matches!(super::filter_ops(&b1), Action::Pass));

        let b2 = batch(&[Op::Update {
            id: 301,
            props: vec![(
                URI,
                Value::Str("https://cdn.discordapp.com/clan-badges/123/abc.png".to_owned()),
            )],
        }]);
        let Action::Replace(out) = super::filter_ops(&b2) else {
            panic!("expected pill container and children to hide on late URI update");
        };
        let ops = decode_ops(&out).unwrap();
        assert!(is_node_hidden(&ops, 300));
        assert!(is_node_hidden(&ops, 301));
        assert!(is_node_hidden(&ops, 302));

        // A node with an avatar descendant must not be hidden by hint label alone.
        UI_TREE.lock().unwrap().clear();
        let row_with_avatar = batch(&[
            Op::Create {
                id: 400,
                kind: "view".to_owned(),
                props: vec![(
                    ACCESSIBILITY_LABEL,
                    Value::Str("Server Tag: CAT".to_owned()),
                )],
            },
            Op::Create {
                id: 401,
                kind: "image".to_owned(),
                props: vec![(
                    URI,
                    Value::Str("https://cdn.discordapp.com/avatars/1/a.png".to_owned()),
                )],
            },
            Op::Children {
                id: 400,
                ids: vec![401],
            },
        ]);
        assert!(matches!(super::filter_ops(&row_with_avatar), Action::Pass));
    }
}
