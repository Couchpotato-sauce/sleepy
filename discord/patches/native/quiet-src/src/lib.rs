//! Native Android quiet hooks: host-call, gateway and UI filters with no
//! QuickJS.
//!
//! This is a `libplg.so` replacement. The patcher renames the host library's
//! `libjnigraphics.so` DT_NEEDED entry to `libplg.so` and fills the `sigs` config
//! block with the gateway registry anchor, so our constructor can hook the
//! event table before Phoenix handles its first event. `hook::jni` patches
//! ART's JNI table for UI batches and host calls, exactly as the JavaScript
//! host did, but the filtering here is Rust.

mod gateway;

use std::{
    collections::{HashMap, HashSet},
    io::Read,
    sync::{
        LazyLock, Mutex, OnceLock, PoisonError,
        atomic::{AtomicBool, AtomicI32, Ordering},
    },
};

use hook::{info, registry::Action, warn};

// UI-op prop ids checked against sh/p2.smali on 360200 (1,038 entries).
const ACCESSIBILITY_HIDDEN: u16 = 7;
const ACCESSIBILITY_HINT: u16 = 8;
const ACCESSIBILITY_ID: u16 = 9;
const ACCESSIBILITY_LABEL: u16 = 11;
const ACCESSIBILITY_TAP_LABEL: u16 = 14;
const ACCESSIBILITY_TEXT: u16 = 15;
const ACTIVE_GAP: u16 = 33;
const ACTIVE_GAP_X: u16 = 34;
const ACTIVE_GAP_Y: u16 = 35;
const ACTIVE_HEIGHT: u16 = 38;
const ACTIVE_HIDDEN: u16 = 39;
const ACTIVE_MARGIN: u16 = 42;
const ACTIVE_PADDING: u16 = 50;
const ACTIVE_WIDTH: u16 = 60;
const ANIMATE: u16 = 71;
const ANIMATED: u16 = 73;
const ARTBOARD: u16 = 77;
const AUTOPLAY: u16 = 85;
const BACKGROUND: u16 = 90;
const BACKGROUND_GRADIENT: u16 = 91;
const BORDER_WIDTH: u16 = 107;
const CACHE_KEY: u16 = 113;
const ELLIPSIZE: u16 = 174;
const FALLBACK: u16 = 191;
const FLEX: u16 = 198;
const FLEX_BASIS: u16 = 199;
const FONT_SIZE: u16 = 207;
const FRAME_NAME: u16 = 211;
const GAP: u16 = 220;
const GAP_X: u16 = 221;
const GAP_Y: u16 = 222;
const GONE: u16 = 224;
const HEIGHT: u16 = 235;
const HIDDEN: u16 = 236;
const ICON: u16 = 245;
const ID_PROP: u16 = 246;
const IMAGE: u16 = 249;
const IMAGE_POOL: u16 = 250;
const LOOP: u16 = 284;
const LOOPING: u16 = 285;
const MARGIN: u16 = 287;
const MAX_HEIGHT: u16 = 292;
const MAX_WIDTH: u16 = 296;
const MIN_HEIGHT: u16 = 299;
const MIN_WIDTH: u16 = 301;
const MUTED: u16 = 312;
const ON: u16 = 320;
const PADDING: u16 = 332;
const PARITY_EXPLICIT_LABEL: u16 = 342;
const PARITY_LABEL: u16 = 343;
const PAUSED: u16 = 348;
const PLAY: u16 = 359;
const PLAYING: u16 = 361;
const POOL: u16 = 366;
const POSTER: u16 = 372;
const RADIUS: u16 = 388;
const REFERENCED_ASSETS: u16 = 396;
const ROLE: u16 = 414;
const ROW_ACCESSIBILITY_ACTIONS: u16 = 421;
const ROW_ACTIONS: u16 = 422;
const SHRINK: u16 = 460;
const SRC: u16 = 471;
const STATE_MACHINE: u16 = 478;
const STREAM_ID: u16 = 486;
const TEXT: u16 = 499;
const URI: u16 = 542;
const VIEW_MODEL_INSTANCE: u16 = 549;
const VISIBLE: u16 = 550;
const WIDTH: u16 = 553;
const ACCESSIBILITY_ROLE_DESC: u16 = 695;
const ANIMS: u16 = 706;
const NATIVE_ID: u16 = 721;
const ROW_ACTIONS_TARGET: u16 = 726;
const LEADING_ICON: u16 = 748;
const ACCESSIBILITY_GRID: u16 = 823;

// Haptic props from the same UI table. They may appear on a press or a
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
        let Ok(file) = std::fs::File::open(path) else {
            continue;
        };
        let mut text = String::new();
        if file
            .take((1 << 20) + 1)
            .read_to_string(&mut text)
            .is_err()
            || text.len() > 1 << 20
        {
            continue;
        }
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
    // The constructor runs under Bionic's dlopen lock. A panic in any setup
    // step must not unwind across the C frame and abort the host.
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(init_inner));
}

fn init_inner() {
    // Note on cache.sqlite: this sink cannot safely clean persisted rows at
    // startup because quiet depends only on hook/serde/sigs (no sqlite3 crate),
    // phx.Db is read-only and requires GUEST_HOST after Phoenix's store starts,
    // system libsqlite.so is private outside the NDK ABI, and calling Java's
    // SQLiteDatabase inside .init_array runs under Bionic's dlopen lock with no
    // schema/WAL/serde guarantees. Instead, gateway.rs strips incoming events
    // (including nested arrays) and filter_ops hides rendered cosmetic nodes by
    // id, asset URI/props, accessibility hints and container structure.
    let _ = CONFIG.set(load_config());
    if let Some(config) = CONFIG.get() {
        hook::jni::set_cosmetic_flags(
            u8::from(config.hide_server_tags) | (u8::from(config.hide_profile_decorations) << 1),
        );
    }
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
    memchr::memmem::find(haystack, needle).is_some()
}

fn has_ignore_ascii_case(haystack: &[u8], needle: &[u8]) -> bool {
    let Some((&first, _)) = needle.split_first() else {
        return false;
    };
    if haystack.len() < needle.len() {
        return false;
    }
    let lower = first.to_ascii_lowercase();
    let upper = first.to_ascii_uppercase();
    let mut start = 0;
    while start + needle.len() <= haystack.len() {
        let Some(at) = memchr::memchr2(lower, upper, &haystack[start..]) else {
            return false;
        };
        let pos = start + at;
        if pos + needle.len() > haystack.len() {
            return false;
        }
        if haystack[pos..pos + needle.len()].eq_ignore_ascii_case(needle) {
            return true;
        }
        start = pos + 1;
    }
    false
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
    // 360200 modules/wp.smali revives an exiting view and its subtree.
    NodeOp11 { id: i32 },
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
        // One op over the cap is enough for the caller to fail closed. Stop
        // here so a frame of tiny ops cannot allocate millions of `Op`s.
        if ops.len() > MAX_FILTER_OPS {
            break;
        }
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
                if !(0..=MAX_TRACKED_NODES as i32).contains(&n) {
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
                    if !(0..=MAX_TRACKED_NODES as i32).contains(&m) {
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
            11 => Op::NodeOp11 { id: r.i32()? },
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
            Op::NodeOp11 { id } => {
                w_u8(&mut out, 11);
                w_i32(&mut out, *id);
            }
        }
    }
    out
}

/// The native settings row repurposed as the Sleepy settings entry. Atomic
/// because the dispatch sink reads it while a UI batch is being filtered.
static SLEEPY_ROW: AtomicI32 = AtomicI32::new(-1);

/// Clears the repurposed row and its dispatch listener together. A cleared UI
/// mirror must not leave the old row routing presses to the settings activity.
fn reset_sleepy_row() {
    if SLEEPY_ROW.swap(-1, Ordering::AcqRel) != -1 {
        hook::jni::listen(hook::jni::DISPATCH, -1);
    }
}

/// Set when the mirror is over its cap; UI filtering stops for the process
/// rather than rewriting a partial tree.
static UI_FILTER_OFF: AtomicBool = AtomicBool::new(false);

/// Maximum tracked UI nodes before UI filtering is turned off; a partial
/// mirror must not rewrite a live child list.
const MAX_TRACKED_NODES: usize = 16_384;
const MAX_HIDDEN: usize = 8_192;
const MAX_FILTER_OPS: usize = 4_096;
/// Reject an oversized UI batch before decoding it into ops and strings.
const MAX_UI_BATCH: usize = 16 << 20;
const MAX_DETACHED_PARENTS: usize = 2_048;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum NodeKind {
    View,
    Scroll,
    List,
    Image,
    Lottie,
    Rive,
    MediaAnim,
    VectorAnim,
    Text,
    #[default]
    Other,
}

impl NodeKind {
    fn from_wire(kind: &str) -> Self {
        match kind {
            "view" | "stack" | "flow" => Self::View,
            "scroll" | "hscroll" | "banner" => Self::Scroll,
            "list" | "navigator" => Self::List,
            "image" => Self::Image,
            "lottie" => Self::Lottie,
            "rive" => Self::Rive,
            "player" | "video" => Self::MediaAnim,
            "vector_anim" | "swipeFill" => Self::VectorAnim,
            "text" => Self::Text,
            _ => Self::Other,
        }
    }

    fn is_anim(self) -> bool {
        matches!(
            self,
            Self::Lottie | Self::Rive | Self::MediaAnim | Self::VectorAnim
        )
    }

    fn is_lottie_or_rive(self) -> bool {
        matches!(self, Self::Lottie | Self::Rive)
    }

    fn is_anim_or_image(self) -> bool {
        matches!(self, Self::Image) || self.is_anim()
    }

    fn is_detach_container(self) -> bool {
        matches!(self, Self::View | Self::Scroll)
    }
}

#[derive(Clone, Default)]
struct NodeInfo {
    kind: NodeKind,
    excluded_subtree: bool,
    excluded_surface: bool,
    protected: bool,
    banner_container: bool,
    profile_surface: bool,
    profile_card_surface: bool,
    row_nameplate_surface: bool,
    non_cosmetic_anim_id: bool,
    has_row_actions: bool,
    has_stream_id: bool,
    has_non_cosmetic_media: bool,
    has_non_cosmetic_anim_props: bool,
    has_widget_anim_props: bool,
    has_profile_card_effect_props: bool,
    has_profile_card_frame_artboard: bool,
    has_cdn_assets_anim: bool,
    has_anim_layer_props: bool,
    has_visual_bg: bool,
    has_pill_style: bool,
    is_avatar: bool,
    is_banner: bool,
    short_tag_text: bool,
    is_row_name_text: bool,
    is_small_spacer: bool,
    non_cosmetic_leaf: bool,
    id_deco: bool,
    asset_deco: bool,
    hint_deco: bool,
    id_tag: bool,
    bare_tag_id: bool,
    is_tag_icon_id: bool,
    server_tag_surface: bool,
    non_server_tag_surface: bool,
    asset_tag: bool,
    hint_tag: bool,
    is_promo: bool,
    is_pending: bool,
    has_non_cosmetic_id: bool,
    cosmetic_hidden: bool,
    parent: Option<i32>,
    children: Vec<i32>,
}

impl NodeInfo {
    fn direct_decoration(&self) -> bool {
        self.id_deco || self.asset_deco || self.hint_deco
    }
}

/// Process-wide mirror of the active UI-op tree and collapsed node set. A promo
/// or cosmetic node can be created in one batch and updated or parented in a
/// later one. Only root 0 clears the whole tree.
#[derive(Default)]
struct UiTree {
    nodes: HashMap<i32, NodeInfo>,
    hidden: HashSet<i32>,
    detached_parents: HashSet<i32>,
    call_surfaces: HashSet<i32>,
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
    // A broad word match hid channels, settings rows and people's names.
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
        "checkpoint",
        "checkpoint-card",
        "profile-checkpoint-card",
        "checkpointprofileentrypoint",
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
        "checkpoint-",
        "checkpoint_",
        "profile-checkpoint-",
        "acct-checkpoint",
        "checkpoint2026",
        "checkpointprofile",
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
    // broad label match once hid real channels.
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
///
/// The id matchers run many times for the same props, so the last eight id
/// strings and their tokens stay in a thread-local cache. A hit avoids
/// rebuilding the token vector and its strings for every matcher.
fn tokenize_id(aid: &str) -> std::rc::Rc<Vec<String>> {
    use std::{cell::RefCell, rc::Rc};
    thread_local! {
        static CACHE: RefCell<Vec<(String, Rc<Vec<String>>)>> =
            const { RefCell::new(Vec::new()) };
    }
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some((_, tokens)) = cache.iter().find(|(cached, _)| cached == aid) {
            return Rc::clone(tokens);
        }
        let tokens = Rc::new(tokenize_id_uncached(aid));
        if cache.len() == 8 {
            cache.remove(0);
        }
        cache.push((aid.to_owned(), Rc::clone(&tokens)));
        tokens
    })
}

fn tokenize_id_uncached(aid: &str) -> Vec<String> {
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

/// Match complete ID components, including compact and camel-case forms.
/// Both the batch decision and the persistent tree use this same matcher.
/// Splitting before joining keeps unrelated IDs like "invoice-card" and
/// "callListener" out of the call path.
fn is_call_surface_id(aid: &str) -> bool {
    let tokens = tokenize_id(aid);
    let mut name = String::new();
    for start in 0..tokens.len() {
        name.clear();
        // Up to three components for picture-in-picture and VoicePiP.
        for part in tokens[start..].iter().take(3) {
            name.push_str(part);
            if matches!(
                name.as_str(),
                "pictureinpicture"
                    | "screenshare"
                    | "pipwindow"
                    | "pipparticipant"
                    | "pipcover"
                    | "pipsnapshot"
                    | "pipcard"
                    | "dockpip"
                    | "conjurepip"
                    | "calltile"
                    | "callview"
                    | "callparticipant"
                    | "callparticipants"
                    | "callrow"
                    | "callheader"
                    | "calllist"
                    | "callstage"
                    | "stagecall"
                    | "incomingcall"
                    | "participanttile"
                    | "videotile"
                    | "videoparticipant"
                    | "videoparticipants"
                    | "videocall"
                    | "voicecall"
                    | "voicestage"
                    | "voicepip"
                    | "voicepipcover"
                    | "voicepipsnapshot"
                    | "voicepipcard"
                    | "voicepanel"
                    | "voicepaneldrawer"
                    | "voicedock"
                    | "voicedrawer"
                    | "voicedrawersettings"
                    | "voicesheet"
                    | "voiceoverlay"
                    | "voicetile"
                    | "voicetiles"
                    | "voicegrid"
                    | "voiceheader"
                    | "voiceoverview"
                    | "voicelauncher"
                    | "voicecard"
                    | "voicescrim"
                    | "paneldrawer"
                    | "drawersettings"
                    | "activitypanel"
                    | "prejoin"
            ) {
                return true;
            }
        }
    }
    false
}

fn has_call_surface(props: &[(u16, Value)]) -> bool {
    id_props(props).any(is_call_surface_id)
        || prop_str(props, ACCESSIBILITY_LABEL).is_some_and(|label| {
            // Some controls use the identifier as their label. Do not scan
            // prose, message text, URLs or arbitrary bytes for substrings.
            !label.is_empty()
                && label.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_.:".contains(&c))
                && is_call_surface_id(label)
                && !id_props(props).any(|id| {
                    in_message(id, "")
                        || starts_with_ignore_ascii_case(id, "voice-channel")
                        || starts_with_ignore_ascii_case(id, "channel-row")
                        || is_voice_row_tokens(&tokenize_id(id))
                })
        })
}

fn touches_call_surface(ops: &[Op]) -> bool {
    ops.iter().any(|op| match op {
        Op::Create { props, .. } | Op::Update { props, .. } => has_call_surface(props),
        _ => false,
    })
}

/// Subtree-wide exclusions: user-authored message content, forum/topic tags,
/// settings screens, tag pickers and composers. Everything inside these subtrees
/// is kept untouched so real content and settings previews never disappear.
fn is_excluded_subtree_tokens(tokens: &[String]) -> bool {
    tokens.iter().any(|t| {
        matches!(
            t.as_str(),
            "topic" | "forum" | "settings" | "unsaved" | "composer" | "picker"
        )
    }) || has_token_seq(tokens, &["chat", "input"], false)
        || has_token_seq(tokens, &["message", "content"], false)
        || has_token_seq(tokens, &["message", "body"], false)
        || has_token_seq(tokens, &["message", "text"], false)
}

fn has_explicit_cosmetic_compound(tokens: &[String]) -> bool {
    has_token_seq(tokens, &["server", "tag"], true)
        || has_token_seq(tokens, &["guild", "tag"], true)
        || has_token_seq(tokens, &["clan", "tag"], true)
        || has_token_seq(tokens, &["clan", "badge"], true)
        || has_token_seq(tokens, &["clan", "icon"], true)
        || has_token_seq(tokens, &["primary", "guild"], false)
        || has_token_seq(tokens, &["tag", "after", "text"], false)
        || has_token_seq(tokens, &["message", "header", "tag"], true)
        || has_token_seq(tokens, &["guild", "chiplet"], true)
        || has_token_seq(tokens, &["clan", "chiplet"], true)
        || has_token_seq(tokens, &["server", "chiplet"], true)
        || has_token_seq(tokens, &["tag", "chiplet"], true)
        || has_token_seq(tokens, &["avatar", "decoration"], true)
        || has_token_seq(tokens, &["profile", "decoration"], true)
        || has_token_seq(tokens, &["profile", "frame"], true)
        || has_token_seq(tokens, &["profile", "effect"], true)
        || has_token_seq(tokens, &["member", "nameplate"], true)
        || has_token_seq(tokens, &["dm", "nameplate"], true)
        || has_token_seq(tokens, &["participant", "nameplate"], true)
}

/// Excludes a node's own id when it names a non-cosmetic surface (ordinary
/// channel/chat rows, topics, forums, settings, message content or unsaved
/// warnings). Channel/chat containers do not exclude their entire subtree, so
/// nested server tag pills and nameplates inside DM/channel lists still hide.
fn is_excluded_cosmetic_surface(tokens: &[String]) -> bool {
    if is_excluded_subtree_tokens(tokens) {
        return true;
    }
    let has_channel_or_chat = tokens
        .iter()
        .any(|t| matches!(t.as_str(), "channel" | "chat"));
    if !has_channel_or_chat {
        return false;
    }
    if has_explicit_cosmetic_compound(tokens) {
        return false;
    }
    let has_user_surface = tokens.iter().any(|t| {
        matches!(
            t.as_str(),
            "member" | "dm" | "author" | "you" | "user" | "participant" | "recipient"
        )
    });
    let has_cosmetic_word = tokens.iter().any(|t| {
        matches!(
            t.as_str(),
            "tag" | "tags" | "decoration" | "decorations" | "effect" | "effects" | "frame" | "frames" | "collectible" | "collectibles"
        )
    });
    !(has_user_surface && has_cosmetic_word)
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

fn is_excluded_subtree_id(aid: &str) -> bool {
    let tokens = tokenize_id(aid);
    is_excluded_subtree_tokens(&tokens)
}

fn is_banner_container_id(aid: &str) -> bool {
    starts_with_ignore_ascii_case(aid, "you-banner-")
        || starts_with_ignore_ascii_case(aid, "profile-banner-")
        || starts_with_ignore_ascii_case(aid, "you_banner_")
        || starts_with_ignore_ascii_case(aid, "profile_banner_")
}

fn is_voice_row_tokens(tokens: &[String]) -> bool {
    has_token_seq(tokens, &["voice", "participant"], true)
        || has_token_seq(tokens, &["voice", "user"], true)
}

fn has_non_cosmetic_anim_token(
    tokens: &[String],
    allow_widget: bool,
    allow_voice_row: bool,
) -> bool {
    let voice_row = allow_voice_row && is_voice_row_tokens(tokens);
    tokens.iter().any(|t| {
        let s = t.as_str();
        if allow_widget && matches!(s, "widget" | "widgets") {
            return false;
        }
        if voice_row && s == "voice" {
            return false;
        }
        matches!(
            s,
            "typing"
                | "spinner"
                | "loader"
                | "loading"
                | "status"
                | "call"
                | "stage"
                | "stream"
                | "voice"
                | "speaking"
                | "waveform"
                | "activity"
                | "activities"
                | "widget"
                | "widgets"
                | "game"
                | "games"
                | "spotify"
                | "reaction"
                | "reactions"
                | "sticker"
                | "stickers"
                | "emoji"
                | "emojis"
                | "attachment"
                | "attachments"
        )
    })
}

fn is_non_cosmetic_anim_id(aid: &str) -> bool {
    let tokens = tokenize_id(aid);
    has_non_cosmetic_anim_token(&tokens, false, true)
}

fn is_profile_card_surface_tokens(tokens: &[String]) -> bool {
    if is_excluded_subtree_tokens(tokens)
        || is_voice_row_tokens(tokens)
        || has_token_seq(tokens, &["dm", "row"], false)
        || has_token_seq(tokens, &["member", "row"], false)
        || has_token_seq(tokens, &["user", "row"], false)
        || has_token_seq(tokens, &["private", "channel"], true)
    {
        return false;
    }
    let is_profile_widget = has_token_seq(tokens, &["profile", "widget"], true);
    if has_non_cosmetic_anim_token(tokens, is_profile_widget, false) {
        return false;
    }
    is_profile_widget
        || has_token_seq(tokens, &["profile", "content"], false)
        || has_token_seq(tokens, &["profile", "effect"], true)
        || tokens.iter().any(|t| matches!(t.as_str(), "profile" | "you"))
}

fn is_profile_card_surface_id(aid: &str) -> bool {
    if is_banner_container_id(aid) {
        return true;
    }
    let tokens = tokenize_id(aid);
    is_profile_card_surface_tokens(&tokens)
}

fn is_row_nameplate_surface_id(aid: &str) -> bool {
    if aid.is_empty() {
        return false;
    }
    let tokens = tokenize_id(aid);
    if is_excluded_subtree_tokens(&tokens)
        || is_voice_row_tokens(&tokens)
        || has_non_cosmetic_anim_token(&tokens, false, false)
    {
        return false;
    }
    has_token_seq(&tokens, &["dm", "row"], false)
        || has_token_seq(&tokens, &["member", "row"], false)
        || has_token_seq(&tokens, &["user", "row"], false)
        || has_token_seq(&tokens, &["private", "channel"], true)
}

fn is_profile_or_row_surface_id(aid: &str) -> bool {
    if is_banner_container_id(aid) {
        return true;
    }
    let tokens = tokenize_id(aid);
    if is_excluded_subtree_tokens(&tokens) {
        return false;
    }
    if is_profile_card_surface_tokens(&tokens) {
        return true;
    }
    if has_non_cosmetic_anim_token(&tokens, false, true) {
        return false;
    }
    is_voice_row_tokens(&tokens)
        || has_token_seq(&tokens, &["dm", "row"], false)
        || has_token_seq(&tokens, &["member", "row"], false)
        || has_token_seq(&tokens, &["user", "row"], false)
        || has_token_seq(&tokens, &["private", "channel"], true)
        || tokens
            .iter()
            .any(|t| matches!(t.as_str(), "avatar" | "participant"))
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
        "profile-main",
        "dm-title",
        "profile-body",
        "main-tabs-dock-frame",
        "composer-controls-frame",
    ]
    .iter()
    .any(|exact| aid.eq_ignore_ascii_case(exact))
        || starts_with_ignore_ascii_case(aid, "you.status_")
        || starts_with_ignore_ascii_case(aid, "dm-row")
        || starts_with_ignore_ascii_case(aid, "dm.row")
        || starts_with_ignore_ascii_case(aid, "private-channel")
        || starts_with_ignore_ascii_case(aid, "private_channel")
        || starts_with_ignore_ascii_case(aid, "channel-row")
        || starts_with_ignore_ascii_case(aid, "channel.row")
        || starts_with_ignore_ascii_case(aid, "channel-list")
        || starts_with_ignore_ascii_case(aid, "channels-list")
        || starts_with_ignore_ascii_case(aid, "dm-list")
        || starts_with_ignore_ascii_case(aid, "voice-channel")
        || starts_with_ignore_ascii_case(aid, "stage-channel")
        || starts_with_ignore_ascii_case(aid, "thread-row")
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
                | "popout"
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

fn is_cosmetic_or_empty_str(value: &str) -> bool {
    value.is_empty()
        || matches_decoration_id(value)
        || matches_decoration_asset_str(value)
        || matches_server_tag_asset_str(value)
}

fn is_non_cosmetic_anim_str(value: &str) -> bool {
    if is_cosmetic_or_empty_str(value) {
        return false;
    }
    tokenize_id(value).iter().any(|t| {
        matches!(
            t.as_str(),
            "typing"
                | "spinner"
                | "loader"
                | "loading"
                | "voice"
                | "speaking"
                | "waveform"
                | "emoji"
                | "emojis"
                | "sticker"
                | "stickers"
                | "attachment"
                | "attachments"
        )
    })
}

fn is_non_cosmetic_local_anim_uri(value: &str) -> bool {
    is_discord_or_local_asset(value) && is_non_cosmetic_anim_str(value)
}

fn has_non_cosmetic_media_uri_prop(props: &[(u16, Value)]) -> bool {
    props.iter().any(|(key, val)| {
        matches!(*key, URI | SRC | POSTER | ICON | IMAGE)
            && visit_value_strings(val, 0, is_non_cosmetic_local_anim_uri)
    })
}

fn is_widget_anim_str(value: &str) -> bool {
    !is_cosmetic_or_empty_str(value)
        && ["spotify", "widget", "activity", "activities", "game"]
            .iter()
            .any(|needle| contains_ignore_ascii_case(value, needle))
}

fn is_profile_card_effect_str(value: &str) -> bool {
    if value.is_empty()
        || is_non_cosmetic_media_uri(value)
        || !is_discord_or_local_asset(value)
        || is_non_cosmetic_anim_str(value)
        || is_widget_anim_str(value)
    {
        return false;
    }
    let tokens = tokenize_id(value);
    has_token_seq(&tokens, &["card", "effect"], true)
        || has_token_seq(&tokens, &["card", "layer"], true)
        || has_token_seq(&tokens, &["card", "frame"], true)
        || has_token_seq(&tokens, &["effect", "bg"], false)
        || has_token_seq(&tokens, &["profile", "effect"], true)
        || has_token_seq(&tokens, &["profile", "frame"], true)
        || has_token_seq(&tokens, &["effect", "layer"], true)
        || has_token_seq(&tokens, &["frame", "layer"], true)
        || has_token_seq(&tokens, &["decoration", "layer"], true)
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

fn is_discord_cdn_assets_uri(value: &str) -> bool {
    if value.is_empty() || is_non_cosmetic_media_uri(value) || !is_discord_or_local_asset(value) {
        return false;
    }
    let path = value.split('?').next().unwrap_or(value);
    (contains_ignore_ascii_case(value, "://") && contains_ignore_ascii_case(value, "/assets/"))
        || ends_with_ignore_ascii_case(path, ".riv")
        || ends_with_ignore_ascii_case(path, ".lottie")
}

fn matches_decoration_asset_str(value: &str) -> bool {
    if value.is_empty() || is_non_cosmetic_media_uri(value) || !is_discord_or_local_asset(value) {
        return false;
    }
    if [
        "avatar-decoration-presets",
        "avatar-decorations",
        "avatar_decorations",
        "avatar-decoration",
        "avatar_decoration",
        "avatardecoration",
        "avatar decoration",
        "profile_effects",
        "profile-effects",
        "profile_effect",
        "profile-effect",
        "profileeffect",
        "profile effect",
        "profile_frames",
        "profile-frames",
        "profile_frame",
        "profile-frame",
        "profileframe",
        "profile frame",
        "effect_layer",
        "effect-layer",
        "effectlayer",
        "frame_layer",
        "frame-layer",
        "framelayer",
        "decoration_layer",
        "decoration-layer",
        "decorationlayer",
        "nameplate",
        "/assets/collectibles/",
        "/collectibles/",
        "collectible",
        "display_name_style",
        "display-name-style",
        "displaynamestyle",
        "orb_profile_badge",
        "orb-profile-badge",
    ]
    .iter()
    .any(|needle| contains_ignore_ascii_case(value, needle))
    {
        return true;
    }
    if !value.contains("://") {
        let tokens = tokenize_id(value);
        return has_token_seq(&tokens, &["avatar", "decoration"], true)
            || has_token_seq(&tokens, &["profile", "effect"], true)
            || has_token_seq(&tokens, &["profile", "frame"], true)
            || has_token_seq(&tokens, &["effect", "layer"], true)
            || has_token_seq(&tokens, &["frame", "layer"], true)
            || has_token_seq(&tokens, &["decoration", "layer"], true)
            || tokens.iter().any(|t| {
                eq_or_plural(t, "nameplate")
                    || eq_or_plural(t, "collectible")
                    || eq_or_plural(t, "decoration")
            });
    }
    false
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
        "clanbadge",
        "/guild-tag-badges/",
        "/guild_tag_badges/",
        "guild-tag-badge",
        "guild_tag_badge",
        "guildtagbadge",
        "server-tag-badge",
        "server_tag_badge",
        "servertagbadge",
        "/guild-tags/",
        "/guild_tags/",
        "/server-tags/",
        "/server_tags/",
        "/clan-tags/",
        "/clan_tags/",
        "guild_tag",
        "guild-tag",
        "guildtag",
        "server_tag",
        "server-tag",
        "servertag",
        "clan_tag",
        "clan-tag",
        "clantag",
        "primary_guild",
        "primary-guild",
        "primaryguild",
        "tag_chiplet",
        "tag-chiplet",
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

const ASSET_KEYS: [u16; 16] = [
    URI,
    SRC,
    POSTER,
    CACHE_KEY,
    ARTBOARD,
    STATE_MACHINE,
    FRAME_NAME,
    REFERENCED_ASSETS,
    ICON,
    IMAGE,
    IMAGE_POOL,
    FALLBACK,
    LEADING_ICON,
    POOL,
    VIEW_MODEL_INSTANCE,
    ANIMS,
];

const HINT_AND_LABEL_KEYS: [u16; 7] = [
    ACCESSIBILITY_HINT,
    ACCESSIBILITY_ROLE_DESC,
    ACCESSIBILITY_TAP_LABEL,
    ACCESSIBILITY_LABEL,
    PARITY_LABEL,
    PARITY_EXPLICIT_LABEL,
    ACCESSIBILITY_TEXT,
];

const ANIM_LAYER_KEYS: [u16; 6] = [
    ARTBOARD,
    STATE_MACHINE,
    FRAME_NAME,
    REFERENCED_ASSETS,
    VIEW_MODEL_INSTANCE,
    ANIMS,
];

fn props_match_asset(props: &[(u16, Value)], pred: fn(&str) -> bool) -> bool {
    props.iter().any(|(key, val)| {
        ASSET_KEYS.contains(key) && visit_value_strings(val, 0, pred)
    })
}

fn has_media_uri_prop(props: &[(u16, Value)]) -> bool {
    props.iter().any(|(key, val)| {
        matches!(*key, URI | SRC | POSTER | ICON | IMAGE)
            && matches!(val, Value::Str(s) if !s.is_empty())
    })
}

fn is_non_zero_visual_prop(val: &Value) -> bool {
    !matches!(val, Value::Null | Value::Bool(false) | Value::I32(0) | Value::I64(0))
}

fn prop_num_val(props: &[(u16, Value)], key: u16) -> Option<f64> {
    props.iter().find_map(|(k, v)| {
        if *k == key {
            match v {
                Value::F64(n) => Some(*n),
                Value::I32(n) => Some(f64::from(*n)),
                Value::I64(n) => Some(*n as f64),
                _ => None,
            }
        } else {
            None
        }
    })
}

fn prop_bool_val(props: &[(u16, Value)], key: u16) -> Option<bool> {
    props.iter().find_map(|(k, v)| {
        if *k == key {
            match v {
                Value::Bool(b) => Some(*b),
                _ => None,
            }
        } else {
            None
        }
    })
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
        && matches!(
            s.as_bytes()[phrase.len()],
            b':' | b',' | b' ' | b'-' | b'(' | b'[' | b')' | b']'
        );
    let before_suffix = s.len() > phrase.len() + 1
        && ends_with_ignore_ascii_case(s, phrase)
        && matches!(
            s.as_bytes()[s.len() - phrase.len() - 1],
            b' ' | b':' | b',' | b'-' | b'(' | b'['
        );
    let wrapped_suffix = s.len() > phrase.len() + 2
        && (ends_with_ignore_ascii_case(s, &format!("({phrase})"))
            || ends_with_ignore_ascii_case(s, &format!("[{phrase}]")));
    after_prefix || before_suffix || wrapped_suffix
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
                        || ends_with_ignore_ascii_case(trimmed, ": nameplate")
                        || starts_with_ignore_ascii_case(trimmed, "nameplate preview"))
            } else {
                matches_label_phrase(s, p)
            }
        })
    })
}

fn matches_decoration_hint(props: &[(u16, Value)]) -> bool {
    const PHRASES: &[&str] = &[
        "avatar decoration",
        "avatar decorations",
        "avatar frame",
        "avatar effect",
        "profile decoration",
        "profile decorations",
        "profile effect",
        "profile effects",
        "profile frame",
        "profile frames",
        "nameplate",
    ];
    matches_cosmetic_hint(props, PHRASES, true)
}

fn matches_server_tag_hint(props: &[(u16, Value)]) -> bool {
    const PHRASES: &[&str] = &["server tag", "guild tag", "clan tag"];
    matches_cosmetic_hint(props, PHRASES, false)
}

fn is_row_name_effect(aid: &str) -> bool {
    aid.eq_ignore_ascii_case("row-name-effect")
}

fn matches_decoration_id(aid: &str) -> bool {
    if aid.is_empty()
        || ![
            "decoration",
            "nameplate",
            "frame",
            "effect",
            "collectible",
            "rive",
            "lottie",
            "style",
        ]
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
        || has_token_seq(&tokens, &["dm", "decoration"], true)
        || has_token_seq(&tokens, &["participant", "decoration"], true)
        || has_token_seq(&tokens, &["banner", "decoration"], true)
        || has_token_seq(&tokens, &["collectible", "decoration"], true)
        || has_token_seq(&tokens, &["decoration", "layer"], true)
        || has_token_seq(&tokens, &["decoration", "overlay"], true)
        || has_token_seq(&tokens, &["decoration", "container"], true)
        || has_token_seq(&tokens, &["decoration", "preview"], true)
        || has_token_seq(&tokens, &["decoration", "preset"], true)
        || has_token_seq(&tokens, &["profile", "frame"], true)
        || has_token_seq(&tokens, &["profile", "preview", "frame"], true)
        || has_token_seq(&tokens, &["preview", "profile", "frame"], true)
        || has_token_seq(&tokens, &["you", "frame"], true)
        || has_token_seq(&tokens, &["banner", "frame"], true)
        || has_token_seq(&tokens, &["avatar", "frame"], true)
        || has_token_seq(&tokens, &["collectible", "frame"], true)
        || has_token_seq(&tokens, &["frame", "layer"], true)
        || has_token_seq(&tokens, &["profile", "effect"], true)
        || has_token_seq(&tokens, &["profile", "preview", "effect"], true)
        || has_token_seq(&tokens, &["preview", "profile", "effect"], true)
        || has_token_seq(&tokens, &["you", "effect"], true)
        || has_token_seq(&tokens, &["banner", "effect"], true)
        || has_token_seq(&tokens, &["avatar", "effect"], true)
        || has_token_seq(&tokens, &["member", "effect"], true)
        || has_token_seq(&tokens, &["dm", "effect"], true)
        || has_token_seq(&tokens, &["collectible", "effect"], true)
        || has_token_seq(&tokens, &["wrapped", "profile", "effect"], true)
        || has_token_seq(&tokens, &["effect", "layer"], true)
        || has_token_seq(&tokens, &["profile", "collectible"], true)
        || has_token_seq(&tokens, &["you", "collectible"], true)
        || has_token_seq(&tokens, &["member", "collectible"], true)
        || has_token_seq(&tokens, &["collectible", "layer"], true)
        || has_token_seq(&tokens, &["collectible", "container"], true)
        || has_token_seq(&tokens, &["collectible", "preview"], true)
        || has_token_seq(&tokens, &["premium", "rive"], false)
        || has_token_seq(&tokens, &["profile", "rive"], false)
        || has_token_seq(&tokens, &["effect", "rive"], false)
        || has_token_seq(&tokens, &["frame", "rive"], false)
        || has_token_seq(&tokens, &["decoration", "rive"], false)
        || has_token_seq(&tokens, &["profile", "lottie"], false)
        || has_token_seq(&tokens, &["effect", "lottie"], false)
        || has_token_seq(&tokens, &["frame", "lottie"], false)
        || has_token_seq(&tokens, &["decoration", "lottie"], false)
        || has_token_seq(&tokens, &["display", "name", "style"], true)
}

fn has_non_server_tag_tokens(tokens: &[String], include_loose_stream: bool) -> bool {
    tokens.iter().any(|t| {
        matches!(
            t.as_str(),
            "bot"
                | "bots"
                | "gif"
                | "gifs"
                | "game"
                | "games"
                | "paypal"
                | "verified"
                | "streamquality"
                | "resolution"
                | "resolutions"
                | "bitrate"
                | "bitrates"
                | "fps"
                | "codec"
                | "codecs"
                | "hd"
                | "uhd"
                | "fhd"
                | "4k"
                | "8k"
                | "hdr"
                | "sdr"
                | "1080p"
                | "720p"
                | "1440p"
        ) || (include_loose_stream && matches!(t.as_str(), "quality" | "stream" | "streams"))
            || (t.ends_with("fps")
                && t.len() > 3
                && t[..t.len() - 3].bytes().all(|b| b.is_ascii_digit()))
    }) || has_token_seq(tokens, &["pay", "pal"], false)
        || has_token_seq(tokens, &["stream", "quality"], false)
        || has_token_seq(tokens, &["4", "k"], false)
        || has_token_seq(tokens, &["8", "k"], false)
        || has_token_seq(tokens, &["1080", "p"], false)
        || has_token_seq(tokens, &["720", "p"], false)
        || has_token_seq(tokens, &["1440", "p"], false)
}

fn is_non_server_tag_tokens(tokens: &[String]) -> bool {
    has_non_server_tag_tokens(tokens, true)
}

fn is_non_server_tag_label_str(value: &str) -> bool {
    !value.is_empty() && has_non_server_tag_tokens(&tokenize_id(value), false)
}

fn is_non_server_tag_wrapper_tokens(tokens: &[String]) -> bool {
    is_non_server_tag_tokens(tokens)
        || tokens
            .iter()
            .any(|t| matches!(t.as_str(), "widget" | "widgets" | "activity" | "activities"))
}

fn is_server_tag_surface_id(aid: &str) -> bool {
    if aid.is_empty() {
        return false;
    }
    let tokens = tokenize_id(aid);
    if is_excluded_subtree_tokens(&tokens) || is_non_server_tag_wrapper_tokens(&tokens) {
        return false;
    }
    is_voice_row_tokens(&tokens)
        || has_token_seq(&tokens, &["profile", "popout"], false)
        || has_token_seq(&tokens, &["profile", "header"], false)
        || has_token_seq(&tokens, &["profile", "name"], false)
        || has_token_seq(&tokens, &["profile", "identity"], false)
        || has_token_seq(&tokens, &["profile", "card"], false)
        || has_token_seq(&tokens, &["profile", "sheet"], false)
        || (tokens.len() == 2 && tokens[0] == "user" && tokens[1] == "profile")
        || has_token_seq(&tokens, &["you", "header"], false)
        || has_token_seq(&tokens, &["you", "profile"], false)
        || has_token_seq(&tokens, &["member", "row"], false)
        || has_token_seq(&tokens, &["member", "header"], false)
        || has_token_seq(&tokens, &["member", "profile"], false)
        || has_token_seq(&tokens, &["guild", "member"], false)
        || has_token_seq(&tokens, &["channel", "member"], false)
        || has_token_seq(&tokens, &["dm", "row"], false)
        || has_token_seq(&tokens, &["dm", "header"], false)
        || has_token_seq(&tokens, &["dm", "title"], false)
        || has_token_seq(&tokens, &["private", "channel"], false)
        || has_token_seq(&tokens, &["message", "author"], false)
}

fn is_bare_tag_compound_id(aid: &str) -> bool {
    if aid.is_empty() || !contains_ignore_ascii_case(aid, "tag") {
        return false;
    }
    let tokens = tokenize_id(aid);
    if is_excluded_cosmetic_surface(&tokens) || is_non_server_tag_wrapper_tokens(&tokens) {
        return false;
    }
    matches!(tokens.as_slice(), [tag, part]
        if tag == "tag" && matches!(part.as_str(), "text" | "icon" | "graphic" | "container"))
}

fn matches_server_tag_id(aid: &str) -> bool {
    if aid.is_empty()
        || (!contains_ignore_ascii_case(aid, "tag")
            && !contains_ignore_ascii_case(aid, "primary")
            && !contains_ignore_ascii_case(aid, "clan")
            && !contains_ignore_ascii_case(aid, "chiplet"))
    {
        return false;
    }
    let tokens = tokenize_id(aid);
    if is_excluded_cosmetic_surface(&tokens) || is_non_server_tag_tokens(&tokens) {
        return false;
    }
    if has_token_seq(&tokens, &["server", "tag"], true)
        || has_token_seq(&tokens, &["guild", "tag"], true)
        || has_token_seq(&tokens, &["clan", "tag"], true)
        || has_token_seq(&tokens, &["clan", "badge"], true)
        || has_token_seq(&tokens, &["clan", "icon"], true)
        || has_token_seq(&tokens, &["primary", "guild"], false)
        || has_token_seq(&tokens, &["primary", "tag"], true)
        || has_token_seq(&tokens, &["tag", "after", "text"], false)
        || has_token_seq(&tokens, &["guild", "chiplet"], true)
        || has_token_seq(&tokens, &["clan", "chiplet"], true)
        || has_token_seq(&tokens, &["server", "chiplet"], true)
        || has_token_seq(&tokens, &["tag", "chiplet"], true)
    {
        return true;
    }
    // Profile tag pills can shorten their id to the text/container without a
    // server, guild or clan word. Keep the profile context so settings, picker
    // and role tag ids stay visible.
    tokens.iter().any(|t| matches!(t.as_str(), "tag" | "tags"))
        && tokens.iter().any(|t| matches!(t.as_str(), "profile" | "user"))
        && !tokens.iter().any(|t| matches!(t.as_str(), "role" | "roles"))
}

fn is_tag_icon_id(aid: &str) -> bool {
    let tokens = tokenize_id(aid);
    !tokens
        .iter()
        .any(|t| matches!(t.as_str(), "container" | "chiplet" | "pill" | "text"))
        && tokens.iter().any(|t| {
            eq_or_plural(t, "icon") || eq_or_plural(t, "graphic") || eq_or_plural(t, "badge")
        })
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
    tree.is_node_direct_tag(0)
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
    set_prop(
        props,
        ACCESSIBILITY_LABEL,
        Value::Str(SLEEPY_LABEL.to_owned()),
    );
    set_prop(props, ACCESSIBILITY_ID, Value::Str(SLEEPY_ID.to_owned()));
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

const HIDE_PROPS: [(u16, Value); 27] = [
    (HIDDEN, Value::Bool(true)),
    (VISIBLE, Value::Bool(false)),
    (GONE, Value::Bool(true)),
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
    (GAP, Value::F64(0.0)),
    (GAP_X, Value::F64(0.0)),
    (GAP_Y, Value::F64(0.0)),
    (ACTIVE_GAP, Value::F64(0.0)),
    (ACTIVE_GAP_X, Value::F64(0.0)),
    (ACTIVE_GAP_Y, Value::F64(0.0)),
    (BORDER_WIDTH, Value::F64(0.0)),
    (MARGIN, Value::Rect([0.0; 4])),
    (PADDING, Value::Rect([0.0; 4])),
    (ACTIVE_MARGIN, Value::Rect([0.0; 4])),
    (ACTIVE_PADDING, Value::Rect([0.0; 4])),
    (ON, Value::Arr(Vec::new())),
];

const ANIM_STOP_PROPS: [(u16, bool); 9] = [
    (AUTOPLAY, false),
    (PLAYING, false),
    (PLAY, false),
    (PAUSED, true),
    (LOOP, false),
    (LOOPING, false),
    (ANIMATE, false),
    (ANIMATED, false),
    (MUTED, true),
];

const STRIP_MEDIA_PROPS: [u16; 18] = [
    URI,
    SRC,
    POSTER,
    ICON,
    IMAGE,
    IMAGE_POOL,
    FALLBACK,
    LEADING_ICON,
    POOL,
    CACHE_KEY,
    ARTBOARD,
    STATE_MACHINE,
    FRAME_NAME,
    REFERENCED_ASSETS,
    VIEW_MODEL_INSTANCE,
    ANIMS,
    BACKGROUND,
    BACKGROUND_GRADIENT,
];

fn set_prop(props: &mut Vec<(u16, Value)>, key: u16, value: Value) {
    if let Some(slot) = props.iter_mut().find(|(k, _)| *k == key) {
        slot.1 = value;
    } else {
        props.push((key, value));
    }
}

fn hide_props_for_node(info: Option<&NodeInfo>) -> Vec<(u16, Value)> {
    let mut props = Vec::from(HIDE_PROPS);
    if info.is_some_and(|n| n.kind.is_anim_or_image()) {
        for (k, v) in ANIM_STOP_PROPS {
            props.push((k, Value::Bool(v)));
        }
    }
    props
}

fn apply_hide(props: &mut Vec<(u16, Value)>, strip_media: bool, stop_anim: bool) {
    let had_anim_prop = props.iter().any(|(k, _)| {
        matches!(
            *k,
            AUTOPLAY | PLAYING | PLAY | PAUSED | LOOP | LOOPING | ANIMATE | ANIMATED
        ) || ANIM_LAYER_KEYS.contains(k)
    });
    if strip_media {
        props.retain(|(k, _)| !STRIP_MEDIA_PROPS.contains(k));
    }
    for (key, value) in HIDE_PROPS {
        set_prop(props, key, value);
    }
    if stop_anim || had_anim_prop {
        for (key, flag) in ANIM_STOP_PROPS {
            set_prop(props, key, Value::Bool(flag));
        }
    }
}

impl UiTree {
    fn clear(&mut self) {
        self.nodes.clear();
        self.hidden.clear();
        self.detached_parents.clear();
        self.call_surfaces.clear();
    }

    fn can_detach_children(&self, parent_id: i32) -> bool {
        let Some(info) = self.nodes.get(&parent_id) else {
            return false;
        };
        // An excluded or streaming parent keeps its whole child list:
        // detaching a hidden child from a call participant or stream
        // surface can blank a tile. Protected containers (profile, DM and
        // channel rows) still detach, so their tag gaps collapse.
        if !info.kind.is_detach_container()
            || info.has_row_actions
            || info.excluded_subtree
            || info.has_stream_id
            || self.is_in_call_context(parent_id)
        {
            return false;
        }
        self.detached_parents.contains(&parent_id)
            || self.detached_parents.len() < MAX_DETACHED_PARENTS
    }

    fn upsert_props(
        &mut self,
        id: i32,
        kind: Option<NodeKind>,
        props: &[(u16, Value)],
        is_pressable: bool,
    ) {
        let info = self.nodes.entry(id).or_default();
        if let Some(kind) = kind {
            // Create replaces the view's properties. Leyline's child cache
            // survives Create, so keep both links and any outstanding edit
            // translation until a list, Delete or root 0 replaces it.
            self.hidden.remove(&id);
            self.call_surfaces.remove(&id);
            *info = NodeInfo {
                kind,
                parent: info.parent,
                children: std::mem::take(&mut info.children),
                non_cosmetic_leaf: kind == NodeKind::Other,
                ..NodeInfo::default()
            };
        }
        if self.call_surfaces.contains(&id) {
            return;
        }
        if has_call_surface(props) {
            self.call_surfaces.insert(id);
            if !self.hidden.is_empty() {
                self.revive(id);
            }
            return;
        }
        if matches_promo(props, is_pressable) {
            info.is_promo = true;
        }
        if matches_pending_count(props) {
            info.is_pending = true;
        }
        if has_prop(props, ROW_ACTIONS)
            || has_prop(props, ROW_ACCESSIBILITY_ACTIONS)
            || has_prop(props, ROW_ACTIONS_TARGET)
            || has_prop(props, ACCESSIBILITY_GRID)
        {
            info.has_row_actions = true;
        }
        if has_prop(props, STREAM_ID) {
            info.has_stream_id = true;
        }
        if props.iter().any(|(k, _)| ANIM_LAYER_KEYS.contains(k)) {
            info.has_anim_layer_props = true;
        }
        if has_prop(props, ELLIPSIZE)
            || prop_num_val(props, FLEX).is_some_and(|v| v > 0.0)
            || prop_bool_val(props, SHRINK) == Some(true)
            || prop_num_val(props, FONT_SIZE).is_some_and(|v| v >= 14.0)
        {
            info.is_row_name_text = true;
            info.non_cosmetic_leaf = true;
        }
        let has_id = id_props(props).next().is_some();
        if has_id {
            let id_deco = id_props(props).any(matches_decoration_id);
            let id_tag = id_props(props).any(matches_server_tag_id);
            let bare_tag = id_props(props).any(is_bare_tag_compound_id);
            let excl_subtree = id_props(props).any(is_excluded_subtree_id);
            let excl_surface = !id_deco
                && !id_tag
                && (excl_subtree
                    || id_props(props).any(|a| {
                        is_excluded_id(a)
                            || starts_with_ignore_ascii_case(a, "message.content")
                            || contains_ignore_ascii_case(a, "message.content")
                    }));
            info.excluded_subtree |= excl_subtree;
            info.excluded_surface = excl_surface;
            info.id_deco |= !excl_subtree
                && (id_deco || (info.kind.is_anim() && id_props(props).any(is_row_name_effect)));
            info.id_tag |= !excl_subtree && id_tag;
            info.bare_tag_id |= !excl_subtree && !id_tag && bare_tag;
            info.is_tag_icon_id |=
                !excl_subtree && (id_tag || bare_tag) && id_props(props).any(is_tag_icon_id);
            info.server_tag_surface |= !excl_subtree && id_props(props).any(is_server_tag_surface_id);
            info.non_server_tag_surface |= !id_tag
                && id_props(props).any(|a| is_non_server_tag_wrapper_tokens(&tokenize_id(a)));
            info.banner_container |= !excl_subtree
                && !info.id_deco
                && !info.id_tag
                && id_props(props).any(is_banner_container_id);
            let cosmetic_id = id_deco || id_tag || bare_tag;
            info.profile_surface |=
                !excl_subtree && !cosmetic_id && id_props(props).any(is_profile_or_row_surface_id);
            info.profile_card_surface |=
                !excl_subtree && !cosmetic_id && id_props(props).any(is_profile_card_surface_id);
            info.row_nameplate_surface |=
                !excl_subtree && !cosmetic_id && id_props(props).any(is_row_nameplate_surface_id);
            info.non_cosmetic_anim_id |= id_props(props).any(is_non_cosmetic_anim_id);
            info.protected |= !info.id_deco
                && !info.id_tag
                && !info.is_promo
                && !info.is_pending
                && id_props(props).any(is_protected_container_id);
            if id_props(props).any(is_avatar_id) {
                info.is_avatar = true;
            }
            info.has_non_cosmetic_id |= id_props(props).any(|a| {
                ![
                    "tag",
                    "decorat",
                    "nameplate",
                    "frame",
                    "effect",
                    "collectible",
                    "clan",
                    "guild",
                    "badge",
                    "chiplet",
                    "rive",
                    "lottie",
                ]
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
            if props_match_asset(props, is_non_cosmetic_media_uri)
                || has_non_cosmetic_media_uri_prop(props)
            {
                info.has_non_cosmetic_media = true;
            }
            if props_match_asset(props, is_non_cosmetic_anim_str) {
                info.has_non_cosmetic_anim_props = true;
            }
            if props_match_asset(props, is_discord_cdn_assets_uri) {
                info.has_cdn_assets_anim = true;
            }
            if !info.excluded_surface {
                info.asset_deco |= props_match_asset(props, matches_decoration_asset_str);
                info.asset_tag |= props_match_asset(props, matches_server_tag_asset_str);
            }
            if !info.direct_decoration() {
                if props_match_asset(props, is_profile_card_effect_str) {
                    info.has_profile_card_effect_props = true;
                }
                if prop_str(props, ARTBOARD).is_some_and(|s| s.eq_ignore_ascii_case("frame")) {
                    info.has_profile_card_frame_artboard = true;
                }
            }
            if info.kind.is_anim_or_image() && has_media_uri_prop(props) {
                info.non_cosmetic_leaf = !info.asset_deco
                    && !info.asset_tag
                    && !info.id_deco
                    && !info.id_tag
                    && !info.has_cdn_assets_anim;
            }
        }
        if let Some(text) = prop_str(props, TEXT) {
            let trimmed = text.trim();
            if !trimmed.is_empty()
                && trimmed.chars().count() <= 6
                && !trimmed.chars().any(char::is_whitespace)
            {
                info.short_tag_text = true;
                info.non_cosmetic_leaf = info.is_row_name_text;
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
        if info.has_visual_bg
            || prop_num_val(props, BORDER_WIDTH).is_some_and(|v| v > 0.0)
            || prop_num_val(props, RADIUS).is_some_and(|v| v > 0.0)
            || info.id_tag
            || info.asset_tag
        {
            info.has_pill_style = true;
        }
        if info.kind == NodeKind::View
            && !has_id
            && !info.has_visual_bg
            && !is_pressable
            && !has_prop(props, ON)
            && prop_num_val(props, FLEX).is_none_or(|v| v <= 0.0)
            && prop_num_val(props, WIDTH).is_none_or(|v| (0.0..=24.0).contains(&v))
            && prop_num_val(props, HEIGHT).is_none_or(|v| (0.0..=24.0).contains(&v))
        {
            info.is_small_spacer = true;
        } else if has_id || info.has_visual_bg || is_pressable || has_prop(props, ON) {
            info.is_small_spacer = false;
        }
        if !info.id_tag
            && !info.asset_tag
            && props.iter().any(|(k, v)| {
                (HINT_AND_LABEL_KEYS.contains(k) || *k == TEXT)
                    && visit_value_strings(v, 0, is_non_server_tag_label_str)
            })
        {
            info.non_server_tag_surface = true;
        }
        if HINT_AND_LABEL_KEYS.into_iter().any(|k| has_prop(props, k)) {
            let allow_hint = !info.excluded_surface
                && !info.protected
                && !info.banner_container
                && !info.has_non_cosmetic_id;
            info.hint_deco |= allow_hint && matches_decoration_hint(props);
            info.hint_tag |=
                allow_hint && !info.non_server_tag_surface && matches_server_tag_hint(props);
        }
        if info.direct_decoration() {
            info.has_widget_anim_props = false;
        } else if !matches_decoration_hint(props)
            && props.iter().any(|(k, v)| {
                !matches!(*k, ACCESSIBILITY_ID | NATIVE_ID | ID_PROP)
                    && visit_value_strings(v, 0, is_widget_anim_str)
            })
        {
            info.has_widget_anim_props = true;
        }
    }

    fn set_children(&mut self, parent_id: i32, ids: Vec<i32>) {
        let old = std::mem::take(&mut self.nodes.entry(parent_id).or_default().children);
        for child in old {
            if let Some(node) = self.nodes.get_mut(&child) {
                if node.parent == Some(parent_id) {
                    node.parent = None;
                }
            }
        }
        for &child in &ids {
            self.nodes.entry(child).or_default().parent = Some(parent_id);
        }
        self.nodes.entry(parent_id).or_default().children = ids;
        if !self.hidden.is_empty() && self.is_in_call_context(parent_id) {
            self.revive(parent_id);
        }
    }

    fn apply_child_edits(
        &mut self,
        parent_id: i32,
        edits: &[(i32, i32, Vec<i32>)],
    ) -> Result<(), &'static str> {
        let old = self.nodes.get(&parent_id).map_or(&[][..], |n| &n.children);
        let mut new_list = Vec::with_capacity(old.len());
        let mut cur = 0usize;
        for &(keep, del, ref ins) in edits {
            // gd.c rejects a keep/drop past the source list. Clamping it
            // would fabricate a different, apparently valid Children op.
            if keep < 0 || del < 0 || keep as usize + del as usize > old.len() - cur {
                return Err("quiet: invalid child edit; UI filtering off");
            }
            if new_list.len() + keep as usize + ins.len() > MAX_TRACKED_NODES {
                return Err("quiet: child list over cap; UI filtering off");
            }
            new_list.extend_from_slice(&old[cur..cur + keep as usize]);
            cur += keep as usize + del as usize;
            new_list.extend_from_slice(ins);
        }
        if new_list.len() + old.len() - cur > MAX_TRACKED_NODES {
            return Err("quiet: child list over cap; UI filtering off");
        }
        new_list.extend_from_slice(&old[cur..]);
        self.set_children(parent_id, new_list);
        Ok(())
    }

    /// A revive restores the whole subtree, including descendants hidden by
    /// `collect_descendants_hidden`. The visited set terminates a malformed
    /// cyclic child list.
    fn revive(&mut self, id: i32) {
        let mut seen = HashSet::new();
        let mut stack = vec![id];
        while let Some(node) = stack.pop() {
            if !seen.insert(node) {
                continue;
            }
            self.hidden.remove(&node);
            // Reviving views does not restore Java's cached child lists.
            if let Some(info) = self.nodes.get_mut(&node) {
                info.cosmetic_hidden = false;
                stack.extend(info.children.iter().copied());
            }
        }
    }

    fn remove(&mut self, id: i32) {
        self.hidden.remove(&id);
        self.call_surfaces.remove(&id);
        // Delete clears only this node's list. The second pass retires
        // its detached flag in wire order, after translating earlier edits.
        if let Some(removed) = self.nodes.remove(&id) {
            for child in removed.children {
                if let Some(node) = self.nodes.get_mut(&child) {
                    if node.parent == Some(id) {
                        node.parent = None;
                    }
                }
            }
        }
    }

    fn is_in_non_server_tag_context(&self, id: i32) -> bool {
        let mut cur = Some(id);
        for _ in 0..12 {
            let Some(node_id) = cur else {
                break;
            };
            let Some(info) = self.nodes.get(&node_id) else {
                break;
            };
            if info.non_server_tag_surface {
                return true;
            }
            if info.id_tag || info.asset_tag {
                return false;
            }
            cur = info.parent;
        }
        false
    }

    fn has_non_server_tag_descendant(&self, root: i32, max_depth: u8) -> bool {
        fn walk(tree: &UiTree, id: i32, is_root: bool, depth: u8, seen: &mut Vec<i32>) -> bool {
            if depth == 0 || seen.contains(&id) {
                return false;
            }
            seen.push(id);
            let Some(info) = tree.nodes.get(&id) else {
                return false;
            };
            if !is_root && info.non_server_tag_surface {
                return true;
            }
            if !is_root && (info.id_tag || info.asset_tag) {
                return false;
            }
            info.children
                .iter()
                .any(|&c| walk(tree, c, false, depth - 1, seen))
        }
        let mut seen = Vec::new();
        walk(self, root, true, max_depth, &mut seen)
    }

    fn has_server_badge(&self, id: i32, depth: u8) -> bool {
        depth != 0 && self.nodes.get(&id).is_some_and(|node| {
            node.children.iter().take(6).any(|&child| {
                self.nodes.get(&child).is_some_and(|info| {
                    !info.excluded_subtree
                        && !info.non_server_tag_surface
                        && (info.asset_tag || self.has_server_badge(child, depth - 1))
                })
            })
        })
    }

    fn is_bare_tag_in_server_context(&self, id: i32) -> bool {
        let Some(info) = self.nodes.get(&id) else {
            return false;
        };
        if !info.bare_tag_id
            || info.excluded_surface
            || info.excluded_subtree
            || info.non_server_tag_surface
            || info.has_stream_id
            || self.has_non_server_tag_descendant(id, 4)
        {
            return false;
        }
        if self.has_server_badge(id, 3) && !self.is_in_non_server_tag_context(id) {
            return true;
        }
        let mut cur = info.parent;
        for _ in 0..12 {
            let Some(anc_id) = cur else {
                return false;
            };
            let Some(anc) = self.nodes.get(&anc_id) else {
                return false;
            };
            if anc.excluded_subtree
                || anc.non_server_tag_surface
                || anc.has_stream_id
                || (anc.bare_tag_id && self.has_non_server_tag_descendant(anc_id, 4))
            {
                return false;
            }
            if anc.id_tag || anc.asset_tag || anc.hint_tag {
                return true;
            }
            if (anc.bare_tag_id || anc.has_pill_style)
                && !anc.server_tag_surface
                && self.has_server_badge(anc_id, 3)
            {
                return true;
            }
            // Do not infer identity from being somewhere inside a profile/DM.
            if anc.excluded_surface || anc.server_tag_surface {
                return false;
            }
            cur = anc.parent;
        }
        false
    }

    fn is_node_id_tag(&self, id: i32) -> bool {
        self.nodes.get(&id).is_some_and(|info| {
            !info.excluded_surface
                && !info.excluded_subtree
                && (info.id_tag || (info.bare_tag_id && self.is_bare_tag_in_server_context(id)))
        })
    }

    fn is_node_direct_tag(&self, id: i32) -> bool {
        self.nodes.get(&id).is_some_and(|info| {
            !info.excluded_surface
                && !info.excluded_subtree
                && (info.id_tag
                    || info.asset_tag
                    || (info.hint_tag && !info.non_server_tag_surface)
                    || (info.bare_tag_id && self.is_bare_tag_in_server_context(id)))
        })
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
            if info.excluded_subtree {
                return true;
            }
            cur = info.parent;
        }
        false
    }

    /// Whether this node is, or lives under, a call or PiP surface.
    fn is_in_call_context(&self, id: i32) -> bool {
        if self.call_surfaces.is_empty() {
            return false;
        }
        let mut cur = Some(id);
        let mut seen = None;
        for depth in 0.. {
            let Some(node_id) = cur else {
                break;
            };
            // Only deep layouts need a visited set. Stop cycles without
            // exposing a live call just because it has an extra wrapper.
            if depth >= 16 && !seen.get_or_insert_with(HashSet::new).insert(node_id) {
                break;
            }
            if self.call_surfaces.contains(&node_id) {
                return true;
            }
            cur = self.nodes.get(&node_id).and_then(|n| n.parent);
        }
        false
    }

    /// A previously collapsed wrapper can acquire a live call child. Keep
    /// the path to the window visible without exempting its other branches.
    fn unhide_call_paths(&mut self, newly_hidden: &mut HashSet<i32>) {
        if self.hidden.is_empty() {
            return;
        }
        let mut seen = HashSet::new();
        for &root in &self.call_surfaces {
            let mut cur = Some(root);
            while let Some(id) = cur {
                if !seen.insert(id) {
                    break;
                }
                let Some(info) = self.nodes.get_mut(&id) else {
                    break;
                };
                self.hidden.remove(&id);
                newly_hidden.remove(&id);
                info.cosmetic_hidden = false;
                cur = info.parent;
            }
        }
    }

    fn is_cosmetic_anim_in_context(&self, id: i32) -> bool {
        let Some(info) = self.nodes.get(&id) else {
            return false;
        };
        if !info.kind.is_anim()
            || info.excluded_surface
            || info.excluded_subtree
            || info.protected
            || info.is_avatar
            || info.is_banner
            || info.has_stream_id
            || info.has_non_cosmetic_media
            || info.has_non_cosmetic_anim_props
            || info.has_widget_anim_props
            || info.non_cosmetic_anim_id
            || self.is_in_excluded_context(id)
            || self.is_in_call_context(id)
        {
            return false;
        }
        let mut in_deco_context = false;
        let mut in_banner = false;
        let mut in_avatar_stack = false;
        let mut in_row_nameplate = false;
        let mut in_profile_card = false;
        let mut has_profile_widget_anc = false;
        let mut in_clean_surface = false;
        let mut widget_surface_closest = false;
        let mut all_unnamed_views_below = true;
        let mut cur = info.parent;
        for depth in 0..10 {
            let Some(anc_id) = cur else {
                break;
            };
            let Some(anc) = self.nodes.get(&anc_id) else {
                break;
            };
            if anc.excluded_subtree {
                return false;
            }
            if (anc.non_cosmetic_anim_id
                || anc.has_widget_anim_props
                || anc.has_non_cosmetic_anim_props)
                && !anc.profile_surface
                && !anc.direct_decoration()
            {
                return false;
            }
            if anc.id_deco || anc.asset_deco || anc.hint_deco {
                in_deco_context = true;
            }
            if anc.banner_container || anc.is_banner {
                in_banner = true;
                in_clean_surface = true;
            }
            if anc.is_avatar && !anc.non_cosmetic_anim_id {
                in_avatar_stack = true;
                in_clean_surface = true;
            }
            if anc.row_nameplate_surface {
                in_row_nameplate = true;
            }
            if anc.profile_surface {
                if !anc.non_cosmetic_anim_id {
                    in_clean_surface = true;
                } else {
                    has_profile_widget_anc = true;
                    if !in_clean_surface && all_unnamed_views_below {
                        widget_surface_closest = true;
                    }
                }
            }
            if anc.profile_card_surface {
                in_profile_card = true;
            }
            let has_text_or_row_sibling = anc.children.iter().any(|&sib| {
                sib != id
                    && self
                        .nodes
                        .get(&sib)
                        .is_some_and(|s| s.kind == NodeKind::Text || s.is_row_name_text)
            });
            let unnamed_wrapper = anc.kind == NodeKind::View
                && !anc.profile_surface
                && !anc.excluded_surface
                && !anc.has_row_actions
                && !anc.has_non_cosmetic_id
                && !anc.non_cosmetic_anim_id;
            if depth < 2 && all_unnamed_views_below && unnamed_wrapper {
                if anc.children.iter().any(|&sib| {
                    sib != id && self.nodes.get(&sib).is_some_and(|s| s.is_banner)
                }) {
                    in_banner = true;
                    in_clean_surface = true;
                }
                if !has_text_or_row_sibling
                    && anc.children.iter().any(|&sib| {
                        sib != id && self.nodes.get(&sib).is_some_and(|s| s.is_avatar)
                    })
                {
                    in_avatar_stack = true;
                    in_clean_surface = true;
                }
            }
            if !unnamed_wrapper || has_text_or_row_sibling {
                all_unnamed_views_below = false;
            }
            cur = anc.parent;
        }
        if in_deco_context {
            return true;
        }
        if in_banner || in_avatar_stack {
            return info.kind.is_lottie_or_rive()
                || info.has_cdn_assets_anim
                || info.has_anim_layer_props;
        }
        if widget_surface_closest {
            // Widget animations can be opaque (no URI or native id); only
            // effect/frame evidence separates one from a real activity widget.
            return info.has_profile_card_effect_props;
        }
        if in_row_nameplate
            && info.has_cdn_assets_anim
            && matches!(info.kind, NodeKind::MediaAnim | NodeKind::Lottie)
        {
            return true;
        }
        in_profile_card
            && (info.has_profile_card_effect_props
                || (has_profile_widget_anc && info.has_profile_card_frame_artboard))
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
            if info.protected
                || tree.call_surfaces.contains(&id)
                || info.is_avatar
                || info.is_banner
                || info.excluded_subtree
                || info.has_stream_id
                || info.has_non_cosmetic_media
            {
                return true;
            }
            let unhidden = !tree.hidden.contains(&id);
            let cosmetic =
                info.direct_decoration() || tree.is_node_direct_tag(id) || info.cosmetic_hidden;
            let tag_text_leaf = ignore_short_tag_text
                && info.kind == NodeKind::Text
                && info.short_tag_text
                && tree.is_tag_text_leaf(id, 0);
            if !is_root {
                if info.is_row_name_text && unhidden && !tag_text_leaf {
                    return true;
                }
                if (info.has_visual_bg || info.banner_container || info.excluded_surface)
                    && !cosmetic
                    && unhidden
                {
                    return true;
                }
                if (info.non_cosmetic_leaf
                    || info.has_widget_anim_props
                    || info.has_non_cosmetic_anim_props)
                    && !cosmetic
                    && unhidden
                    && !tag_text_leaf
                {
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
                && ((decorations && (info.direct_decoration() || info.cosmetic_hidden))
                    || (server_tags
                        && (tree.is_node_direct_tag(id) || info.cosmetic_hidden)))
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
        if (decorations && info.direct_decoration()) || (server_tags && self.is_node_direct_tag(id)) {
            return true;
        }
        if info.cosmetic_hidden && (decorations || server_tags) {
            return true;
        }
        info.kind == NodeKind::View
            && !info.protected
            && !info.banner_container
            && self.has_shallow_cosmetic_descendant(id, decorations, server_tags, 6)
    }

    fn is_leaf_tag_icon(&self, id: i32, depth: u8) -> bool {
        let Some(info) = self.nodes.get(&id) else {
            return false;
        };
        if info.kind.is_anim_or_image() {
            return self.is_node_direct_tag(id) && info.children.is_empty();
        }
        if info.is_tag_icon_id && self.is_node_id_tag(id) && !info.has_visual_bg {
            if info.children.is_empty() {
                return true;
            }
            if info.children.len() == 1 {
                return self.nodes.get(&info.children[0]).is_some_and(|c| {
                    c.kind.is_anim_or_image()
                        && c.children.is_empty()
                        && !c.protected
                        && !c.is_avatar
                        && !c.is_banner
                        && !c.has_stream_id
                        && !c.has_non_cosmetic_media
                });
            }
        }
        if depth < 2
            && info.kind == NodeKind::View
            && !info.protected
            && !info.banner_container
            && !info.has_pill_style
            && info.children.len() == 1
        {
            return self.is_leaf_tag_icon(info.children[0], depth + 1);
        }
        false
    }

    fn is_styled_tag_text_in_pill(&self, text_id: i32) -> bool {
        let mut cur_parent = self.nodes.get(&text_id).and_then(|n| n.parent);
        for hops in 0..3 {
            let Some(parent_id) = cur_parent else {
                return false;
            };
            let Some(parent) = self.nodes.get(&parent_id) else {
                return false;
            };
            if parent.kind != NodeKind::View
                || parent.protected
                || parent.banner_container
                || parent.excluded_surface
                || parent.non_server_tag_surface
                || self.is_in_excluded_context(parent_id)
            {
                return false;
            }
            if self.is_node_id_tag(parent_id) || parent.asset_tag {
                return true;
            }
            if hops < 2 && !parent.has_visual_bg {
                cur_parent = parent.parent;
                continue;
            }
            if parent.profile_surface {
                let text = self.nodes.get(&text_id);
                let compact = text.is_some_and(|n| n.short_tag_text && !n.is_row_name_text);
                if compact && !self.subtree_has_protected_or_real_content(parent_id, true) {
                    return true;
                }
            }
            return false;
        }
        false
    }

    /// The accessibility ids on the profile tag pill disappear in current
    /// builds: the visible chip is a styled pressable with a server-tag badge
    /// image and a short text sibling, and the text may carry row-name props.
    /// Accept that shape when a styled pill wraps it, so the chip's text and
    /// padding hide together.
    fn has_server_badge_sibling(&self, text_id: i32) -> bool {
        let Some(text) = self.nodes.get(&text_id) else {
            return false;
        };
        let Some(parent_id) = text.parent else {
            return false;
        };
        let Some(parent) = self.nodes.get(&parent_id) else {
            return false;
        };
        if parent.kind != NodeKind::View
            || parent.protected
            || parent.banner_container
            || parent.excluded_surface
            || parent.non_server_tag_surface
            || parent.children.len() > 3
            || self.is_in_excluded_context(parent_id)
        {
            return false;
        }
        let has_badge = parent.children.iter().any(|&sib| {
            sib != text_id
                && self.nodes.get(&sib).is_some_and(|info| {
                    !info.excluded_subtree
                        && !info.non_server_tag_surface
                        && (info.asset_tag || info.hint_tag)
                })
        });
        if !has_badge {
            return false;
        }
        // The chip's content row is unstyled; the pill style (background,
        // radius, padding) sits on the single wrapper above it. A styled row
        // with the name text as its direct child is a header row, not a chip.
        if parent.has_pill_style || parent.has_visual_bg {
            return false;
        }
        let Some(anc_id) = parent.parent else {
            return false;
        };
        let Some(anc) = self.nodes.get(&anc_id) else {
            return false;
        };
        if anc.kind != NodeKind::View
            || anc.protected
            || anc.banner_container
            || anc.excluded_surface
            || anc.non_server_tag_surface
            || anc.profile_surface
            || self.is_in_excluded_context(anc_id)
            || anc.children.len() != 1
            || anc.children[0] != parent_id
        {
            return false;
        }
        anc.has_pill_style
    }

    fn is_tag_text_leaf(&self, id: i32, depth: u8) -> bool {
        let Some(child) = self.nodes.get(&id) else {
            return false;
        };
        if child.kind == NodeKind::Text
            && child.short_tag_text
            && child.children.is_empty()
            && !child.protected
            && !child.non_server_tag_surface
        {
            return !child.is_row_name_text
                || self.is_styled_tag_text_in_pill(id)
                || self.has_server_badge_sibling(id);
        }
        if depth < 2
            && child.kind == NodeKind::View
            && !child.protected
            && !child.profile_surface
            && !child.banner_container
            && !child.has_visual_bg
            && child.children.len() == 1
        {
            return self.is_tag_text_leaf(child.children[0], depth + 1);
        }
        false
    }

    fn is_empty_spacer(&self, id: i32) -> bool {
        self.nodes.get(&id).is_some_and(|child| {
            child.kind == NodeKind::View
                && child.children.is_empty()
                && !child.has_visual_bg
                && !child.protected
                && !child.non_cosmetic_leaf
                && !child.is_row_name_text
        })
    }

    fn is_tag_pill_container(&self, id: i32) -> bool {
        let Some(info) = self.nodes.get(&id) else {
            return false;
        };
        if info.kind != NodeKind::View
            || info.protected
            || info.profile_surface
            || info.banner_container
            || info.excluded_surface
            || info.non_server_tag_surface
            || self.is_in_excluded_context(id)
            || self.is_in_call_context(id)
            || self.is_in_non_server_tag_context(id)
            || self.has_non_server_tag_descendant(id, 4)
            || !(1..=4).contains(&info.children.len())
            || self.subtree_has_protected_or_real_content(id, true)
        {
            return false;
        }
        let mut icon_count = 0usize;
        let mut text_count = 0usize;
        for &child_id in &info.children {
            if self.is_leaf_tag_icon(child_id, 0) {
                icon_count += 1;
            } else if self.is_tag_text_leaf(child_id, 0) {
                text_count += 1;
            } else if self.is_empty_spacer(child_id) {
                continue;
            } else {
                return false;
            }
        }
        icon_count >= 1 && text_count <= 1
    }

    fn collect_descendants_hidden(&mut self, root: i32, depth: u8, newly_hidden: &mut HashSet<i32>) {
        if depth == 0 {
            return;
        }
        let children = self
            .nodes
            .get(&root)
            .map(|n| n.children.clone())
            .unwrap_or_default();
        for child_id in children {
            let can_hide = self.nodes.get(&child_id).is_some_and(|c| {
                !c.protected
                    && !c.is_avatar
                    && !c.is_banner
                    && !c.excluded_subtree
                    && !c.has_stream_id
                    && !c.has_non_cosmetic_media
                    && !self.is_in_call_context(child_id)
                    && (!c.is_row_name_text
                        || self.is_node_direct_tag(child_id)
                        || self.is_tag_text_leaf(child_id, 0))
            });
            if !can_hide {
                continue;
            }
            if let Some(c) = self.nodes.get_mut(&child_id) {
                c.cosmetic_hidden = true;
            }
            if self.hidden.insert(child_id) {
                newly_hidden.insert(child_id);
            }
            self.collect_descendants_hidden(child_id, depth - 1, newly_hidden);
        }
    }

    fn resolve_hidden(&mut self, touched: &[i32], flags: FilterFlags) -> HashSet<i32> {
        let mut candidates = Vec::new();
        let mut seen = HashSet::new();
        for &id in touched {
            // A markerless call update needs no cosmetic subtree walk.
            if self.is_in_call_context(id) {
                continue;
            }
            let mut cur = Some(id);
            for _ in 0..8 {
                let Some(node_id) = cur else {
                    break;
                };
                if seen.insert(node_id) {
                    candidates.push(node_id);
                }
                cur = self.nodes.get(&node_id).and_then(|n| n.parent);
            }
            // Shallow downward scan so pre-built wrappers attached in a later
            // batch are re-evaluated under their new ancestor surface.
            let mut stack = vec![(id, 0u8)];
            while let Some((node_id, depth)) = stack.pop() {
                if depth >= 6 {
                    continue;
                }
                if let Some(info) = self.nodes.get(&node_id) {
                    for &c in &info.children {
                        if seen.insert(c) {
                            candidates.push(c);
                            stack.push((c, depth + 1));
                        }
                    }
                }
            }
        }

        let mut newly_hidden = HashSet::new();
        let mark_hidden =
            |tree: &mut UiTree, newly: &mut HashSet<i32>, id: i32, cosmetic: bool| -> bool {
                if tree.call_surfaces.contains(&id)
                    || tree.nodes.get(&id).is_some_and(|n| n.has_stream_id)
                {
                    return false;
                }
                if cosmetic {
                    if let Some(n) = tree.nodes.get_mut(&id) {
                        n.cosmetic_hidden = true;
                    }
                }
                if tree.hidden.insert(id) {
                    newly.insert(id);
                    true
                } else {
                    false
                }
            };

        for &id in &candidates {
            // Promo and pending badges use separate rules from cosmetics.
            // None may zero a live call's descendants on a partial update.
            if self.is_in_call_context(id) {
                continue;
            }
            let excluded = self.is_in_excluded_context(id);
            let anim_ctx = flags.decorations && self.is_cosmetic_anim_in_context(id);
            let Some(info) = self.nodes.get(&id).cloned() else {
                continue;
            };
            let allow_deco = info.id_deco
                || info.asset_deco
                || anim_ctx
                || (info.hint_deco && !self.subtree_has_protected_or_real_content(id, false));
            let allow_tag = self.is_node_id_tag(id)
                || info.asset_tag
                || (info.hint_tag
                    && !info.non_server_tag_surface
                    && !self.subtree_has_protected_or_real_content(id, true));
            // Some cosmetic names also identify the containing avatar/row.
            // Keep a mixed container; its independently matched overlay can go.
            let real_media = info.is_avatar || info.is_banner || info.has_stream_id
                || info.has_non_cosmetic_media;
            let deco_hit = !excluded && flags.decorations && allow_deco && !real_media
                && (info.children.is_empty() || !self.subtree_has_protected_or_real_content(id, false));
            let tag_hit = !excluded && flags.server_tags && allow_tag
                && !info.non_server_tag_surface
                && !self.is_in_non_server_tag_context(id)
                && !real_media;
            let non_cosmetic_hit =
                (flags.declutter && info.is_promo) || (flags.pending && info.is_pending);
            if deco_hit || tag_hit || non_cosmetic_hit {
                mark_hidden(self, &mut newly_hidden, id, deco_hit || tag_hit);
                if deco_hit || tag_hit {
                    self.collect_descendants_hidden(id, 6, &mut newly_hidden);
                }
            }
        }

        for _ in 0..6 {
            let mut changed_round = false;

            if flags.server_tags {
                for &id in &candidates {
                    if self.hidden.contains(&id) || !self.is_tag_pill_container(id) {
                        continue;
                    }
                    changed_round |= mark_hidden(self, &mut newly_hidden, id, true);
                    self.collect_descendants_hidden(id, 4, &mut newly_hidden);
                }
            }

            for &id in &candidates {
                if self.hidden.contains(&id)
                    || self.is_in_excluded_context(id)
                    || self.is_in_call_context(id)
                {
                    continue;
                }
                let Some(info) = self.nodes.get(&id).cloned() else {
                    continue;
                };
                if info.kind == NodeKind::View
                    && !info.protected
                    && !info.banner_container
                    && !info.excluded_surface
                    && !info.is_avatar
                    && !info.is_banner
                    && !info.children.is_empty()
                    && !self.subtree_has_protected_or_real_content(id, false)
                    && self.has_shallow_cosmetic_descendant(
                        id,
                        flags.decorations,
                        flags.server_tags,
                        6,
                    )
                {
                    let mut any_cosmetic = false;
                    let all_cosmetic_or_spacer = info.children.iter().all(|&c| {
                        if self.is_cosmetic_hidden(c, flags.decorations, flags.server_tags) {
                            any_cosmetic = true;
                            true
                        } else {
                            self.is_empty_spacer(c)
                        }
                    });
                    if any_cosmetic && all_cosmetic_or_spacer {
                        changed_round |= mark_hidden(self, &mut newly_hidden, id, true);
                        for c in info.children {
                            if self.is_empty_spacer(c) {
                                changed_round |= mark_hidden(self, &mut newly_hidden, c, true);
                            }
                        }
                    }
                }
            }

            for &id in &candidates {
                if self.hidden.contains(&id)
                    || self.is_in_excluded_context(id)
                    || self.is_in_call_context(id)
                {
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
                        4,
                    )
                {
                    changed_round |= mark_hidden(self, &mut newly_hidden, id, true);
                }
            }

            for &id in &candidates {
                if self.is_in_excluded_context(id) || self.is_in_call_context(id) {
                    continue;
                }
                let Some(children) = self.nodes.get(&id).map(|n| n.children.clone()) else {
                    continue;
                };
                if children.len() < 2 {
                    continue;
                }
                // Collapse a trailing small fixed spacer right before detached cosmetic nodes.
                let mut idx = children.len();
                while idx > 0 {
                    idx -= 1;
                    let c = children[idx];
                    if self.is_cosmetic_hidden(c, flags.decorations, flags.server_tags) {
                        continue;
                    }
                    if self.nodes.get(&c).is_some_and(|n| {
                        n.is_small_spacer && n.children.is_empty() && !n.protected
                    }) && idx + 1 < children.len()
                        && self.is_cosmetic_hidden(
                            children[idx + 1],
                            flags.decorations,
                            flags.server_tags,
                        )
                    {
                        changed_round |= mark_hidden(self, &mut newly_hidden, c, true);
                        continue;
                    }
                    break;
                }
            }

            for &id in &candidates {
                if self.nodes.get(&id).is_some_and(|n| n.cosmetic_hidden)
                    && self.hidden.contains(&id)
                {
                    let before = newly_hidden.len();
                    self.collect_descendants_hidden(id, 6, &mut newly_hidden);
                    if newly_hidden.len() != before {
                        changed_round = true;
                    }
                }
            }

            if !changed_round {
                break;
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

/// Mirror guest lists first, then replay changes to the host cache in wire
/// order. With no flags (call or near-limit batch), the only allowed rewrite
/// is an edit against a list we previously shortened.
fn filter_segment(
    segment: &mut [Op],
    tree: &mut UiTree,
    flags: Option<FilterFlags>,
    changed: &mut bool,
    collapsed: &mut usize,
    edit_budget: &mut usize,
) -> Result<Vec<Op>, &'static str> {
    let mut created_or_updated = HashSet::new();
    let mut deleted = HashSet::new();
    let mut touched = Vec::new();
    let mut edit_lists = vec![None; segment.len()];

    for (idx, op) in segment.iter().enumerate() {
        match op {
            Op::Create { id, props, .. } | Op::Update { id, props } => {
                let kind = match op {
                    Op::Create { kind, .. } => Some(NodeKind::from_wire(kind)),
                    _ => None,
                };
                tree.upsert_props(*id, kind, props, pressable(props));
                if flags.is_some() {
                    created_or_updated.insert(*id);
                    deleted.remove(id);
                    touched.push(*id);
                }
            }
            Op::Children { id, ids } => {
                tree.set_children(*id, ids.clone());
                if flags.is_some() {
                    touched.push(*id);
                    touched.extend_from_slice(ids);
                }
            }
            Op::ChildEdits { id, edits } => {
                tree.apply_child_edits(*id, edits)?;
                let children = &tree.nodes[id].children;
                // A tiny edit can expand to a large list repeatedly.
                *edit_budget = edit_budget.checked_sub(children.len())
                    .ok_or("quiet: expanded child lists over cap; UI filtering off")?;
                if flags.is_some() || tree.detached_parents.contains(id) {
                    edit_lists[idx] = Some(children.clone());
                }
                if flags.is_some() {
                    touched.push(*id);
                    for (_, _, ins) in edits {
                        touched.extend_from_slice(ins);
                    }
                }
            }
            Op::Delete { ids } => {
                for &id in ids {
                    tree.remove(id);
                    if flags.is_some() {
                        deleted.insert(id);
                    }
                }
            }
            Op::NodeOp11 { id } => tree.revive(*id),
            _ => {}
        }
        // Count actual new IDs, including children with no Create. An
        // update-only batch or a root reset need not grow the tree at all.
        if tree.nodes.len() > MAX_TRACKED_NODES {
            return Err("quiet: UI tree over cap; UI filtering off");
        }
    }

    let mut newly_hidden = flags.map(|f| tree.resolve_hidden(&touched, f)).unwrap_or_default();
    if !newly_hidden.is_empty() || flags.is_none()
        || segment.iter().any(|op| matches!(op, Op::Children { .. } | Op::ChildEdits { .. }))
    {
        tree.unhide_call_paths(&mut newly_hidden);
    }
    if tree.hidden.len() > MAX_HIDDEN {
        return Err("quiet: hidden nodes over cap; UI filtering off");
    }
    let mut rewritten_parents = HashSet::new();

    for (idx, op) in segment.iter_mut().enumerate() {
        let is_create = matches!(op, Op::Create { .. });
        match op {
            Op::Create { id, props, .. } | Op::Update { id, props } => {
                let is_row = SLEEPY_ROW.load(Ordering::Acquire) == *id;
                if flags.is_none() && !is_row {
                    continue;
                }
                let in_call = tree.is_in_call_context(*id);
                if is_row && (is_create || in_call) {
                    reset_sleepy_row();
                }
                let Some(flags) = flags.filter(|_| !in_call) else {
                    continue;
                };
                process_node_props(*id, props, flags.haptics, changed);
                if tree.hidden.contains(id) {
                    let info = tree.nodes.get(id);
                    // Real media keeps its source and playback even on a
                    // collapsed node. The host may still own its video tile.
                    let real_media = info.is_some_and(|n| {
                        n.has_non_cosmetic_media || n.has_stream_id || n.protected
                    });
                    let strip_media = !real_media
                        && info.is_some_and(|n| n.cosmetic_hidden || n.kind.is_anim_or_image());
                    let stop_anim = !real_media && info.is_some_and(|n| n.kind.is_anim_or_image());
                    apply_hide(props, strip_media, stop_anim);
                    *collapsed += 1;
                    *changed = true;
                }
            }
            Op::Children { id, .. } if flags.is_none() => {
                // Java now has the entire guest list, even if it includes
                // nodes with hidden props. Its next edit can pass through.
                tree.detached_parents.remove(id);
            }
            Op::Children { id, .. } | Op::ChildEdits { id, .. } => {
                let id = *id;
                let was_detached = tree.detached_parents.contains(&id);
                if flags.is_none() && !was_detached {
                    continue;
                }
                let list = match op {
                    Op::Children { ids, .. } => ids,
                    _ => edit_lists[idx].as_mut().ok_or("quiet: missing child list; UI filtering off")?,
                };
                let original_len = list.len();
                if tree.can_detach_children(id) {
                    list.retain(|c| !tree.hidden.contains(c));
                }
                if list.len() < original_len {
                    tree.detached_parents.insert(id);
                } else if was_detached {
                    tree.detached_parents.remove(&id);
                } else {
                    continue;
                }
                if let Some(ids) = edit_lists[idx].take() {
                    *op = Op::Children { id, ids };
                }
                rewritten_parents.insert(id);
                *changed = true;
            }
            Op::Delete { ids } => {
                for id in ids {
                    tree.detached_parents.remove(id);
                    if SLEEPY_ROW.load(Ordering::Acquire) == *id {
                        reset_sleepy_row();
                    }
                }
            }
            _ => {}
        }
    }

    if flags.is_none() {
        return Ok(Vec::new());
    }

    let mut extra_ops = Vec::new();
    let mut parents_to_resync = HashSet::new();
    let mut synthetic_ids = Vec::new();
    for &id in &newly_hidden {
        if let Some(parent_id) = tree.nodes.get(&id).and_then(|n| n.parent) {
            if !rewritten_parents.contains(&parent_id)
                && !deleted.contains(&parent_id)
                && tree.nodes.contains_key(&parent_id)
                && tree.can_detach_children(parent_id)
            {
                parents_to_resync.insert(parent_id);
            }
        }
        if !created_or_updated.contains(&id)
            && !deleted.contains(&id)
            && tree.nodes.contains_key(&id)
        {
            synthetic_ids.push(id);
        }
    }
    synthetic_ids.sort_unstable();
    for id in synthetic_ids {
        let info = tree.nodes.get(&id);
        extra_ops.push(Op::Update {
            id,
            props: hide_props_for_node(info),
        });
        *collapsed += 1;
        *changed = true;
    }

    let mut resync_ids: Vec<i32> = parents_to_resync.into_iter().collect();
    resync_ids.sort_unstable();
    for parent_id in resync_ids {
        // Earlier synthetic lists may have filled the detach budget.
        if !tree.can_detach_children(parent_id) {
            continue;
        }
        if let Some(raw) = tree.nodes.get(&parent_id).map(|n| &n.children) {
            let filtered: Vec<i32> = raw
                .iter()
                .copied()
                .filter(|c| !tree.hidden.contains(c))
                .collect();
            if filtered.len() < raw.len() {
                tree.detached_parents.insert(parent_id);
                extra_ops.push(Op::Children {
                    id: parent_id,
                    ids: filtered,
                });
                *changed = true;
            }
        }
    }

    if SLEEPY_ROW.load(Ordering::Acquire) != -1 {
        for op in segment.iter_mut() {
            if let Op::Create { id, props, .. } | Op::Update { id, props } = op {
                if !tree.is_in_call_context(*id) {
                    *changed |= rename_sleepy_text(props);
                }
            }
        }
    }

    Ok(extra_ops)
}

fn process_node_props(
    id: i32,
    props: &mut Vec<(u16, Value)>,
    haptics: bool,
    changed: &mut bool,
) {
    if haptics {
        *changed |= strip_haptics(props);
    }
    if SLEEPY_ROW.load(Ordering::Acquire) == -1
        && matches_sleepy_row(props, pressable(props))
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

/// Stops UI filtering for the process and drops the mirror. A batch the
/// filter cannot mirror would leave the host's cached child lists ahead of
/// the mirror, and a later rewrite could then drop live children.
fn stop_ui_filter(tree: &mut UiTree, reason: &str) {
    UI_FILTER_OFF.store(true, Ordering::Release);
    reset_sleepy_row();
    tree.clear();
    warn!("{reason}");
}

fn filter_ops_with_flags(batch: &[u8], flags: FilterFlags) -> Action {
    if UI_FILTER_OFF.load(Ordering::Acquire) {
        return Action::Pass;
    }
    if batch.len() > MAX_UI_BATCH {
        // Forwarding a batch the mirror cannot see would desync the host's
        // cached child lists; stop rewriting instead.
        let mut tree = UI_TREE
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        stop_ui_filter(
            &mut tree,
            "quiet: UI batch over cap; UI filtering off until restart",
        );
        return Action::Pass;
    }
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
            let mut tree = UI_TREE
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            stop_ui_filter(
                &mut tree,
                "quiet: UI batch could not be mirrored; UI filtering off",
            );
            return Action::Pass;
        },
    };
    let mut tree = UI_TREE.lock().unwrap_or_else(PoisonError::into_inner);
    if ops.len() > MAX_FILTER_OPS {
        stop_ui_filter(&mut tree, "quiet: UI batch over op cap; UI filtering off");
        return Action::Pass;
    }

    // A hide or settings rewrite must fit the u16 prop count. Mirror
    // near-limit batches just like calls so the child caches stay in sync.
    let prop_headroom = HIDE_PROPS.len() + ANIM_STOP_PROPS.len() + 2;
    let mirror_only = touches_call_surface(&ops) || ops.iter().any(|op| {
        matches!(
            op,
            Op::Create { props, .. } | Op::Update { props, .. }
                if props.len() > u16::MAX as usize - prop_headroom
        )
    });
    let mut changed = false;
    let mut collapsed = 0usize;
    let mut edit_budget = MAX_UI_BATCH / size_of::<i32>();
    // Synthetic ops belong just before the next root reset. Call batches
    // never synthesize ops, even when a child edit needs translation.
    let mut additions = Vec::new();
    let mut start = 0usize;

    while start < ops.len() {
        // Only root 0 starts a new tree. A non-zero root re-parents an
        // existing node into the window and leaves every cached child list
        // and hide decision in place, so the mirror must not clear on it.
        let root_at = ops[start..]
            .iter()
            .position(|op| matches!(op, Op::Root { id: 0 }))
            .map(|offset| start + offset);
        let end = root_at.unwrap_or(ops.len());
        if end > start {
            let extra = match filter_segment(
                &mut ops[start..end],
                &mut tree,
                (!mirror_only).then_some(flags),
                &mut changed,
                &mut collapsed,
                &mut edit_budget,
            ) {
                Ok(extra) => extra,
                Err(reason) => {
                    stop_ui_filter(&mut tree, reason);
                    return Action::Pass;
                }
            };
            if !extra.is_empty() {
                additions.push((end, extra));
            }
        }
        if let Some(at) = root_at {
            // A new tree can reuse ids; stale tree and collapse decisions must go.
            tree.clear();
            reset_sleepy_row();
            start = at + 1;
        } else {
            break;
        }
    }

    // The mirror is up to date; encoding and logging do not need the lock.
    drop(tree);

    if !changed {
        Action::Pass
    } else {
        if !additions.is_empty() {
            let mut out = Vec::with_capacity(ops.len());
            let mut source = ops.into_iter();
            let mut prev = 0;
            for (end, extra) in additions {
                out.extend(source.by_ref().take(end - prev));
                out.extend(extra);
                prev = end;
            }
            out.extend(source);
            ops = out;
        }
        if ops.iter().any(|op| {
            matches!(
                op,
                Op::Create { props, .. } | Op::Update { props, .. }
                    if props.len() > u16::MAX as usize
            )
        }) {
            // Safety net for the pre-mutation check above: the mirror already
            // recorded the hides but the host gets the original frame, so stop
            // rewriting rather than let the two child-list copies drift.
            let mut tree = UI_TREE.lock().unwrap_or_else(PoisonError::into_inner);
            stop_ui_filter(
                &mut tree,
                "quiet: too many props in a filtered batch; UI filtering off",
            );
            return Action::Pass;
        }
        if collapsed > 0 {
            info!("quiet: collapsed {collapsed} promotion node(s)");
        }
        Action::Replace(encode_ops(&ops))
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
    fn needle_matchers_keep_case_and_bounds() {
        assert!(has(b"discord.com/api/", b"/api/"));
        assert!(!has(b"discord.com/api", b"/api/"));
        assert!(has_ignore_ascii_case(b"API.SPOTIFY.COM", b"api.spotify.com"));
        assert!(has_ignore_ascii_case(b"api.spotify.com", b"API.SPOTIFY.COM"));
        assert!(!has_ignore_ascii_case(b"api.spotify.co", b"api.spotify.com"));
        assert!(!has_ignore_ascii_case(b"x", b""));
        assert!(!has(b"", b"x"));
    }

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
            "dm-guild-tag",
            "messageAuthorServerTag",
            "reply-guild-tag",
            "tag-after-text",
            "tagAfterText",
            "serverTagText",
            "guildTagIcon",
            "clanTagGraphic",
            "primaryGuildTagContainer",
            "primaryTagText",
            "profile-tag",
            "profileTagContainer",
            "profile-popout-tag-text",
            "profile-header-tag-icon",
        ] {
            assert!(matches_server_tag(&with_id(id)), "server tag missed: {id}");
        }
        for id in [
            "member-tag-container",
            "memberTag",
            "dm-tag",
            "dmTagContainer",
            "message-author-tag",
            "member-row-tag-graphic",
            "dm-tag-container",
            "TagTextInput",
            "message-header-tag",
            "author-role-tag",
            "TagText",
            "TagIcon",
            "TagGraphic",
            "TagContainer",
            "tag-text",
            "tag_icon",
            "tag-graphic",
            "tag_container",
            "BotTag",
            "BotTagText",
            "BotTagContainer",
            "GifTag",
            "GifTagContainer",
            "GameTag",
            "GameTagIcon",
            "PayPalVerifiedTag",
            "PayPalVerifiedTagText",
            "StreamQualityTag",
            "StreamQualityTagText",
            "channel-row",
            "channel-topic-tag",
            "channel-topic-tags",
            "channel-topic-tag-text",
            "topic-tag",
            "topic-tag-container",
            "forum-tag",
            "forum-tags",
            "forum-post-tag",
            "forum-tag-text",
            "forum-tag-graphic",
            "pillTagsContainer",
            "chat-input",
            "chat-input-tag-text",
            "chat-message-nameplate",
            "channel-nameplate",
            "channel-tag-container",
            "settings.profile",
            "settings-profile-effects",
            "settings-tag-row",
            "settings-tag-text",
            "settings-tag-container",
            "composer-tag-icon",
            "tag-picker-container",
            "message-content-1",
            "message-content-server-tag",
            "message-content-tag-text",
            "message-text-tag-icon",
            "message-body-tag-container",
            "user-profile-popout",
            "profile-widgets",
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

    #[test]
    fn hides_profile_header_server_tag_text_and_collapses_gap() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        let ops = batch(&[
            Op::Create {
                id: 1,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("user-profile-popout".to_owned()))],
            },
            Op::Create {
                id: 2,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("profile-header".to_owned()))],
            },
            Op::Create {
                id: 3,
                kind: "text".to_owned(),
                props: vec![
                    (TEXT, Value::Str("sleepy".to_owned())),
                    (FONT_SIZE, Value::F64(20.0)),
                ],
            },
            Op::Create {
                id: 4,
                kind: "view".to_owned(),
                props: vec![(WIDTH, Value::F64(6.0)), (HEIGHT, Value::F64(1.0))],
            },
            Op::Create {
                id: 5,
                kind: "view".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("profile-server-tag".to_owned())),
                    (BACKGROUND, Value::I32(0x22ffffff)),
                    (RADIUS, Value::F64(4.0)),
                ],
            },
            Op::Create {
                id: 6,
                kind: "text".to_owned(),
                props: vec![
                    (TEXT, Value::Str("DEV".to_owned())),
                    (FONT_SIZE, Value::F64(14.0)),
                    (ELLIPSIZE, Value::Str("tail".to_owned())),
                    (SHRINK, Value::Bool(true)),
                ],
            },
            Op::Create { id: 7, kind: "image".to_owned(), props: vec![(URI, Value::Str(TEST_CLAN_BADGE.to_owned()))] },
            Op::Children { id: 5, ids: vec![7, 6] },
            Op::Children { id: 2, ids: vec![3, 4, 5] },
            Op::Children { id: 1, ids: vec![2] },
        ]);
        let Action::Replace(out) = super::filter_ops(&ops) else {
            panic!("expected profile header server tag to filter");
        };
        let decoded = decode_ops(&out).unwrap();
        // tag container detached from profile header children
        for op in &decoded {
            if let Op::Children { id, ids } = op {
                if *id == 2 {
                    assert!(ids.contains(&3), "username must remain");
                    assert!(!ids.contains(&5), "server tag container must be detached");
                    assert!(!ids.contains(&4), "gap spacer before tag should collapse");
                }
            }
        }
        // tag text hidden
        for id in [5, 6, 7] {
            assert!(is_node_hidden(&decoded, id), "tag node {id} should be hidden");
        }
    }

    #[test]
    fn hides_unlabelled_profile_tag_chip_with_badge_and_padding() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        let ops = batch(&[
            Op::Create {
                id: 1,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("user-profile-popout".to_owned()))],
            },
            Op::Create {
                id: 2,
                kind: "view".to_owned(),
                props: vec![
                    (BACKGROUND, Value::I32(0x22ffffff)),
                    (RADIUS, Value::F64(4.0)),
                ],
            },
            Op::Create {
                id: 3,
                kind: "view".to_owned(),
                props: vec![],
            },
            Op::Create {
                id: 4,
                kind: "image".to_owned(),
                props: vec![(URI, Value::Str(TEST_CLAN_BADGE.to_owned()))],
            },
            Op::Create {
                id: 5,
                kind: "text".to_owned(),
                props: vec![
                    (TEXT, Value::Str("VALT".to_owned())),
                    (FONT_SIZE, Value::F64(14.0)),
                    (ELLIPSIZE, Value::Str("tail".to_owned())),
                    (SHRINK, Value::Bool(true)),
                ],
            },
            Op::Children { id: 3, ids: vec![4, 5] },
            Op::Children { id: 2, ids: vec![3] },
            Op::Children { id: 1, ids: vec![2] },
        ]);
        let Action::Replace(out) = super::filter_ops(&ops) else {
            panic!("expected unlabelled profile tag chip to filter");
        };
        let decoded = decode_ops(&out).unwrap();
        for id in [2, 3, 4, 5] {
            assert!(
                is_node_hidden(&decoded, id),
                "tag chip node {id} should be hidden"
            );
        }
    }

    #[test]
    fn keeps_short_name_next_to_badge_outside_a_styled_pill() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        let ops = batch(&[
            Op::Create {
                id: 1,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("member-row".to_owned()))],
            },
            Op::Create {
                id: 2,
                kind: "image".to_owned(),
                props: vec![(URI, Value::Str(TEST_CLAN_BADGE.to_owned()))],
            },
            Op::Create {
                id: 3,
                kind: "text".to_owned(),
                props: vec![
                    (TEXT, Value::Str("Sleepy".to_owned())),
                    (FONT_SIZE, Value::F64(16.0)),
                    (ELLIPSIZE, Value::Str("tail".to_owned())),
                ],
            },
            Op::Children { id: 1, ids: vec![2, 3] },
        ]);
        let Action::Replace(out) = super::filter_ops(&ops) else {
            panic!("expected the badge icon to hide while the name stays");
        };
        let decoded = decode_ops(&out).unwrap();
        assert!(!is_node_hidden(&decoded, 1), "member row must remain");
        assert!(!is_node_hidden(&decoded, 3), "short name must remain");
    }

    #[test]
    fn hides_animated_avatar_decoration_inside_its_profile_container() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        let ops = batch(&[
            Op::Create {
                id: 1,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("profile-main".to_owned()))],
            },
            Op::Create {
                id: 2,
                kind: "view".to_owned(),
                props: vec![(
                    ACCESSIBILITY_ID,
                    Value::Str("profile-avatar-decoration".to_owned()),
                )],
            },
            Op::Create {
                id: 3,
                kind: "vector_anim".to_owned(),
                props: vec![
                    (SRC, Value::Str("res://decoration.riv".to_owned())),
                    (AUTOPLAY, Value::Bool(true)),
                ],
            },
            Op::Create {
                id: 4,
                kind: "text".to_owned(),
                props: vec![
                    (TEXT, Value::Str("Jo".to_owned())),
                    (FONT_SIZE, Value::F64(16.0)),
                    (ELLIPSIZE, Value::Str("tail".to_owned())),
                ],
            },
            Op::Children { id: 2, ids: vec![3] },
            Op::Children { id: 1, ids: vec![4, 2] },
        ]);
        let Action::Replace(out) = super::filter_ops(&ops) else {
            panic!("expected animated avatar decoration to be hidden");
        };
        let decoded = decode_ops(&out).unwrap();
        for id in [2, 3] {
            assert!(
                is_node_hidden(&decoded, id),
                "animated decoration node {id} should be hidden"
            );
        }
        let decoration = node_props(&decoded, 3).unwrap();
        assert!(!has_prop(decoration, SRC));
        assert_eq!(prop_bool_val(decoration, AUTOPLAY), Some(false));
        assert!(!is_node_hidden(&decoded, 1), "profile main must remain");
        assert!(!is_node_hidden(&decoded, 4), "username must remain");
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

    const TEST_CLAN_BADGE: &str = "https://cdn.discordapp.com/clan-badges/1/example.png";

    fn clan_badge_props(part: &str) -> Vec<(u16, Value)> {
        vec![
            (ACCESSIBILITY_ID, Value::Str(part.to_owned())),
            (URI, Value::Str(TEST_CLAN_BADGE.to_owned())),
        ]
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

    fn view(id: i32, aid: &str) -> Op {
        Op::Create {
            id,
            kind: "view".to_owned(),
            props: vec![(ACCESSIBILITY_ID, Value::Str(aid.to_owned()))],
        }
    }

    #[test]
    fn preserves_leyline_op11_while_filtering_the_rest_of_the_batch() {
        // Reducing the new opcode to an unknown op used to discard the whole
        // batch. Use hand-written wire bytes, not encode_ops, for this opcode.
        let command = [11, 0x78, 0x56, 0x34, 0x12];
        let mut data = vec![1];
        data.extend(command);
        data.extend(&batch(&[Op::Create {
            id: 8,
            kind: "image".to_owned(),
            props: clan_badge_props("reply-guild-tag"),
        }])[1..]);
        assert_eq!(encode_ops(&decode_ops(&data).unwrap()), data);
        assert!(decode_ops(&[1, 11, 0]).is_err());
        assert!(decode_ops(&[1, 12, 0, 0, 0, 0]).is_err());
        // A frame of one-byte ops stops at the cap instead of decoding the
        // whole 16 MiB into a multi-hundred-MB `Vec<Op>`.
        let mut flood = vec![1u8];
        flood.extend(std::iter::repeat_n(8u8, MAX_FILTER_OPS + 1_000));
        assert_eq!(
            decode_ops(&flood).unwrap().len(),
            MAX_FILTER_OPS + 1,
            "the decoder stops one op past the cap"
        );

        let Action::Replace(out) = filter_ops(&data) else {
            panic!("the clan badge in a Leyline batch should be hidden");
        };
        assert_eq!(out[1..6], command);
        let ops = decode_ops(&out).unwrap();
        assert!(is_node_hidden(&ops, 8));
        assert!(!has_prop(node_props(&ops, 8).unwrap(), URI));
    }

    #[test]
    fn revive_clears_hidden_state() {
        let mut tree = UiTree::default();
        // A grandchild and a cycle exercise the full traversal and the
        // visited set; the test must terminate.
        tree.set_children(7, vec![42]);
        tree.set_children(42, vec![43]);
        tree.set_children(43, vec![7]);
        tree.hidden.insert(7);
        tree.hidden.insert(42);
        tree.hidden.insert(43);
        tree.detached_parents.insert(7);
        tree.detached_parents.insert(42);
        tree.detached_parents.insert(43);
        tree.revive(7);
        assert!(!tree.hidden.contains(&7));
        assert!(!tree.hidden.contains(&42));
        assert!(!tree.hidden.contains(&43));
        assert!(tree.detached_parents.contains(&7));
        assert!(tree.detached_parents.contains(&42));
        assert!(tree.detached_parents.contains(&43));
    }

    #[test]
    fn hides_renderer_layers_and_preserves_member_identity() {
        let node = |id, kind: &str, aid: &str, media: &str| Op::Create {
            id,
            kind: kind.to_owned(),
            props: vec![
                (ACCESSIBILITY_ID, Value::Str(aid.to_owned())),
                (SRC, Value::Str(media.to_owned())),
                (AUTOPLAY, Value::Bool(true)),
            ],
        };
        let data = batch(&[
            Op::Root { id: 0 },
            node(1, "view", "profile-main", ""),
            node(2, "vector_anim", "profile-frame-front", "res://frame.riv"),
            node(3, "image", "profile-frame-behind", "res://frame.png"),
            node(4, "vector_anim", "profile-effect-layer", "res://effect.riv"),
            node(5, "image", "profile-avatar-decoration", "https://cdn.discordapp.com/avatar-decoration-presets/example.png"),
            node(6, "image", "profile-banner", "https://cdn.discordapp.com/banners/1/a_test.gif"),
            node(7, "view", "dm-title", ""),
            node(8, "lottie", "profile-nameplate", "res://cosmetic.json"),
            node(9, "view", "member-row", ""),
            node(10, "vector_anim", "row-name-effect", "res://example.riv"),
            node(11, "image", "member-avatar", "https://cdn.discordapp.com/avatars/1/a_test.gif"),
            Op::Create {
                id: 12,
                kind: "text".to_owned(),
                props: vec![(TEXT, Value::Str("Jo".to_owned()))],
            },
            node(13, "rive", "spinner", "res://spinner.riv"),
            Op::Children { id: 1, ids: vec![2, 3, 4, 5, 6, 13] },
            Op::Children { id: 7, ids: vec![8] },
            Op::Children { id: 9, ids: vec![10, 11, 12] },
        ]);
        let Action::Replace(out) = filter_ops(&data) else {
            panic!("expected the cosmetic layers to be hidden");
        };
        let ops = decode_ops(&out).unwrap();
        for id in [2, 3, 4, 5, 8, 10] {
            assert!(is_node_hidden(&ops, id), "layer {id}");
            let props = node_props(&ops, id).unwrap();
            assert!(!has_prop(props, SRC));
            assert_eq!(prop_bool_val(props, AUTOPLAY), Some(false));
        }
        for id in [1, 6, 7, 9, 11, 12, 13] {
            assert!(!is_node_hidden(&ops, id), "real view {id}");
        }
        assert_eq!(prop_bool_val(node_props(&ops, 11).unwrap(), AUTOPLAY), Some(true));
        assert_eq!(prop_str(node_props(&ops, 12).unwrap(), TEXT), Some("Jo"));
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
    fn call_surface_batches_are_forwarded_untouched() {
        for aid in [
            "video-call-tile",
            "call-view",
            "picture-in-picture",
            "screen-share",
            "screenshare",
            "pip-window",
            "Call-View",
            "VIDEO-CALL-Tile",
            "Picture-In-Picture",
            "PIP-Window",
            "Screen-Share",
            "CallView",
            "CallTile",
            "VideoCall",
            "PictureInPicture",
            "PIPWindow",
            "ScreenShare",
            "VoicePipSnapshot",
            "voicePipCover",
            "callrow",
            "call-row",
            "callHeader",
            "call-list-row",
            "participant-tile",
            "ParticipantTile",
            "videoTile",
            "incoming-call",
            "stage-call-title",
            "stage-call-grid",
            "stage-call-drawer",
            "stage_call",
            "call_stage",
            "callstage",
            "voice-stage",
            "voice-stage-scalert",
            "conjure-pip-under-stage-call",
            "voice-panel",
            "voice-panel-drawer",
            "voice-dock-pip-overlay",
            "voice-drawer-settings",
            "voice-drawer-settings-scroll",
            "voice-pip-card",
            "voice-tiles",
            "voice-overview",
            "prejoin-drawer",
            "prejoin-tray-card",
            "activity-panel-pip-card",
            "VoicePanel",
            "voicePanelDrawer",
            "voice-panel-drawer-fill",
            "prejoin-drawer-fill",
            "voice-drawer-settings-list",
            "voice-dock-press-fill",
            "voice_grid",
            "VoiceHeader",
            "voiceoverview",
            "VoiceLauncher",
            "VoiceScrim",
            "VoiceCard",
            "voice_overlay",
            "voiceSheet",
            "drawerSettings",
            "panelDrawer",
            "voiceTile",
            "conjure-pip-layer",
        ] {
            // An unparented promo forces a rewrite on the ordinary path.
            let data = batch(&[create(1, aid), view(2, "dm-quests")]);
            assert!(matches!(filter_ops(&data), Action::Pass), "{aid}");
            assert!(is_call_surface_id(aid), "{aid}");
        }
    }

    #[test]
    fn ordinary_content_and_similar_ids_do_not_bypass_filtering() {
        for (key, value) in [
            (TEXT, "voice-panel"),
            (URI, "https://example.invalid/prejoin-sheet.png"),
            (ACCESSIBILITY_LABEL, "Open the voice-panel settings"),
            (ACCESSIBILITY_ID, "invoice-card"),
            (ACCESSIBILITY_ID, "recall-list"),
            (ACCESSIBILITY_ID, "callListener"),
            (ACCESSIBILITY_ID, "voice-callback"),
            (ACCESSIBILITY_ID, "prejoiner"),
            (ACCESSIBILITY_ID, "activity-panelist"),
            (ACCESSIBILITY_ID, "VoiceParticipant"),
            (ACCESSIBILITY_ID, "voice-participant:33"),
            (ACCESSIBILITY_ID, "voice-channel"),
        ] {
            let data = batch(&[
                Op::Create {
                    id: 1,
                    kind: "view".to_owned(),
                    props: vec![(key, Value::Str(value.to_owned()))],
                },
                view(2, "dm-quests"),
                Op::Children { id: 1, ids: vec![2] },
            ]);
            let Action::Replace(out) = filter_ops(&data) else {
                panic!("unexpected call protection for {value}");
            };
            assert!(is_node_hidden(&decode_ops(&out).unwrap(), 2), "{value}");
        }
        for id in ["voice-channel:1", "voice-participant:2", "message.content:3"] {
            let props = [
                (ACCESSIBILITY_ID, Value::Str(id.to_owned())),
                (ACCESSIBILITY_LABEL, Value::Str("prejoin".to_owned())),
            ];
            assert!(!has_call_surface(&props), "{id}");
        }
    }

    #[test]
    fn deep_call_context_ends_on_reuse_or_a_parent_cycle() {
        let mut tree = UiTree::default();
        let props = [(ACCESSIBILITY_ID, Value::Str("voice-panel".to_owned()))];
        tree.upsert_props(1, Some(NodeKind::View), &props, false);
        for id in 1..20 {
            tree.set_children(id, vec![id + 1]);
        }
        assert!(tree.is_in_call_context(20));
        tree.upsert_props(1, Some(NodeKind::View), &[], false);
        assert!(!tree.is_in_call_context(20));
        tree.upsert_props(21, Some(NodeKind::View), &props, false);
        tree.set_children(20, vec![1]);
        assert!(!tree.is_in_call_context(20));
        tree.remove(21);
        assert!(tree.call_surfaces.is_empty());
    }

    #[test]
    fn markerless_updates_protect_the_whole_call_subtree() {
        let _g = serial();
        for key in [ACCESSIBILITY_ID, NATIVE_ID, ID_PROP, ACCESSIBILITY_LABEL] {
            UI_TREE.lock().unwrap().clear();
            let first = batch(&[
                Op::Create {
                    id: 1,
                    kind: "view".to_owned(),
                    props: vec![(key, Value::Str("PictureInPicture".to_owned()))],
                },
                view(2, "dm-quests"),
                view(3, "avatar-decoration"),
                Op::Children { id: 1, ids: vec![2, 3] },
            ]);
            assert!(matches!(super::filter_ops(&first), Action::Pass));
            let follow = batch(&[Op::Update {
                id: 2,
                props: vec![(HEIGHT, Value::F64(40.0))],
            }]);
            assert!(matches!(super::filter_ops(&follow), Action::Pass), "{key}");
            assert!(UI_TREE.lock().unwrap().hidden.is_empty());
        }
    }

    #[test]
    fn a_drawer_is_not_an_empty_spacer_in_a_cosmetic_wrapper() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        let first = batch(&[
            view(1, "container"),
            view(2, "voice-panel-drawer-fill"),
            view(3, "avatar-decoration"),
            Op::Children { id: 1, ids: vec![2, 3] },
        ]);
        assert!(matches!(super::filter_ops(&first), Action::Pass));
        let follow = batch(&[Op::Update { id: 3, props: vec![] }]);
        let Action::Replace(out) = super::filter_ops(&follow) else {
            panic!("the sibling decoration should still collapse");
        };
        let ops = decode_ops(&out).unwrap();
        assert!(!is_node_hidden(&ops, 1));
        assert_eq!(children_of(&ops, 1), Some(vec![2]));
    }

    /// A tap on another call opens the prejoin sheet over the live panel
    /// and the voice settings drawer carries its own black fill. Both
    /// batches must reach the host byte for byte: hiding or detaching a
    /// node inside either leaves a black or grey sheet and a stale child
    /// list the next call batch edits against.
    #[test]
    fn voice_drawer_and_prejoin_batches_keep_their_fill_and_children() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        reset_sleepy_row();
        let drawer = batch(&[
            Op::Create {
                id: 1,
                kind: "view".to_owned(),
                props: vec![
                    (
                        ACCESSIBILITY_ID,
                        Value::Str("voice-drawer-settings".to_owned()),
                    ),
                    (BACKGROUND, Value::I32(0xFF00_0000u32 as i32)),
                ],
            },
            Op::Create {
                id: 2,
                kind: "image".to_owned(),
                props: vec![(
                    ACCESSIBILITY_ID,
                    Value::Str("avatar-decoration".to_owned()),
                )],
            },
            Op::Create { id: 3, kind: "view".to_owned(), props: vec![] },
            Op::Children { id: 1, ids: vec![2, 3] },
        ]);
        assert!(matches!(super::filter_ops(&drawer), Action::Pass));
        let prejoin = batch(&[create(4, "prejoin-drawer-settings")]);
        assert!(matches!(super::filter_ops(&prejoin), Action::Pass));
        // A marker-less size update of a drawer node stays visible too.
        let update = batch(&[Op::Update {
            id: 2,
            props: vec![(HEIGHT, Value::F64(40.0))],
        }]);
        if let Action::Replace(out) = super::filter_ops(&update) {
            let ops = decode_ops(&out).unwrap();
            assert!(!is_node_hidden(&ops, 2));
        }
    }

    #[test]
    fn forwarded_call_batch_feeds_the_mirror() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        let call = batch(&[Op::Create {
            id: 7,
            kind: "video".to_owned(),
            props: vec![
                (
                    ACCESSIBILITY_ID,
                    Value::Str("VoicePipSnapshot".to_owned()),
                ),
                (STREAM_ID, Value::Str("stream-1".to_owned())),
            ],
        }]);
        assert!(matches!(super::filter_ops(&call), Action::Pass));
        let follow = batch(&[Op::Update {
            id: 7,
            props: vec![
                (
                    ACCESSIBILITY_ID,
                    Value::Str("avatar-decoration".to_owned()),
                ),
                (HEIGHT, Value::F64(40.0)),
            ],
        }]);
        if let Action::Replace(out) = super::filter_ops(&follow) {
            let ops = decode_ops(&out).unwrap();
            assert!(
                !is_node_hidden(&ops, 7),
                "a call surface must stay visible after a marker-less update"
            );
        }
    }

    #[test]
    fn standalone_call_ids_match_the_batch_and_the_mirror() {
        for aid in [
            "prejoin", "prejoin-sheet", "activity-panel", "activity_panel",
            "drawer-settings", "panel-drawer", "PictureInPicture", "calllist",
            "VideoParticipant", "callparticipant", "VoicePiP", "voice_scrim",
        ] {
            assert!(touches_call_surface(&[view(1, aid)]), "{aid}");
            assert!(is_call_surface_id(aid), "{aid}");
        }
        for aid in ["activity-feed", "drawer", "channel-list", "voice-channel"] {
            assert!(!touches_call_surface(&[view(1, aid)]), "{aid}");
        }
    }

    #[test]
    fn standalone_prejoin_and_activity_panel_batches_forward_untouched() {
        // The decoration node is created before the host parents it, so
        // the tree cannot yet place it under the call surface: on the
        // cosmetic path it hides, and Pass here proves the batch was
        // forwarded, not merely left visible by the context check.
        for aid in ["prejoin", "prejoin-sheet", "activity-panel"] {
            let data = batch(&[
                Op::Create {
                    id: 2,
                    kind: "image".to_owned(),
                    props: vec![(
                        ACCESSIBILITY_ID,
                        Value::Str("avatar-decoration".to_owned()),
                    )],
                },
                Op::Create {
                    id: 1,
                    kind: "view".to_owned(),
                    props: vec![
                        (ACCESSIBILITY_ID, Value::Str(aid.to_owned())),
                        (BACKGROUND, Value::I32(0xFF00_0000u32 as i32)),
                    ],
                },
                Op::Create { id: 3, kind: "view".to_owned(), props: vec![] },
            ]);
            assert!(matches!(filter_ops(&data), Action::Pass), "{aid}");
        }
    }

    #[test]
    fn call_surface_id_covers_sheet_overlay_drawer_and_singular_tile() {
        for aid in [
            "voice-sheet",
            "voice-overlay",
            "panel-drawer",
            "drawer-settings",
            "voice-tile",
            "voicesheet",
            "VoiceOverlay",
            "panelDrawer",
            "drawerSettings",
            "voiceTile",
        ] {
            assert!(super::is_call_surface_id(aid), "{aid}");
        }
        for aid in ["voice-channel", "settings-drawer", "panel-settings"] {
            assert!(!super::is_call_surface_id(aid), "{aid}");
        }
    }

    #[test]
    fn sheet_overlay_and_tile_nodes_survive_markerless_updates() {
        let _g = serial();
        for aid in [
            "voice-sheet",
            "voice-overlay",
            "panel-drawer",
            "voice-tile",
        ] {
            UI_TREE.lock().unwrap().clear();
            reset_sleepy_row();
            let create = batch(&[Op::Create {
                id: 7,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str(aid.to_owned()))],
            }]);
            assert!(matches!(super::filter_ops(&create), Action::Pass), "{aid}");
            let follow = batch(&[Op::Update {
                id: 7,
                props: vec![
                    (
                        ACCESSIBILITY_ID,
                        Value::Str("avatar-decoration".to_owned()),
                    ),
                    (HEIGHT, Value::F64(40.0)),
                ],
            }]);
            if let Action::Replace(out) = super::filter_ops(&follow) {
                let ops = decode_ops(&out).unwrap();
                assert!(!is_node_hidden(&ops, 7), "{aid}");
            }
        }
    }

    #[test]
    fn reused_id_that_becomes_a_call_surface_clears_stale_hidden_state() {
        let mut tree = UiTree::default();
        tree.upsert_props(
            5,
            Some(NodeKind::View),
            &[(ACCESSIBILITY_ID, Value::Str("dm-quests".to_owned()))],
            false,
        );
        tree.hidden.insert(5);
        // The host reuses id 5 for a call surface with no Delete or
        // Root 0 in between: the stale hide must not survive the reuse.
        tree.upsert_props(
            5,
            Some(NodeKind::View),
            &[(ACCESSIBILITY_ID, Value::Str("voice-panel-main".to_owned()))],
            false,
        );
        assert!(tree.call_surfaces.contains(&5));
        assert!(!tree.hidden.contains(&5));
        // The same holds when an Update, not a Create, renames the node.
        tree.upsert_props(
            6,
            Some(NodeKind::View),
            &[(ACCESSIBILITY_ID, Value::Str("dm-quests".to_owned()))],
            false,
        );
        tree.hidden.insert(6);
        tree.upsert_props(
            6,
            None,
            &[(ACCESSIBILITY_ID, Value::Str("voice-tile".to_owned()))],
            false,
        );
        assert!(!tree.hidden.contains(&6));
    }

    #[test]
    fn recreated_call_surface_id_stays_in_its_parents_child_list() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        reset_sleepy_row();
        let first = batch(&[
            Op::Create { id: 10, kind: "view".to_owned(), props: vec![] },
            Op::Create {
                id: 11,
                kind: "view".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("dm-quests".to_owned())),
                    (HEIGHT, Value::F64(44.0)),
                ],
            },
            Op::Create { id: 12, kind: "view".to_owned(), props: vec![] },
            Op::Children { id: 10, ids: vec![11, 12] },
        ]);
        let Action::Replace(out) = super::filter_ops(&first) else {
            panic!("expected the promo child to collapse");
        };
        assert_eq!(children_of(&decode_ops(&out).unwrap(), 10), Some(vec![12]));
        // Id 11 is reused for a live call surface with no Delete first.
        let reused = batch(&[Op::Create {
            id: 11,
            kind: "view".to_owned(),
            props: vec![(
                ACCESSIBILITY_ID,
                Value::Str("voice-panel-main".to_owned()),
            )],
        }]);
        assert!(matches!(super::filter_ops(&reused), Action::Pass));
        assert!(!UI_TREE.lock().unwrap().hidden.contains(&11));
        // The parent lists the reused node again: it must stay listed.
        let relisted = batch(&[Op::Children { id: 10, ids: vec![11, 12] }]);
        if let Action::Replace(out) = super::filter_ops(&relisted) {
            let ops = decode_ops(&out).unwrap();
            assert_eq!(children_of(&ops, 10), Some(vec![11, 12]));
        }
    }

    // Guest list [2, 3], host list [3]. Callers hold the test lock.
    fn shortened_parent() {
        UI_TREE.lock().unwrap().clear();
        reset_sleepy_row();
        let first = batch(&[
            view(1, "container"),
            view(2, "dm-quests"),
            view(3, "content"),
            Op::Children { id: 1, ids: vec![2, 3] },
        ]);
        let Action::Replace(out) = super::filter_ops(&first) else {
            panic!("expected a shortened parent");
        };
        assert_eq!(children_of(&decode_ops(&out).unwrap(), 1), Some(vec![3]));
    }

    fn append_after_two() -> Op {
        Op::ChildEdits { id: 1, edits: vec![(2, 0, vec![4])] }
    }

    #[test]
    fn promoting_a_shortened_parent_restores_the_guest_list_on_edit() {
        let _g = serial();
        for promote in [
            view(1, "voice-panel"),
            Op::Update {
                id: 1,
                props: vec![(NATIVE_ID, Value::Str("voice-panel".to_owned()))],
            },
            Op::NodeOp11 { id: 1 },
        ] {
            shortened_parent();
            let call = batch(&[promote, view(4, "voice-dock"), append_after_two()]);
            let Action::Replace(out) = super::filter_ops(&call) else {
                panic!("Java cannot keep two entries from its one-child list");
            };
            let ops = decode_ops(&out).unwrap();
            assert_eq!(children_of(&ops, 1), Some(vec![2, 3, 4]));
            assert!(!UI_TREE.lock().unwrap().detached_parents.contains(&1));
        }
    }

    #[test]
    fn forwarded_full_list_ends_translation_before_the_next_edit() {
        let _g = serial();
        shortened_parent();
        let call = batch(&[
            view(4, "voice-dock"),
            Op::Children { id: 1, ids: vec![2, 3] },
            append_after_two(),
        ]);
        assert!(matches!(super::filter_ops(&call), Action::Pass));
        let tree = UI_TREE.lock().unwrap();
        assert_eq!(tree.nodes[&1].children, [2, 3, 4]);
        assert!(!tree.detached_parents.contains(&1));
    }

    #[test]
    fn repeated_edits_use_each_intermediate_list_and_stop_after_resync() {
        let _g = serial();
        for marker in ["voice-panel", "ordinary"] {
            shortened_parent();
            let data = batch(&[
                view(4, marker),
                append_after_two(),
                Op::ChildEdits { id: 1, edits: vec![(0, 1, vec![])] },
                Op::ChildEdits { id: 1, edits: vec![(1, 1, vec![])] },
            ]);
            let Action::Replace(out) = super::filter_ops(&data) else {
                panic!("expected translated edits for {marker}");
            };
            let ops = decode_ops(&out).unwrap();
            assert!(matches!(&ops[1], Op::Children { ids, .. } if ids == &[3, 4]));
            assert!(matches!(&ops[2], Op::Children { ids, .. } if ids == &[3, 4]));
            assert!(matches!(&ops[3], Op::ChildEdits { .. }));
            let tree = UI_TREE.lock().unwrap();
            assert_eq!(tree.nodes[&1].children, [3]);
            assert!(!tree.detached_parents.contains(&1));
        }
    }

    #[test]
    fn root_zero_resets_both_lists_between_edits() {
        let _g = serial();
        for marker in ["prejoin", "ordinary"] {
            shortened_parent();
            let data = batch(&[
                view(4, marker),
                append_after_two(),
                Op::Root { id: 0 },
                view(1, "container"),
                view(2, "item"),
                Op::ChildEdits { id: 1, edits: vec![(0, 0, vec![2])] },
            ]);
            let Action::Replace(out) = super::filter_ops(&data) else {
                panic!("expected translation before the reset");
            };
            let ops = decode_ops(&out).unwrap();
            assert!(matches!(&ops[1], Op::Children { ids, .. } if ids == &[3, 4]));
            assert!(matches!(&ops[2], Op::Root { id: 0 }));
            assert!(matches!(&ops[5], Op::ChildEdits { .. }));
            let tree = UI_TREE.lock().unwrap();
            assert_eq!(tree.nodes[&1].children, [2]);
            assert!(tree.detached_parents.is_empty() && tree.hidden.is_empty());
        }
    }

    #[test]
    fn invalid_child_edits_do_not_clamp_or_replace_the_list() {
        let mut tree = UiTree::default();
        tree.set_children(1, vec![2, 3]);
        for edits in [
            vec![(-1, 0, vec![])],
            vec![(1, -1, vec![])],
            vec![(1, 1, vec![4]), (1, 0, vec![])],
            vec![(0, 0, vec![4; MAX_TRACKED_NODES])],
        ] {
            assert!(tree.apply_child_edits(1, &edits).is_err());
            assert_eq!(tree.nodes[&1].children, [2, 3]);
        }
    }

    #[test]
    fn list_caps_count_new_ids_and_expanded_edits() {
        let mut tree = UiTree::default();
        let mut apply = |ops: &mut [Op], mut budget| {
            filter_segment(ops, &mut tree, None, &mut false, &mut 0, &mut budget)
        };
        let ids = (2..=MAX_TRACKED_NODES as i32).collect();
        assert!(apply(&mut [Op::Children { id: 1, ids }], 0).is_ok());
        assert!(apply(&mut [Op::Update { id: 2, props: vec![] }], 0).is_ok());
        assert!(apply(&mut [Op::ChildEdits { id: 1, edits: vec![] }], 2).is_err());
        let overflow = Op::Children { id: 2, ids: vec![MAX_TRACKED_NODES as i32 + 1] };
        assert!(apply(&mut [overflow], 0).is_err());
    }

    #[test]
    fn near_limit_props_still_translate_an_outstanding_edit() {
        let _g = serial();
        shortened_parent();
        let data = batch(&[
            Op::Create {
                id: 4,
                kind: "view".to_owned(),
                props: vec![(1, Value::Null); u16::MAX as usize],
            },
            append_after_two(),
        ]);
        let Action::Replace(out) = super::filter_ops(&data) else {
            panic!("a near-limit batch must still translate the edit");
        };
        let ops = decode_ops(&out).unwrap();
        assert_eq!(node_props(&ops, 4).unwrap().len(), u16::MAX as usize);
        assert_eq!(children_of(&ops, 1), Some(vec![3, 4]));
    }

    #[test]
    fn an_edit_before_delete_still_uses_the_shortened_host_list() {
        let _g = serial();
        shortened_parent();
        let later = batch(&[
            view(4, "item"),
            append_after_two(),
            Op::Delete { ids: vec![1] },
        ]);
        let Action::Replace(out) = super::filter_ops(&later) else {
            panic!("a later delete must not suppress the earlier translation");
        };
        let ops = decode_ops(&out).unwrap();
        assert_eq!(children_of(&ops, 1), Some(vec![2, 3, 4]));
        assert!(!UI_TREE.lock().unwrap().detached_parents.contains(&1));
    }

    #[test]
    fn reparenting_a_hidden_child_into_a_call_stops_further_hides() {
        let _g = serial();
        shortened_parent();
        let move_child = batch(&[
            view(4, "voice-drawer-settings"),
            Op::Children { id: 1, ids: vec![3] },
            Op::Children { id: 4, ids: vec![2] },
        ]);
        assert!(matches!(super::filter_ops(&move_child), Action::Pass));
        let size = batch(&[Op::Update {
            id: 2,
            props: vec![(HEIGHT, Value::F64(40.0))],
        }]);
        assert!(matches!(super::filter_ops(&size), Action::Pass));
        assert!(!UI_TREE.lock().unwrap().hidden.contains(&2));
    }

    #[test]
    fn a_reused_drawer_child_releases_its_collapsed_wrapper() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        let first = batch(&[
            view(1, "container"),
            view(2, "avatar-decoration"),
            Op::Children { id: 1, ids: vec![2] },
        ]);
        assert!(matches!(super::filter_ops(&first), Action::Replace(_)));
        assert!(UI_TREE.lock().unwrap().hidden.contains(&1));
        let call = batch(&[view(2, "prejoin-drawer-fill")]);
        assert!(matches!(super::filter_ops(&call), Action::Pass));
        let size = batch(&[Op::Update {
            id: 1,
            props: vec![(HEIGHT, Value::F64(40.0))],
        }]);
        assert!(matches!(super::filter_ops(&size), Action::Pass));
        assert!(UI_TREE.lock().unwrap().hidden.is_empty());
    }

    #[test]
    fn forwarded_reuse_and_delete_disarm_the_settings_row() {
        let _g = serial();
        for replacement in [
            view(1, "voice-panel"),
            Op::Delete { ids: vec![1] },
        ] {
            UI_TREE.lock().unwrap().clear();
            reset_sleepy_row();
            let row = batch(&[create(1, "Phoenix, Early Access")]);
            assert!(matches!(super::filter_ops(&row), Action::Replace(_)));
            let call = batch(&[view(2, "prejoin"), replacement]);
            assert!(matches!(super::filter_ops(&call), Action::Pass));
            let row = sleepy_row();
            reset_sleepy_row();
            assert_eq!(row, None);
        }
    }

    #[test]
    fn call_surface_id_detector_covers_unseparated_and_camel_case() {
        for aid in [
            "VoicePipSnapshot",
            "voicePipCover",
            "callrow",
            "callRow",
            "call-header",
            "ParticipantTile",
            "voice-pip:33",
            "incomingCall",
            "videoTile",
            "stage-call-title",
            "stage-call-grid",
            "stage_call",
            "call_stage",
            "callstage",
            "voice-stage",
            "voiceStage",
            "voice-call",
            "voice-panel-drawer",
            "voice-dock-pip-overlay",
            "voice-drawer-settings",
            "voice-pip-card",
            "voice-tiles",
            "voice-overview-title",
            "prejoin-tray-card",
            "activity-panel-layer",
            "VoicePanel",
        ] {
            assert!(super::is_call_surface_id(aid), "{aid}");
        }
        for aid in [
            "callback-settings",
            "participant-settings",
            "voice-channel",
            "voice-participant:33",
            "stage-section",
            "profile-stage",
            "stage-channel",
        ] {
            assert!(!super::is_call_surface_id(aid), "{aid}");
        }
    }

    #[test]
    fn oversized_prop_batch_forwards_and_mirrors_without_overflow() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        reset_sleepy_row();
        // A promo node at the wire prop cap must forward untouched: adding
        // the hide props would overflow the u16 count. The mirror still
        // records the node, so a later partial update can hide it safely.
        let filler: Vec<(u16, Value)> = (0..u16::MAX as usize - 1)
            .map(|_| (1u16, Value::Null))
            .chain(std::iter::once((
                ACCESSIBILITY_ID,
                Value::Str("dm-quests".to_owned()),
            )))
            .collect();
        let big = batch(&[Op::Create {
            id: 9,
            kind: "view".to_owned(),
            props: filler,
        }]);
        assert!(matches!(super::filter_ops(&big), Action::Pass));
        let later = batch(&[Op::Update {
            id: 9,
            props: vec![(HEIGHT, Value::F64(44.0))],
        }]);
        let Action::Replace(out) = super::filter_ops(&later) else {
            panic!("expected the mirrored promo node to hide on a later update");
        };
        let ops = decode_ops(&out).unwrap();
        assert!(is_node_hidden(&ops, 9));
    }

    #[test]
    fn streaming_parent_keeps_hidden_children_in_its_list() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        let data = batch(&[
            Op::Create {
                id: 20,
                kind: "view".to_owned(),
                props: vec![(STREAM_ID, Value::Str("stream-1".to_owned()))],
            },
            Op::Create {
                id: 21,
                kind: "view".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("dm-quests".to_owned())),
                    (HEIGHT, Value::F64(44.0)),
                ],
            },
            Op::Create { id: 22, kind: "view".to_owned(), props: vec![] },
            Op::Children {
                id: 20,
                ids: vec![21, 22],
            },
        ]);
        let Action::Replace(out) = super::filter_ops(&data) else {
            panic!("expected the promo child to collapse");
        };
        let ops = decode_ops(&out).unwrap();
        assert!(is_node_hidden(&ops, 21));
        assert_eq!(children_of(&ops, 20), Some(vec![21, 22]));
    }

    #[test]
    fn hidden_node_with_real_media_keeps_its_source() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        let data = batch(&[Op::Create {
            id: 30,
            kind: "image".to_owned(),
            props: vec![
                (ACCESSIBILITY_ID, Value::Str("dm-quests".to_owned())),
                (
                    URI,
                    Value::Str("https://cdn.discordapp.com/attachments/1/x.png".to_owned()),
                ),
                (HEIGHT, Value::F64(44.0)),
            ],
        }]);
        let Action::Replace(out) = super::filter_ops(&data) else {
            panic!("expected the promo image to collapse");
        };
        let ops = decode_ops(&out).unwrap();
        let props = node_props(&ops, 30).unwrap();
        assert_eq!(prop_bool(props, GONE), Some(true));
        assert_eq!(
            prop_str(props, URI),
            Some("https://cdn.discordapp.com/attachments/1/x.png")
        );
    }

    #[test]
    fn recreated_sleepy_row_id_clears_the_stale_row() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        reset_sleepy_row();
        let row = batch(&[Op::Create {
            id: 40,
            kind: "view".to_owned(),
            props: vec![
                (
                    ACCESSIBILITY_LABEL,
                    Value::Str("Phoenix, Early Access".to_owned()),
                ),
                (ON, Value::Arr(vec![Value::Str("press".to_owned())])),
            ],
        }]);
        let _ = super::filter_ops(&row);
        assert_eq!(sleepy_row(), Some(40));
        // The host reuses id 40 for an unrelated node: the stale row goes.
        let reused = batch(&[Op::Create {
            id: 40,
            kind: "view".to_owned(),
            props: vec![(ACCESSIBILITY_LABEL, Value::Str("Billing".to_owned()))],
        }]);
        let _ = super::filter_ops(&reused);
        assert_eq!(sleepy_row(), None);
        reset_sleepy_row();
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
            "checkpoint-card",
            "profile-checkpoint-123",
            "checkpoint-intro-popover-card",
            "checkpoint-share-card-1",
            "checkpoint-spinner",
            "acct-checkpoint",
            "CheckpointProfileEntrypoint",
            "checkpointProfileCard",
        ] {
            assert!(matches_promo(&with_id(id), false), "{id} was kept");
        }
        for id in ["channel-shop-123", "channel-boosters", "checkpointed"] {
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
        assert!(matches_decoration(&[(
            SRC,
            Value::Str(
                "https://cdn.discordapp.com/assets/collectibles/nameplates/nameplates/1/asset.webm"
                    .to_owned()
            )
        )]));
        assert!(matches_decoration(&[(
            ARTBOARD,
            Value::Str("profile_frame_1".to_owned())
        )]));
        assert!(matches_decoration(&[(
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
        assert!(matches_server_tag(&[(
            ACCESSIBILITY_LABEL,
            Value::Str("Server Tag: CAT".to_owned())
        )]));
        assert!(matches_server_tag(&[(
            ACCESSIBILITY_HINT,
            Value::Str("Tap to inspect guild tag".to_owned())
        )]));
        assert!(matches_decoration(&[(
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
        assert!(!matches_server_tag(&[(
            TEXT,
            Value::Str("Server Tag: CAT".to_owned())
        )]));
        assert!(!matches_decoration(&[(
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

        // Short tag word with row-name styling inside a scoped TagContainer hides,
        // while a short username with the same styling stays visible.
        let styled_pill = batch(&[
            Op::Create {
                id: 300,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("profile-header".to_owned()))],
            },
            Op::Create {
                id: 301,
                kind: "text".to_owned(),
                props: vec![
                    (TEXT, Value::Str("Al".to_owned())),
                    (FONT_SIZE, Value::F64(16.0)),
                    (ELLIPSIZE, Value::Str("tail".to_owned())),
                    (FLEX, Value::F64(1.0)),
                    (SHRINK, Value::Bool(true)),
                ],
            },
            Op::Create {
                id: 302,
                kind: "view".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("TagContainer".to_owned())),
                    (BACKGROUND, Value::I32(0x22ffffff)),
                    (RADIUS, Value::F64(4.0)),
                ],
            },
            Op::Create {
                id: 303,
                kind: "image".to_owned(),
                props: clan_badge_props("TagIcon"),
            },
            Op::Create {
                id: 304,
                kind: "text".to_owned(),
                props: vec![
                    (TEXT, Value::Str("CAT".to_owned())),
                    (FONT_SIZE, Value::F64(14.0)),
                    (ELLIPSIZE, Value::Str("tail".to_owned())),
                    (FLEX, Value::F64(1.0)),
                    (SHRINK, Value::Bool(true)),
                ],
            },
            Op::Children {
                id: 302,
                ids: vec![303, 304],
            },
            Op::Children {
                id: 300,
                ids: vec![301, 302],
            },
        ]);
        let Action::Replace(out_styled) = filter_ops(&styled_pill) else {
            panic!("expected styled unnamed pill to be replaced");
        };
        let ops_styled = decode_ops(&out_styled).unwrap();
        assert!(is_node_hidden(&ops_styled, 302));
        assert!(is_node_hidden(&ops_styled, 303));
        assert!(is_node_hidden(&ops_styled, 304));
        assert!(!is_node_hidden(&ops_styled, 300));
        assert!(!is_node_hidden(&ops_styled, 301));
        assert_eq!(children_of(&ops_styled, 300), Some(vec![301]));

        // A standalone short text node without tag context must never hide.
        let standalone_short = batch(&[Op::Create {
            id: 400,
            kind: "text".to_owned(),
            props: vec![(TEXT, Value::Str("CAT".to_owned()))],
        }]);
        assert!(matches!(filter_ops(&standalone_short), Action::Pass));

        // Bare Tag* compounds inside excluded subtrees stay untouched.
        for excl in [
            "message.content:1",
            "channel-topic-header",
            "forum-post-list",
            "settings-screen",
            "message-composer",
            "server-tag-picker",
        ] {
            let inside_excluded = batch(&[
                Op::Create {
                    id: 500,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str(excl.to_owned()))],
                },
                Op::Create {
                    id: 501,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("TagContainer".to_owned()))],
                },
                Op::Create {
                    id: 502,
                    kind: "image".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("TagIcon".to_owned()))],
                },
                Op::Create {
                    id: 503,
                    kind: "text".to_owned(),
                    props: vec![
                        (ACCESSIBILITY_ID, Value::Str("TagText".to_owned())),
                        (TEXT, Value::Str("CAT".to_owned())),
                    ],
                },
                Op::Children { id: 501, ids: vec![502, 503] },
                Op::Children { id: 500, ids: vec![501] },
            ]);
            assert!(
                matches!(filter_ops(&inside_excluded), Action::Pass),
                "Tag* inside {excl} must stay visible"
            );
        }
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
            // The profile card effect chain inside profile-widgets plus real media guards.
            Op::Create {
                id: 17,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("profile-widgets".to_owned()))],
            },
            Op::Create {
                id: 18,
                kind: "view".to_owned(),
                props: vec![(
                    ACCESSIBILITY_ID,
                    Value::Str("profileContentContainer".to_owned()),
                )],
            },
            Op::Create {
                id: 19,
                kind: "text".to_owned(),
                props: vec![(TEXT, Value::Str("About".to_owned()))],
            },
            Op::Create {
                id: 20,
                kind: "view".to_owned(),
                props: vec![(
                    ACCESSIBILITY_ID,
                    Value::Str("profileEffectPreviewContainer".to_owned()),
                )],
            },
            Op::Create {
                id: 21,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("profileEffectLayer".to_owned()))],
            },
            Op::Create {
                id: 22,
                kind: "vector_anim".to_owned(),
                props: vec![
                    (FRAME_NAME, Value::Str("CardEffect".to_owned())),
                    (AUTOPLAY, Value::Bool(true)),
                    (LOOP, Value::Bool(true)),
                ],
            },
            Op::Create {
                id: 23,
                kind: "vector_anim".to_owned(),
                props: vec![
                    (ARTBOARD, Value::Str("Frame".to_owned())),
                    (AUTOPLAY, Value::Bool(true)),
                ],
            },
            Op::Create {
                id: 24,
                kind: "rive".to_owned(),
                props: vec![
                    (SRC, Value::Str("res://card_effect".to_owned())),
                    (AUTOPLAY, Value::Bool(true)),
                    (LOOP, Value::Bool(true)),
                ],
            },
            Op::Create {
                id: 25,
                kind: "rive".to_owned(),
                props: vec![
                    (ARTBOARD, Value::Str("ProfileEffectLayer".to_owned())),
                    (AUTOPLAY, Value::Bool(true)),
                ],
            },
            Op::Create {
                id: 26,
                kind: "video".to_owned(),
                props: vec![
                    (STREAM_ID, Value::Str("call-stream-1".to_owned())),
                    (
                        SRC,
                        Value::Str("https://cdn.discordapp.com/assets/call.webm".to_owned()),
                    ),
                ],
            },
            Op::Create {
                id: 27,
                kind: "image".to_owned(),
                props: vec![(
                    URI,
                    Value::Str("https://cdn.discordapp.com/attachments/1/2/photo.png".to_owned()),
                )],
            },
            Op::Create {
                id: 28,
                kind: "lottie".to_owned(),
                props: vec![
                    (
                        URI,
                        Value::Str("https://cdn.discordapp.com/emojis/111.lottie".to_owned()),
                    ),
                    (AUTOPLAY, Value::Bool(true)),
                ],
            },
            Op::Create {
                id: 29,
                kind: "lottie".to_owned(),
                props: vec![
                    (
                        URI,
                        Value::Str("https://cdn.discordapp.com/stickers/222.json".to_owned()),
                    ),
                    (AUTOPLAY, Value::Bool(true)),
                ],
            },
            Op::Create {
                id: 30,
                kind: "lottie".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("typing-indicator".to_owned())),
                    (URI, Value::Str("res://typing".to_owned())),
                ],
            },
            Op::Create {
                id: 31,
                kind: "spinner".to_owned(),
                props: vec![(ANIMATED, Value::Bool(true))],
            },
            Op::Create {
                id: 32,
                kind: "lottie".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("loading-spinner".to_owned())),
                    (URI, Value::Str("res://spinner".to_owned())),
                    (AUTOPLAY, Value::Bool(true)),
                ],
            },
            Op::Create {
                id: 33,
                kind: "view".to_owned(),
                props: vec![(
                    ACCESSIBILITY_ID,
                    Value::Str("voice-participant:33".to_owned()),
                )],
            },
            Op::Create {
                id: 34,
                kind: "rive".to_owned(),
                props: vec![
                    (SRC, Value::Str("res://speaking".to_owned())),
                    (AUTOPLAY, Value::Bool(true)),
                ],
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
                id: 21,
                ids: vec![22],
            },
            Op::Children {
                id: 20,
                ids: vec![21],
            },
            Op::Children {
                id: 18,
                ids: vec![19, 20, 23, 24, 27, 28, 29, 30, 31, 32],
            },
            Op::Children {
                id: 17,
                ids: vec![18, 25],
            },
            Op::Children {
                id: 33,
                ids: vec![34],
            },
            Op::Children {
                id: 10,
                ids: vec![11, 14, 17, 26, 33],
            },
        ]);
        let Action::Replace(out) = filter_ops(&with_cosmetics) else {
            panic!("expected cosmetic children to be hidden");
        };
        let ops = decode_ops(&out).unwrap();
        for id in [13, 16, 20, 21, 22, 23, 24, 25] {
            assert!(is_node_hidden(&ops, id), "expected cosmetic node {id} hidden");
        }
        for id in [
            10, 11, 12, 14, 15, 17, 18, 19, 26, 27, 28, 29, 30, 31, 32, 33, 34,
        ] {
            assert!(!is_node_hidden(&ops, id), "real node {id} must stay visible");
        }
        assert_eq!(
            children_of(&ops, 18),
            Some(vec![19, 27, 28, 29, 30, 31, 32])
        );
        assert_eq!(children_of(&ops, 17), Some(vec![18]));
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

    fn children_of(ops: &[Op], target_id: i32) -> Option<Vec<i32>> {
        ops.iter().rev().find_map(|op| match op {
            Op::Children { id, ids } if *id == target_id => Some(ids.clone()),
            _ => None,
        })
    }

    fn node_props(ops: &[Op], target_id: i32) -> Option<&[(u16, Value)]> {
        ops.iter().rev().find_map(|op| match op {
            Op::Create { id, props, .. } | Op::Update { id, props } if *id == target_id => {
                Some(props.as_slice())
            }
            _ => None,
        })
    }

    #[test]
    fn hides_dm_and_channel_list_tags_and_collapses_gaps() {
        let with_id = |id: &str| vec![(ACCESSIBILITY_ID, Value::Str(id.to_owned()))];
        for id in [
            "dm-row-guild-tag",
            "dm-channel-server-tag",
            "channel-list-guild-tag",
            "voice-channel-guild-tag",
            "voice-guild-tag-chiplet",
            "guild-tag-chiplet",
            "base-guild-tag-chiplet",
            "channel-member-guild-tag",
            "voice-participant-guild-tag",
            "dm-guild-tag-text",
            "dm-guild-tag-icon",
            "dm-guild-tag-graphic",
            "dm-guild-tag-container",
            "voice-participant-guild-tag-container",
        ] {
            assert!(matches_server_tag(&with_id(id)), "tag id missed: {id}");
        }
        for id in [
            "profileEffectLayer",
            "profile-frame-layer-preload-mobile",
            "premiumRiveContainer",
            "wrappedProfileEffect",
            "decoration-layer",
            "effect-layer",
            "frame-layer",
            "channel-member-nameplate",
            "dm-channel-avatar-decoration",
        ] {
            assert!(matches_decoration(&with_id(id)), "deco id missed: {id}");
        }

        // DM list inside private-channels + channel list with voice participant & real channel.
        let dm_and_channels = batch(&[
            Op::Create {
                id: 1,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("private-channels".to_owned()))],
            },
            Op::Create {
                id: 2,
                kind: "view".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("dm-row:111".to_owned())),
                    (ACCESSIBILITY_LABEL, Value::Str("Al, Online".to_owned())),
                    (ON, Value::Arr(vec![Value::Str("press".to_owned())])),
                ],
            },
            Op::Create {
                id: 3,
                kind: "image".to_owned(),
                props: vec![(
                    URI,
                    Value::Str("https://cdn.discordapp.com/avatars/111/a.png".to_owned()),
                )],
            },
            Op::Create {
                id: 4,
                kind: "view".to_owned(),
                props: vec![(GAP, Value::F64(6.0))],
            },
            Op::Create {
                id: 5,
                kind: "text".to_owned(),
                props: vec![
                    (TEXT, Value::Str("Al".to_owned())),
                    (FONT_SIZE, Value::F64(16.0)),
                    (ELLIPSIZE, Value::Str("tail".to_owned())),
                ],
            },
            // Small spacer before the tag slot.
            Op::Create {
                id: 6,
                kind: "view".to_owned(),
                props: vec![(WIDTH, Value::F64(4.0))],
            },
            // Unnamed outer slot -> styled pill -> nested icon/text wrappers.
            Op::Create {
                id: 7,
                kind: "view".to_owned(),
                props: vec![(MARGIN, Value::Rect([6.0, 0.0, 0.0, 0.0]))],
            },
            Op::Create {
                id: 8,
                kind: "view".to_owned(),
                props: vec![
                    (BACKGROUND, Value::I32(0x22ffffff)),
                    (RADIUS, Value::F64(4.0)),
                    (ON, Value::Arr(vec![Value::Str("press".to_owned())])),
                ],
            },
            Op::Create {
                id: 9,
                kind: "view".to_owned(),
                props: vec![],
            },
            Op::Create {
                id: 10,
                kind: "image".to_owned(),
                props: vec![(
                    URI,
                    Value::Str("https://cdn.discordapp.com/clan-badges/99/b.png".to_owned()),
                )],
            },
            Op::Create {
                id: 11,
                kind: "view".to_owned(),
                props: vec![],
            },
            Op::Create {
                id: 12,
                kind: "text".to_owned(),
                props: vec![
                    (TEXT, Value::Str("CAT".to_owned())),
                    (FONT_SIZE, Value::F64(12.0)),
                ],
            },
            Op::Create {
                id: 13,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("unread-badge".to_owned()))],
            },
            Op::Create {
                id: 14,
                kind: "text".to_owned(),
                props: vec![(TEXT, Value::Str("2".to_owned()))],
            },
            // Channel list container with a real channel row AND a voice participant with a tag.
            Op::Create {
                id: 20,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("channel-list".to_owned()))],
            },
            Op::Create {
                id: 21,
                kind: "view".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("navigation.channel:21".to_owned())),
                    (ON, Value::Arr(vec![Value::Str("press".to_owned())])),
                ],
            },
            Op::Create {
                id: 22,
                kind: "text".to_owned(),
                props: vec![(TEXT, Value::Str("general".to_owned()))],
            },
            Op::Create {
                id: 23,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("channel-unread".to_owned()))],
            },
            Op::Create {
                id: 24,
                kind: "view".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("voice-participant:24".to_owned())),
                    (ON, Value::Arr(vec![Value::Str("press".to_owned())])),
                ],
            },
            Op::Create {
                id: 25,
                kind: "image".to_owned(),
                props: vec![(
                    URI,
                    Value::Str("https://cdn.discordapp.com/avatars/24/v.png".to_owned()),
                )],
            },
            Op::Create {
                id: 26,
                kind: "text".to_owned(),
                props: vec![
                    (TEXT, Value::Str("Bob".to_owned())),
                    (FONT_SIZE, Value::F64(16.0)),
                ],
            },
            Op::Create {
                id: 27,
                kind: "view".to_owned(),
                props: vec![(
                    ACCESSIBILITY_ID,
                    Value::Str("voice-guild-tag-chiplet".to_owned()),
                )],
            },
            Op::Create {
                id: 28,
                kind: "image".to_owned(),
                props: vec![(
                    URI,
                    Value::Str("https://cdn.discordapp.com/guild-tag-badges/5/g.webp".to_owned()),
                )],
            },
            Op::Create {
                id: 29,
                kind: "image".to_owned(),
                props: vec![(URI, Value::Str("res://ic_muted".to_owned()))],
            },
            Op::Children { id: 9, ids: vec![10] },
            Op::Children { id: 11, ids: vec![12] },
            Op::Children { id: 8, ids: vec![9, 11] },
            Op::Children { id: 7, ids: vec![8] },
            Op::Children { id: 4, ids: vec![5, 6, 7] },
            Op::Children { id: 13, ids: vec![14] },
            Op::Children { id: 2, ids: vec![3, 4, 13] },
            Op::Children { id: 1, ids: vec![2] },
            Op::Children { id: 21, ids: vec![22, 23] },
            Op::Children { id: 27, ids: vec![28] },
            Op::Children { id: 24, ids: vec![25, 26, 27, 29] },
            Op::Children { id: 20, ids: vec![21, 24] },
        ]);

        let Action::Replace(out) = filter_ops(&dm_and_channels) else {
            panic!("expected DM and channel-list tags to be filtered");
        };
        let ops = decode_ops(&out).unwrap();

        // Tag pill, nested wrappers, badge, text and trailing spacer are hidden.
        for id in [6, 7, 8, 9, 10, 11, 12, 27, 28] {
            assert!(is_node_hidden(&ops, id), "expected node {id} hidden");
        }
        // DM row, channel row, avatars, names, unread badge and mute icon stay visible.
        for id in [1, 2, 3, 4, 5, 13, 14, 20, 21, 22, 23, 24, 25, 26, 29] {
            assert!(!is_node_hidden(&ops, id), "node {id} must not be hidden");
        }
        // Layout gap collapsed via parent Children detachment.
        assert_eq!(children_of(&ops, 4), Some(vec![5]));
        assert_eq!(children_of(&ops, 24), Some(vec![25, 26, 29]));
        // Parent rows retain their press handler.
        let dm_props = node_props(&ops, 2).unwrap();
        assert!(pressable(dm_props));
        let ch_props = node_props(&ops, 21).unwrap();
        assert!(pressable(ch_props));

        // Short username next to a badge-only pill must stay visible.
        let badge_only = batch(&[
            Op::Create {
                id: 50,
                kind: "view".to_owned(),
                props: vec![],
            },
            Op::Create {
                id: 51,
                kind: "text".to_owned(),
                props: vec![
                    (TEXT, Value::Str("Al".to_owned())),
                    (FONT_SIZE, Value::F64(16.0)),
                    (ELLIPSIZE, Value::Str("tail".to_owned())),
                ],
            },
            Op::Create {
                id: 52,
                kind: "view".to_owned(),
                props: vec![(BACKGROUND, Value::I32(0x22ffffff))],
            },
            Op::Create {
                id: 53,
                kind: "image".to_owned(),
                props: vec![(
                    URI,
                    Value::Str("https://cdn.discordapp.com/clan-badges/9/x.png".to_owned()),
                )],
            },
            Op::Children { id: 52, ids: vec![53] },
            Op::Children { id: 50, ids: vec![51, 52] },
        ]);
        let Action::Replace(out2) = filter_ops(&badge_only) else {
            panic!("expected badge-only pill to filter");
        };
        let ops2 = decode_ops(&out2).unwrap();
        assert!(is_node_hidden(&ops2, 52));
        assert!(is_node_hidden(&ops2, 53));
        assert!(!is_node_hidden(&ops2, 50));
        assert!(!is_node_hidden(&ops2, 51));
        assert_eq!(children_of(&ops2, 50), Some(vec![51]));

        // Channel list participant using TagContainer + TagGraphic + TagText collapses cleanly.
        let bare_tag_in_list = batch(&[
            Op::Create {
                id: 60,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("channel-list".to_owned()))],
            },
            Op::Create {
                id: 61,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("voice-participant:61".to_owned()))],
            },
            Op::Create {
                id: 62,
                kind: "text".to_owned(),
                props: vec![
                    (TEXT, Value::Str("Ed".to_owned())),
                    (FONT_SIZE, Value::F64(16.0)),
                    (ELLIPSIZE, Value::Str("tail".to_owned())),
                ],
            },
            Op::Create {
                id: 63,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("TagContainer".to_owned()))],
            },
            Op::Create {
                id: 64,
                kind: "image".to_owned(),
                props: clan_badge_props("TagGraphic"),
            },
            Op::Create {
                id: 65,
                kind: "text".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("TagText".to_owned())),
                    (TEXT, Value::Str("DEV".to_owned())),
                    (FONT_SIZE, Value::F64(14.0)),
                ],
            },
            Op::Children { id: 63, ids: vec![64, 65] },
            Op::Children { id: 61, ids: vec![62, 63] },
            Op::Children { id: 60, ids: vec![61] },
        ]);
        let Action::Replace(out3) = filter_ops(&bare_tag_in_list) else {
            panic!("expected TagContainer inside channel list to filter");
        };
        let ops3 = decode_ops(&out3).unwrap();
        for id in [63, 64, 65] {
            assert!(is_node_hidden(&ops3, id), "expected node {id} hidden");
        }
        for id in [60, 61, 62] {
            assert!(!is_node_hidden(&ops3, id), "node {id} must stay visible");
        }
        assert_eq!(children_of(&ops3, 61), Some(vec![62]));

        // An identified server tag collapses without removing the DM name.
        let dm_bare_tag = batch(&[
            Op::Create {
                id: 70,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("dm-row:70".to_owned()))],
            },
            Op::Create {
                id: 71,
                kind: "text".to_owned(),
                props: vec![
                    (TEXT, Value::Str("Bo".to_owned())),
                    (FONT_SIZE, Value::F64(16.0)),
                    (ELLIPSIZE, Value::Str("tail".to_owned())),
                ],
            },
            Op::Create {
                id: 72,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("TagContainer".to_owned()))],
            },
            Op::Create {
                id: 73,
                kind: "image".to_owned(),
                props: clan_badge_props("TagIcon"),
            },
            Op::Create {
                id: 74,
                kind: "text".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("TagText".to_owned())),
                    (TEXT, Value::Str("OWL".to_owned())),
                    (FONT_SIZE, Value::F64(14.0)),
                    (ELLIPSIZE, Value::Str("tail".to_owned())),
                    (SHRINK, Value::Bool(true)),
                ],
            },
            Op::Children { id: 72, ids: vec![73, 74] },
            Op::Children { id: 70, ids: vec![71, 72] },
        ]);
        let Action::Replace(out4) = filter_ops(&dm_bare_tag) else {
            panic!("expected TagContainer inside DM row to filter");
        };
        let ops4 = decode_ops(&out4).unwrap();
        for id in [72, 73, 74] {
            assert!(is_node_hidden(&ops4, id), "expected DM tag node {id} hidden");
        }
        assert!(!is_node_hidden(&ops4, 70));
        assert!(!is_node_hidden(&ops4, 71));
        assert_eq!(children_of(&ops4, 70), Some(vec![71]));
    }

    #[test]
    fn collapses_gap_across_late_updates_and_translates_child_edits() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();

        // Batch 1: name row [name, tag_pill([img, "CAT"])] before badge URI arrives.
        let b1 = batch(&[
            Op::Create { id: 1, kind: "view".to_owned(), props: vec![(GAP, Value::F64(8.0))] },
            Op::Create { id: 2, kind: "text".to_owned(), props: vec![(TEXT, Value::Str("Bob".to_owned()))] },
            Op::Create { id: 3, kind: "view".to_owned(), props: vec![] },
            Op::Create { id: 4, kind: "image".to_owned(), props: vec![] },
            Op::Create { id: 5, kind: "text".to_owned(), props: vec![(TEXT, Value::Str("CAT".to_owned()))] },
            Op::Children { id: 3, ids: vec![4, 5] },
            Op::Children { id: 1, ids: vec![2, 3] },
        ]);
        assert!(matches!(super::filter_ops(&b1), Action::Pass));

        // Batch 2: late URI update reveals node 4 is a clan badge -> hides 3/4/5 and detaches 3 from 1.
        let b2 = batch(&[Op::Update {
            id: 4,
            props: vec![(
                URI,
                Value::Str("https://cdn.discordapp.com/clan-badges/1/z.png".to_owned()),
            )],
        }]);
        let Action::Replace(out2) = super::filter_ops(&b2) else {
            panic!("expected synthetic parent Children op on late tag update");
        };
        let ops2 = decode_ops(&out2).unwrap();
        assert!(is_node_hidden(&ops2, 3));
        assert!(is_node_hidden(&ops2, 4));
        assert!(is_node_hidden(&ops2, 5));
        assert_eq!(children_of(&ops2, 1), Some(vec![2]));
        assert_eq!(prop_bool(node_props(&ops2, 3).unwrap(), GONE), Some(true));

        // Batch 3: Rust sends ChildEdits with keep=2 (its unfiltered count) to append node 6.
        let b3 = batch(&[
            Op::Create { id: 6, kind: "view".to_owned(), props: vec![(ACCESSIBILITY_ID, Value::Str("unread".to_owned()))] },
            Op::ChildEdits { id: 1, edits: vec![(2, 0, vec![6])] },
        ]);
        let Action::Replace(out3) = super::filter_ops(&b3) else {
            panic!("expected ChildEdits on detached parent to be translated to Children");
        };
        let ops3 = decode_ops(&out3).unwrap();
        assert!(!ops3.iter().any(|op| matches!(op, Op::ChildEdits { .. })));
        assert_eq!(children_of(&ops3, 1), Some(vec![2, 6]));

        // List parent keeps all children (preserving row indices) while collapsing the promo row with GONE=true.
        UI_TREE.lock().unwrap().clear();
        let list_batch = batch(&[
            Op::Create { id: 10, kind: "list".to_owned(), props: vec![] },
            Op::Create { id: 11, kind: "view".to_owned(), props: vec![(ACCESSIBILITY_ID, Value::Str("dm-row:1".to_owned()))] },
            Op::Create { id: 12, kind: "view".to_owned(), props: vec![(ACCESSIBILITY_ID, Value::Str("dm-quests".to_owned())), (HEIGHT, Value::F64(44.0))] },
            Op::Children { id: 10, ids: vec![11, 12] },
        ]);
        let Action::Replace(out_list) = super::filter_ops(&list_batch) else {
            panic!("expected quest row in list to collapse");
        };
        let ops_list = decode_ops(&out_list).unwrap();
        assert_eq!(children_of(&ops_list, 10), Some(vec![11, 12]));
        assert!(is_node_hidden(&ops_list, 12));
        assert_eq!(prop_bool(node_props(&ops_list, 12).unwrap(), GONE), Some(true));
        assert_eq!(prop_f64(node_props(&ops_list, 12).unwrap(), HEIGHT), Some(0.0));
    }

    /// A non-zero root re-parents that node into the window; the host keeps
    /// its view map and cached child lists. Clearing the mirror on it lost
    /// every hide and detach decision, so a later child edit hit the host's
    /// shortened list and reset the UI.
    #[test]
    fn overlay_root_keeps_mirror_state() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();

        let b1 = batch(&[
            Op::Create { id: 1, kind: "view".to_owned(), props: vec![(GAP, Value::F64(8.0))] },
            Op::Create { id: 2, kind: "text".to_owned(), props: vec![(TEXT, Value::Str("Bob".to_owned()))] },
            Op::Create { id: 3, kind: "view".to_owned(), props: vec![] },
            Op::Create { id: 4, kind: "image".to_owned(), props: vec![] },
            Op::Create { id: 5, kind: "text".to_owned(), props: vec![(TEXT, Value::Str("CAT".to_owned()))] },
            Op::Children { id: 3, ids: vec![4, 5] },
            Op::Children { id: 1, ids: vec![2, 3] },
        ]);
        assert!(matches!(super::filter_ops(&b1), Action::Pass));
        let b2 = batch(&[Op::Update {
            id: 4,
            props: vec![(
                URI,
                Value::Str("https://cdn.discordapp.com/clan-badges/1/z.png".to_owned()),
            )],
        }]);
        assert!(matches!(super::filter_ops(&b2), Action::Replace(_)));
        assert!(UI_TREE.lock().unwrap().detached_parents.contains(&1));

        // The call overlay root is node 7, which the host does not reset. This
        // batch carries no call marker, so it takes the ordinary filter path
        // and the batch splitter must keep the mirror.
        let overlay = batch(&[Op::Root { id: 7 }]);
        assert!(matches!(super::filter_ops(&overlay), Action::Pass));
        assert!(UI_TREE.lock().unwrap().detached_parents.contains(&1));

        let late = batch(&[Op::Update {
            id: 4,
            props: vec![(HEIGHT, Value::F64(40.0))],
        }]);
        let Action::Replace(out) = super::filter_ops(&late) else {
            panic!("expected the hidden tag to stay hidden across a non-zero root");
        };
        let ops = decode_ops(&out).unwrap();
        assert!(is_node_hidden(&ops, 4));
    }

    /// A call batch is forwarded untouched so its surface cannot be hidden,
    /// but an edit to a parent the filter shortened must still become the full
    /// children op the host would build. Forwarding the edit unchanged makes
    /// Java throw "childEdits past view" and reset the whole UI.
    #[test]
    fn call_batch_translates_child_edits_on_a_detached_parent() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();

        let b1 = batch(&[
            Op::Create { id: 1, kind: "view".to_owned(), props: vec![(GAP, Value::F64(8.0))] },
            Op::Create { id: 2, kind: "text".to_owned(), props: vec![(TEXT, Value::Str("Bob".to_owned()))] },
            Op::Create { id: 3, kind: "view".to_owned(), props: vec![] },
            Op::Create { id: 4, kind: "image".to_owned(), props: vec![] },
            Op::Create { id: 5, kind: "text".to_owned(), props: vec![(TEXT, Value::Str("CAT".to_owned()))] },
            Op::Children { id: 3, ids: vec![4, 5] },
            Op::Children { id: 1, ids: vec![2, 3] },
        ]);
        assert!(matches!(super::filter_ops(&b1), Action::Pass));
        let b2 = batch(&[Op::Update {
            id: 4,
            props: vec![(
                URI,
                Value::Str("https://cdn.discordapp.com/clan-badges/1/z.png".to_owned()),
            )],
        }]);
        assert!(matches!(super::filter_ops(&b2), Action::Replace(_)));
        assert!(UI_TREE.lock().unwrap().detached_parents.contains(&1));

        // The guest edits its own two-child list; the host cache holds one.
        // The overlay root in the same batch must not clear the mirror.
        let call = batch(&[
            Op::Root { id: 7 },
            Op::Create {
                id: 20,
                kind: "view".to_owned(),
                props: vec![(
                    ACCESSIBILITY_ID,
                    Value::Str("VoicePipSnapshot".to_owned()),
                )],
            },
            Op::Create { id: 6, kind: "view".to_owned(), props: vec![(ACCESSIBILITY_ID, Value::Str("unread".to_owned()))] },
            Op::ChildEdits { id: 1, edits: vec![(2, 0, vec![6])] },
        ]);
        let Action::Replace(out) = super::filter_ops(&call) else {
            panic!("expected a call childEdits on a detached parent to be translated");
        };
        let ops = decode_ops(&out).unwrap();
        assert!(ops.iter().any(|op| matches!(op, Op::Create { id: 20, .. })));
        assert!(!ops.iter().any(|op| matches!(op, Op::ChildEdits { .. })));
        assert_eq!(children_of(&ops, 1), Some(vec![2, 6]));
    }

    #[test]
    fn removes_decoration_nameplate_frame_effect_and_anim_layers_while_protecting_real_media() {
        // CamelCase Rive/Lottie layer metadata props match without accessibilityId.
        for props in [
            vec![(ARTBOARD, Value::Str("ProfileEffect".to_owned()))],
            vec![(STATE_MACHINE, Value::Str("AvatarDecorationSM".to_owned()))],
            vec![(FRAME_NAME, Value::Str("ProfileFrameLoop".to_owned()))],
            vec![(
                VIEW_MODEL_INSTANCE,
                Value::Str("NameplatePreview".to_owned()),
            )],
        ] {
            assert!(matches_decoration(&props), "decoration prop missed: {props:?}");
        }

        let batch_data = batch(&[
            // Profile scroll + banner zoom with real animated banner + unnamed Rive frame + Lottie effect wrapper.
            Op::Create {
                id: 1,
                kind: "scroll".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("profile-scroll".to_owned()))],
            },
            Op::Create {
                id: 2,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("profile-banner-zoom".to_owned()))],
            },
            Op::Create {
                id: 3,
                kind: "image".to_owned(),
                props: vec![(
                    URI,
                    Value::Str("https://cdn.discordapp.com/banners/1/a_real.gif".to_owned()),
                )],
            },
            Op::Create {
                id: 4,
                kind: "rive".to_owned(),
                props: vec![
                    (URI, Value::Str("https://cdn.discordapp.com/assets/abcdef12.riv".to_owned())),
                    (ARTBOARD, Value::Str("Main".to_owned())),
                    (STATE_MACHINE, Value::Str("State Machine 1".to_owned())),
                    (AUTOPLAY, Value::Bool(true)),
                    (LOOP, Value::Bool(true)),
                ],
            },
            Op::Create {
                id: 5,
                kind: "view".to_owned(),
                props: vec![(BACKGROUND_GRADIENT, Value::I32(0x112233))],
            },
            Op::Create {
                id: 6,
                kind: "lottie".to_owned(),
                props: vec![
                    (URI, Value::Str("https://cdn.discordapp.com/assets/987654.json".to_owned())),
                    (FRAME_NAME, Value::Str("fx".to_owned())),
                    (PLAYING, Value::Bool(true)),
                ],
            },
            // Avatar stack with real avatar + unnamed Lottie decoration.
            Op::Create {
                id: 7,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("profile-avatar".to_owned()))],
            },
            Op::Create {
                id: 8,
                kind: "image".to_owned(),
                props: vec![(
                    URI,
                    Value::Str("https://cdn.discordapp.com/avatars/1/a.png".to_owned()),
                )],
            },
            Op::Create {
                id: 9,
                kind: "lottie".to_owned(),
                props: vec![
                    (URI, Value::Str("https://cdn.discordapp.com/assets/deco123.json".to_owned())),
                    (AUTOPLAY, Value::Bool(true)),
                ],
            },
            // Hidden cosmetic container propagates downward to nested unnamed Lottie.
            Op::Create {
                id: 10,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("profileEffectLayer".to_owned()))],
            },
            Op::Create {
                id: 11,
                kind: "lottie".to_owned(),
                props: vec![
                    (URI, Value::Str("res://sparkle".to_owned())),
                    (AUTOPLAY, Value::Bool(true)),
                ],
            },
            // DM row with nameplate video inside a styled gradient wrapper + typing lottie + real avatar/name.
            Op::Create {
                id: 12,
                kind: "view".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("dm-row:55".to_owned())),
                    (ON, Value::Arr(vec![Value::Str("press".to_owned())])),
                ],
            },
            Op::Create {
                id: 13,
                kind: "view".to_owned(),
                props: vec![(BACKGROUND, Value::I32(0x334455))],
            },
            Op::Create {
                id: 14,
                kind: "video".to_owned(),
                props: vec![
                    (SRC, Value::Str("https://cdn.discordapp.com/assets/nameplate1.webm".to_owned())),
                    (AUTOPLAY, Value::Bool(true)),
                    (LOOPING, Value::Bool(true)),
                ],
            },
            Op::Create {
                id: 15,
                kind: "lottie".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("typing-dots".to_owned())),
                    (URI, Value::Str("res://typing".to_owned())),
                ],
            },
            Op::Create {
                id: 16,
                kind: "text".to_owned(),
                props: vec![(TEXT, Value::Str("Alice".to_owned()))],
            },
            // Real call video tile (streamId) and chat attachment video must stay untouched.
            Op::Create {
                id: 17,
                kind: "video".to_owned(),
                props: vec![
                    (STREAM_ID, Value::Str("stream-1".to_owned())),
                    (SRC, Value::Str("https://cdn.discordapp.com/assets/call.webm".to_owned())),
                ],
            },
            Op::Create {
                id: 18,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("message.content:99".to_owned()))],
            },
            Op::Create {
                id: 19,
                kind: "video".to_owned(),
                props: vec![(
                    SRC,
                    Value::Str("https://cdn.discordapp.com/attachments/1/2/clip.mp4".to_owned()),
                )],
            },
            Op::Create {
                id: 20,
                kind: "swipeFill".to_owned(),
                props: vec![(URI, Value::Str("res://ic_reply".to_owned()))],
            },
            // Profile card effect chain under profile-widgets with vector_anim, unnamed Rive, and real-media guards.
            Op::Create {
                id: 21,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("profile-widgets".to_owned()))],
            },
            Op::Create {
                id: 22,
                kind: "view".to_owned(),
                props: vec![(
                    ACCESSIBILITY_ID,
                    Value::Str("profileContentContainer".to_owned()),
                )],
            },
            Op::Create {
                id: 23,
                kind: "text".to_owned(),
                props: vec![(TEXT, Value::Str("Profile Card".to_owned()))],
            },
            Op::Create {
                id: 24,
                kind: "view".to_owned(),
                props: vec![(
                    ACCESSIBILITY_ID,
                    Value::Str("profileEffectPreviewContainer".to_owned()),
                )],
            },
            Op::Create {
                id: 25,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("profileEffectLayer".to_owned()))],
            },
            Op::Create {
                id: 26,
                kind: "vector_anim".to_owned(),
                props: vec![
                    (ANIMS, Value::Arr(vec![Value::Str("effect".to_owned())])),
                    (FRAME_NAME, Value::Str("SparkleLoop".to_owned())),
                    (AUTOPLAY, Value::Bool(true)),
                    (LOOP, Value::Bool(true)),
                ],
            },
            Op::Create {
                id: 27,
                kind: "vector_anim".to_owned(),
                props: vec![
                    (FRAME_NAME, Value::Str("CardFrame".to_owned())),
                    (AUTOPLAY, Value::Bool(true)),
                    (LOOPING, Value::Bool(true)),
                ],
            },
            Op::Create {
                id: 28,
                kind: "rive".to_owned(),
                props: vec![
                    (SRC, Value::Str("res://card_layer".to_owned())),
                    (AUTOPLAY, Value::Bool(true)),
                    (PLAYING, Value::Bool(true)),
                ],
            },
            Op::Create {
                id: 29,
                kind: "rive".to_owned(),
                props: vec![
                    (ARTBOARD, Value::Str("ProfileEffectLayer".to_owned())),
                    (AUTOPLAY, Value::Bool(true)),
                    (LOOP, Value::Bool(true)),
                ],
            },
            Op::Create {
                id: 30,
                kind: "lottie".to_owned(),
                props: vec![
                    (
                        URI,
                        Value::Str("https://cdn.discordapp.com/emojis/999.lottie".to_owned()),
                    ),
                    (AUTOPLAY, Value::Bool(true)),
                ],
            },
            Op::Create {
                id: 31,
                kind: "lottie".to_owned(),
                props: vec![
                    (
                        URI,
                        Value::Str("https://cdn.discordapp.com/stickers/888.json".to_owned()),
                    ),
                    (AUTOPLAY, Value::Bool(true)),
                ],
            },
            Op::Create {
                id: 32,
                kind: "rive".to_owned(),
                props: vec![
                    (URI, Value::Str("res://spinner".to_owned())),
                    (AUTOPLAY, Value::Bool(true)),
                ],
            },
            Op::Create {
                id: 33,
                kind: "rive".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("typing-indicator".to_owned())),
                    (SRC, Value::Str("res://typing".to_owned())),
                    (AUTOPLAY, Value::Bool(true)),
                ],
            },
            Op::Create {
                id: 34,
                kind: "video".to_owned(),
                props: vec![(
                    SRC,
                    Value::Str("https://cdn.discordapp.com/attachments/1/2/demo.mp4".to_owned()),
                )],
            },
            Op::Create {
                id: 35,
                kind: "image".to_owned(),
                props: vec![(
                    URI,
                    Value::Str("https://cdn.discordapp.com/avatars/55/a.png".to_owned()),
                )],
            },
            Op::Create {
                id: 36,
                kind: "image".to_owned(),
                props: vec![(
                    URI,
                    Value::Str("https://cdn.discordapp.com/banners/55/b.png".to_owned()),
                )],
            },
            Op::Create {
                id: 37,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("voice-channel:7".to_owned()))],
            },
            Op::Create {
                id: 38,
                kind: "lottie".to_owned(),
                props: vec![
                    (
                        URI,
                        Value::Str("https://cdn.discordapp.com/assets/voice_wave.json".to_owned()),
                    ),
                    (AUTOPLAY, Value::Bool(true)),
                ],
            },
            Op::Create {
                id: 39,
                kind: "view".to_owned(),
                props: vec![(
                    ACCESSIBILITY_ID,
                    Value::Str("voice-participant:8".to_owned()),
                )],
            },
            Op::Create {
                id: 40,
                kind: "lottie".to_owned(),
                props: vec![
                    (
                        ACCESSIBILITY_ID,
                        Value::Str("voice-speaking-ring".to_owned()),
                    ),
                    (
                        URI,
                        Value::Str("https://cdn.discordapp.com/assets/ring.json".to_owned()),
                    ),
                    (AUTOPLAY, Value::Bool(true)),
                ],
            },
            Op::Children { id: 5, ids: vec![6] },
            Op::Children { id: 2, ids: vec![3, 4, 5] },
            Op::Children { id: 7, ids: vec![8, 9] },
            Op::Children { id: 10, ids: vec![11] },
            Op::Children { id: 13, ids: vec![14] },
            Op::Children { id: 12, ids: vec![13, 15, 16, 20] },
            Op::Children { id: 18, ids: vec![19] },
            Op::Children { id: 25, ids: vec![26] },
            Op::Children { id: 24, ids: vec![25] },
            Op::Children {
                id: 22,
                ids: vec![23, 24, 28, 30, 31, 32, 33, 34, 35, 36],
            },
            Op::Children {
                id: 21,
                ids: vec![22, 27, 29],
            },
            Op::Children { id: 37, ids: vec![38] },
            Op::Children { id: 39, ids: vec![40] },
            Op::Children {
                id: 1,
                ids: vec![2, 7, 10, 12, 17, 18, 21, 37, 39],
            },
        ]);

        let Action::Replace(out) = filter_ops(&batch_data) else {
            panic!("expected cosmetic anim/effect/nameplate layers to be removed");
        };
        let ops = decode_ops(&out).unwrap();

        for id in [4, 5, 6, 9, 10, 11, 13, 14, 24, 25, 26, 27, 28, 29] {
            assert!(is_node_hidden(&ops, id), "expected cosmetic node {id} hidden");
        }
        for id in [
            1, 2, 3, 7, 8, 12, 15, 16, 17, 18, 19, 20, 21, 22, 23, 30, 31, 32, 33, 34, 35, 36,
            37, 38, 39, 40,
        ] {
            assert!(!is_node_hidden(&ops, id), "real node {id} must stay visible");
        }

        // Detached from profile-banner-zoom, avatar stack, dm-row, profileContentContainer, profile-widgets, and profile-scroll.
        assert_eq!(children_of(&ops, 2), Some(vec![3]));
        assert_eq!(children_of(&ops, 7), Some(vec![8]));
        assert_eq!(children_of(&ops, 12), Some(vec![15, 16, 20]));
        assert_eq!(
            children_of(&ops, 22),
            Some(vec![23, 30, 31, 32, 33, 34, 35, 36])
        );
        assert_eq!(children_of(&ops, 21), Some(vec![22]));
        assert_eq!(
            children_of(&ops, 1),
            Some(vec![2, 7, 12, 17, 18, 21, 37, 39])
        );

        // Playback stopped and asset/background props stripped on hidden animation layers.
        for anim_id in [4, 6, 9, 11, 14, 26, 27, 28, 29] {
            let props = node_props(&ops, anim_id).unwrap();
            assert_eq!(prop_bool(props, AUTOPLAY), Some(false));
            assert_eq!(prop_bool(props, PLAYING), Some(false));
            assert_eq!(prop_bool(props, PLAY), Some(false));
            assert_eq!(prop_bool(props, PAUSED), Some(true));
            assert_eq!(prop_bool(props, LOOP), Some(false));
            assert_eq!(prop_bool(props, LOOPING), Some(false));
            assert_eq!(prop_bool(props, GONE), Some(true));
            assert!(!has_prop(props, URI));
            assert!(!has_prop(props, SRC));
            assert!(!has_prop(props, ARTBOARD));
            assert!(!has_prop(props, STATE_MACHINE));
            assert!(!has_prop(props, FRAME_NAME));
            assert!(!has_prop(props, ANIMS));
        }
        assert!(!has_prop(node_props(&ops, 5).unwrap(), BACKGROUND_GRADIENT));
        assert!(!has_prop(node_props(&ops, 13).unwrap(), BACKGROUND));
    }

    #[test]
    fn hides_profile_popout_server_tag_while_keeping_username_and_widgets() {
        let popout = batch(&[
            Op::Create {
                id: 1,
                kind: "view".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("user-profile-popout".to_owned())),
                    (BACKGROUND, Value::I32(0x111214)),
                ],
            },
            Op::Create {
                id: 2,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("profile-header".to_owned()))],
            },
            Op::Create {
                id: 3,
                kind: "image".to_owned(),
                props: vec![(
                    URI,
                    Value::Str("https://cdn.discordapp.com/avatars/1/a.png".to_owned()),
                )],
            },
            Op::Create {
                id: 4,
                kind: "text".to_owned(),
                props: vec![
                    (TEXT, Value::Str("Al".to_owned())),
                    (FONT_SIZE, Value::F64(16.0)),
                    (ELLIPSIZE, Value::Str("tail".to_owned())),
                ],
            },
            Op::Create {
                id: 5,
                kind: "view".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("TagContainer".to_owned())),
                    (BACKGROUND, Value::I32(0x22ffffff)),
                    (RADIUS, Value::F64(4.0)),
                ],
            },
            Op::Create {
                id: 6,
                kind: "image".to_owned(),
                props: clan_badge_props("TagIcon"),
            },
            Op::Create {
                id: 7,
                kind: "text".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("TagText".to_owned())),
                    (TEXT, Value::Str("CAT".to_owned())),
                    (FONT_SIZE, Value::F64(14.0)),
                    (ELLIPSIZE, Value::Str("tail".to_owned())),
                    (SHRINK, Value::Bool(true)),
                ],
            },
            Op::Create {
                id: 8,
                kind: "view".to_owned(),
                props: vec![
                    (BACKGROUND, Value::I32(0x22ffffff)),
                    (RADIUS, Value::F64(4.0)),
                ],
            },
            Op::Create {
                id: 9,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("TagGraphic".to_owned()))],
            },
            Op::Create {
                id: 10,
                kind: "image".to_owned(),
                props: vec![(URI, Value::Str(TEST_CLAN_BADGE.to_owned()))],
            },
            Op::Create {
                id: 11,
                kind: "text".to_owned(),
                props: vec![
                    (TEXT, Value::Str("DEV".to_owned())),
                    (FONT_SIZE, Value::F64(12.0)),
                ],
            },
            Op::Create {
                id: 12,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("profile-widgets".to_owned()))],
            },
            Op::Create {
                id: 13,
                kind: "lottie".to_owned(),
                props: vec![(
                    URI,
                    Value::Str("https://cdn.discordapp.com/assets/game_widget.json".to_owned()),
                )],
            },
            Op::Create {
                id: 14,
                kind: "text".to_owned(),
                props: vec![(TEXT, Value::Str("PS5".to_owned()))],
            },
            Op::Create {
                id: 15,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("TagContainer".to_owned()))],
            },
            Op::Create {
                id: 16,
                kind: "view".to_owned(),
                props: vec![(GAP, Value::F64(4.0))],
            },
            Op::Create {
                id: 17,
                kind: "image".to_owned(),
                props: clan_badge_props("TagIcon"),
            },
            Op::Create {
                id: 18,
                kind: "text".to_owned(),
                props: vec![
                    (TEXT, Value::Str("OWL".to_owned())),
                    (FONT_SIZE, Value::F64(14.0)),
                    (ELLIPSIZE, Value::Str("tail".to_owned())),
                ],
            },
            Op::Children { id: 5, ids: vec![6, 7] },
            Op::Children { id: 9, ids: vec![10] },
            Op::Children { id: 8, ids: vec![9, 11] },
            Op::Children { id: 16, ids: vec![17, 18] },
            Op::Children { id: 15, ids: vec![16] },
            Op::Children { id: 2, ids: vec![3, 4, 5, 8, 15] },
            Op::Children { id: 12, ids: vec![13, 14] },
            Op::Children { id: 1, ids: vec![2, 12] },
        ]);
        let Action::Replace(out) = filter_ops(&popout) else {
            panic!("expected profile pop-out tags to be hidden");
        };
        let ops = decode_ops(&out).unwrap();
        for id in [5, 6, 7, 8, 9, 10, 11, 15, 16, 17, 18] {
            assert!(is_node_hidden(&ops, id), "expected tag node {id} hidden");
        }
        for id in [1, 2, 3, 4, 12, 13, 14] {
            assert!(!is_node_hidden(&ops, id), "node {id} must stay visible");
        }
        assert_eq!(children_of(&ops, 2), Some(vec![3, 4]));
    }

    #[test]
    fn keeps_short_username_next_to_tag_icon_in_profile_header() {
        // Shape 1: profile-header directly holding short styled username + TagIcon.
        // Shape 2: user-profile-popout directly holding short styled username + TagGraphic.
        // Shape 3: unnamed header row inside user-profile-popout holding short styled username + TagIcon.
        let header_shapes = batch(&[
            Op::Create {
                id: 1,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("profile-header".to_owned()))],
            },
            Op::Create {
                id: 2,
                kind: "text".to_owned(),
                props: vec![
                    (TEXT, Value::Str("Al".to_owned())),
                    (FONT_SIZE, Value::F64(16.0)),
                    (ELLIPSIZE, Value::Str("tail".to_owned())),
                    (FLEX, Value::F64(1.0)),
                    (SHRINK, Value::Bool(true)),
                ],
            },
            Op::Create {
                id: 3,
                kind: "image".to_owned(),
                props: clan_badge_props("TagIcon"),
            },
            Op::Create {
                id: 10,
                kind: "view".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("user-profile-popout".to_owned())),
                    (BACKGROUND, Value::I32(0x111214)),
                ],
            },
            Op::Create {
                id: 11,
                kind: "text".to_owned(),
                props: vec![
                    (TEXT, Value::Str("Bo".to_owned())),
                    (FONT_SIZE, Value::F64(16.0)),
                    (ELLIPSIZE, Value::Str("tail".to_owned())),
                ],
            },
            Op::Create {
                id: 12,
                kind: "image".to_owned(),
                props: clan_badge_props("TagGraphic"),
            },
            Op::Create {
                id: 20,
                kind: "view".to_owned(),
                props: vec![(GAP, Value::F64(6.0))],
            },
            Op::Create {
                id: 21,
                kind: "text".to_owned(),
                props: vec![
                    (TEXT, Value::Str("Ed".to_owned())),
                    (FONT_SIZE, Value::F64(16.0)),
                    (ELLIPSIZE, Value::Str("tail".to_owned())),
                    (FLEX, Value::F64(1.0)),
                ],
            },
            Op::Create {
                id: 22,
                kind: "image".to_owned(),
                props: clan_badge_props("TagIcon"),
            },
            Op::Create {
                id: 30,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("profile-widgets".to_owned()))],
            },
            Op::Children { id: 1, ids: vec![2, 3] },
            Op::Children { id: 20, ids: vec![21, 22] },
            Op::Children { id: 10, ids: vec![1, 11, 12, 20, 30] },
        ]);
        let Action::Replace(out) = filter_ops(&header_shapes) else {
            panic!("expected tag icons to hide while keeping profile header usernames");
        };
        let ops = decode_ops(&out).unwrap();
        for id in [3, 12, 22] {
            assert!(is_node_hidden(&ops, id), "expected tag icon {id} hidden");
        }
        for id in [1, 2, 10, 11, 20, 21, 30] {
            assert!(!is_node_hidden(&ops, id), "username/header node {id} must stay visible");
        }
        assert_eq!(children_of(&ops, 1), Some(vec![2]));
        assert_eq!(children_of(&ops, 20), Some(vec![21]));
        assert_eq!(children_of(&ops, 10), Some(vec![1, 11, 20, 30]));

        // Standalone unnamed header row (no server-tag surface) keeps bare TagIcon visible too.
        let standalone_header = batch(&[
            Op::Create {
                id: 40,
                kind: "view".to_owned(),
                props: vec![],
            },
            Op::Create {
                id: 41,
                kind: "text".to_owned(),
                props: vec![
                    (TEXT, Value::Str("Jo".to_owned())),
                    (FONT_SIZE, Value::F64(16.0)),
                    (ELLIPSIZE, Value::Str("tail".to_owned())),
                ],
            },
            Op::Create {
                id: 42,
                kind: "image".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("TagIcon".to_owned()))],
            },
            Op::Children { id: 40, ids: vec![41, 42] },
        ]);
        assert!(
            matches!(filter_ops(&standalone_header), Action::Pass),
            "bare TagIcon outside known server-tag surface must stay visible"
        );
    }

    #[test]
    fn hides_profile_card_effects_across_batches_and_protects_real_media_surfaces() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();

        // Batch 1: pre-built profile-widgets -> profileContentContainer -> profileEffectPreviewContainer -> profileEffectLayer -> vector_anim + unnamed rive.
        let b1 = batch(&[
            Op::Create {
                id: 1,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("profile-widgets".to_owned()))],
            },
            Op::Create {
                id: 2,
                kind: "view".to_owned(),
                props: vec![(
                    ACCESSIBILITY_ID,
                    Value::Str("profileContentContainer".to_owned()),
                )],
            },
            Op::Create {
                id: 3,
                kind: "text".to_owned(),
                props: vec![(TEXT, Value::Str("Display Name".to_owned()))],
            },
            Op::Create {
                id: 4,
                kind: "view".to_owned(),
                props: vec![(
                    ACCESSIBILITY_ID,
                    Value::Str("profileEffectPreviewContainer".to_owned()),
                )],
            },
            Op::Create {
                id: 5,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("profileEffectLayer".to_owned()))],
            },
            Op::Create {
                id: 6,
                kind: "vector_anim".to_owned(),
                props: vec![
                    (FRAME_NAME, Value::Str("CardEffect".to_owned())),
                    (AUTOPLAY, Value::Bool(true)),
                ],
            },
            Op::Create {
                id: 7,
                kind: "rive".to_owned(),
                props: vec![
                    (SRC, Value::Str("res://effect_bg".to_owned())),
                    (AUTOPLAY, Value::Bool(true)),
                ],
            },
            Op::Children { id: 5, ids: vec![6] },
            Op::Children { id: 4, ids: vec![5] },
            Op::Children { id: 2, ids: vec![3, 4, 7] },
            Op::Children { id: 1, ids: vec![2] },
        ]);
        let Action::Replace(out1) = super::filter_ops(&b1) else {
            panic!("expected profile card effect chain to filter");
        };
        let ops1 = decode_ops(&out1).unwrap();
        for id in [4, 5, 6, 7] {
            assert!(is_node_hidden(&ops1, id), "expected cosmetic {id} hidden");
        }
        for id in [1, 2, 3] {
            assert!(!is_node_hidden(&ops1, id), "card node {id} must stay visible");
        }
        assert_eq!(children_of(&ops1, 2), Some(vec![3]));

        // Batch 2: late attachment of a pre-built unnamed vector_anim wrapper into profile-widgets.
        let b2 = batch(&[
            Op::Create {
                id: 8,
                kind: "vector_anim".to_owned(),
                props: vec![
                    (VIEW_MODEL_INSTANCE, Value::Str("ProfileFrameLayer".to_owned())),
                    (AUTOPLAY, Value::Bool(true)),
                ],
            },
            Op::Children {
                id: 1,
                ids: vec![2, 8],
            },
        ]);
        let Action::Replace(out2) = super::filter_ops(&b2) else {
            panic!("expected late-attached vector_anim inside profile-widgets to hide");
        };
        let ops2 = decode_ops(&out2).unwrap();
        assert!(is_node_hidden(&ops2, 8));
        assert_eq!(children_of(&ops2, 1), Some(vec![2]));

        // Negative cases in isolation: each real-media/non-cosmetic category stays untouched (Action::Pass).
        let negative_cases = [
            // STREAM_ID call stream inside profile-scroll
            vec![
                Op::Create {
                    id: 100,
                    kind: "scroll".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("profile-scroll".to_owned()))],
                },
                Op::Create {
                    id: 101,
                    kind: "video".to_owned(),
                    props: vec![
                        (STREAM_ID, Value::Str("stream-42".to_owned())),
                        (SRC, Value::Str("https://cdn.discordapp.com/assets/call.webm".to_owned())),
                    ],
                },
                Op::Children { id: 100, ids: vec![101] },
            ],
            // /avatars/ inside profile-widgets
            vec![
                Op::Create {
                    id: 110,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("profile-widgets".to_owned()))],
                },
                Op::Create {
                    id: 111,
                    kind: "rive".to_owned(),
                    props: vec![(
                        URI,
                        Value::Str("https://cdn.discordapp.com/avatars/1/a.png".to_owned()),
                    )],
                },
                Op::Children { id: 110, ids: vec![111] },
            ],
            // /banners/ inside profile-banner-zoom
            vec![
                Op::Create {
                    id: 120,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("profile-banner-zoom".to_owned()))],
                },
                Op::Create {
                    id: 121,
                    kind: "image".to_owned(),
                    props: vec![(
                        URI,
                        Value::Str("https://cdn.discordapp.com/banners/1/b.gif".to_owned()),
                    )],
                },
                Op::Children { id: 120, ids: vec![121] },
            ],
            // /attachments/ inside profileContentContainer
            vec![
                Op::Create {
                    id: 130,
                    kind: "view".to_owned(),
                    props: vec![(
                        ACCESSIBILITY_ID,
                        Value::Str("profileContentContainer".to_owned()),
                    )],
                },
                Op::Create {
                    id: 131,
                    kind: "video".to_owned(),
                    props: vec![(
                        SRC,
                        Value::Str("https://cdn.discordapp.com/attachments/1/2/v.mp4".to_owned()),
                    )],
                },
                Op::Children { id: 130, ids: vec![131] },
            ],
            // /emojis/ inside profileContentContainer
            vec![
                Op::Create {
                    id: 140,
                    kind: "view".to_owned(),
                    props: vec![(
                        ACCESSIBILITY_ID,
                        Value::Str("profileContentContainer".to_owned()),
                    )],
                },
                Op::Create {
                    id: 141,
                    kind: "lottie".to_owned(),
                    props: vec![
                        (URI, Value::Str("https://cdn.discordapp.com/emojis/1.lottie".to_owned())),
                        (AUTOPLAY, Value::Bool(true)),
                    ],
                },
                Op::Children { id: 140, ids: vec![141] },
            ],
            // /stickers/ inside profileContentContainer
            vec![
                Op::Create {
                    id: 150,
                    kind: "view".to_owned(),
                    props: vec![(
                        ACCESSIBILITY_ID,
                        Value::Str("profileContentContainer".to_owned()),
                    )],
                },
                Op::Create {
                    id: 151,
                    kind: "lottie".to_owned(),
                    props: vec![
                        (URI, Value::Str("https://cdn.discordapp.com/stickers/1.json".to_owned())),
                        (AUTOPLAY, Value::Bool(true)),
                    ],
                },
                Op::Children { id: 150, ids: vec![151] },
            ],
            // typing indicator inside dm-row
            vec![
                Op::Create {
                    id: 160,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("dm-row:160".to_owned()))],
                },
                Op::Create {
                    id: 161,
                    kind: "lottie".to_owned(),
                    props: vec![
                        (ACCESSIBILITY_ID, Value::Str("typing-dots".to_owned())),
                        (URI, Value::Str("res://typing".to_owned())),
                    ],
                },
                Op::Children { id: 160, ids: vec![161] },
            ],
            // spinner inside profile-scroll (non-cosmetic container + unnamed spinner)
            vec![
                Op::Create {
                    id: 170,
                    kind: "scroll".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("profile-scroll".to_owned()))],
                },
                Op::Create {
                    id: 171,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("profile-spinner".to_owned()))],
                },
                Op::Create {
                    id: 172,
                    kind: "vector_anim".to_owned(),
                    props: vec![
                        (FRAME_NAME, Value::Str("Spinner".to_owned())),
                        (AUTOPLAY, Value::Bool(true)),
                    ],
                },
                Op::Children { id: 171, ids: vec![172] },
                Op::Children { id: 170, ids: vec![171] },
            ],
            // voice surfaces (voice-channel + voice-participant with speaking wave)
            vec![
                Op::Create {
                    id: 180,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("voice-channel:180".to_owned()))],
                },
                Op::Create {
                    id: 181,
                    kind: "lottie".to_owned(),
                    props: vec![(
                        URI,
                        Value::Str("https://cdn.discordapp.com/assets/voice_eq.json".to_owned()),
                    )],
                },
                Op::Create {
                    id: 182,
                    kind: "view".to_owned(),
                    props: vec![(
                        ACCESSIBILITY_ID,
                        Value::Str("voice-participant:182".to_owned()),
                    )],
                },
                Op::Create {
                    id: 183,
                    kind: "rive".to_owned(),
                    props: vec![
                        (SRC, Value::Str("res://speaking".to_owned())),
                        (AUTOPLAY, Value::Bool(true)),
                    ],
                },
                Op::Children { id: 180, ids: vec![181] },
                Op::Children { id: 182, ids: vec![183] },
            ],
        ];
        for (idx, ops) in negative_cases.iter().enumerate() {
            UI_TREE.lock().unwrap().clear();
            assert!(
                matches!(super::filter_ops(&batch(ops)), Action::Pass),
                "negative case {idx} must pass untouched"
            );
        }
    }

    #[test]
    fn keeps_profile_content_vectors_rive_widgets_and_real_anim_media_visible() {
        let pass_cases = [
            // Id-less vector_anim with FRAME_NAME/AUTOPLAY directly under profileContentContainer.
            vec![
                Op::Create {
                    id: 1,
                    kind: "view".to_owned(),
                    props: vec![(
                        ACCESSIBILITY_ID,
                        Value::Str("profileContentContainer".to_owned()),
                    )],
                },
                Op::Create {
                    id: 2,
                    kind: "vector_anim".to_owned(),
                    props: vec![
                        (FRAME_NAME, Value::Str("Pulse".to_owned())),
                        (AUTOPLAY, Value::Bool(true)),
                    ],
                },
                Op::Children { id: 1, ids: vec![2] },
            ],
            // Id-less vector_anim with ARTBOARD/STATE_MACHINE/ANIMS directly under profileContentContainer inside profile-widgets.
            vec![
                Op::Create {
                    id: 10,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("profile-widgets".to_owned()))],
                },
                Op::Create {
                    id: 11,
                    kind: "view".to_owned(),
                    props: vec![(
                        ACCESSIBILITY_ID,
                        Value::Str("profileContentContainer".to_owned()),
                    )],
                },
                Op::Create {
                    id: 12,
                    kind: "vector_anim".to_owned(),
                    props: vec![
                        (ARTBOARD, Value::Str("Main".to_owned())),
                        (STATE_MACHINE, Value::Str("State Machine 1".to_owned())),
                        (ANIMS, Value::Arr(vec![Value::Str("idle".to_owned())])),
                        (AUTOPLAY, Value::Bool(true)),
                    ],
                },
                Op::Children { id: 11, ids: vec![12] },
                Op::Children { id: 10, ids: vec![11] },
            ],
            // Rive game widget with only SRC and no game/activity id inside profileContentContainer.
            vec![
                Op::Create {
                    id: 20,
                    kind: "view".to_owned(),
                    props: vec![(
                        ACCESSIBILITY_ID,
                        Value::Str("profileContentContainer".to_owned()),
                    )],
                },
                Op::Create {
                    id: 21,
                    kind: "rive".to_owned(),
                    props: vec![(SRC, Value::Str("res://chess".to_owned()))],
                },
                Op::Children { id: 20, ids: vec![21] },
            ],
            // Rive widgets naming game/activity/spotify/widget stay visible even under profile-widgets.
            vec![
                Op::Create {
                    id: 30,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("profile-widgets".to_owned()))],
                },
                Op::Create {
                    id: 31,
                    kind: "rive".to_owned(),
                    props: vec![(SRC, Value::Str("res://game_board".to_owned()))],
                },
                Op::Create {
                    id: 32,
                    kind: "rive".to_owned(),
                    props: vec![(
                        URI,
                        Value::Str("https://cdn.discordapp.com/assets/spotify_eq.riv".to_owned()),
                    )],
                },
                Op::Create {
                    id: 33,
                    kind: "rive".to_owned(),
                    props: vec![
                        (ARTBOARD, Value::Str("ActivityWidget".to_owned())),
                        (AUTOPLAY, Value::Bool(true)),
                    ],
                },
                Op::Children {
                    id: 30,
                    ids: vec![31, 32, 33],
                },
            ],
            // Opaque Rive with SRC res://opaque.riv and accessibility label "Game" directly under profile-widgets stays visible,
            // as do opaque Rives with generic artboards or widget-labeled wrappers.
            vec![
                Op::Create {
                    id: 80,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("profile-widgets".to_owned()))],
                },
                Op::Create {
                    id: 81,
                    kind: "rive".to_owned(),
                    props: vec![
                        (SRC, Value::Str("res://opaque.riv".to_owned())),
                        (ACCESSIBILITY_LABEL, Value::Str("Game".to_owned())),
                    ],
                },
                Op::Create {
                    id: 82,
                    kind: "rive".to_owned(),
                    props: vec![
                        (SRC, Value::Str("res://opaque.riv".to_owned())),
                        (ARTBOARD, Value::Str("Main".to_owned())),
                        (STATE_MACHINE, Value::Str("State Machine 1".to_owned())),
                        (AUTOPLAY, Value::Bool(true)),
                    ],
                },
                Op::Create {
                    id: 83,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_LABEL, Value::Str("Spotify".to_owned()))],
                },
                Op::Create {
                    id: 84,
                    kind: "rive".to_owned(),
                    props: vec![(AUTOPLAY, Value::Bool(true))],
                },
                Op::Create {
                    id: 85,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_HINT, Value::Str("Open activity widget".to_owned()))],
                },
                Op::Create {
                    id: 86,
                    kind: "vector_anim".to_owned(),
                    props: vec![
                        (FRAME_NAME, Value::Str("Pulse".to_owned())),
                        (AUTOPLAY, Value::Bool(true)),
                    ],
                },
                Op::Children { id: 83, ids: vec![84] },
                Op::Children { id: 85, ids: vec![86] },
                Op::Children {
                    id: 80,
                    ids: vec![81, 82, 83, 85],
                },
            ],
            // Id-less typing/spinner/voice vectors and animations under profile, you, DM, member, and participant surfaces.
            vec![
                Op::Create {
                    id: 40,
                    kind: "scroll".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("profile-scroll".to_owned()))],
                },
                Op::Create {
                    id: 41,
                    kind: "vector_anim".to_owned(),
                    props: vec![
                        (FRAME_NAME, Value::Str("Spinner".to_owned())),
                        (AUTOPLAY, Value::Bool(true)),
                    ],
                },
                Op::Create {
                    id: 42,
                    kind: "vector_anim".to_owned(),
                    props: vec![
                        (ARTBOARD, Value::Str("Main".to_owned())),
                        (STATE_MACHINE, Value::Str("State Machine 1".to_owned())),
                        (AUTOPLAY, Value::Bool(true)),
                    ],
                },
                Op::Create {
                    id: 43,
                    kind: "lottie".to_owned(),
                    props: vec![
                        (
                            URI,
                            Value::Str("https://cdn.discordapp.com/assets/typing_dots.json".to_owned()),
                        ),
                        (AUTOPLAY, Value::Bool(true)),
                    ],
                },
                Op::Children {
                    id: 40,
                    ids: vec![41, 42, 43],
                },
            ],
            vec![
                Op::Create {
                    id: 50,
                    kind: "scroll".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("you-scroll".to_owned()))],
                },
                Op::Create {
                    id: 51,
                    kind: "vector_anim".to_owned(),
                    props: vec![
                        (ANIMS, Value::Arr(vec![Value::Str("pulse".to_owned())])),
                        (FRAME_NAME, Value::Str("TypingDots".to_owned())),
                        (AUTOPLAY, Value::Bool(true)),
                    ],
                },
                Op::Children { id: 50, ids: vec![51] },
            ],
            vec![
                Op::Create {
                    id: 60,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("dm-row:60".to_owned()))],
                },
                Op::Create {
                    id: 61,
                    kind: "image".to_owned(),
                    props: vec![(
                        URI,
                        Value::Str("https://cdn.discordapp.com/avatars/60/a.png".to_owned()),
                    )],
                },
                Op::Create {
                    id: 62,
                    kind: "text".to_owned(),
                    props: vec![
                        (TEXT, Value::Str("Alice".to_owned())),
                        (FONT_SIZE, Value::F64(16.0)),
                        (ELLIPSIZE, Value::Str("tail".to_owned())),
                    ],
                },
                Op::Create {
                    id: 63,
                    kind: "vector_anim".to_owned(),
                    props: vec![
                        (FRAME_NAME, Value::Str("Dots".to_owned())),
                        (AUTOPLAY, Value::Bool(true)),
                    ],
                },
                Op::Children {
                    id: 60,
                    ids: vec![61, 62, 63],
                },
            ],
            vec![
                Op::Create {
                    id: 70,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("member-row:70".to_owned()))],
                },
                Op::Create {
                    id: 71,
                    kind: "vector_anim".to_owned(),
                    props: vec![
                        (STATE_MACHINE, Value::Str("Loader".to_owned())),
                        (AUTOPLAY, Value::Bool(true)),
                    ],
                },
                Op::Create {
                    id: 72,
                    kind: "view".to_owned(),
                    props: vec![(
                        ACCESSIBILITY_ID,
                        Value::Str("voice-participant:72".to_owned()),
                    )],
                },
                Op::Create {
                    id: 73,
                    kind: "vector_anim".to_owned(),
                    props: vec![
                        (FRAME_NAME, Value::Str("Ring".to_owned())),
                        (AUTOPLAY, Value::Bool(true)),
                    ],
                },
                Op::Create {
                    id: 74,
                    kind: "lottie".to_owned(),
                    props: vec![
                        (
                            URI,
                            Value::Str("https://cdn.discordapp.com/assets/voice_wave.json".to_owned()),
                        ),
                        (AUTOPLAY, Value::Bool(true)),
                    ],
                },
                Op::Children { id: 70, ids: vec![71] },
                Op::Children {
                    id: 72,
                    ids: vec![73, 74],
                },
            ],
        ];
        for (idx, ops) in pass_cases.iter().enumerate() {
            assert!(
                matches!(filter_ops(&batch(ops)), Action::Pass),
                "negative profile/widget case {idx} must pass untouched"
            );
        }

        // Mixed card: profileEffectLayer chain hides while sibling vector_anim + Rive widget in profileContentContainer stay visible.
        let mixed_card = batch(&[
            Op::Create {
                id: 100,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("profile-widgets".to_owned()))],
            },
            Op::Create {
                id: 101,
                kind: "view".to_owned(),
                props: vec![(
                    ACCESSIBILITY_ID,
                    Value::Str("profileContentContainer".to_owned()),
                )],
            },
            Op::Create {
                id: 102,
                kind: "view".to_owned(),
                props: vec![(
                    ACCESSIBILITY_ID,
                    Value::Str("profileEffectPreviewContainer".to_owned()),
                )],
            },
            Op::Create {
                id: 103,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("profileEffectLayer".to_owned()))],
            },
            Op::Create {
                id: 104,
                kind: "vector_anim".to_owned(),
                props: vec![
                    (FRAME_NAME, Value::Str("CardEffect".to_owned())),
                    (AUTOPLAY, Value::Bool(true)),
                ],
            },
            Op::Create {
                id: 105,
                kind: "vector_anim".to_owned(),
                props: vec![
                    (FRAME_NAME, Value::Str("Pulse".to_owned())),
                    (AUTOPLAY, Value::Bool(true)),
                ],
            },
            Op::Create {
                id: 106,
                kind: "rive".to_owned(),
                props: vec![(
                    SRC,
                    Value::Str("https://cdn.discordapp.com/assets/chess.riv".to_owned()),
                )],
            },
            Op::Children { id: 103, ids: vec![104] },
            Op::Children { id: 102, ids: vec![103] },
            Op::Children {
                id: 101,
                ids: vec![102, 105, 106],
            },
            Op::Children { id: 100, ids: vec![101] },
        ]);
        let Action::Replace(out_mixed) = filter_ops(&mixed_card) else {
            panic!("expected profileEffectLayer chain in mixed card to hide");
        };
        let ops_mixed = decode_ops(&out_mixed).unwrap();
        for hidden_id in [102, 103, 104] {
            assert!(is_node_hidden(&ops_mixed, hidden_id));
        }
        for keep_id in [100, 101, 105, 106] {
            assert!(!is_node_hidden(&ops_mixed, keep_id));
        }
        assert_eq!(children_of(&ops_mixed, 101), Some(vec![105, 106]));

        // Avatar stack vector_anim decoration still hides, and late-attached unnamed vector wrapper under profile-widgets still hides.
        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        let b1 = batch(&[
            Op::Create {
                id: 200,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("profile-widgets".to_owned()))],
            },
            Op::Create {
                id: 201,
                kind: "view".to_owned(),
                props: vec![],
            },
            Op::Create {
                id: 202,
                kind: "image".to_owned(),
                props: vec![(
                    URI,
                    Value::Str("https://cdn.discordapp.com/avatars/1/a.png".to_owned()),
                )],
            },
            Op::Create {
                id: 203,
                kind: "vector_anim".to_owned(),
                props: vec![
                    (FRAME_NAME, Value::Str("AvatarRing".to_owned())),
                    (AUTOPLAY, Value::Bool(true)),
                ],
            },
            Op::Children {
                id: 201,
                ids: vec![202, 203],
            },
        ]);
        let Action::Replace(out_avatar) = super::filter_ops(&b1) else {
            panic!("expected avatar stack vector_anim decoration to hide");
        };
        let ops_avatar = decode_ops(&out_avatar).unwrap();
        assert!(is_node_hidden(&ops_avatar, 203));
        assert!(!is_node_hidden(&ops_avatar, 201));
        assert!(!is_node_hidden(&ops_avatar, 202));
        assert_eq!(children_of(&ops_avatar, 201), Some(vec![202]));

        let b2 = batch(&[
            Op::Create {
                id: 204,
                kind: "view".to_owned(),
                props: vec![],
            },
            Op::Create {
                id: 205,
                kind: "vector_anim".to_owned(),
                props: vec![
                    (VIEW_MODEL_INSTANCE, Value::Str("ProfileFrameLayer".to_owned())),
                    (AUTOPLAY, Value::Bool(true)),
                ],
            },
            Op::Children {
                id: 204,
                ids: vec![205],
            },
            Op::Children {
                id: 200,
                ids: vec![204],
            },
        ]);
        let Action::Replace(out_late) = super::filter_ops(&b2) else {
            panic!("expected late-attached vector wrapper under profile-widgets to hide");
        };
        let ops_late = decode_ops(&out_late).unwrap();
        assert!(is_node_hidden(&ops_late, 204));
        assert!(is_node_hidden(&ops_late, 205));
        assert_eq!(children_of(&ops_late, 200), Some(vec![]));

        // A widget can carry either an effect or an opaque Rive animation.
        // Only the two effects with frame/effect evidence should hide.
        UI_TREE.lock().unwrap().clear();
        let direct_effects_and_opaque_game = batch(&[
            Op::Create {
                id: 300,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("profile-widgets".to_owned()))],
            },
            Op::Create {
                id: 301,
                kind: "rive".to_owned(),
                props: vec![
                    (SRC, Value::Str("res://opaque.riv".to_owned())),
                    (ACCESSIBILITY_LABEL, Value::Str("Game".to_owned())),
                ],
            },
            Op::Create {
                id: 302,
                kind: "vector_anim".to_owned(),
                props: vec![
                    (FRAME_NAME, Value::Str("CardFrame".to_owned())),
                    (AUTOPLAY, Value::Bool(true)),
                ],
            },
            Op::Create {
                id: 303,
                kind: "rive".to_owned(),
                props: vec![(AUTOPLAY, Value::Bool(true)), (LOOP, Value::Bool(true))],
            },
            Op::Create {
                id: 304,
                kind: "rive".to_owned(),
                props: vec![
                    (SRC, Value::Str("res://card_effect.riv".to_owned())),
                    (ARTBOARD, Value::Str("Main".to_owned())),
                ],
            },
            Op::Children {
                id: 300,
                ids: vec![301, 302, 303, 304],
            },
        ]);
        let Action::Replace(out_direct_fx) = super::filter_ops(&direct_effects_and_opaque_game)
        else {
            panic!("expected direct effects under profile-widgets to hide");
        };
        let ops_direct_fx = decode_ops(&out_direct_fx).unwrap();
        for hidden_id in [302, 304] {
            assert!(
                is_node_hidden(&ops_direct_fx, hidden_id),
                "expected direct profile-widgets effect {hidden_id} hidden"
            );
        }
        assert!(!is_node_hidden(&ops_direct_fx, 300));
        assert!(!is_node_hidden(&ops_direct_fx, 301));
        assert!(!is_node_hidden(&ops_direct_fx, 303));
        assert_eq!(children_of(&ops_direct_fx, 300), Some(vec![301, 303]));
    }

    #[test]
    fn keeps_short_username_in_unnamed_pill_styled_header_row_while_hiding_tag_icon() {
        let header_rows = batch(&[
            // Unnamed pill-styled header row (background + border + radius) inside user-profile-popout.
            Op::Create {
                id: 1,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("user-profile-popout".to_owned()))],
            },
            Op::Create {
                id: 2,
                kind: "view".to_owned(),
                props: vec![
                    (BACKGROUND, Value::I32(0x22ffffff)),
                    (BORDER_WIDTH, Value::F64(1.0)),
                    (RADIUS, Value::F64(6.0)),
                ],
            },
            Op::Create {
                id: 3,
                kind: "text".to_owned(),
                props: vec![
                    (TEXT, Value::Str("Max".to_owned())),
                    (FONT_SIZE, Value::F64(16.0)),
                    (ELLIPSIZE, Value::Str("tail".to_owned())),
                    (FLEX, Value::F64(1.0)),
                    (SHRINK, Value::Bool(true)),
                ],
            },
            Op::Create {
                id: 4,
                kind: "image".to_owned(),
                props: clan_badge_props("TagIcon"),
            },
            // Border + radius only unnamed pill-styled header row inside member-row with 6-char username.
            Op::Create {
                id: 10,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("member-row:10".to_owned()))],
            },
            Op::Create {
                id: 11,
                kind: "view".to_owned(),
                props: vec![
                    (BORDER_WIDTH, Value::F64(1.0)),
                    (RADIUS, Value::F64(8.0)),
                ],
            },
            Op::Create {
                id: 12,
                kind: "text".to_owned(),
                props: vec![
                    (TEXT, Value::Str("Sophie".to_owned())),
                    (FONT_SIZE, Value::F64(14.0)),
                    (ELLIPSIZE, Value::Str("tail".to_owned())),
                    (SHRINK, Value::Bool(true)),
                ],
            },
            Op::Create {
                id: 13,
                kind: "image".to_owned(),
                props: clan_badge_props("TagIcon"),
            },
            // Unnamed pill-styled header row wrapping the short username in a View + direct TagIcon.
            Op::Create {
                id: 20,
                kind: "view".to_owned(),
                props: vec![
                    (BACKGROUND, Value::I32(0x11ffffff)),
                    (RADIUS, Value::F64(4.0)),
                ],
            },
            Op::Create {
                id: 21,
                kind: "view".to_owned(),
                props: vec![],
            },
            Op::Create {
                id: 22,
                kind: "text".to_owned(),
                props: vec![
                    (TEXT, Value::Str("Bo".to_owned())),
                    (FONT_SIZE, Value::F64(16.0)),
                    (ELLIPSIZE, Value::Str("tail".to_owned())),
                ],
            },
            Op::Create {
                id: 23,
                kind: "image".to_owned(),
                props: clan_badge_props("TagIcon"),
            },
            Op::Children { id: 2, ids: vec![3, 4] },
            Op::Children { id: 21, ids: vec![22] },
            Op::Children { id: 20, ids: vec![21, 23] },
            Op::Children { id: 1, ids: vec![2, 20] },
            Op::Children { id: 11, ids: vec![12, 13] },
            Op::Children { id: 10, ids: vec![11] },
        ]);

        let Action::Replace(out) = filter_ops(&header_rows) else {
            panic!("expected direct TagIcon inside unnamed pill-styled header rows to hide");
        };
        let ops = decode_ops(&out).unwrap();
        for icon_id in [4, 13, 23] {
            assert!(is_node_hidden(&ops, icon_id), "expected TagIcon {icon_id} hidden");
        }
        for keep_id in [1, 2, 3, 10, 11, 12, 20, 21, 22] {
            assert!(!is_node_hidden(&ops, keep_id), "expected username/row {keep_id} visible");
        }
        assert_eq!(children_of(&ops, 2), Some(vec![3]));
        assert_eq!(children_of(&ops, 11), Some(vec![12]));
        assert_eq!(children_of(&ops, 20), Some(vec![21]));
    }

    #[test]
    fn keeps_non_server_tag_group_ids_visible_while_hiding_profile_popout_tags() {
        let with_id = |id: &str| vec![(ACCESSIBILITY_ID, Value::Str(id.to_owned()))];
        for id in [
            "BotTag",
            "BotTagText",
            "BotTagIcon",
            "BotTagGraphic",
            "BotTagContainer",
            "bot-tag",
            "GifTag",
            "GifTagText",
            "GifTagIcon",
            "GifTagGraphic",
            "GifTagContainer",
            "gif-tag",
            "GameTag",
            "GameTagText",
            "GameTagIcon",
            "GameTagGraphic",
            "GameTagContainer",
            "game-tag",
            "PayPalVerifiedTag",
            "PayPalVerifiedTagText",
            "PayPalVerifiedTagIcon",
            "PayPalVerifiedTagGraphic",
            "PayPalVerifiedTagContainer",
            "paypal-verified-tag",
            "StreamQualityTag",
            "StreamQualityTagText",
            "StreamQualityTagIcon",
            "StreamQualityTagGraphic",
            "StreamQualityTagContainer",
            "stream-quality-tag",
            "video-quality-tag-text",
            "quality-tag-container",
            "hd-tag-text",
            "TagText",
            "TagIcon",
            "TagGraphic",
            "TagContainer",
        ] {
            assert!(!matches_server_tag(&with_id(id)), "non-server tag id matched: {id}");
        }

        // Negative tree cases: BotTag, GifTag, GameTag, PayPalVerifiedTag, stream-quality tags
        // (both direct ids and wrapping TagContainer/TagIcon/TagGraphic/TagText) remain visible,
        // even inside profile/member/DM/voice surfaces or standalone.
        let negative_trees = [
            // BotTag inside profile-header + member-row wrapping TagGroup
            vec![
                Op::Create {
                    id: 1,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("user-profile-popout".to_owned()))],
                },
                Op::Create {
                    id: 2,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("profile-header".to_owned()))],
                },
                Op::Create {
                    id: 3,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("BotTag".to_owned()))],
                },
                Op::Create {
                    id: 4,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("TagContainer".to_owned()))],
                },
                Op::Create {
                    id: 5,
                    kind: "image".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("TagIcon".to_owned()))],
                },
                Op::Create {
                    id: 6,
                    kind: "text".to_owned(),
                    props: vec![
                        (ACCESSIBILITY_ID, Value::Str("TagText".to_owned())),
                        (TEXT, Value::Str("APP".to_owned())),
                    ],
                },
                Op::Create {
                    id: 7,
                    kind: "text".to_owned(),
                    props: vec![
                        (ACCESSIBILITY_ID, Value::Str("BotTagText".to_owned())),
                        (TEXT, Value::Str("BOT".to_owned())),
                    ],
                },
                Op::Children { id: 4, ids: vec![5, 6] },
                Op::Children { id: 3, ids: vec![4] },
                Op::Children { id: 2, ids: vec![3, 7] },
                Op::Children { id: 1, ids: vec![2] },
            ],
            // GifTag standalone & wrapping TagContainer/TagText
            vec![
                Op::Create {
                    id: 10,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("GifTag".to_owned()))],
                },
                Op::Create {
                    id: 11,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("TagContainer".to_owned()))],
                },
                Op::Create {
                    id: 12,
                    kind: "text".to_owned(),
                    props: vec![
                        (ACCESSIBILITY_ID, Value::Str("TagText".to_owned())),
                        (TEXT, Value::Str("GIF".to_owned())),
                    ],
                },
                Op::Create {
                    id: 13,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("GifTagContainer".to_owned()))],
                },
                Op::Children { id: 11, ids: vec![12] },
                Op::Children { id: 10, ids: vec![11, 13] },
            ],
            // GameTag inside profile-widgets & standalone
            vec![
                Op::Create {
                    id: 20,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("user-profile-popout".to_owned()))],
                },
                Op::Create {
                    id: 21,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("profile-widgets".to_owned()))],
                },
                Op::Create {
                    id: 22,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("GameTag".to_owned()))],
                },
                Op::Create {
                    id: 23,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("TagContainer".to_owned()))],
                },
                Op::Create {
                    id: 24,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("TagGraphic".to_owned()))],
                },
                Op::Create {
                    id: 25,
                    kind: "text".to_owned(),
                    props: vec![
                        (ACCESSIBILITY_ID, Value::Str("TagText".to_owned())),
                        (TEXT, Value::Str("RPG".to_owned())),
                    ],
                },
                Op::Create {
                    id: 26,
                    kind: "text".to_owned(),
                    props: vec![
                        (ACCESSIBILITY_ID, Value::Str("GameTagText".to_owned())),
                        (TEXT, Value::Str("LIVE".to_owned())),
                    ],
                },
                Op::Children { id: 23, ids: vec![24, 25] },
                Op::Children { id: 22, ids: vec![23] },
                Op::Children { id: 21, ids: vec![22, 26] },
                Op::Children { id: 20, ids: vec![21] },
            ],
            // PayPalVerifiedTag inside profile & standalone
            vec![
                Op::Create {
                    id: 30,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("user-profile-popout".to_owned()))],
                },
                Op::Create {
                    id: 31,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("PayPalVerifiedTag".to_owned()))],
                },
                Op::Create {
                    id: 32,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("TagContainer".to_owned()))],
                },
                Op::Create {
                    id: 33,
                    kind: "image".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("TagIcon".to_owned()))],
                },
                Op::Create {
                    id: 34,
                    kind: "text".to_owned(),
                    props: vec![
                        (ACCESSIBILITY_ID, Value::Str("TagText".to_owned())),
                        (TEXT, Value::Str("PayPal".to_owned())),
                    ],
                },
                Op::Create {
                    id: 35,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("PayPalVerifiedTagContainer".to_owned()))],
                },
                Op::Children { id: 32, ids: vec![33, 34] },
                Op::Children { id: 31, ids: vec![32] },
                Op::Children { id: 30, ids: vec![31, 35] },
            ],
            // StreamQualityTag inside voice-participant and stream tile
            vec![
                Op::Create {
                    id: 40,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("voice-participant:40".to_owned()))],
                },
                Op::Create {
                    id: 41,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("StreamQualityTag".to_owned()))],
                },
                Op::Create {
                    id: 42,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("TagContainer".to_owned()))],
                },
                Op::Create {
                    id: 43,
                    kind: "image".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("TagIcon".to_owned()))],
                },
                Op::Create {
                    id: 44,
                    kind: "text".to_owned(),
                    props: vec![
                        (ACCESSIBILITY_ID, Value::Str("TagText".to_owned())),
                        (TEXT, Value::Str("1080p".to_owned())),
                    ],
                },
                Op::Create {
                    id: 45,
                    kind: "text".to_owned(),
                    props: vec![
                        (ACCESSIBILITY_ID, Value::Str("StreamQualityTagText".to_owned())),
                        (TEXT, Value::Str("60FPS".to_owned())),
                    ],
                },
                Op::Children { id: 42, ids: vec![43, 44] },
                Op::Children { id: 41, ids: vec![42] },
                Op::Children { id: 40, ids: vec![41, 45] },
            ],
            // Wrapper carrying only accessibility label "Bot" and bare TagText/TagIcon inside user-profile-popout/profile-header stays visible.
            vec![
                Op::Create {
                    id: 50,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("user-profile-popout".to_owned()))],
                },
                Op::Create {
                    id: 51,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("profile-header".to_owned()))],
                },
                Op::Create {
                    id: 52,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_LABEL, Value::Str("Bot".to_owned()))],
                },
                Op::Create {
                    id: 53,
                    kind: "image".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("TagIcon".to_owned()))],
                },
                Op::Create {
                    id: 54,
                    kind: "text".to_owned(),
                    props: vec![
                        (ACCESSIBILITY_ID, Value::Str("TagText".to_owned())),
                        (TEXT, Value::Str("APP".to_owned())),
                    ],
                },
                Op::Children { id: 52, ids: vec![53, 54] },
                Op::Children { id: 51, ids: vec![52] },
                Op::Children { id: 50, ids: vec![51] },
            ],
            // TagContainer wrapping TagIcon + TagText("BOT") directly in profile-header without wrapper label stays visible.
            vec![
                Op::Create {
                    id: 60,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("profile-header".to_owned()))],
                },
                Op::Create {
                    id: 61,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("TagContainer".to_owned()))],
                },
                Op::Create {
                    id: 62,
                    kind: "image".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("TagIcon".to_owned()))],
                },
                Op::Create {
                    id: 63,
                    kind: "text".to_owned(),
                    props: vec![
                        (ACCESSIBILITY_ID, Value::Str("TagText".to_owned())),
                        (TEXT, Value::Str("BOT".to_owned())),
                    ],
                },
                Op::Children { id: 61, ids: vec![62, 63] },
                Op::Children { id: 60, ids: vec![61] },
            ],
            // Label, hint, tap-label and text non-server tag vetos inside member-row, dm-row and profile-header stay visible.
            vec![
                Op::Create {
                    id: 70,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("member-row:70".to_owned()))],
                },
                Op::Create {
                    id: 71,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_HINT, Value::Str("PayPal Verified".to_owned()))],
                },
                Op::Create {
                    id: 72,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("TagContainer".to_owned()))],
                },
                Op::Create {
                    id: 73,
                    kind: "image".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("TagIcon".to_owned()))],
                },
                Op::Create {
                    id: 74,
                    kind: "text".to_owned(),
                    props: vec![
                        (ACCESSIBILITY_ID, Value::Str("TagText".to_owned())),
                        (TEXT, Value::Str("OK".to_owned())),
                    ],
                },
                Op::Create {
                    id: 75,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("dm-row:75".to_owned()))],
                },
                Op::Create {
                    id: 76,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_TAP_LABEL, Value::Str("View game details".to_owned()))],
                },
                Op::Create {
                    id: 77,
                    kind: "view".to_owned(),
                    props: vec![(ACCESSIBILITY_ID, Value::Str("TagContainer".to_owned()))],
                },
                Op::Create {
                    id: 78,
                    kind: "text".to_owned(),
                    props: vec![
                        (ACCESSIBILITY_ID, Value::Str("TagText".to_owned())),
                        (TEXT, Value::Str("RPG".to_owned())),
                    ],
                },
                Op::Children { id: 72, ids: vec![73, 74] },
                Op::Children { id: 71, ids: vec![72] },
                Op::Children { id: 70, ids: vec![71] },
                Op::Children { id: 77, ids: vec![78] },
                Op::Children { id: 76, ids: vec![77] },
                Op::Children { id: 75, ids: vec![76] },
            ],
        ];
        for (idx, ops) in negative_trees.iter().enumerate() {
            assert!(
                matches!(filter_ops(&batch(ops)), Action::Pass),
                "non-server TagGroup negative tree {idx} must pass untouched"
            );
        }

        // Mixed profile-header: "Bot" wrapper with bare TagIcon/TagText stays visible while sibling server tag hides.
        let mixed_popout = batch(&[
            Op::Create {
                id: 80,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("user-profile-popout".to_owned()))],
            },
            Op::Create {
                id: 81,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("profile-header".to_owned()))],
            },
            Op::Create {
                id: 82,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_LABEL, Value::Str("Bot".to_owned()))],
            },
            Op::Create {
                id: 83,
                kind: "image".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("TagIcon".to_owned()))],
            },
            Op::Create {
                id: 84,
                kind: "text".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("TagText".to_owned())),
                    (TEXT, Value::Str("APP".to_owned())),
                ],
            },
            Op::Create {
                id: 85,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("TagContainer".to_owned()))],
            },
            Op::Create {
                id: 86,
                kind: "image".to_owned(),
                props: clan_badge_props("TagIcon"),
            },
            Op::Create {
                id: 87,
                kind: "text".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("TagText".to_owned())),
                    (TEXT, Value::Str("CAT".to_owned())),
                ],
            },
            Op::Children { id: 82, ids: vec![83, 84] },
            Op::Children { id: 85, ids: vec![86, 87] },
            Op::Children { id: 81, ids: vec![82, 85] },
            Op::Children { id: 80, ids: vec![81] },
        ]);
        let Action::Replace(out_mixed) = filter_ops(&mixed_popout) else {
            panic!("expected sibling server tag in profile-header to hide");
        };
        let ops_mixed = decode_ops(&out_mixed).unwrap();
        for keep_id in [80, 81, 82, 83, 84] {
            assert!(!is_node_hidden(&ops_mixed, keep_id), "expected bot tag node {keep_id} visible");
        }
        for hide_id in [85, 86, 87] {
            assert!(is_node_hidden(&ops_mixed, hide_id), "expected sibling server tag {hide_id} hidden");
        }
        assert_eq!(children_of(&ops_mixed, 81), Some(vec![82]));

        // Cover every non-server label/hint/tap-label/text veto term and ensure normal labels stay unaffected.
        for label in [
            "bot",
            "gif",
            "game",
            "paypal",
            "verified",
            "stream quality",
            "resolution",
            "bitrate",
            "fps",
            "60fps",
            "codec",
            "HD",
            "UHD",
            "FHD",
            "4K",
            "8K",
            "HDR",
            "SDR",
            "1080p",
            "720p",
            "1440p",
        ] {
            for key in [ACCESSIBILITY_LABEL, ACCESSIBILITY_HINT, ACCESSIBILITY_TAP_LABEL, TEXT] {
                let veto_tree = batch(&[
                    Op::Create {
                        id: 90,
                        kind: "view".to_owned(),
                        props: vec![(ACCESSIBILITY_ID, Value::Str("profile-header".to_owned()))],
                    },
                    Op::Create {
                        id: 91,
                        kind: "view".to_owned(),
                        props: vec![(key, Value::Str(label.to_owned()))],
                    },
                    Op::Create {
                        id: 92,
                        kind: "view".to_owned(),
                        props: vec![(ACCESSIBILITY_ID, Value::Str("TagContainer".to_owned()))],
                    },
                    Op::Create {
                        id: 93,
                        kind: "image".to_owned(),
                        props: vec![(ACCESSIBILITY_ID, Value::Str("TagIcon".to_owned()))],
                    },
                    Op::Create {
                        id: 94,
                        kind: "text".to_owned(),
                        props: vec![
                            (ACCESSIBILITY_ID, Value::Str("TagText".to_owned())),
                            (TEXT, Value::Str("TAG".to_owned())),
                        ],
                    },
                    Op::Children { id: 92, ids: vec![93, 94] },
                    Op::Children { id: 91, ids: vec![92] },
                    Op::Children { id: 90, ids: vec![91] },
                ]);
                assert!(
                    matches!(filter_ops(&veto_tree), Action::Pass),
                    "expected non-server veto for key {key} label {label:?} to keep bare Tag* visible"
                );
            }
        }
        assert!(!is_non_server_tag_label_str("Al, Online"));
        assert!(!is_non_server_tag_label_str("Live stream"));
        assert!(!is_non_server_tag_label_str("Shadow"));
        assert!(!is_non_server_tag_label_str("Robot"));
        assert!(!is_non_server_tag_label_str("Gift"));

        // Positive case: profile pop-out TagText, TagIcon, TagGraphic and TagContainer still hide.
        let popout_bare_tags = batch(&[
            Op::Create {
                id: 100,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("user-profile-popout".to_owned()))],
            },
            Op::Create {
                id: 101,
                kind: "text".to_owned(),
                props: vec![
                    (TEXT, Value::Str("Al".to_owned())),
                    (FONT_SIZE, Value::F64(16.0)),
                    (ELLIPSIZE, Value::Str("tail".to_owned())),
                ],
            },
            Op::Create {
                id: 102,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("TagContainer".to_owned()))],
            },
            Op::Create {
                id: 103,
                kind: "image".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("TagIcon".to_owned()))],
            },
            Op::Create {
                id: 104,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("TagGraphic".to_owned()))],
            },
            Op::Create {
                id: 105,
                kind: "image".to_owned(),
                props: vec![(URI, Value::Str(TEST_CLAN_BADGE.to_owned()))],
            },
            Op::Create {
                id: 106,
                kind: "text".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("TagText".to_owned())),
                    (TEXT, Value::Str("CAT".to_owned())),
                    (FONT_SIZE, Value::F64(14.0)),
                ],
            },
            Op::Children { id: 104, ids: vec![105] },
            Op::Children { id: 102, ids: vec![103, 104, 106] },
            Op::Children { id: 100, ids: vec![101, 102] },
        ]);
        let Action::Replace(out) = filter_ops(&popout_bare_tags) else {
            panic!("expected profile pop-out TagContainer/TagIcon/TagGraphic/TagText to hide");
        };
        let ops = decode_ops(&out).unwrap();
        for id in [102, 103, 104, 105, 106] {
            assert!(is_node_hidden(&ops, id), "expected popout tag node {id} hidden");
        }
        assert!(!is_node_hidden(&ops, 100));
        assert!(!is_node_hidden(&ops, 101));
        assert_eq!(children_of(&ops, 100), Some(vec![101]));

        // A profile pop-out can contain other chips. With no badge, tag
        // label or guild ID, the bare parts must all stay visible.
        let popout_direct = batch(&[
            Op::Create {
                id: 110,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("profile-popout".to_owned()))],
            },
            Op::Create {
                id: 111,
                kind: "text".to_owned(),
                props: vec![
                    (TEXT, Value::Str("Ada".to_owned())),
                    (FONT_SIZE, Value::F64(16.0)),
                    (ELLIPSIZE, Value::Str("tail".to_owned())),
                ],
            },
            Op::Create {
                id: 112,
                kind: "text".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("TagText".to_owned())),
                    (TEXT, Value::Str("TAG".to_owned())),
                ],
            },
            Op::Create {
                id: 113,
                kind: "image".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("TagIcon".to_owned()))],
            },
            Op::Create {
                id: 114,
                kind: "image".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("TagGraphic".to_owned()))],
            },
            Op::Create {
                id: 115,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("TagContainer".to_owned()))],
            },
            Op::Children {
                id: 110,
                ids: vec![111, 112, 113, 114, 115],
            },
        ]);
        assert!(matches!(filter_ops(&popout_direct), Action::Pass));
    }
}
