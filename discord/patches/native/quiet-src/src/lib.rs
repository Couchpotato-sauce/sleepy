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
    collections::{HashMap, HashSet, VecDeque},
    io::Read,
    sync::{
        LazyLock, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering},
    },
    time::Instant,
};

use hook::{info, registry::Action, warn};

// UI-op prop ids checked against the current mobile prop table (1,040 entries).
const ACCESSIBILITY_HIDDEN: u16 = 7;
const ACCESSIBILITY_HINT: u16 = 8;
const ACCESSIBILITY_ID: u16 = 9;
const ACCESSIBILITY_LABEL: u16 = 11;
const ACCESSIBILITY_TAP_LABEL: u16 = 14;
const ACCESSIBILITY_TEXT: u16 = 15;
const ACTIVE_HIDDEN: u16 = 39;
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
const FONT_SIZE: u16 = 207;
const FRAME_NAME: u16 = 211;
#[cfg(test)]
const GAP: u16 = 220;
const GONE: u16 = 224;
const HEIGHT: u16 = 235;
const HIDDEN: u16 = 236;
const ICON: u16 = 245;
const ID_PROP: u16 = 246;
const IMAGE: u16 = 249;
const IMAGE_POOL: u16 = 250;
const LOOP: u16 = 284;
const LOOPING: u16 = 285;
#[cfg(test)]
const MARGIN: u16 = 287;
const MUTED: u16 = 312;
const ON: u16 = 320;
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
// Leyline s7/r7 binds a view to the Motion overlay separately from
// the slot that positions it. Either end can arrive without a text id.
const PORTAL_KEY: u16 = 736;
const PORTAL_SLOT: u16 = 737;
const LEADING_ICON: u16 = 748;
const CAMERA_ZOOM_SLOT: u16 = 756;
const SHARED_PRESENTER: u16 = 907;
const SURFACE_VIEW: u16 = 977;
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

/// Splits a list setting into snowflake ids. Anything shorter than 15 digits
/// is not a Discord id, so a stray number in the text is ignored.
fn ids(text: &str) -> HashSet<String> {
    text.split(|c: char| !c.is_ascii_digit())
        .filter(|id| id.len() >= 15)
        .map(str::to_owned)
        .collect()
}

/// Reads `quiet.json` using `serde_json::Value` (already compiled for gateway
/// filtering) so startup config avoids a separate derive-generated visitor.
/// Missing keys keep defaults, so the file can grow without a migration.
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
        let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(&text)
        else {
            return defaults;
        };
        let flag = |key: &str, default: bool| {
            map.get(key)
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(default)
        };
        let list = |key: &str| {
            map.get(key)
                .and_then(serde_json::Value::as_str)
                .map_or_else(HashSet::new, ids)
        };
        return Config {
            declutter_ui: flag("declutterUi", defaults.declutter_ui),
            block_analytics: flag("blockAnalytics", defaults.block_analytics),
            no_haptics: flag("noHaptics", defaults.no_haptics),
            hide_pending_counts: flag("hidePendingCounts", defaults.hide_pending_counts),
            silent_typing: flag("silentTyping", defaults.silent_typing),
            hide_server_tags: flag("hideServerTags", defaults.hide_server_tags),
            hide_profile_decorations: flag(
                "hideProfileDecorations",
                defaults.hide_profile_decorations,
            ),
            server_boost: flag("serverBoost", defaults.server_boost),
            clear_urls: flag("clearUrls", defaults.clear_urls),
            silenced: list("silenceUsers"),
            blocked_stickers: list("blockStickers"),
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
    hook::jni::set_sink(sink);
    hook::jni::set_ops_error_hook(on_java_ops_error);
    hook::jni::listen(hook::jni::OPS, 1);
    hook::jni::listen(hook::jni::INVOKE, 1);
    hook::jni::attach();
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

/// Java's UIManager resets its view cache and enters its error state when
/// applyOps throws. Clear the mirror so Rust cannot keep rewriting a tree the
/// host has already abandoned.
fn on_java_ops_error() {
    UI_FILTER_OFF.store(true, Ordering::Release);
    reset_sleepy_row();
    if let Ok(mut tree) = UI_TREE.lock() {
        tree.clear();
    }
    warn!("quiet: Java applyOps failed; UI filtering off");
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

#[cfg(test)]
fn has(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || haystack.len() < needle.len() {
        return false;
    }
    memchr::memmem::find(haystack, needle).is_some()
}

pub(crate) fn has_ignore_ascii_case(haystack: &[u8], needle: &[u8]) -> bool {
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
        let at = if lower == upper {
            memchr::memchr(lower, &haystack[start..])
        } else {
            memchr::memchr2(lower, upper, &haystack[start..])
        };
        let Some(at) = at else {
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
    if frame.len() < 4 {
        return Action::Pass;
    }
    let cfg = CONFIG.get();
    let block_analytics = cfg.is_none_or(|config| config.block_analytics);
    let silent_typing = cfg.is_some_and(|config| config.silent_typing);
    // Every API path needle starts with '/'. Skip Discord API detection and
    // all path scans on binary/non-path host calls that have no slash.
    if memchr::memchr(b'/', frame).is_some()
        && (has_ignore_ascii_case(frame, b"discord.com") || has_ignore_ascii_case(frame, b"/api/"))
    {
        if silent_typing && has_ignore_ascii_case(frame, b"/typing") {
            info!("quiet: blocked /typing");
            return Action::Drop;
        }
        if !block_analytics {
            return Action::Pass;
        }
        // Every path that exists to sell, upsell, track or promote something.
        // The settings, profile and message endpoints are deliberately absent.
        // Deduplicated and packed into one byte slice to avoid pointer tables.
        const API_NEEDLES: &[u8] = b"\
/science\n\
/scienc0\n\
/analytics\n\
/affinit\n\
/metrics\n\
/telemetry\n\
/beaker\n\
/reporting\n\
/attribution\n\
/sentry\n\
/crash-report\n\
/external-reports\n\
/debug/temporal\n\
/connections/contacts\n\
/connections/spotify\n\
/debug-logs\n\
/error-reporting-proxy\n\
/activities/statistics\n\
/users/@me/survey\n\
/users/@me/embedded-survey\n\
/ads/\n\
/quests\n\
/quest-home\n\
/collectibles\n\
/claim-premium-collectibles\n\
/valid-collectibles\n\
/orbs\n\
/wishlist\n\
/premium\n\
/billing\n\
/perks\n\
/reward\n\
/promotion\n\
/bogo-promotions\n\
/outbound-promotions\n\
/partner-perks\n\
/program-rewards\n\
/tenure-reward\n\
/claim-reward\n\
/creator-monetization\n\
/entitlement\n\
/content-inventory\n\
/guild-role-subscription\n\
/guild_role_subscriptions\n\
/role-subscriptions\n\
/skus\n\
/authorize-payment\n\
/app-store-consent\n\
/reactivation-offers\n\
/activate-perk\n\
/google-play/\n\
/user-offer\n\
/referral\n\
/nitro\n\
/trial\n\
/upsell\n\
/virtual-currency\n\
/virtual_currency\n\
/iap\n\
/boost\n\
/applied-boosts\n\
/powerups\n\
/guild_boosting\n\
/track\n\
/shop\n\
/game-shop\n\
/gift\n\
/store\n\
/subscription\n\
/purchase\n\
/checkout\n\
/payment";
        for needle in API_NEEDLES.split(|&b| b == b'\n') {
            if has_ignore_ascii_case(frame, needle) {
                info!(
                    "quiet: blocked {}",
                    std::str::from_utf8(needle).unwrap_or("API path")
                );
                return Action::Drop;
            }
        }
    }
    if !block_analytics {
        return Action::Pass;
    }
    const HOSTS_DOTLESS: &[u8] = b"\
appsflyer\n\
dc-telemetry\n\
firebaselogging\n\
firebasecrashlytics\n\
amplitude\n\
phoenix-external-reports";
    for host in HOSTS_DOTLESS.split(|&b| b == b'\n') {
        if has_ignore_ascii_case(frame, host) {
            info!(
                "quiet: blocked host {}",
                std::str::from_utf8(host).unwrap_or("tracker")
            );
            return Action::Drop;
        }
    }
    if memchr::memchr(b'.', frame).is_none() {
        return Action::Pass;
    }
    // Push notification registration fetches Firebase Installations and
    // Remote Config. Blocking either host breaks FCM token registration, so
    // both stay absent from this table.
    const HOSTS_DOTTED: &[u8] = b"\
app.adjust.com\n\
api.spotify.com\n\
braintreegateway.com\n\
dealer.spotify.com\n\
onelink.me\n\
crashlytics.com\n\
app-measurement.com\n\
google-analytics.com\n\
googletagmanager.com\n\
doubleclick.net\n\
googlesyndication.com\n\
sentry.io\n\
sentry-cdn.com\n\
litix.io\n\
segment.io\n\
qualtrics.com\n\
datadog.discord.tools\n\
phoenix-errmon.vibeyard.tools\n\
stats.paypal.com\n\
c.paypal.com\n\
paypal.com/xoplatform/logger\n\
bugsnag.com\n\
rollbar.com\n\
instabug.com\n\
embrace.io\n\
newrelic.com\n\
mixpanel.com\n\
hotjar.com\n\
fullstory.com\n\
smartlook.com\n\
heap.io\n\
braze.com\n\
iterable.com\n\
airship.com\n\
leanplum.com\n\
clevertap.com\n\
moengage.com\n\
singular.net\n\
kochava.com\n\
branch.io\n\
tenjin.io\n\
conviva.com\n\
mux.com\n\
quantserve.com\n\
scorecardresearch.com";
    for host in HOSTS_DOTTED.split(|&b| b == b'\n') {
        if has_ignore_ascii_case(frame, host) {
            info!(
                "quiet: blocked host {}",
                std::str::from_utf8(host).unwrap_or("tracker")
            );
            return Action::Drop;
        }
    }
    Action::Pass
}

// ---------------------------------------------------------------------------
// UI ops: decoder, promotion matcher and encoder
// ---------------------------------------------------------------------------

#[cfg_attr(test, derive(Clone, Debug))]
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

#[cfg_attr(test, derive(Clone, Debug))]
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
    // The current build's qc/hd and modules/gq call this "handedOn". RecyclerView
    // receives a subset of rows. The edit base and parents do not change.
    ChildSubset {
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
    // Current modules/wp.smali revives an exiting view and its subtree.
    NodeOp11 { id: i32 },
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
    depth: usize,
    values: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            at: 0,
            depth: 0,
            values: 0,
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
        const MAX_VALUES: usize = 250_000;
        if self.values >= MAX_VALUES {
            return Err("ui-op value budget exceeded");
        }
        self.values += 1;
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
        if ops.len() > MAX_MIRROR_OPS {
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
            12 => {
                let id = r.i32()?;
                let n = r.i32()?;
                if !(0..=MAX_TRACKED_NODES as i32).contains(&n) {
                    return Err("bad child subset count");
                }
                let mut ids = Vec::with_capacity((n as usize).min(r.remaining() / 4));
                for _ in 0..n {
                    ids.push(r.i32()?);
                }
                Op::ChildSubset { id, ids }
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
            Op::ChildSubset { id, ids } => {
                w_u8(&mut out, 12);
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
// Large transitions can still carry edits against a shortened host list.
// Bound decoding separately from the more expensive cosmetic tree walk.
const MAX_MIRROR_OPS: usize = 16_384;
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
    Video,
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
            // The mobile leyline/vc maps "video" to voice/l6 (call video) and
            // "maskedVideo" to uh/f (decorative masked ExoPlayer playback).
            "video" => Self::Video,
            "maskedVideo" | "player" => Self::MediaAnim,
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

#[derive(Default)]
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
    layout: GuestLayout,
    host_hidden: bool,
    // One bit per playback override still outstanding on Android.
    anim_stopped: u16,
    layout_collapse: bool,
    stripped: Vec<(u16, Value)>,
    is_pressable: bool,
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
    // The paths to the window and the subtrees rooted at call surfaces.
    // A sibling of an ancestor is deliberately outside this set.
    call_paths: HashSet<i32>,
    // The active non-zero overlay/window root promoted by Op::Root.
    active_root: Option<i32>,
    // Recently deleted subtrees kept so Op::NodeOp11 can restore protection.
    exiting: HashMap<i32, ExitingNode>,
    exiting_order: VecDeque<i32>,
}

struct ExitingNode {
    info: NodeInfo,
    call_surface: bool,
}

const MAX_EXITING: usize = 2_048;

static UI_TREE: LazyLock<Mutex<UiTree>> = LazyLock::new(Mutex::default);

/// Stack-backed visited set for shallow tree walks (avoids heap allocation for
/// normal subtrees of <= 16 nodes).
struct SmallSeen {
    inline: [i32; 16],
    len: usize,
    overflow: Vec<i32>,
}

impl SmallSeen {
    fn new() -> Self {
        Self {
            inline: [0; 16],
            len: 0,
            overflow: Vec::new(),
        }
    }

    fn insert(&mut self, id: i32) -> bool {
        if self.overflow.is_empty() {
            if self.inline[..self.len].contains(&id) {
                return false;
            }
            if self.len < self.inline.len() {
                self.inline[self.len] = id;
                self.len += 1;
            } else {
                self.overflow.reserve(32);
                self.overflow.extend_from_slice(&self.inline);
                self.overflow.push(id);
            }
            true
        } else {
            if self.overflow.contains(&id) {
                return false;
            }
            self.overflow.push(id);
            true
        }
    }
}

/// Compile-time packed sorted string table: flat `.rodata` bytes + `u16`
/// offsets with zero dynamic relocations and `O(log N)` binary search.
const fn packed_len(items: &[&str]) -> usize {
    let mut total = 0usize;
    let mut i = 0usize;
    while i < items.len() {
        total += items[i].len();
        i += 1;
    }
    total
}

const fn pack_sorted<const B: usize, const N: usize>(items: &[&str]) -> ([u8; B], [u16; N]) {
    let mut bytes = [0u8; B];
    let mut offsets = [0u16; N];
    let mut pos = 0usize;
    let mut i = 0usize;
    while i < items.len() {
        if i > 0 {
            let a = items[i - 1].as_bytes();
            let b = items[i].as_bytes();
            let mut k = 0usize;
            let mut lt = false;
            let mut gt = false;
            while k < a.len() && k < b.len() {
                if a[k] < b[k] {
                    lt = true;
                    break;
                }
                if a[k] > b[k] {
                    gt = true;
                    break;
                }
                k += 1;
            }
            assert!(
                lt || (!gt && a.len() < b.len()),
                "packed table must be strictly sorted"
            );
        }
        offsets[i] = pos as u16;
        let src = items[i].as_bytes();
        let mut j = 0usize;
        while j < src.len() {
            bytes[pos] = src[j];
            pos += 1;
            j += 1;
        }
        i += 1;
    }
    offsets[items.len()] = pos as u16;
    (bytes, offsets)
}

fn packed_contains_lower(needle: &[u8], bytes: &[u8], offsets: &[u16]) -> bool {
    let mut lo = 0usize;
    let mut hi = offsets.len() - 1;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let entry = &bytes[offsets[mid] as usize..offsets[mid + 1] as usize];
        match entry.cmp(needle) {
            std::cmp::Ordering::Equal => return true,
            std::cmp::Ordering::Less => lo = mid + 1,
            std::cmp::Ordering::Greater => hi = mid,
        }
    }
    false
}

fn packed_contains_icase(raw: &str, bytes: &[u8], offsets: &[u16]) -> bool {
    let needle = raw.as_bytes();
    let mut lo = 0usize;
    let mut hi = offsets.len() - 1;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let entry = &bytes[offsets[mid] as usize..offsets[mid + 1] as usize];
        let mut ord = std::cmp::Ordering::Equal;
        for (&a, &b) in entry.iter().zip(needle.iter()) {
            let cmp = a.cmp(&b.to_ascii_lowercase());
            if cmp != std::cmp::Ordering::Equal {
                ord = cmp;
                break;
            }
        }
        if ord == std::cmp::Ordering::Equal {
            ord = entry.len().cmp(&needle.len());
        }
        match ord {
            std::cmp::Ordering::Equal => return true,
            std::cmp::Ordering::Less => lo = mid + 1,
            std::cmp::Ordering::Greater => hi = mid,
        }
    }
    false
}

fn any_line_contains_icase(haystack: &str, lines: &str) -> bool {
    lines
        .split('\n')
        .any(|needle| contains_ignore_ascii_case(haystack, needle))
}

fn any_line_starts_with_icase(value: &str, lines: &str) -> bool {
    lines
        .split('\n')
        .any(|prefix| starts_with_ignore_ascii_case(value, prefix))
}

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

fn extract_id_props(props: &[(u16, Value)]) -> ([&str; 3], usize) {
    let mut slots: [Option<&str>; 3] = [None; 3];
    for (k, v) in props {
        let idx = match *k {
            ACCESSIBILITY_ID => 0,
            NATIVE_ID => 1,
            ID_PROP => 2,
            _ => continue,
        };
        if slots[idx].is_none() {
            if let Value::Str(s) = v {
                if !s.is_empty() {
                    slots[idx] = Some(s.as_str());
                }
            }
        }
    }
    let mut out = [""; 3];
    let mut len = 0;
    for s in slots.into_iter().flatten() {
        out[len] = s;
        len += 1;
    }
    (out, len)
}

fn pressable(props: &[(u16, Value)]) -> bool {
    let from_on = props
        .iter()
        .find(|(k, _)| *k == ON)
        .is_some_and(|(_, value)| match value {
            Value::Arr(items) => items.iter().any(|item| match item {
                Value::Str(event) => any_line_contains_icase(event, "press\nnavigate\nlongpress"),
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
    has_ignore_ascii_case(haystack.as_bytes(), needle.as_bytes())
}

fn starts_with_ignore_ascii_case(value: &str, prefix: &str) -> bool {
    value.len() >= prefix.len()
        && value.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
}

fn ends_with_ignore_ascii_case(value: &str, suffix: &str) -> bool {
    value.len() >= suffix.len()
        && value.as_bytes()[value.len() - suffix.len()..].eq_ignore_ascii_case(suffix.as_bytes())
}

fn promo_strings(props: &[(u16, Value)]) -> (&str, &str, &str) {
    let mut aid = "";
    let mut label = "";
    let mut text = "";
    for (k, v) in props {
        let Value::Str(s) = v else { continue };
        match *k {
            ACCESSIBILITY_ID if aid.is_empty() => aid = s.as_str(),
            ACCESSIBILITY_LABEL if label.is_empty() => label = s.as_str(),
            TEXT if text.is_empty() => text = s.as_str(),
            _ => {}
        }
    }
    (aid, label, text)
}

fn in_message(aid: &str, label: &str) -> bool {
    starts_with_ignore_ascii_case(aid, "message.")
        || starts_with_ignore_ascii_case(aid, "message_")
        || starts_with_ignore_ascii_case(aid, "message-")
        || contains_ignore_ascii_case(aid, "message.content")
        || contains_ignore_ascii_case(label, "message")
}

#[cfg(test)]
fn matches_promo(props: &[(u16, Value)], is_pressable: bool) -> bool {
    let (aid, label, text) = promo_strings(props);
    let (aids, len) = extract_id_props(props);
    matches_promo_with_ids(aid, &aids[..len], label, text, is_pressable)
}

/// Profile and account popout dividers, matching the desktop
/// `declutter.profileDividers` rule. Only ids on those surfaces hide, so
/// ordinary list, banner and alert dividers stay visible.
fn is_profile_divider_id(id: &str) -> bool {
    (contains_ignore_ascii_case(id, "divider")
        || contains_ignore_ascii_case(id, "separator"))
        && (starts_with_ignore_ascii_case(id, "acct-")
            || any_line_contains_icase(
                id,
                "profile\nhosted\nuser-popout\naccount-popout\nuser-context",
            ))
}

fn matches_promo_with_ids(
    aid: &str,
    aids: &[&str],
    label: &str,
    text: &str,
    is_pressable: bool,
) -> bool {
    if in_message(aid, label) || aids.iter().any(|a| in_message(a, "")) {
        return false;
    }
    if aids.iter().any(|a| is_profile_divider_id(a)) {
        return true;
    }
    // Security, privacy and account-management dialogs use "upsell" or
    // "nitro" in ids without being promotions. Keep them visible.
    const NON_PROMO_PREFIXES: &str = "\
passkey-upsell\n\
connection-two-way-upsell\n\
activity-sharing-upsell\n\
nitro-plan-\n\
settings-nitro-\n\
manage-subscription\n\
cancel-subscription";
    if aids
        .iter()
        .any(|a| any_line_starts_with_icase(a, NON_PROMO_PREFIXES))
    {
        return false;
    }
    // Exact view ids and explicit marketing ids come first. They are
    // unambiguous even when the id mentions a profile, as the profile upsell
    // CTAs do. Entries subsumed by PROMO_PREFIXES are omitted.
    const PROMO_ID_ITEMS: &[&str] = &[
        "applied-boosts",
        "boost",
        "boost-upsell",
        "boosts",
        "bounties-modal",
        "bounties-start-earning-footer",
        "channel-list-shop",
        "channel-list-store",
        "checkpoint",
        "collectibles-tab",
        "dm-family-center",
        "dm-nitro-row",
        "dm-orbs",
        "dm-premium-row",
        "dm-quests",
        "dm-shop-row",
        "dm-store-row",
        "dm-wishlist-row",
        "dns-styled-name",
        "emoji-offer",
        "emoji-offer-get",
        "emoji-offer-label",
        "gb-applied-card",
        "gb-applied-row",
        "gift-icon",
        "gift-icon-coachmark",
        "gift-intent-card",
        "gift-intent-send-gift",
        "gift-slot",
        "gift-subscriptions",
        "gift-tab",
        "gift-tier-0",
        "gift-tier-2",
        "gift-upsell",
        "gift_icon",
        "gift_icon_coachmark",
        "giftbutton",
        "giftbuttonview",
        "guild-cap-upsell",
        "guild-profile-upsell",
        "guild-profile-upsell-get-nitro",
        "guild.action:subscriptions",
        "manage_subscriptions",
        "orb-balance",
        "orbs",
        "quests",
        "quests-tab",
        "referral-banner-copy",
        "server boost",
        "server boosts",
        "server shop",
        "server store",
        "shop",
        "shop-tab",
        "shop-upsell",
        "social-layer-storefront",
        "sticker-offer",
        "sticker-offer-get",
        "sticker-offer-label",
        "store-tab",
        "subscriptions",
        "tab-boost",
        "tab-shop",
        "wishlist",
        "wishlist-tab",
        "you-expiring-trial-card",
        "you-expiring-trial-claim",
        "you-expiring-trial-close",
        "you-expiring-trial-copy",
        "you-referral-program-coachmark",
        "you-wishlist-coachmark",
    ];
    const PROMO_IDS: ([u8; packed_len(PROMO_ID_ITEMS)], [u16; PROMO_ID_ITEMS.len() + 1]) =
        pack_sorted(PROMO_ID_ITEMS);
    if aids
        .iter()
        .any(|a| packed_contains_icase(a, &PROMO_IDS.0, &PROMO_IDS.1))
    {
        return true;
    }
    // Server boost, shop and marketing surfaces carry family prefixes; each
    // child (hero, tab, row, checkout) belongs to the same surface.
    const PROMO_PREFIXES: &str = "\
acct-checkpoint\n\
boost-banner\n\
boost-goal\n\
boost-progress\n\
boost-row\n\
boost_banner\n\
boost_goal\n\
boost_progress\n\
boost_row\n\
bundle-\n\
channel-list-boost\n\
channel-list-header-boost\n\
channel_list_boost\n\
checkpoint-\n\
checkpoint2026\n\
checkpoint_\n\
checkpointprofile\n\
bounties-\n\
composer.gift\n\
composer-gift\n\
composer-voice-message\n\
delete-voice-message\n\
emoji-offer\n\
collectibles-shop\n\
dm-header-staff-tag\n\
game-server-shop\n\
game-shop-\n\
game_server_shop\n\
game_shop-\n\
gift-box\n\
gift-button\n\
gift-promo\n\
gift_button\n\
guild-boost\n\
guild-cap-upsell\n\
guild-event-upsell\n\
guild-header-boost\n\
guild-powerups\n\
guild-profile-upsell\n\
guild-sheet-emoji-upsell\n\
guild-upsell\n\
guild-profile-cta\n\
guild-role-subscriptions\n\
guild-shop\n\
guild-subscriptions\n\
guild.action:boost_goal\n\
guild.action:creator_monetization\n\
guild.action:premium_progress\n\
guild.action:role_subscriptions\n\
guild.action:server_boosts\n\
guild.action:server_subscriptions\n\
guild_boost\n\
guild_shop\n\
guild_store\n\
member-group-staff-tag\n\
nitro\n\
non-staff\n\
not-staff\n\
orbs-\n\
plan-select\n\
powerups-\n\
premium\n\
profile-checkpoint-\n\
profile-upsell\n\
record-voice-message\n\
send-voice-message\n\
promo-\n\
quest-home\n\
quest-dock-\n\
role-subscriptions\n\
server subscription\n\
server-shop\n\
server-subscriptions\n\
server-tag-upsell\n\
server_shop\n\
server_store\n\
staff-tag\n\
sticker-offer\n\
storefront-\n\
trial-\n\
upgrade\n\
voice-message-send\n\
voice-slot\n\
voice-summary\n\
upsell";
    if aids
        .iter()
        .any(|a| any_line_starts_with_icase(a, PROMO_PREFIXES))
    {
        return true;
    }
    // Catch a shop or boost surface whose id has a longer family name. A
    // channel, DM or member row keeps its own id so a channel named Shop or
    // Boosters still renders.
    const ROW_PREFIXES: &str = "\
channel-\n\
dm-\n\
member-\n\
user-\n\
guild-member-\n\
voice\n\
stage\n\
thread\n\
guild.action:\n\
guild-";
    let any_row_prefix = aids
        .iter()
        .any(|a| any_line_starts_with_icase(a, ROW_PREFIXES));
    if !any_row_prefix
        && aids.iter().any(|a| {
            contains_ignore_ascii_case(a, "shop") || contains_ignore_ascii_case(a, "boost")
        })
    {
        return true;
    }
    // Mobile builds label Orb wallet/quest surfaces, wishlist/checkpoint
    // cards and upsell/promo badges with CamelCase or underscore ids
    // (`OrbsMenuFrame`, `orb-wallet-entry`, `orbs_balance`,
    // `profile-wishlist-card`, `CheckpointUserStatusMenuItem`,
    // `GuildProfileCreateTagUpsell`, `profile-display-name-styles-promo`).
    // Match whole id components so a channel, user or server named Orbs,
    // Nitro, Wishlist or Upsell stays visible.
    if !any_row_prefix
        && aids.iter().any(|a| {
            !a.is_empty()
                && tokenize_id(a).as_slice().iter().any(|t| {
                    eq_or_plural(t, "orb")
                        || eq_or_plural(t, "wishlist")
                        || eq_or_plural(t, "checkpoint")
                        || eq_or_plural(t, "upsell")
                        || eq_or_plural(t, "promo")
                        || any_line_eq_icase(t, "promotion\npromotions\nnitro")
                })
        })
    {
        return true;
    }
    // Exact short row labels, matched on the label or text, never a substring.
    // Settings, profiles, avatars, channels, DMs and servers are never
    // promotion surfaces by label: a channel, person or server can be named
    // Shop, Quests or Nitro.
    const LABEL_EXCL: &str = "\
settings\n\
profile\n\
member\n\
user\n\
avatar\n\
channel\n\
dm-row\n\
guild\n\
voice\n\
stage\n\
thread\n\
call";
    if aids.iter().any(|a| any_line_contains_icase(a, LABEL_EXCL)) {
        return false;
    }
    // A phrase label is only a promotion row when the node is pressable; a
    // message body can contain the same words.
    if !is_pressable {
        return false;
    }
    // Phrases only. A single word like "shop" can be a channel name, and a
    // broad label match once hid real channels.
    const EXACT_ITEMS: &[&str] = &[
        "get boosts",
        "get nitro",
        "gift",
        "gift a new nitro membership",
        "gift nitro",
        "gift nitro basic",
        "nitro",
        "nitro gift",
        "orbs",
        "orbs balance",
        "quests",
        "send a gift",
        "send gift",
        "server boost",
        "server boosts",
        "server shop",
        "server store",
        "shop",
        "try nitro",
        "wishlist",
    ];
    const EXACT: ([u8; packed_len(EXACT_ITEMS)], [u16; EXACT_ITEMS.len() + 1]) =
        pack_sorted(EXACT_ITEMS);
    let exact = |value: &str| {
        let value = value.trim();
        !value.is_empty()
            && value.len() <= 32
            && packed_contains_icase(value, &EXACT.0, &EXACT.1)
    };
    exact(label)
        || exact(text)
        || starts_with_ignore_ascii_case(label, "quests,")
        || starts_with_ignore_ascii_case(label, "shop,")
        || starts_with_ignore_ascii_case(label, "nitro,")
}

/// Zero-allocation stack buffer for tokenized accessibility IDs (falls back to
/// a heap `Vec` only when an ID has more than 16 tokens).
struct IdTokens<'a> {
    inline: [&'a str; 16],
    len: usize,
    overflow: Vec<&'a str>,
}

impl<'a> IdTokens<'a> {
    fn new() -> Self {
        Self {
            inline: [""; 16],
            len: 0,
            overflow: Vec::new(),
        }
    }

    fn push(&mut self, token: &'a str) {
        if self.overflow.is_empty() {
            if self.len < self.inline.len() {
                self.inline[self.len] = token;
                self.len += 1;
            } else {
                self.overflow.reserve(24);
                self.overflow.extend_from_slice(&self.inline);
                self.overflow.push(token);
            }
        } else {
            self.overflow.push(token);
        }
    }

    fn as_slice(&self) -> &[&'a str] {
        if self.overflow.is_empty() {
            &self.inline[..self.len]
        } else {
            &self.overflow
        }
    }
}

/// Splits an accessibility id on non-alphanumeric separators and camelCase or
/// letter-digit boundaries into borrowed slices without heap allocations for
/// normal IDs. Callers compare tokens ASCII case-insensitively.
fn tokenize_id(aid: &str) -> IdTokens<'_> {
    let mut tokens = IdTokens::new();
    let bytes = aid.as_bytes();
    if aid.is_ascii() {
        let mut start: Option<usize> = None;
        let mut prev: u8 = 0;
        for (idx, &b) in bytes.iter().enumerate() {
            if !b.is_ascii_alphanumeric() {
                if let Some(s) = start.take() {
                    tokens.push(&aid[s..idx]);
                }
                prev = b;
                continue;
            }
            let next = bytes.get(idx + 1).copied().unwrap_or(0);
            let camel_split = b.is_ascii_uppercase()
                && (prev.is_ascii_lowercase()
                    || prev.is_ascii_digit()
                    || (prev.is_ascii_uppercase() && next.is_ascii_lowercase()));
            let digit_split = b.is_ascii_digit() && prev.is_ascii_alphabetic();
            if let Some(s) = start {
                if camel_split || digit_split {
                    tokens.push(&aid[s..idx]);
                    start = Some(idx);
                }
            } else {
                start = Some(idx);
            }
            prev = b;
        }
        if let Some(s) = start {
            tokens.push(&aid[s..]);
        }
        return tokens;
    }
    let mut start: Option<usize> = None;
    let mut prev: Option<char> = None;
    let mut chars = aid.char_indices().peekable();
    while let Some((idx, ch)) = chars.next() {
        if !ch.is_alphanumeric() {
            if let Some(s) = start.take() {
                tokens.push(&aid[s..idx]);
            }
            prev = Some(ch);
            continue;
        }
        let next = chars.peek().map(|&(_, c)| c);
        let camel_split = ch.is_ascii_uppercase()
            && (prev.is_some_and(|p| p.is_ascii_lowercase() || p.is_ascii_digit())
                || (prev.is_some_and(|p| p.is_ascii_uppercase())
                    && next.is_some_and(|n| n.is_ascii_lowercase())));
        let digit_split = ch.is_ascii_digit() && prev.is_some_and(|p| p.is_ascii_alphabetic());
        if let Some(s) = start {
            if camel_split || digit_split {
                tokens.push(&aid[s..idx]);
                start = Some(idx);
            }
        } else {
            start = Some(idx);
        }
        prev = Some(ch);
    }
    if let Some(s) = start {
        tokens.push(&aid[s..]);
    }
    tokens
}

fn eq_or_plural(token: &str, base: &str) -> bool {
    token.eq_ignore_ascii_case(base)
        || (token.len() == base.len() + 1
            && matches!(token.as_bytes().last(), Some(b's' | b'S'))
            && token.as_bytes()[..base.len()].eq_ignore_ascii_case(base.as_bytes()))
}

fn strip_plural_ascii(token: &str) -> &str {
    if matches!(token.as_bytes().last(), Some(b's' | b'S')) {
        &token[..token.len() - 1]
    } else {
        token
    }
}

fn has_token_pair(tokens: &[&str], a: &str, b: &str, plural_b: bool) -> bool {
    tokens.windows(2).any(|w| {
        w[0].eq_ignore_ascii_case(a)
            && if plural_b {
                eq_or_plural(w[1], b)
            } else {
                w[1].eq_ignore_ascii_case(b)
            }
    })
}

fn has_token_triple(tokens: &[&str], a: &str, b: &str, c: &str, plural_c: bool) -> bool {
    tokens.windows(3).any(|w| {
        w[0].eq_ignore_ascii_case(a)
            && w[1].eq_ignore_ascii_case(b)
            && if plural_c {
                eq_or_plural(w[2], c)
            } else {
                w[2].eq_ignore_ascii_case(c)
            }
    })
}

/// Match complete ID components, including compact and camel-case forms.
/// Both the batch decision and the persistent tree use this same matcher.
/// Splitting before joining keeps unrelated IDs like "invoice-card" and
/// "callListener" out of the call path.
fn is_call_surface_tokens(tokens: &[&str]) -> bool {
    const CALL_SURFACE_ITEMS: &[&str] = &[
        "callaccept",
        "callbar",
        "callcard",
        "calldecline",
        "callfaces",
        "callheader",
        "callicon",
        "calllist",
        "calloverflow",
        "callparticipant",
        "callparticipants",
        "callrow",
        "callstage",
        "calltile",
        "calltitle",
        "callview",
        "conjurepip",
        "dockpip",
        "dockpressfill",
        "dockptt",
        "dockring",
        "dockringing",
        "dockshown",
        "dockvoice",
        "draweractivity",
        "drawerapps",
        "drawerconsoles",
        "drawerleave",
        "drawerprocessing",
        "drawersettings",
        "drawerstage",
        "drawerstream",
        "drawervoice",
        "goliveupsell",
        "goliveupselltwo",
        "incomingavatar",
        "incomingcall",
        "incomingname",
        "panelcamera",
        "panelchat",
        "panelcontrols",
        "paneldrawer",
        "panelinvite",
        "panelleavestage",
        "panelmute",
        "panelptt",
        "panelraisehand",
        "panelstream",
        "paneltitle",
        "panelvideo",
        "panelvoice",
        "participanttile",
        "pictureinpicture",
        "pipcard",
        "pipcover",
        "piphandoff",
        "piphost",
        "pipparticipant",
        "pipsnapshot",
        "pipwindow",
        "prejoin",
        "premiumupsellstream",
        "profilestream",
        "profilevoice",
        "screenshare",
        "soundboardnitro",
        "soundboardupsell",
        "stageactionbar",
        "stageaudience",
        "stageaudiencetile",
        "stagecall",
        "stagechat",
        "stageexpanded",
        "stagejoin",
        "stagesectionaudience",
        "stagesectionspeaker",
        "stagesectionspeakers",
        "stagesettings",
        "stagespeaker",
        "stagestream",
        "stagestreamfullscreen",
        "streamclose",
        "streamfocus",
        "streaminfo",
        "streamlongpress",
        "streampill",
        "streampreview",
        "streamquality",
        "streamshield",
        "streamspeakermute",
        "streamtile",
        "streamvideo",
        "tileclip",
        "tilelayers",
        "tileoverlayportal",
        "tileoverlays",
        "tilepill",
        "tileshield",
        "tilestatus",
        "tilevideo",
        "videocall",
        "videoparticipant",
        "videoparticipants",
        "videoportal",
        "videotile",
        "viewerdrawer",
        "voiceactivity",
        "voiceaudio",
        "voicecall",
        "voicecamerazoom",
        "voicecard",
        "voicechat",
        "voicechromeportal",
        "voicechromeslot",
        "voiceconsole",
        "voicecontrols",
        "voicedisconnect",
        "voicedrawer",
        "voicedrawersettings",
        "voiceeffect",
        "voicefocus",
        "voicefocused",
        "voicegain",
        "voicegrid",
        "voiceheader",
        "voicelauncher",
        "voicenoise",
        "voiceoverlay",
        "voiceoverview",
        "voicepanel",
        "voicepaneldrawer",
        "voicepip",
        "voicepipcard",
        "voicepipcover",
        "voicepipsnapshot",
        "voiceprocessing",
        "voicerec",
        "voicerecording",
        "voicereportcall",
        "voicescrim",
        "voicesettings",
        "voicesheet",
        "voicesoundboard",
        "voicestage",
        "voicestream",
        "voicethermal",
        "voicetile",
        "voicetiles",
        "voiceuser",
        "voiceusers",
        "voiceusersheet",
        "voicevideo",
        "voicewarning",
    ];
    const CALL_SURFACES: (
        [u8; packed_len(CALL_SURFACE_ITEMS)],
        [u16; CALL_SURFACE_ITEMS.len() + 1],
    ) = pack_sorted(CALL_SURFACE_ITEMS);
    const CALL_BUCKETS: [u8; 27] = {
        let mut buckets = [0u8; 27];
        let mut i = 0usize;
        let mut b = 0usize;
        while b < 26 {
            buckets[b] = i as u8;
            let letter = b'a' + b as u8;
            while i < CALL_SURFACE_ITEMS.len()
                && CALL_SURFACE_ITEMS[i].as_bytes()[0] == letter
            {
                i += 1;
            }
            b += 1;
        }
        buckets[26] = i as u8;
        buckets
    };
    const MAX_CALL_LEN: usize = 21;

    let mut buf = [0u8; MAX_CALL_LEN];
    for start in 0..tokens.len() {
        let Some(&first) = tokens[start].as_bytes().first() else {
            continue;
        };
        let first = first.to_ascii_lowercase();
        if !first.is_ascii_lowercase() {
            continue;
        }
        let bucket = (first - b'a') as usize;
        let lo0 = CALL_BUCKETS[bucket] as usize;
        let hi0 = CALL_BUCKETS[bucket + 1] as usize;
        if lo0 == hi0 {
            continue;
        }
        let mut len = 0usize;
        // Up to four components so stage/stream full-screen ids match too.
        for part in tokens[start..].iter().take(4) {
            let bytes = part.as_bytes();
            if len + bytes.len() > MAX_CALL_LEN {
                break;
            }
            for &b in bytes {
                buf[len] = b.to_ascii_lowercase();
                len += 1;
            }
            let needle = &buf[..len];
            let mut lo = lo0;
            let mut hi = hi0;
            while lo < hi {
                let mid = lo + (hi - lo) / 2;
                let entry = &CALL_SURFACES.0
                    [CALL_SURFACES.1[mid] as usize..CALL_SURFACES.1[mid + 1] as usize];
                match entry.cmp(needle) {
                    std::cmp::Ordering::Equal => return true,
                    std::cmp::Ordering::Less => lo = mid + 1,
                    std::cmp::Ordering::Greater => hi = mid,
                }
            }
        }
    }
    false
}

fn is_call_surface_id(aid: &str) -> bool {
    !aid.is_empty() && is_call_surface_tokens(tokenize_id(aid).as_slice())
}

fn has_call_surface(props: &[(u16, Value)]) -> bool {
    // A null binding is the teardown half of the same handoff. The Motion
    // portal props also bind ordinary animated views with array values, so
    // only scalar/string/null bindings mark a call surface.
    let is_call_prop = |key: u16, value: &Value| match key {
        STREAM_ID | CAMERA_ZOOM_SLOT | SHARED_PRESENTER | SURFACE_VIEW => true,
        PORTAL_KEY | PORTAL_SLOT => !matches!(
            value,
            Value::Arr(_) | Value::Obj(_) | Value::Map(_) | Value::Words(_) | Value::Rect(_)
        ),
        _ => false,
    };
    if props.iter().any(|(key, value)| is_call_prop(*key, value)) {
        return true;
    }
    let (aids, aid_len) = extract_id_props(props);
    let aids = &aids[..aid_len];
    if aids.iter().any(|&id| is_call_surface_id(id)) {
        return true;
    }
    prop_str(props, ACCESSIBILITY_LABEL).is_some_and(|label| {
        // Some controls use the identifier as their label. Do not scan
        // prose, message text, URLs or arbitrary bytes for substrings.
        !label.is_empty()
            && label
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_.:".contains(&c))
            && is_call_surface_id(label)
            && !aids.iter().any(|&id| {
                in_message(id, "")
                    || starts_with_ignore_ascii_case(id, "voice-channel")
                    || starts_with_ignore_ascii_case(id, "channel-row")
                    || is_voice_row_tokens(tokenize_id(id).as_slice())
            })
    })
}

fn touches_call_surface(ops: &[Op]) -> bool {
    ops.iter().any(|op| match op {
        Op::Create { kind, props, .. } => {
            NodeKind::from_wire(kind) == NodeKind::Video || has_call_surface(props)
        }
        Op::Update { props, .. } => has_call_surface(props),
        _ => false,
    })
}

// Inspect the old tree before mirroring. Removal, reparenting, and revive
// often mention only an integer, and the final tree can lack that path.
fn touches_call_path(ops: &[Op], tree: &UiTree) -> bool {
    let paths = &tree.call_paths;
    if paths.is_empty() && !tree.exiting.values().any(|exit| exit.call_surface) {
        return false;
    }
    // A tile can already have a new parent when the guest finally edits
    // it out of the old list. Inspect each source list at most once.
    let mut checked = HashSet::new();
    let mut touches_list = |id: &i32| {
        paths.contains(id)
            || (checked.insert(*id)
                && tree.nodes.get(id).is_some_and(|n| n.children.iter().any(|c| paths.contains(c))))
    };
    ops.iter().take_while(|op| !matches!(op, Op::Root { id: 0 })).any(|op| match op {
        Op::Create { id, .. }
        | Op::Update { id, .. }
        | Op::Root { id }
        | Op::ScrollTo { id, .. } => paths.contains(id),
        Op::NodeOp11 { id } => {
            paths.contains(id)
                || tree.exiting.get(id).is_some_and(|exit| exit.call_surface)
                || tree.exiting_has_call_surface(*id)
        }
        Op::Children { id, ids } => touches_list(id) || ids.iter().any(|c| paths.contains(c)),
        Op::ChildSubset { id, ids } => paths.contains(id) || ids.iter().any(|c| paths.contains(c)),
        Op::ChildEdits { id, edits } => {
            touches_list(id)
                || edits.iter().any(|(_, _, ids)| ids.iter().any(|c| paths.contains(c)))
        }
        Op::Delete { ids } => ids.iter().any(|id| paths.contains(id)),
        Op::Focus { id } => id.is_some_and(|id| paths.contains(&id)),
        Op::RequestFrame | Op::Motion { .. } => false,
    })
}

fn any_line_eq_icase(value: &str, lines: &str) -> bool {
    lines.split('\n').any(|item| value.eq_ignore_ascii_case(item))
}

/// Subtree-wide exclusions: user-authored message content, forum/topic tags,
/// settings screens, tag pickers and composers. Everything inside these subtrees
/// is kept untouched so real content and settings previews never disappear.
fn is_excluded_subtree_tokens(tokens: &[&str]) -> bool {
    if tokens.iter().any(|&t| {
        any_line_eq_icase(t, "settings\nunsaved\ncomposer\npicker\navailable-tags\npost-tags")
    }) {
        return true;
    }
    if tokens.windows(2).any(|w| {
        (w[0].eq_ignore_ascii_case("chat") && w[1].eq_ignore_ascii_case("input"))
            || (w[0].eq_ignore_ascii_case("message")
                && any_line_eq_icase(w[1], "content\nbody\ntext"))
            || (w[0].eq_ignore_ascii_case("channel") && w[1].eq_ignore_ascii_case("topic"))
            || ((w[0].eq_ignore_ascii_case("forum") || w[0].eq_ignore_ascii_case("topic"))
                && eq_or_plural(w[1], "tag"))
    }) {
        return true;
    }
    // Forum-post lists and applied forum tag chips stay excluded, while a
    // forum channel or post screen still lets server tags hide.
    tokens.windows(3).any(|w| {
        w[0].eq_ignore_ascii_case("forum")
            && w[1].eq_ignore_ascii_case("post")
            && (w[2].eq_ignore_ascii_case("list") || eq_or_plural(w[2], "tag"))
    })
}

fn has_explicit_cosmetic_compound(tokens: &[&str]) -> bool {
    if tokens.iter().any(|&t| eq_or_plural(t, "chiplet")) {
        return true;
    }
    if tokens.windows(2).any(|w| {
        let a = w[0];
        let b = w[1];
        let b_sing = strip_plural_ascii(b);
        if b_sing.eq_ignore_ascii_case("tag") {
            any_line_eq_icase(a, "server\nguild\nclan")
        } else if b_sing.eq_ignore_ascii_case("decoration") {
            a.eq_ignore_ascii_case("avatar") || a.eq_ignore_ascii_case("profile")
        } else if b_sing.eq_ignore_ascii_case("nameplate") {
            any_line_eq_icase(a, "member\ndm\nparticipant")
        } else if a.eq_ignore_ascii_case("clan") {
            b_sing.eq_ignore_ascii_case("badge") || b_sing.eq_ignore_ascii_case("icon")
        } else if a.eq_ignore_ascii_case("profile") {
            b_sing.eq_ignore_ascii_case("frame") || b_sing.eq_ignore_ascii_case("effect")
        } else {
            a.eq_ignore_ascii_case("primary") && b.eq_ignore_ascii_case("guild")
        }
    }) {
        return true;
    }
    has_token_triple(tokens, "tag", "after", "text", false)
        || has_token_triple(tokens, "message", "header", "tag", true)
}

/// Excludes a node's own id when it names a non-cosmetic surface (ordinary
/// channel/chat rows, topics, forums, settings, message content or unsaved
/// warnings). Channel/chat containers do not exclude their entire subtree, so
/// nested server tag pills and nameplates inside DM/channel lists still hide.
fn is_excluded_cosmetic_surface(tokens: &[&str]) -> bool {
    if is_excluded_subtree_tokens(tokens) {
        return true;
    }
    let has_channel_or_chat = tokens
        .iter()
        .any(|&t| t.eq_ignore_ascii_case("channel") || t.eq_ignore_ascii_case("chat"));
    if !has_channel_or_chat {
        return false;
    }
    if has_explicit_cosmetic_compound(tokens) {
        return false;
    }
    let has_user_surface = tokens
        .iter()
        .any(|&t| any_line_eq_icase(t, "member\ndm\nauthor\nyou\nuser\nparticipant\nrecipient"));
    let has_cosmetic_word = tokens.iter().any(|&t| {
        any_line_eq_icase(
            strip_plural_ascii(t),
            "tag\ndecoration\neffect\nframe\ncollectible",
        )
    });
    !(has_user_surface && has_cosmetic_word)
}

fn is_banner_container_id(aid: &str) -> bool {
    any_line_starts_with_icase(aid, "you-banner-\nprofile-banner-\nyou_banner_\nprofile_banner_")
}

fn is_voice_row_tokens(tokens: &[&str]) -> bool {
    tokens.windows(2).any(|w| {
        w[0].eq_ignore_ascii_case("voice")
            && (eq_or_plural(w[1], "participant") || eq_or_plural(w[1], "user"))
    })
}

fn has_non_cosmetic_anim_token(
    tokens: &[&str],
    allow_widget: bool,
    allow_voice_row: bool,
) -> bool {
    const ANIM_TOKEN_ITEMS: &[&str] = &[
        "activities",
        "activity",
        "attachment",
        "attachments",
        "call",
        "emoji",
        "emojis",
        "game",
        "games",
        "loader",
        "loading",
        "reaction",
        "reactions",
        "speaking",
        "spinner",
        "spotify",
        "stage",
        "status",
        "sticker",
        "stickers",
        "stream",
        "typing",
        "voice",
        "waveform",
        "widget",
        "widgets",
    ];
    const ANIM_TOKENS: (
        [u8; packed_len(ANIM_TOKEN_ITEMS)],
        [u16; ANIM_TOKEN_ITEMS.len() + 1],
    ) = pack_sorted(ANIM_TOKEN_ITEMS);

    let voice_row = allow_voice_row && is_voice_row_tokens(tokens);
    tokens.iter().any(|&t| {
        if allow_widget && eq_or_plural(t, "widget") {
            return false;
        }
        if voice_row && t.eq_ignore_ascii_case("voice") {
            return false;
        }
        packed_contains_icase(t, &ANIM_TOKENS.0, &ANIM_TOKENS.1)
    })
}

fn is_row_container_tokens(tokens: &[&str]) -> bool {
    tokens.windows(2).any(|w| {
        (w[1].eq_ignore_ascii_case("row")
            && (w[0].eq_ignore_ascii_case("dm")
                || w[0].eq_ignore_ascii_case("member")
                || w[0].eq_ignore_ascii_case("user")))
            || (w[0].eq_ignore_ascii_case("private") && eq_or_plural(w[1], "channel"))
    })
}

fn is_profile_card_surface_tokens(tokens: &[&str]) -> bool {
    if is_excluded_subtree_tokens(tokens)
        || is_voice_row_tokens(tokens)
        || is_row_container_tokens(tokens)
    {
        return false;
    }
    let is_profile_widget = has_token_pair(tokens, "profile", "widget", true);
    if has_non_cosmetic_anim_token(tokens, is_profile_widget, false) {
        return false;
    }
    tokens
        .iter()
        .any(|&t| t.eq_ignore_ascii_case("profile") || t.eq_ignore_ascii_case("you"))
}

fn is_row_nameplate_surface_tokens(aid: &str, tokens: &[&str]) -> bool {
    if aid.is_empty()
        || is_excluded_subtree_tokens(tokens)
        || is_voice_row_tokens(tokens)
        || has_non_cosmetic_anim_token(tokens, false, false)
    {
        return false;
    }
    is_row_container_tokens(tokens)
}

fn is_profile_or_row_surface_tokens(aid: &str, tokens: &[&str]) -> bool {
    if is_banner_container_id(aid) {
        return true;
    }
    if is_excluded_subtree_tokens(tokens) {
        return false;
    }
    if is_profile_card_surface_tokens(tokens) {
        return true;
    }
    if has_non_cosmetic_anim_token(tokens, false, true) {
        return false;
    }
    is_voice_row_tokens(tokens)
        || is_row_container_tokens(tokens)
        || tokens
            .iter()
            .any(|&t| t.eq_ignore_ascii_case("avatar") || t.eq_ignore_ascii_case("participant"))
}

fn is_protected_container_tokens(aid: &str, tokens: &[&str]) -> bool {
    const PROTECTED_EXACT_ITEMS: &[&str] = &[
        "composer-controls-frame",
        "dm-title",
        "main-tabs-dock-frame",
        "profile-avatar",
        "profile-body",
        "profile-header",
        "profile-main",
        "profile-name",
        "profile-scroll",
        "profile-stage",
        "profile-tab-pages",
        "you-bar",
        "you-nav",
        "you-root",
        "you-scroll",
        "you-tab-pages",
        "you_tab_settings_button",
    ];
    const PROTECTED_EXACT: (
        [u8; packed_len(PROTECTED_EXACT_ITEMS)],
        [u16; PROTECTED_EXACT_ITEMS.len() + 1],
    ) = pack_sorted(PROTECTED_EXACT_ITEMS);
    const PROTECTED_PREFIXES: &str = "\
you.status_\n\
dm-row\n\
dm.row\n\
private-channel\n\
private_channel\n\
channel-row\n\
channel.row\n\
channel-list\n\
channels-list\n\
dm-list\n\
voice-channel\n\
stage-channel\n\
thread-row\n\
navigation.\n\
guild.\n\
member-row\n\
user-row\n\
message.";
    if packed_contains_icase(aid, &PROTECTED_EXACT.0, &PROTECTED_EXACT.1)
        || any_line_starts_with_icase(aid, PROTECTED_PREFIXES)
    {
        return true;
    }
    const PROTECTED_TOKENS: &str = "\
avatar\n\
root\n\
scroll\n\
tab\n\
tabs\n\
nav\n\
dock\n\
composer\n\
input\n\
sheet\n\
modal\n\
popout\n\
stage\n\
status";
    tokens
        .iter()
        .any(|&t| any_line_eq_icase(t, PROTECTED_TOKENS))
}

fn is_avatar_id(aid: &str, tokens: &[&str]) -> bool {
    starts_with_ignore_ascii_case(aid, "you.status_")
        || (contains_ignore_ascii_case(aid, "avatar") && !matches_decoration_id_tokens(aid, tokens))
}

fn is_non_cosmetic_media_uri(value: &str) -> bool {
    const NON_COSMETIC_URIS: &str = "\
/attachments/\n\
/ephemeral-attachments/\n\
/external/\n\
/emojis/\n\
/stickers/\n\
/avatars/\n\
/embed/avatars/\n\
/banners/\n\
/icons/\n\
/splashes/\n\
/discovery-splashes/\n\
/app-icons/\n\
/app-assets/";
    any_line_contains_icase(value, NON_COSMETIC_URIS)
}

fn is_cosmetic_or_empty_str(value: &str) -> bool {
    value.is_empty()
        || matches_decoration_id(value)
        || matches_decoration_asset_str(value)
        || matches_server_tag_asset_str(value)
}

fn is_non_cosmetic_anim_str(value: &str) -> bool {
    const LOCAL_ANIM_TOKENS: &str = "\
typing\n\
spinner\n\
loader\n\
loading\n\
voice\n\
speaking\n\
waveform\n\
emoji\n\
emojis\n\
sticker\n\
stickers\n\
attachment\n\
attachments";
    if value.is_empty() {
        return false;
    }
    let tokens = tokenize_id(value);
    tokens
        .as_slice()
        .iter()
        .any(|&t| any_line_eq_icase(t, LOCAL_ANIM_TOKENS))
        && !is_cosmetic_or_empty_str(value)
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
    !value.is_empty()
        && any_line_contains_icase(value, "spotify\nwidget\nactivity\nactivities\ngame")
        && !is_cosmetic_or_empty_str(value)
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
    tokens.as_slice().windows(2).any(|w| {
        let a = w[0];
        let b = w[1];
        let b_sing = strip_plural_ascii(b);
        if a.eq_ignore_ascii_case("card") {
            any_line_eq_icase(b_sing, "effect\nlayer\nframe")
        } else if a.eq_ignore_ascii_case("profile") {
            b_sing.eq_ignore_ascii_case("effect") || b_sing.eq_ignore_ascii_case("frame")
        } else if b_sing.eq_ignore_ascii_case("layer") {
            any_line_eq_icase(a, "effect\nframe\ndecoration")
        } else {
            a.eq_ignore_ascii_case("effect") && b.eq_ignore_ascii_case("bg")
        }
    })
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
        || any_line_starts_with_icase(value, "res://\nasset://\nfile://")
        || any_line_contains_icase(
            value,
            "discordapp.com\ndiscordapp.net\ndiscord.com\ndiscord.media",
        )
}

fn is_discord_cdn_assets_uri(value: &str) -> bool {
    if value.is_empty() || is_non_cosmetic_media_uri(value) || !is_discord_or_local_asset(value) {
        return false;
    }
    let path = value.split('?').next().unwrap_or(value);
    (value.contains("://") && contains_ignore_ascii_case(value, "/assets/"))
        || ends_with_ignore_ascii_case(path, ".riv")
        || ends_with_ignore_ascii_case(path, ".lottie")
}

fn matches_decoration_asset_str(value: &str) -> bool {
    if value.is_empty() || is_non_cosmetic_media_uri(value) || !is_discord_or_local_asset(value) {
        return false;
    }
    // Deduplicated substrings covering every decoration asset pattern.
    const DECO_ASSETS: &str = "\
avatar-decoration\n\
avatar_decoration\n\
avatardecoration\n\
avatar decoration\n\
profile_effect\n\
profile-effect\n\
profileeffect\n\
profile effect\n\
profile_frame\n\
profile-frame\n\
profileframe\n\
profile frame\n\
effect_layer\n\
effect-layer\n\
effectlayer\n\
frame_layer\n\
frame-layer\n\
framelayer\n\
decoration_layer\n\
decoration-layer\n\
decorationlayer\n\
nameplate\n\
collectible\n\
display_name_style\n\
display-name-style\n\
displaynamestyle\n\
orb_profile_badge\n\
orb-profile-badge";
    if any_line_contains_icase(value, DECO_ASSETS) {
        return true;
    }
    if !value.contains("://") {
        let tokens = tokenize_id(value);
        let ts = tokens.as_slice();
        return ts.iter().any(|&t| {
            eq_or_plural(t, "nameplate")
                || eq_or_plural(t, "collectible")
                || eq_or_plural(t, "decoration")
        }) || ts.windows(2).any(|w| {
            let a = w[0];
            let b_sing = strip_plural_ascii(w[1]);
            (a.eq_ignore_ascii_case("avatar") && b_sing.eq_ignore_ascii_case("decoration"))
                || (a.eq_ignore_ascii_case("profile")
                    && (b_sing.eq_ignore_ascii_case("effect")
                        || b_sing.eq_ignore_ascii_case("frame")))
                || (b_sing.eq_ignore_ascii_case("layer")
                    && any_line_eq_icase(a, "effect\nframe\ndecoration"))
        });
    }
    false
}

fn matches_server_tag_asset_str(value: &str) -> bool {
    if value.is_empty() || is_non_cosmetic_media_uri(value) || !is_discord_or_local_asset(value) {
        return false;
    }
    // Deduplicated substrings covering every server/guild/clan tag asset pattern.
    const TAG_ASSETS: &str = "\
clan-badge\n\
clan_badge\n\
clanbadge\n\
guild_tag\n\
guild-tag\n\
guildtag\n\
server_tag\n\
server-tag\n\
servertag\n\
clan_tag\n\
clan-tag\n\
clantag\n\
primary_guild\n\
primary-guild\n\
primaryguild\n\
chiplet";
    any_line_contains_icase(value, TAG_ASSETS)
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

fn props_match_asset(props: &[(u16, Value)], pred: fn(&str) -> bool) -> bool {
    props.iter().any(|(key, val)| {
        ASSET_KEYS.contains(key) && visit_value_strings(val, 0, pred)
    })
}

fn is_non_zero_visual_prop(val: &Value) -> bool {
    !matches!(val, Value::Null | Value::Bool(false) | Value::I32(0) | Value::I64(0))
}

#[cfg(test)]
fn prop_bool_val(props: &[(u16, Value)], key: u16) -> Option<bool> {
    prop_bool(props, key)
}

fn is_excluded_label_phrase(s: &str) -> bool {
    const LABEL_PHRASE_EXCL: &str = "\
channel\n\
unread\n\
mentions\n\
settings\n\
message\n\
, online\n\
, offline\n\
, idle\n\
, do not disturb\n\
, dnd\n\
, streaming\n\
, typing";
    any_line_contains_icase(s, LABEL_PHRASE_EXCL)
}

fn matches_trimmed_phrase(s: &str, phrase: &str) -> bool {
    if s.eq_ignore_ascii_case(phrase) {
        return true;
    }
    let bytes = s.as_bytes();
    let plen = phrase.len();
    let after_prefix = s.len() > plen
        && starts_with_ignore_ascii_case(s, phrase)
        && matches!(
            bytes[plen],
            b':' | b',' | b' ' | b'-' | b'(' | b'[' | b')' | b']'
        );
    let before_suffix = s.len() > plen + 1
        && ends_with_ignore_ascii_case(s, phrase)
        && matches!(
            bytes[s.len() - plen - 1],
            b' ' | b':' | b',' | b'-' | b'(' | b'['
        );
    let wrapped_suffix = s.len() > plen + 2
        && matches!(
            (bytes[s.len() - plen - 2], bytes[s.len() - 1]),
            (b'(', b')') | (b'[', b']')
        )
        && bytes[s.len() - plen - 1..s.len() - 1].eq_ignore_ascii_case(phrase.as_bytes());
    after_prefix || before_suffix || wrapped_suffix
}

fn matches_cosmetic_hint(props: &[(u16, Value)], phrases: &str, strict_nameplate: bool) -> bool {
    let hint_hit = [
        ACCESSIBILITY_HINT,
        ACCESSIBILITY_ROLE_DESC,
        ACCESSIBILITY_TAP_LABEL,
    ]
    .into_iter()
    .filter_map(|k| prop_str(props, k))
    .any(|s| {
        !contains_ignore_ascii_case(s, "message")
            && !contains_ignore_ascii_case(s, "settings")
            && !contains_ignore_ascii_case(s, "channel")
            && any_line_contains_icase(s, phrases)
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
    .any(|raw| {
        let s = raw.trim();
        if s.len() > 48 {
            return false;
        }
        if strict_nameplate
            && (starts_with_ignore_ascii_case(s, "nameplate:")
                || ends_with_ignore_ascii_case(s, ", nameplate")
                || ends_with_ignore_ascii_case(s, ": nameplate")
                || starts_with_ignore_ascii_case(s, "nameplate preview"))
        {
            return true;
        }
        if s.is_empty() || is_excluded_label_phrase(s) {
            return false;
        }
        phrases.split('\n').any(|p| {
            !(strict_nameplate && p == "nameplate") && matches_trimmed_phrase(s, p)
        })
    })
}

fn matches_decoration_hint(props: &[(u16, Value)]) -> bool {
    const PHRASES: &str = "\
avatar decoration\n\
avatar decorations\n\
avatar frame\n\
avatar effect\n\
profile decoration\n\
profile decorations\n\
profile effect\n\
profile effects\n\
profile frame\n\
profile frames\n\
nameplate";
    matches_cosmetic_hint(props, PHRASES, true)
}

fn matches_server_tag_hint(props: &[(u16, Value)]) -> bool {
    const PHRASES: &str = "server tag\nguild tag\nclan tag\nprimary guild";
    matches_cosmetic_hint(props, PHRASES, false)
}

fn is_row_name_effect(aid: &str) -> bool {
    aid.eq_ignore_ascii_case("row-name-effect")
}

fn matches_decoration_id_tokens(aid: &str, tokens: &[&str]) -> bool {
    const DECO_HINTS: &str = "decoration\nnameplate\nframe\neffect\ncollectible\nrive\nlottie\nstyle";
    if aid.is_empty() || !any_line_contains_icase(aid, DECO_HINTS) {
        return false;
    }
    if is_excluded_cosmetic_surface(tokens) {
        return false;
    }
    if tokens.iter().any(|&t| eq_or_plural(t, "nameplate")) {
        return true;
    }
    if tokens.windows(2).any(|w| {
        let a = w[0];
        let b = w[1];
        let b_sing = strip_plural_ascii(b);
        if b_sing.eq_ignore_ascii_case("decoration") {
            any_line_eq_icase(
                a,
                "avatar\nprofile\nyou\nmember\nuser\ndm\nparticipant\nbanner\ncollectible",
            )
        } else if b_sing.eq_ignore_ascii_case("layer") {
            any_line_eq_icase(a, "decoration\nframe\neffect\ncollectible")
        } else if b_sing.eq_ignore_ascii_case("overlay") || b_sing.eq_ignore_ascii_case("preset") {
            a.eq_ignore_ascii_case("decoration")
        } else if b_sing.eq_ignore_ascii_case("container") || b_sing.eq_ignore_ascii_case("preview")
        {
            a.eq_ignore_ascii_case("decoration") || a.eq_ignore_ascii_case("collectible")
        } else if b_sing.eq_ignore_ascii_case("frame") {
            any_line_eq_icase(a, "profile\nyou\nbanner\navatar\ncollectible")
        } else if b_sing.eq_ignore_ascii_case("effect") {
            any_line_eq_icase(a, "profile\nyou\nbanner\navatar\nmember\ndm\ncollectible")
        } else if b_sing.eq_ignore_ascii_case("collectible") {
            any_line_eq_icase(a, "profile\nyou\nmember")
        } else if b.eq_ignore_ascii_case("rive") {
            any_line_eq_icase(a, "premium\nprofile\neffect\nframe\ndecoration")
        } else if b.eq_ignore_ascii_case("lottie") {
            any_line_eq_icase(a, "profile\neffect\nframe\ndecoration")
        } else {
            false
        }
    }) {
        return true;
    }
    tokens.windows(3).any(|w| {
        let (a, b, c) = (w[0], w[1], w[2]);
        let frame_or_effect = eq_or_plural(c, "frame") || eq_or_plural(c, "effect");
        (a.eq_ignore_ascii_case("profile") && b.eq_ignore_ascii_case("preview") && frame_or_effect)
            || (a.eq_ignore_ascii_case("preview")
                && b.eq_ignore_ascii_case("profile")
                && frame_or_effect)
            || (a.eq_ignore_ascii_case("wrapped")
                && b.eq_ignore_ascii_case("profile")
                && eq_or_plural(c, "effect"))
            || (a.eq_ignore_ascii_case("display")
                && b.eq_ignore_ascii_case("name")
                && eq_or_plural(c, "style"))
    })
}

fn matches_decoration_id(aid: &str) -> bool {
    const DECO_HINTS: &str = "decoration\nnameplate\nframe\neffect\ncollectible\nrive\nlottie\nstyle";
    if aid.is_empty() || !any_line_contains_icase(aid, DECO_HINTS) {
        return false;
    }
    let tokens = tokenize_id(aid);
    matches_decoration_id_tokens(aid, tokens.as_slice())
}

fn has_non_server_tag_tokens(tokens: &[&str], include_loose_stream: bool) -> bool {
    const NON_TAG_ITEMS: &[&str] = &[
        "1080p",
        "1440p",
        "4k",
        "720p",
        "8k",
        "bitrate",
        "bitrates",
        "bot",
        "bots",
        "codec",
        "codecs",
        "fhd",
        "fps",
        "game",
        "games",
        "gif",
        "gifs",
        "hd",
        "hdr",
        "paypal",
        "resolution",
        "resolutions",
        "sdr",
        "streamquality",
        "uhd",
        "verified",
    ];
    const NON_TAG: ([u8; packed_len(NON_TAG_ITEMS)], [u16; NON_TAG_ITEMS.len() + 1]) =
        pack_sorted(NON_TAG_ITEMS);

    tokens.iter().any(|&t| {
        packed_contains_icase(t, &NON_TAG.0, &NON_TAG.1)
            || (include_loose_stream
                && (t.eq_ignore_ascii_case("quality") || eq_or_plural(t, "stream")))
            || (t.len() > 3
                && ends_with_ignore_ascii_case(t, "fps")
                && t[..t.len() - 3].bytes().all(|b| b.is_ascii_digit()))
    }) || tokens.windows(2).any(|w| {
        (w[0].eq_ignore_ascii_case("pay") && w[1].eq_ignore_ascii_case("pal"))
            || (w[0].eq_ignore_ascii_case("stream") && w[1].eq_ignore_ascii_case("quality"))
            || (w[1].eq_ignore_ascii_case("k") && (w[0] == "4" || w[0] == "8"))
            || (w[1].eq_ignore_ascii_case("p")
                && (w[0] == "1080" || w[0] == "720" || w[0] == "1440"))
    })
}

fn is_non_server_tag_tokens(tokens: &[&str]) -> bool {
    has_non_server_tag_tokens(tokens, true)
}

fn is_non_server_tag_label_str(value: &str) -> bool {
    !value.is_empty() && has_non_server_tag_tokens(tokenize_id(value).as_slice(), false)
}

fn is_non_server_tag_wrapper_tokens(tokens: &[&str]) -> bool {
    is_non_server_tag_tokens(tokens)
        || tokens
            .iter()
            .any(|&t| any_line_eq_icase(t, "widget\nwidgets\nactivity\nactivities"))
}

fn is_server_tag_surface_tokens(aid: &str, tokens: &[&str]) -> bool {
    if aid.is_empty()
        || is_excluded_subtree_tokens(tokens)
        || is_non_server_tag_wrapper_tokens(tokens)
    {
        return false;
    }
    if is_voice_row_tokens(tokens)
        || (tokens.len() == 2
            && tokens[0].eq_ignore_ascii_case("user")
            && tokens[1].eq_ignore_ascii_case("profile"))
    {
        return true;
    }
    tokens.windows(2).any(|w| {
        let (a, b) = (w[0], w[1]);
        if a.eq_ignore_ascii_case("profile") {
            any_line_eq_icase(b, "popout\nheader\nname\nidentity\ncard\nsheet")
        } else if a.eq_ignore_ascii_case("you") {
            b.eq_ignore_ascii_case("header") || b.eq_ignore_ascii_case("profile")
        } else if a.eq_ignore_ascii_case("member") {
            any_line_eq_icase(b, "row\nheader\nprofile")
        } else if b.eq_ignore_ascii_case("member") {
            a.eq_ignore_ascii_case("guild") || a.eq_ignore_ascii_case("channel")
        } else if a.eq_ignore_ascii_case("dm") {
            any_line_eq_icase(b, "row\nheader\ntitle")
        } else if a.eq_ignore_ascii_case("private") {
            b.eq_ignore_ascii_case("channel")
        } else {
            a.eq_ignore_ascii_case("message") && b.eq_ignore_ascii_case("author")
        }
    })
}

/// Tag management, settings and picker ids name the same words as the
/// displayed pill (`server-tag-search`, `profile-add-tag`,
/// `UserProfilePrimaryGuildEditButton`, `server_tag_picker`). They stay
/// visible; only the pill shown next to a name hides.
fn is_tag_management_tokens(tokens: &[&str]) -> bool {
    // A `channel-list-*` tag is displayed in the channel list, not managed;
    // its `list` token is a surface, not a picker.
    let picker_list = tokens.iter().any(|&t| t.eq_ignore_ascii_case("list"))
        && !tokens.iter().any(|&t| t.eq_ignore_ascii_case("channel"));
    const MGMT_TOKENS: &str = "\
search\n\
rows\n\
add\n\
edit\n\
sheet\n\
picker\n\
settings\n\
customize\n\
create\n\
adopt\n\
retry\n\
admin";
    picker_list || tokens.iter().any(|&t| any_line_eq_icase(t, MGMT_TOKENS))
}

#[cfg(test)]
fn is_bare_tag_compound_id(aid: &str) -> bool {
    is_bare_tag_compound_tokens(aid, tokenize_id(aid).as_slice())
}

fn is_bare_tag_compound_tokens(aid: &str, tokens: &[&str]) -> bool {
    if aid.is_empty() || !contains_ignore_ascii_case(aid, "tag") {
        return false;
    }
    if is_excluded_cosmetic_surface(tokens) || is_non_server_tag_wrapper_tokens(tokens) {
        return false;
    }
    // The clan chiplet layout names its text child just `tag`
    // (`clan_tag_chiplet_view.xml`: container, badge, tag).
    match tokens {
        [tag] => tag.eq_ignore_ascii_case("tag"),
        [tag, part] => {
            tag.eq_ignore_ascii_case("tag")
                && any_line_eq_icase(part, "text\nicon\ngraphic\ncontainer")
        }
        _ => false,
    }
}

fn matches_server_tag_tokens(aid: &str, tokens: &[&str]) -> bool {
    if aid.is_empty() || !any_line_contains_icase(aid, "tag\nprimary\nclan\nchiplet") {
        return false;
    }
    if is_excluded_cosmetic_surface(tokens)
        || is_non_server_tag_tokens(tokens)
        || is_tag_management_tokens(tokens)
    {
        return false;
    }
    // `chiplet` is server-tag-only vocabulary (`server-tag-row-chiplet`,
    // `tag_chiplet`); a lone chiplet id is the same pill without the tag word.
    if tokens.iter().any(|&t| eq_or_plural(t, "chiplet"))
        || tokens.windows(2).any(|w| {
            let (a, b) = (w[0], w[1]);
            if eq_or_plural(b, "tag") {
                any_line_eq_icase(a, "server\nguild\nclan\nprimary")
            } else if a.eq_ignore_ascii_case("clan") {
                eq_or_plural(b, "badge") || eq_or_plural(b, "icon")
            } else {
                a.eq_ignore_ascii_case("primary") && b.eq_ignore_ascii_case("guild")
            }
        })
        || has_token_triple(tokens, "tag", "after", "text", false)
        || (tokens.len() >= 2
            && tokens[0].eq_ignore_ascii_case("author")
            && tokens[1].eq_ignore_ascii_case("tag"))
        || (has_token_pair(tokens, "dm", "start", false)
            && tokens.iter().any(|&t| t.eq_ignore_ascii_case("tag")))
    {
        return true;
    }
    // Profile tag pills can shorten their id to the text/container without a
    // server, guild or clan word. Keep the profile context so settings, picker
    // and role tag ids stay visible.
    tokens.iter().any(|&t| eq_or_plural(t, "tag"))
        && tokens
            .iter()
            .any(|&t| t.eq_ignore_ascii_case("profile") || t.eq_ignore_ascii_case("user"))
        && !tokens.iter().any(|&t| eq_or_plural(t, "role"))
}

fn is_tag_icon_tokens(tokens: &[&str]) -> bool {
    !tokens
        .iter()
        .any(|&t| any_line_eq_icase(t, "container\nchiplet\npill\ntext"))
        && tokens.iter().any(|&t| {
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

fn is_pending_count_id(aid: &str) -> bool {
    any_line_eq_icase(
        aid,
        "dm-friends-badge\ndm-message-requests-badge\ndm-premium-offers-badge",
    )
}

/// Exact accessibility ids of the pending-request badges. The request rows and
/// the Pending tab stay; only the number disappears.
#[cfg(test)]
fn matches_pending_count(props: &[(u16, Value)]) -> bool {
    is_pending_count_id(prop_str(props, ACCESSIBILITY_ID).unwrap_or_default())
}

fn strip_haptics(props: &mut Vec<(u16, Value)>) -> bool {
    let before = props.len();
    props.retain(|(key, value)| !HAPTIC.contains(key) || has_word_list(value));
    props.len() != before
}

/// The native Settings row that opens Phoenix's Early Access page. The
/// minimal build has no Phoenix plugins, so this row becomes the Sleepy
/// settings entry; its press is intercepted in the dispatch sink.
fn matches_sleepy_row(props: &[(u16, Value)], is_pressable: bool) -> bool {
    if !is_pressable {
        return false;
    }
    let (aid, label, text) = promo_strings(props);
    if in_message(aid, label)
        || any_line_contains_icase(aid, "channel\nuser\nprofile\nmember\navatar\nguild")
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

fn is_sleepy_rewritten(props: &[(u16, Value)]) -> bool {
    prop_str(props, ACCESSIBILITY_ID) == Some(SLEEPY_ID)
        && prop_str(props, ACCESSIBILITY_LABEL) == Some(SLEEPY_LABEL)
}

fn has_sleepy_text(props: &[(u16, Value)]) -> bool {
    props.iter().any(|(key, value)| {
        matches!(*key, TEXT | ACCESSIBILITY_LABEL | ACCESSIBILITY_TEXT)
            && match value {
                Value::Str(text) => {
                    text.eq_ignore_ascii_case("phoenix")
                        || starts_with_ignore_ascii_case(text, "phoenix,")
                        || text.eq_ignore_ascii_case(SLEEPY_LABEL)
                }
                _ => false,
            }
    })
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
        || any_line_contains_icase(aid, "channel\nuser\nprofile\nmember\navatar\nguild")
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

// sh/g1 applies hidden=true as View.GONE. Do not erase press handlers,
// flex constraints, margins or fills when collapsing a reusable wrapper.
// Only override scalar properties that we can restore on a later bind.
const HIDE_FLAGS: [(u16, bool); 5] = [
    (HIDDEN, true),
    (VISIBLE, false),
    (GONE, true),
    (ACCESSIBILITY_HIDDEN, true),
    (ACTIVE_HIDDEN, true),
];
const SIZES: [u16; 2] = [WIDTH, HEIGHT];

#[derive(Clone, Copy, Default)]
enum VisibilityFlag {
    #[default]
    Unset,
    Bool(bool),
    Other,
}

#[derive(Clone, Copy, Default)]
enum Dimension {
    #[default]
    Unset,
    I32(i32),
    I64(i64),
    F64(f64),
    // Keep fill, percent and other non-numeric guest values untouched.
    Other,
}

#[derive(Clone, Default)]
struct GuestLayout {
    flags: [VisibilityFlag; HIDE_FLAGS.len()],
    sizes: [Dimension; SIZES.len()],
    flex: Dimension,
}

impl GuestLayout {
    fn observe(&mut self, props: &[(u16, Value)]) {
        for (key, value) in props {
            if let Some(i) = SIZES.iter().position(|k| k == key) {
                self.sizes[i] = match value {
                    Value::Null => Dimension::Unset,
                    Value::I32(n) => Dimension::I32(*n),
                    Value::I64(n) => Dimension::I64(*n),
                    Value::F64(n) => Dimension::F64(*n),
                    _ => Dimension::Other,
                };
            } else if let Some(i) = HIDE_FLAGS.iter().position(|(k, _)| k == key) {
                self.flags[i] = match value {
                    Value::Null => VisibilityFlag::Unset,
                    Value::Bool(v) => VisibilityFlag::Bool(*v),
                    _ => VisibilityFlag::Other,
                };
            } else if *key == FLEX {
                self.flex = match value {
                    Value::Null => Dimension::Unset,
                    Value::I32(n) => Dimension::I32(*n),
                    Value::I64(n) => Dimension::I64(*n),
                    Value::F64(n) => Dimension::F64(*n),
                    _ => Dimension::Other,
                };
            }
        }
    }

    fn flex_positive(&self) -> bool {
        match self.flex {
            Dimension::I32(n) => n > 0,
            Dimension::I64(n) => n > 0,
            Dimension::F64(n) => n > 0.0,
            _ => false,
        }
    }

    fn known_small(dim: Dimension) -> bool {
        match dim {
            Dimension::I32(n) => (0..=24).contains(&n),
            Dimension::I64(n) => (0..=24).contains(&n),
            Dimension::F64(n) => (0.0..=24.0).contains(&n) && n.is_finite(),
            _ => false,
        }
    }

    fn both_sizes_known_small(&self) -> bool {
        Self::known_small(self.sizes[0]) && Self::known_small(self.sizes[1])
    }

    fn write(&self, props: &mut Vec<(u16, Value)>, hide: bool) {
        for ((key, hidden), guest) in HIDE_FLAGS.into_iter().zip(self.flags) {
            let value = match guest {
                VisibilityFlag::Other => continue,
                VisibilityFlag::Unset => Value::Null,
                VisibilityFlag::Bool(v) => Value::Bool(v),
            };
            set_prop(props, key, if hide { Value::Bool(hidden) } else { value });
        }
        for (key, guest) in SIZES.into_iter().zip(self.sizes) {
            let value = match guest {
                Dimension::Other => continue,
                Dimension::Unset => Value::Null,
                Dimension::I32(n) => Value::I32(n),
                Dimension::I64(n) => Value::I64(n),
                Dimension::F64(n) => Value::F64(n),
            };
            set_prop(props, key, if hide { Value::F64(0.0) } else { value });
        }
    }
}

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

const MAX_STRIPPED_UNITS: usize = 64;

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
        if !has_word_list(&slot.1) {
            slot.1 = value;
        }
    } else {
        props.push((key, value));
    }
}

// gd.k numbers Words and WPatch values in decode order across the whole
// batch, including nested props. Removing one changes later patch targets
// and can make Leyline reject the entire batch.
fn has_word_list(value: &Value) -> bool {
    match value {
        Value::Words(_) | Value::WPatch { .. } => true,
        Value::Arr(items) => items.iter().any(has_word_list),
        Value::Obj(items) => items.iter().any(|(_, v)| has_word_list(v)),
        Value::Map(items) => items.iter().any(|(_, v)| has_word_list(v)),
        _ => false,
    }
}

fn value_units(value: &Value) -> usize {
    fn walk(value: &Value, limit: usize) -> usize {
        match value {
            Value::Str(s) => 1usize.saturating_add(s.len() / 256),
            Value::Arr(items) => {
                let mut used = 1usize;
                for item in items {
                    if used > limit {
                        return used;
                    }
                    used = used.saturating_add(walk(item, limit - used));
                }
                used
            }
            Value::Obj(items) => {
                let mut used = 1usize;
                for (_, v) in items {
                    if used > limit {
                        return used;
                    }
                    used = used.saturating_add(walk(v, limit - used));
                }
                used
            }
            Value::Map(items) => {
                let mut used = 1usize;
                for (_, v) in items {
                    if used > limit {
                        return used;
                    }
                    used = used.saturating_add(walk(v, limit - used));
                }
                used
            }
            _ => 1,
        }
    }
    walk(value, MAX_STRIPPED_UNITS)
}

fn save_stripped_prop(
    stripped: &mut Vec<(u16, Value)>,
    used_units: &mut usize,
    key: u16,
    value: Value,
) {
    let units = value_units(&value);
    if let Some(pos) = stripped.iter().position(|(k, _)| *k == key) {
        let old_units = value_units(&stripped[pos].1);
        let next = used_units.saturating_sub(old_units).saturating_add(units);
        if next <= MAX_STRIPPED_UNITS {
            stripped[pos].1 = value;
            *used_units = next;
        } else {
            // Drop both the oversized replacement and the now-stale saved value.
            stripped.remove(pos);
            *used_units = used_units.saturating_sub(old_units);
        }
    } else if used_units.saturating_add(units) <= MAX_STRIPPED_UNITS {
        stripped.push((key, value));
        *used_units = used_units.saturating_add(units);
    }
}

fn emit_node_restore(id: i32, info: &mut NodeInfo, out: &mut Vec<Op>) -> bool {
    if !info.host_hidden && info.stripped.is_empty() {
        return false;
    }
    let mut props = std::mem::take(&mut info.stripped);
    if info.host_hidden {
        info.layout.write(&mut props, false);
        info.host_hidden = false;
    }
    if info.anim_stopped != 0 {
        for (bit, (key, _)) in ANIM_STOP_PROPS.into_iter().enumerate() {
            if info.anim_stopped & (1 << bit) != 0 && !props.iter().any(|(k, _)| *k == key) {
                props.push((key, Value::Null));
            }
        }
        info.anim_stopped = 0;
    }
    out.push(Op::Update { id, props });
    true
}

fn apply_hide(props: &mut Vec<(u16, Value)>, info: &mut NodeInfo) {
    info.host_hidden = true;
    info.layout.write(props, true);
    if info.kind.is_anim_or_image() && !info.has_non_cosmetic_media && !info.protected {
        let mut used_units = info
            .stripped
            .iter()
            .map(|(_, v)| value_units(v))
            .fold(0usize, usize::saturating_add);
        let mut kept = Vec::with_capacity(props.len());
        for (key, value) in props.drain(..) {
            if STRIP_MEDIA_PROPS.contains(&key) && !has_word_list(&value) {
                save_stripped_prop(&mut info.stripped, &mut used_units, key, value);
            } else if ANIM_STOP_PROPS.iter().any(|(k, _)| *k == key) && !has_word_list(&value) {
                // Keep the guest's original playback flags so a restore can
                // put them back instead of leaving the node paused or muted.
                save_stripped_prop(&mut info.stripped, &mut used_units, key, value);
            } else {
                kept.push((key, value));
            }
        }
        *props = kept;
        for (key, flag) in ANIM_STOP_PROPS {
            set_prop(props, key, Value::Bool(flag));
        }
        info.anim_stopped = (1 << ANIM_STOP_PROPS.len()) - 1;
    }
}

impl UiTree {
    fn clear(&mut self) {
        self.nodes.clear();
        self.hidden.clear();
        self.detached_parents.clear();
        self.call_surfaces.clear();
        self.call_paths.clear();
        self.active_root = None;
        self.exiting.clear();
        self.exiting_order.clear();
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
            if self.exiting.remove(&id).is_some() {
                self.exiting_order.retain(|queued| *queued != id);
            }
            *info = NodeInfo {
                kind,
                parent: info.parent,
                children: std::mem::take(&mut info.children),
                non_cosmetic_leaf: kind == NodeKind::Other,
                ..NodeInfo::default()
            };
        }
        if is_pressable {
            info.is_pressable = true;
        }
        // An update forwarded on call entry already replaced these flags.
        // Do not append Null over the guest's newer playback state.
        if info.anim_stopped != 0 {
            for (bit, (key, _)) in ANIM_STOP_PROPS.iter().enumerate() {
                if has_prop(props, *key) {
                    info.anim_stopped &= !(1 << bit);
                }
            }
        }
        if !info.stripped.is_empty() && !props.is_empty() {
            // A guest Update carrying a previously stripped key supersedes the
            // saved value: if the node stays hidden, apply_hide saves the new
            // one; if it enters a call path, the guest Update passes through
            // and restore must not clobber it with the older snapshot.
            for (k, _) in props {
                if let Some(pos) = info.stripped.iter().position(|(sk, _)| sk == k) {
                    info.stripped.remove(pos);
                    if info.stripped.is_empty() {
                        break;
                    }
                }
            }
        }
        info.layout.observe(props);
        if self.call_surfaces.contains(&id) {
            return;
        }
        if info.kind == NodeKind::Video || has_call_surface(props) {
            self.call_surfaces.insert(id);
            self.hidden.remove(&id);
            return;
        }
        let mut aid_slots: [Option<&str>; 3] = [None; 3];
        let mut label_str = "";
        let mut text_opt: Option<&str> = None;
        let mut has_asset = false;
        let mut has_hint_label = false;
        let mut has_on = false;
        let mut has_bg = false;
        let mut has_visual_bg = false;
        let mut has_pill_num = false;
        let mut has_non_cosmetic_anim_layer = false;
        let mut has_row_actions = false;
        let mut has_row_name_prop = false;
        let mut has_media_uri = false;
        let mut artboard_frame = false;
        let mut first_flex = true;
        let mut first_shrink = true;
        let mut first_font_size = true;
        let mut first_border_w = true;
        let mut first_radius = true;
        let mut first_artboard = true;
        for (k, v) in props {
            match *k {
                ACCESSIBILITY_ID => {
                    if aid_slots[0].is_none() {
                        if let Value::Str(s) = v {
                            if !s.is_empty() {
                                aid_slots[0] = Some(s.as_str());
                            }
                        }
                    }
                }
                NATIVE_ID => {
                    if aid_slots[1].is_none() {
                        if let Value::Str(s) = v {
                            if !s.is_empty() {
                                aid_slots[1] = Some(s.as_str());
                            }
                        }
                    }
                }
                ID_PROP => {
                    if aid_slots[2].is_none() {
                        if let Value::Str(s) = v {
                            if !s.is_empty() {
                                aid_slots[2] = Some(s.as_str());
                            }
                        }
                    }
                }
                ACCESSIBILITY_LABEL => {
                    has_hint_label = true;
                    if label_str.is_empty() {
                        if let Value::Str(s) = v {
                            label_str = s.as_str();
                        }
                    }
                }
                ACCESSIBILITY_HINT
                | ACCESSIBILITY_ROLE_DESC
                | ACCESSIBILITY_TAP_LABEL
                | PARITY_LABEL
                | PARITY_EXPLICIT_LABEL
                | ACCESSIBILITY_TEXT => {
                    has_hint_label = true;
                }
                TEXT => {
                    if text_opt.is_none() {
                        if let Value::Str(s) = v {
                            text_opt = Some(s.as_str());
                        }
                    }
                }
                ROW_ACTIONS | ROW_ACCESSIBILITY_ACTIONS | ROW_ACTIONS_TARGET
                | ACCESSIBILITY_GRID => {
                    has_row_actions = true;
                }
                ELLIPSIZE => has_row_name_prop = true,
                FLEX if first_flex => {
                    first_flex = false;
                    if matches!(v, Value::F64(n) if *n > 0.0)
                        || matches!(v, Value::I32(n) if *n > 0)
                        || matches!(v, Value::I64(n) if *n > 0)
                    {
                        has_row_name_prop = true;
                    }
                }
                SHRINK if first_shrink => {
                    first_shrink = false;
                    if matches!(v, Value::Bool(true)) {
                        has_row_name_prop = true;
                    }
                }
                FONT_SIZE if first_font_size => {
                    first_font_size = false;
                    if matches!(v, Value::F64(n) if *n >= 14.0)
                        || matches!(v, Value::I32(n) if *n >= 14)
                        || matches!(v, Value::I64(n) if *n >= 14)
                    {
                        has_row_name_prop = true;
                    }
                }
                BACKGROUND | BACKGROUND_GRADIENT => {
                    has_bg = true;
                    if is_non_zero_visual_prop(v) {
                        has_visual_bg = true;
                    }
                }
                BORDER_WIDTH if first_border_w => {
                    first_border_w = false;
                    if matches!(v, Value::F64(n) if *n > 0.0)
                        || matches!(v, Value::I32(n) if *n > 0)
                        || matches!(v, Value::I64(n) if *n > 0)
                    {
                        has_pill_num = true;
                    }
                }
                RADIUS if first_radius => {
                    first_radius = false;
                    if matches!(v, Value::F64(n) if *n > 0.0)
                        || matches!(v, Value::I32(n) if *n > 0)
                        || matches!(v, Value::I64(n) if *n > 0)
                    {
                        has_pill_num = true;
                    }
                }
                ON => has_on = true,
                URI | SRC | POSTER | ICON | IMAGE => {
                    has_asset = true;
                    if matches!(v, Value::Str(s) if !s.is_empty()) {
                        has_media_uri = true;
                    }
                }
                ARTBOARD => {
                    has_asset = true;
                    has_non_cosmetic_anim_layer = true;
                    if first_artboard {
                        first_artboard = false;
                        if let Value::Str(s) = v {
                            artboard_frame = s.eq_ignore_ascii_case("frame");
                        }
                    }
                }
                STATE_MACHINE | FRAME_NAME | REFERENCED_ASSETS | VIEW_MODEL_INSTANCE | ANIMS => {
                    has_asset = true;
                    has_non_cosmetic_anim_layer = true;
                }
                CACHE_KEY | IMAGE_POOL | FALLBACK | LEADING_ICON | POOL => {
                    has_asset = true;
                }
                _ => {}
            }
        }
        let aid_primary = aid_slots[0].unwrap_or_default();
        let mut aids_buf = [""; 3];
        let mut aid_len = 0usize;
        for s in aid_slots.into_iter().flatten() {
            aids_buf[aid_len] = s;
            aid_len += 1;
        }
        let aids = &aids_buf[..aid_len];

        // An explicit new primary identity replaces the old classification.
        // Partial size, fill, and motion updates have no such meaning.
        if !aid_primary.is_empty() {
            info.is_promo = false;
            info.is_pending = false;
        }
        if matches_promo_with_ids(
            aid_primary,
            aids,
            label_str,
            text_opt.unwrap_or_default(),
            is_pressable,
        ) {
            info.is_promo = true;
        }
        if is_pending_count_id(aid_primary) {
            info.is_pending = true;
        }
        if has_row_actions {
            info.has_row_actions = true;
        }
        if has_non_cosmetic_anim_layer {
            info.has_anim_layer_props = true;
        }
        if has_row_name_prop {
            info.is_row_name_text = true;
            info.non_cosmetic_leaf = true;
        }
        let has_id = !aids.is_empty();
        if has_id {
            let mut toks = [IdTokens::new(), IdTokens::new(), IdTokens::new()];
            for (i, &a) in aids.iter().enumerate() {
                toks[i] = tokenize_id(a);
            }
            let pairs = |i: usize| (aids[i], toks[i].as_slice());
            let mut id_deco = false;
            let mut id_tag = false;
            let mut bare_tag = false;
            let mut excl_subtree = false;
            let mut any_excl_id = false;
            let mut any_row_name_effect = false;
            let mut any_tag_icon = false;
            let mut any_server_tag_surface = false;
            let mut any_non_server_tag_wrapper = false;
            let mut any_banner_container = false;
            let mut any_profile_or_row = false;
            let mut any_profile_card = false;
            let mut any_row_nameplate = false;
            let mut any_non_cosmetic_anim_id = false;
            let mut any_protected = false;
            let mut any_avatar = false;
            let mut any_non_cosmetic_id = false;
            const COSMETIC_ID_HINTS: &str = "\
tag\n\
decorat\n\
nameplate\n\
frame\n\
effect\n\
collectible\n\
clan\n\
guild\n\
badge\n\
chiplet\n\
rive\n\
lottie";
            for i in 0..aid_len {
                let (a, t) = pairs(i);
                id_deco |= matches_decoration_id_tokens(a, t);
                id_tag |= matches_server_tag_tokens(a, t);
                bare_tag |= is_bare_tag_compound_tokens(a, t);
                excl_subtree |= is_excluded_subtree_tokens(t);
                any_excl_id |= is_excluded_cosmetic_surface(t)
                    || contains_ignore_ascii_case(a, "message.content");
                any_row_name_effect |= is_row_name_effect(a);
                any_tag_icon |= is_tag_icon_tokens(t);
                any_server_tag_surface |= is_server_tag_surface_tokens(a, t);
                any_non_server_tag_wrapper |= is_non_server_tag_wrapper_tokens(t);
                let is_banner = is_banner_container_id(a);
                any_banner_container |= is_banner;
                any_profile_or_row |= is_profile_or_row_surface_tokens(a, t);
                any_profile_card |= is_banner || is_profile_card_surface_tokens(t);
                any_row_nameplate |= is_row_nameplate_surface_tokens(a, t);
                any_non_cosmetic_anim_id |= has_non_cosmetic_anim_token(t, false, true);
                any_protected |= is_protected_container_tokens(a, t);
                any_avatar |= is_avatar_id(a, t);
                any_non_cosmetic_id |= !any_line_contains_icase(a, COSMETIC_ID_HINTS);
            }
            let excl_surface = !id_deco && !id_tag && (excl_subtree || any_excl_id);
            info.excluded_subtree |= excl_subtree;
            if excl_subtree {
                // A recycled content or settings node can still be GONE
                // because of the previous occupant's decoration or badge.
                info.cosmetic_hidden = false;
                info.layout_collapse = false;
                info.id_deco = false;
                info.id_tag = false;
                info.bare_tag_id = false;
                info.is_tag_icon_id = false;
            }
            info.excluded_surface = excl_surface;
            info.id_deco |= !excl_subtree && (id_deco || (info.kind.is_anim() && any_row_name_effect));
            info.id_tag |= !excl_subtree && id_tag;
            info.bare_tag_id |= !excl_subtree && !id_tag && bare_tag;
            info.is_tag_icon_id |= !excl_subtree && (id_tag || bare_tag) && any_tag_icon;
            info.server_tag_surface |= !excl_subtree && any_server_tag_surface;
            info.non_server_tag_surface |= !id_tag && any_non_server_tag_wrapper;
            info.banner_container |=
                !excl_subtree && !info.id_deco && !info.id_tag && any_banner_container;
            let cosmetic_id = id_deco || id_tag || bare_tag;
            info.profile_surface |= !excl_subtree && !cosmetic_id && any_profile_or_row;
            info.profile_card_surface |= !excl_subtree && !cosmetic_id && any_profile_card;
            info.row_nameplate_surface |= !excl_subtree && !cosmetic_id && any_row_nameplate;
            info.non_cosmetic_anim_id |= any_non_cosmetic_anim_id;
            info.protected |= !info.id_deco
                && !info.id_tag
                && !info.is_promo
                && !info.is_pending
                && any_protected;
            if any_avatar {
                info.is_avatar = true;
            }
            info.has_non_cosmetic_id |= any_non_cosmetic_id;
            if info.excluded_surface {
                info.asset_deco = false;
                info.asset_tag = false;
                info.hint_deco = false;
                info.hint_tag = false;
            }
        }
        if has_asset {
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
                if artboard_frame {
                    info.has_profile_card_frame_artboard = true;
                }
            }
            if info.kind.is_anim_or_image() && has_media_uri {
                info.non_cosmetic_leaf = !info.asset_deco
                    && !info.asset_tag
                    && !info.id_deco
                    && !info.id_tag
                    && !info.has_cdn_assets_anim;
            }
        }
        if let Some(text) = text_opt {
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
        if has_bg {
            info.has_visual_bg = has_visual_bg;
        }
        if info.has_visual_bg || has_pill_num || info.id_tag || info.asset_tag {
            info.has_pill_style = true;
        }
        info.is_small_spacer = info.kind == NodeKind::View
            && !has_id
            && !info.has_non_cosmetic_id
            && !info.has_visual_bg
            && !info.is_pressable
            && !info.has_row_actions
            && !has_on
            && !info.layout.flex_positive()
            && info.layout.both_sizes_known_small();
        if !info.id_tag
            && !info.asset_tag
            && (has_hint_label || text_opt.is_some())
            && props.iter().any(|(k, v)| {
                (HINT_AND_LABEL_KEYS.contains(k) || *k == TEXT)
                    && visit_value_strings(v, 0, is_non_server_tag_label_str)
            })
        {
            info.non_server_tag_surface = true;
        }
        let mut deco_hint: Option<bool> = None;
        if has_hint_label {
            let allow_hint = !info.excluded_surface
                && !info.protected
                && !info.banner_container
                && !info.has_non_cosmetic_id;
            if allow_hint {
                let hit = matches_decoration_hint(props);
                deco_hint = Some(hit);
                info.hint_deco |= hit;
                info.hint_tag |= !info.non_server_tag_surface && matches_server_tag_hint(props);
            }
        }
        if info.direct_decoration() {
            info.has_widget_anim_props = false;
        } else if (!has_hint_label || !deco_hint.unwrap_or_else(|| matches_decoration_hint(props)))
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
            if let Some(exit) = self.exiting.get_mut(&child) {
                if exit.info.parent == Some(parent_id) {
                    exit.info.parent = None;
                }
            }
            if let Some(node) = self.nodes.get_mut(&child) {
                if node.parent == Some(parent_id) {
                    node.parent = None;
                }
            }
        }
        for &child in &ids {
            // Indexed edits keep null slots. A slot alone cannot replace
            // the exiting Android view or its saved layout on revive.
            if let Some(exit) = self.exiting.get_mut(&child) {
                exit.info.parent = Some(parent_id);
            } else {
                self.nodes.entry(child).or_default().parent = Some(parent_id);
            }
        }
        self.nodes.entry(parent_id).or_default().children = ids;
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

    #[cfg(test)]
    fn revive(&mut self, id: i32) -> bool {
        self.revive_into(id, &mut Vec::new())
    }

    /// A revive restores the whole subtree, including descendants hidden by
    /// `collect_descendants_hidden`, and any deleted call-surface metadata
    /// stashed by `remove`. The visited set terminates a malformed cyclic list.
    fn revive_into(&mut self, id: i32, revived: &mut Vec<i32>) -> bool {
        let mut restored_any = false;
        let mut seen = HashSet::new();
        let mut stack = vec![id];
        while let Some(node) = stack.pop() {
            if !seen.insert(node) {
                continue;
            }
            if let Some(exit) = self.exiting.remove(&node) {
                self.exiting_order.retain(|queued| *queued != node);
                // Create retires the old generation. Keep the saved list in
                // place on the common path instead of rebuilding it with
                // a linear contains() for each child.
                match self.nodes.entry(node) {
                    std::collections::hash_map::Entry::Vacant(slot) => {
                        slot.insert(exit.info);
                    }
                    std::collections::hash_map::Entry::Occupied(mut slot) => {
                        let live = slot.get_mut();
                        if live.children.is_empty() {
                            live.children = exit.info.children;
                        }
                    }
                }
                if exit.call_surface {
                    self.call_surfaces.insert(node);
                }
                restored_any = true;
            }
            self.hidden.remove(&node);
            let stored_parent = self.nodes.get(&node).and_then(|n| n.parent);
            let parent_gone = stored_parent.is_some_and(|p| !self.nodes.contains_key(&p));
            if let Some(info) = self.nodes.get_mut(&node) {
                if parent_gone {
                    info.parent = None;
                }
                info.cosmetic_hidden = false;
                info.layout_collapse = false;
                if info.host_hidden || !info.stripped.is_empty() {
                    revived.push(node);
                }
                let children = info.children.clone();
                for child in &children {
                    if let Some(child_info) = self.nodes.get_mut(child) {
                        if child_info.parent.is_none() {
                            child_info.parent = Some(node);
                        }
                    }
                }
                stack.extend(children);
            }
        }
        // A parent restored before its children had no child entries to link
        // yet. Reattach restored children after the whole subtree is present.
        for &node in &seen {
            let children = match self.nodes.get(&node) {
                Some(info) => info.children.clone(),
                None => continue,
            };
            for child in children {
                if let Some(child_info) = self.nodes.get_mut(&child) {
                    if child_info.parent.is_none() {
                        child_info.parent = Some(node);
                    }
                }
            }
        }
        restored_any
    }

    fn remove(&mut self, id: i32) {
        self.hidden.remove(&id);
        let was_surface = self.call_surfaces.remove(&id);
        // Delete clears only this node's list. The second pass retires
        // its detached flag in wire order, after translating earlier edits.
        if let Some(removed) = self.nodes.remove(&id) {
            if self.active_root == Some(id) {
                self.active_root = None;
            }
            for &child in &removed.children {
                if let Some(node) = self.nodes.get_mut(&child) {
                    if node.parent == Some(id) {
                        node.parent = None;
                    }
                }
            }
            while self.exiting.len() >= MAX_EXITING {
                let Some(old) = self.exiting_order.pop_front() else {
                    break;
                };
                self.exiting.remove(&old);
            }
            self.exiting_order.push_back(id);
            self.exiting.insert(
                id,
                ExitingNode {
                    info: removed,
                    call_surface: was_surface,
                },
            );
        }
    }

    fn promote_root(&mut self, id: i32) {
        self.active_root = Some(id);
        self.hidden.remove(&id);
        if let Some(info) = self.nodes.get_mut(&id) {
            info.parent = None;
            info.cosmetic_hidden = false;
            info.layout_collapse = false;
        }
    }

    fn is_active_root(&self, id: i32) -> bool {
        self.active_root == Some(id)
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
        fn walk(tree: &UiTree, id: i32, is_root: bool, depth: u8, seen: &mut SmallSeen) -> bool {
            if depth == 0 || !seen.insert(id) {
                return false;
            }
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
        let mut seen = SmallSeen::new();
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
            || self.is_in_call_context(id)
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
                || self.call_surfaces.contains(&anc_id)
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

    /// Includes wrappers that determine whether the tile has a visible rect.
    fn is_in_call_context(&self, id: i32) -> bool {
        self.call_paths.contains(&id)
    }

    fn is_descendant_of(&self, id: i32, ancestor: i32) -> bool {
        if id == ancestor {
            return true;
        }
        let mut cur = self.nodes.get(&id).and_then(|n| n.parent);
        for _ in 0..8 {
            let Some(node) = cur else {
                return false;
            };
            if node == ancestor {
                return true;
            }
            cur = self.nodes.get(&node).and_then(|n| n.parent);
        }
        false
    }

    /// Build this once per structural change. Walk down from actual
    /// surfaces first, then up from their parents, never down from an
    /// ancestor. The two walks have separate visited sets so nested
    /// surfaces cannot truncate one another's path.
    fn refresh_call_paths(&mut self) {
        self.call_paths.clear();
        if self.call_surfaces.is_empty() {
            return;
        }
        let mut stack: Vec<_> = self.call_surfaces.iter().copied().collect();
        while let Some(id) = stack.pop() {
            if !self.call_paths.insert(id) {
                continue;
            }
            if let Some(node) = self.nodes.get(&id) {
                stack.extend(
                    node.children.iter().copied().filter(|child| {
                        self.nodes.get(child).is_some_and(|n| n.parent == Some(id))
                    }),
                );
            }
        }
        let mut ancestors = HashSet::new();
        for &root in &self.call_surfaces {
            let mut cur = self.nodes.get(&root).and_then(|n| n.parent);
            while let Some(id) = cur {
                if !ancestors.insert(id) {
                    break;
                }
                cur = self.nodes.get(&id).and_then(|n| n.parent);
            }
        }
        self.call_paths.extend(ancestors);
        for id in &self.call_paths {
            self.hidden.remove(id);
            if let Some(info) = self.nodes.get_mut(id) {
                info.cosmetic_hidden = false;
                info.layout_collapse = false;
            }
        }
        if self.call_paths.contains(&SLEEPY_ROW.load(Ordering::Acquire)) {
            reset_sleepy_row();
        }
    }

    // Keep stale entries for the guest's next indexed edit. Replaying a
    // synthetic list must not steal a view that moved to another parent or was
    // promoted to the window root, so filter to live children that still
    // belong to this parent instead of skipping restoration entirely.
    fn current_children(&self, id: i32) -> Option<Vec<i32>> {
        let node = self.nodes.get(&id)?;
        // Deleted ids stay in the list: gd.c indexes the guest's original
        // child array, and aq.smali skips null views while storing the full
        // array length. Only live children that moved away are omitted.
        Some(
            node.children
                .iter()
                .copied()
                .filter(|c| {
                    *c != id
                        && self.nodes.get(c).is_none_or(|n| n.parent == Some(id))
                })
                .collect(),
        )
    }

    fn exiting_has_call_surface(&self, id: i32) -> bool {
        if !self.exiting.contains_key(&id) {
            return false;
        }
        let mut seen = HashSet::new();
        let mut stack = vec![id];
        while let Some(node) = stack.pop() {
            if !seen.insert(node) {
                continue;
            }
            if self.call_surfaces.contains(&node) || self.call_paths.contains(&node) {
                return true;
            }
            if let Some(exit) = self.exiting.get(&node) {
                if exit.call_surface {
                    return true;
                }
                stack.extend(exit.info.children.iter().copied());
            }
            if let Some(info) = self.nodes.get(&node) {
                stack.extend(
                    info.children
                        .iter()
                        .copied()
                        .filter(|c| self.call_surfaces.contains(c) || self.exiting.contains_key(c)),
                );
            }
        }
        false
    }

    fn has_stale_child(&self, id: i32) -> bool {
        self.nodes.get(&id).is_some_and(|node| {
            node.children.iter().any(|child| {
                *child == id
                    || self
                        .nodes
                        .get(child)
                        .is_none_or(|n| n.parent != Some(id))
            })
        })
    }

    // Forgetting a hide in Rust does not change the Android view. Undo
    // only our own overrides, using the latest guest values, after the
    // last partial update and before the next root reset.
    fn restore_call_paths(
        &mut self,
        out: &mut Vec<Op>,
        budget: &mut usize,
    ) -> Result<(), &'static str> {
        let mut restore: Vec<i32> = self
            .call_paths
            .iter()
            .copied()
            .chain(self.active_root)
            .filter(|id| {
                self.nodes
                    .get(id)
                    .is_some_and(|n| n.host_hidden || !n.stripped.is_empty())
                    || self.detached_parents.contains(id)
            })
            .collect();
        restore.sort_unstable();
        restore.dedup();
        for id in restore {
            let full_len = self.nodes.get(&id).map_or(0, |n| n.children.len());
            let is_root = self.active_root == Some(id);
            if let Some(info) = self.nodes.get_mut(&id) {
                emit_node_restore(id, info, out);
                if is_root {
                    info.cosmetic_hidden = false;
                }
            }
            if is_root {
                self.hidden.remove(&id);
            }
            if self.detached_parents.contains(&id) {
                if let Some(list) = self.current_children(id) {
                    let complete = list.len() == full_len;
                    *budget = budget
                        .checked_sub(list.len())
                        .ok_or("quiet: restored child lists over cap; UI filtering off")?;
                    out.push(Op::Children { id, ids: list });
                    if complete {
                        self.detached_parents.remove(&id);
                    }
                }
            }
        }
        Ok(())
    }

    fn restore_revived(&mut self, revived: &[i32], out: &mut Vec<Op>) {
        if revived.is_empty() {
            return;
        }
        let mut ids = revived.to_vec();
        ids.sort_unstable();
        ids.dedup();
        for id in ids {
            if self.hidden.contains(&id) {
                continue;
            }
            if let Some(info) = self.nodes.get_mut(&id) {
                emit_node_restore(id, info, out);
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
            seen: &mut SmallSeen,
        ) -> bool {
            if depth > 8 || !seen.insert(id) {
                return false;
            }
            let Some(info) = tree.nodes.get(&id) else {
                return false;
            };
            if info.protected
                || tree.call_surfaces.contains(&id)
                || info.is_avatar
                || info.is_banner
                || info.excluded_subtree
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
        let Some(info) = self.nodes.get(&root) else {
            return false;
        };
        if info.protected
            || self.call_surfaces.contains(&root)
            || info.is_avatar
            || info.is_banner
            || info.excluded_subtree
            || info.has_non_cosmetic_media
        {
            return true;
        }
        if info.children.is_empty() {
            return false;
        }
        let mut seen = SmallSeen::new();
        seen.insert(root);
        info.children
            .iter()
            .any(|&c| walk(self, c, false, ignore_short_tag_text, 1, &mut seen))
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
            seen: &mut SmallSeen,
        ) -> bool {
            if depth == 0 || !seen.insert(id) {
                return false;
            }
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
        let mut seen = SmallSeen::new();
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
                        && !self.is_in_call_context(info.children[0])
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

    // A former gap or all-cosmetic wrapper can acquire a fill or a
    // real child on chat return. Retire only inferences about layout.
    fn release_layout_collapses(&mut self, changed: &[i32]) -> Vec<i32> {
        let mut released = Vec::new();
        for &start in changed {
            let mut cur = Some(start);
            for _ in 0..8 {
                let Some(id) = cur else { break };
                let Some(info) = self.nodes.get(&id) else { break };
                if !info.layout_collapse || !self.hidden.contains(&id) {
                    break;
                }
                if self.is_empty_spacer(id)
                    || (!info.children.is_empty()
                        && info.children.iter().all(|c| {
                            self.is_cosmetic_hidden(*c, true, true) || self.is_empty_spacer(*c)
                        }))
                {
                    break;
                }
                cur = info.parent;
                self.hidden.remove(&id);
                if let Some(info) = self.nodes.get_mut(&id) {
                    info.cosmetic_hidden = false;
                    info.layout_collapse = false;
                }
                released.push(id);
            }
        }
        released
    }

    fn is_empty_spacer(&self, id: i32) -> bool {
        self.nodes.get(&id).is_some_and(|child| {
            child.kind == NodeKind::View
                && child.children.is_empty()
                && child.is_small_spacer
                && !child.is_pressable
                && !child.has_row_actions
                && !child.layout.flex_positive()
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
            let can_hide = !self.is_active_root(child_id)
                && self.nodes.get(&child_id).is_some_and(|c| {
                c.parent == Some(root)
                    && !c.protected
                    && !c.is_avatar
                    && !c.is_banner
                    && !c.excluded_subtree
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
        // Keep the window root out of every collapse pass, including
        // synthetic updates; its children are still evaluated independently.
        seen.extend(self.active_root);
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
                if tree.is_active_root(id) || tree.is_in_call_context(id) {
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

        let collapse_layout = |tree: &mut UiTree, newly: &mut HashSet<i32>, id| {
            if !mark_hidden(tree, newly, id, true) {
                return false;
            }
            if let Some(info) = tree.nodes.get_mut(&id) {
                info.layout_collapse = true;
            }
            true
        };

        for &id in &candidates {
            // Promo and pending badges use separate rules from cosmetics.
            // None may zero a live call's descendants on a partial update.
            if self.is_in_call_context(id) {
                continue;
            }
            let Some(info) = self.nodes.get(&id) else {
                continue;
            };
            let excluded = self.is_in_excluded_context(id);
            let anim_ctx = flags.decorations && self.is_cosmetic_anim_in_context(id);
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
            let real_media = info.is_avatar || info.is_banner || info.has_non_cosmetic_media;
            let deco_hit = !excluded
                && flags.decorations
                && allow_deco
                && !real_media
                && (info.children.is_empty()
                    || !self.subtree_has_protected_or_real_content(id, false));
            let tag_hit = !excluded
                && flags.server_tags
                && allow_tag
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
                let spacers_to_hide: Option<Vec<i32>> = {
                    let Some(info) = self.nodes.get(&id) else {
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
                            Some(
                                info.children
                                    .iter()
                                    .copied()
                                    .filter(|&c| self.is_empty_spacer(c))
                                    .collect(),
                            )
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                };
                if let Some(spacers) = spacers_to_hide {
                    changed_round |= collapse_layout(self, &mut newly_hidden, id);
                    for c in spacers {
                        changed_round |= collapse_layout(self, &mut newly_hidden, c);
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
                let mut trailing_spacers: Vec<i32> = Vec::new();
                if let Some(info) = self.nodes.get(&id) {
                    let children = &info.children;
                    if children.len() >= 2 {
                        // Collapse a trailing small fixed spacer right before detached cosmetic nodes.
                        let mut idx = children.len();
                        let mut next_is_cosmetic = false;
                        while idx > 0 {
                            idx -= 1;
                            let c = children[idx];
                            if self.is_cosmetic_hidden(c, flags.decorations, flags.server_tags) {
                                next_is_cosmetic = true;
                                continue;
                            }
                            if next_is_cosmetic && self.is_empty_spacer(c) {
                                trailing_spacers.push(c);
                                // Once hidden, this spacer counts as cosmetic_hidden for its predecessor.
                                next_is_cosmetic = true;
                                continue;
                            }
                            break;
                        }
                    }
                }
                for c in trailing_spacers {
                    changed_round |= collapse_layout(self, &mut newly_hidden, c);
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

struct SegmentError {
    reason: &'static str,
    resync: Vec<Op>,
}

fn snapshot_detached_parent(
    tree: &UiTree,
    snap_detached: &HashSet<i32>,
    saved: &mut HashMap<i32, Option<Vec<i32>>>,
    parent_id: i32,
) {
    if snap_detached.contains(&parent_id) {
        saved
            .entry(parent_id)
            .or_insert_with(|| tree.current_children(parent_id));
    }
}

fn snapshot_detached_of_child(
    tree: &UiTree,
    snap_detached: &HashSet<i32>,
    saved: &mut HashMap<i32, Option<Vec<i32>>>,
    child_id: i32,
) {
    if !snap_detached.is_empty() {
        if let Some(parent_id) = tree.nodes.get(&child_id).and_then(|n| n.parent) {
            snapshot_detached_parent(tree, snap_detached, saved, parent_id);
        }
    }
}

fn collect_detached_resync(
    tree: &UiTree,
    mut saved: Option<&mut HashMap<i32, Option<Vec<i32>>>>,
    budget: &mut usize,
) -> Option<(Vec<Op>, Vec<i32>)> {
    if tree.detached_parents.is_empty() {
        return Some((Vec::new(), Vec::new()));
    }
    let mut parents: Vec<i32> = tree.detached_parents.iter().copied().collect();
    parents.sort_unstable();
    let mut resync = Vec::with_capacity(parents.len());
    let mut resync_parents = Vec::with_capacity(parents.len());
    let mut rem = *budget;
    for &parent_id in &parents {
        let list = saved
            .as_deref_mut()
            .and_then(|map| map.remove(&parent_id))
            .unwrap_or_else(|| tree.current_children(parent_id));
        if let Some(ids) = list {
            rem = rem.checked_sub(ids.len())?;
            resync.push(Op::Children { id: parent_id, ids });
            resync_parents.push(parent_id);
        } else {
            resync_parents.push(parent_id);
        }
    }
    *budget = rem;
    Some((resync, resync_parents))
}

// Do not abandon View.GONE and zero-size overrides on a permanent
// pass-through. Keep this recovery bounded to scalar layout props, even
// when the rejected batch or a stored media source is very large.
fn append_layout_resync(tree: &UiTree, out: &mut Vec<Op>) {
    let mut ids: Vec<_> = tree.nodes.iter()
        .filter_map(|(&id, n)| n.host_hidden.then_some(id))
        .collect();
    ids.sort_unstable();
    for id in ids {
        let mut props = Vec::with_capacity(HIDE_FLAGS.len() + SIZES.len());
        tree.nodes[&id].layout.write(&mut props, false);
        out.push(Op::Update { id, props });
    }
}

fn stop_resync(tree: &UiTree) -> Vec<Op> {
    let mut budget = MAX_UI_BATCH / size_of::<i32>();
    let mut out = collect_detached_resync(tree, None, &mut budget)
        .map_or_else(Vec::new, |(ops, _)| ops);
    append_layout_resync(tree, &mut out);
    out
}

fn prepend_resync_and_stop(
    tree: &mut UiTree,
    reason: &str,
    resync: Vec<Op>,
    batch: &[u8],
) -> Action {
    stop_ui_filter(tree, reason);
    // gq.e accepts a recovery batch only if the first op is Root(0).
    // The reset discards every view and list the prefix could repair.
    if batch.starts_with(&[1, 5, 0, 0, 0, 0]) {
        return Action::Pass;
    }
    if !resync.is_empty() && batch.first() == Some(&1) {
        let mut out = encode_ops(&resync);
        out.extend_from_slice(&batch[1..]);
        Action::Replace(out)
    } else {
        Action::Pass
    }
}

/// Mirror guest lists first, then replay changes to the host cache in wire
/// order. A call or near-limit batch can only repair earlier sink changes.
fn filter_segment(
    segment: &mut [Op],
    tree: &mut UiTree,
    flags: Option<FilterFlags>,
    changed: &mut bool,
    collapsed: &mut usize,
    edit_budget: &mut usize,
) -> Result<Vec<Op>, SegmentError> {
    // On error the caller clears the tree after resync. Only the detached
    // set and the previous child lists participate in that repair.
    let snap_detached = tree.detached_parents.clone();
    let snap_budget = *edit_budget;
    let mut saved_detached: HashMap<i32, Option<Vec<i32>>> = HashMap::new();

    match filter_segment_inner(
        segment,
        tree,
        flags,
        changed,
        collapsed,
        edit_budget,
        &snap_detached,
        &mut saved_detached,
    ) {
        Ok(extra) => Ok(extra),
        Err(reason) => {
            tree.detached_parents = snap_detached;
            let mut resync_budget = snap_budget;
            let resync = if let Some((ops, parents)) =
                collect_detached_resync(tree, Some(&mut saved_detached), &mut resync_budget)
            {
                *edit_budget = resync_budget;
                for parent_id in parents {
                    tree.detached_parents.remove(&parent_id);
                }
                ops
            } else {
                Vec::new()
            };
            Err(SegmentError { reason, resync })
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn filter_segment_inner(
    segment: &mut [Op],
    tree: &mut UiTree,
    flags: Option<FilterFlags>,
    changed: &mut bool,
    collapsed: &mut usize,
    edit_budget: &mut usize,
    snap_detached: &HashSet<i32>,
    saved_detached: &mut HashMap<i32, Option<Vec<i32>>>,
) -> Result<Vec<Op>, &'static str> {
    let mut created_or_updated = HashSet::new();
    let mut deleted = HashSet::new();
    let mut touched = Vec::new();
    let mut revived = Vec::new();
    let mut shape_changes = Vec::new();
    let mut released = Vec::new();
    let mut translated = HashSet::new();
    let mut edit_lists: Vec<(usize, Option<Vec<i32>>)> = Vec::new();
    // The pre-scan puts every batch mentioning an existing path into
    // mirror-only mode. Unrelated list churn cannot change those paths.
    let may_move_call = flags.is_none() && !tree.call_surfaces.is_empty();
    let mut paths_changed = false;

    for (idx, op) in segment.iter().enumerate() {
        if let Op::Create { id, .. } | Op::Update { id, .. }
            | Op::Children { id, .. } | Op::ChildEdits { id, .. } = op
        {
            if tree.hidden.contains(id) && tree.nodes.get(id).is_some_and(|n| n.layout_collapse) {
                shape_changes.push(*id);
            }
        }
        match op {
            Op::Create { id, props, .. } | Op::Update { id, props } => {
                let kind = match op {
                    Op::Create { kind, .. } => Some(NodeKind::from_wire(kind)),
                    _ => None,
                };
                let was_surface = tree.call_surfaces.contains(id);
                let old_hide = tree.hidden.contains(id);
                tree.upsert_props(*id, kind, props, pressable(props));
                if old_hide {
                    let info = &tree.nodes[id];
                    if kind.is_some() || (!info.cosmetic_hidden && !info.is_promo && !info.is_pending) {
                        // Create and identity updates can replace the only
                        // decoration without sending another Children op.
                        if let Some(parent) = info.parent {
                            shape_changes.push(parent);
                        }
                        tree.hidden.remove(id);
                        released.push(*id);
                    }
                }
                paths_changed |= was_surface != tree.call_surfaces.contains(id);
                if flags.is_some() {
                    created_or_updated.insert(*id);
                    deleted.remove(id);
                    touched.push(*id);
                }
            }
            Op::Children { id, ids } => {
                if !snap_detached.is_empty() {
                    snapshot_detached_parent(tree, snap_detached, saved_detached, *id);
                    for &child in ids {
                        snapshot_detached_of_child(tree, snap_detached, saved_detached, child);
                    }
                }
                paths_changed |= may_move_call;
                tree.set_children(*id, ids.clone());
                if flags.is_some() {
                    touched.push(*id);
                    touched.extend_from_slice(ids);
                }
            }
            Op::ChildEdits { id, edits } => {
                if !snap_detached.is_empty() {
                    snapshot_detached_parent(tree, snap_detached, saved_detached, *id);
                    for (_, _, ins) in edits {
                        for &child in ins {
                            snapshot_detached_of_child(tree, snap_detached, saved_detached, child);
                        }
                    }
                }
                paths_changed |= may_move_call;
                tree.apply_child_edits(*id, edits)?;
                let children = &tree.nodes[id].children;
                if flags.is_some() || (tree.detached_parents.contains(id) && translated.insert(*id)) {
                    // A mirror-only edit restores the entire list once.
                    // A tiny edit can expand to a large list repeatedly.
                    *edit_budget = edit_budget.checked_sub(children.len())
                        .ok_or("quiet: expanded child lists over cap; UI filtering off")?;
                    edit_lists.push((idx, Some(children.clone())));
                }
                if flags.is_some() {
                    touched.push(*id);
                    for (_, _, ins) in edits {
                        touched.extend_from_slice(ins);
                    }
                }
            }
            Op::Delete { ids } => {
                if !snap_detached.is_empty() {
                    for &id in ids {
                        snapshot_detached_parent(tree, snap_detached, saved_detached, id);
                        snapshot_detached_of_child(tree, snap_detached, saved_detached, id);
                    }
                }
                paths_changed |= may_move_call;
                for &id in ids {
                    tree.remove(id);
                    if flags.is_some() {
                        deleted.insert(id);
                    }
                }
            }
            Op::Root { id } => {
                if *id != 0 {
                    snapshot_detached_of_child(tree, snap_detached, saved_detached, *id);
                    tree.promote_root(*id);
                    paths_changed = true;
                }
            }
            Op::NodeOp11 { id } => {
                if !snap_detached.is_empty() {
                    snapshot_detached_parent(tree, snap_detached, saved_detached, *id);
                }
                paths_changed |= tree.revive_into(*id, &mut revived);
            }
            _ => {}
        }
        // Count actual new IDs, including children with no Create. An
        // update-only batch or a root reset need not grow the tree at all.
        if tree.nodes.len() > MAX_TRACKED_NODES {
            return Err("quiet: UI tree over cap; UI filtering off");
        }
    }

    if paths_changed {
        tree.refresh_call_paths();
    }
    released.extend(tree.release_layout_collapses(&shape_changes));
    let newly_hidden = flags.map(|f| tree.resolve_hidden(&touched, f)).unwrap_or_default();
    if tree.hidden.len() > MAX_HIDDEN {
        return Err("quiet: hidden nodes over cap; UI filtering off");
    }
    let mut rewritten_parents = HashSet::new();
    let mut edit_cursor = 0usize;

    for (idx, op) in segment.iter_mut().enumerate() {
        let is_create = matches!(op, Op::Create { .. });
        match op {
            Op::Create { id, props, .. } | Op::Update { id, props } => {
                let is_row = SLEEPY_ROW.load(Ordering::Acquire) == *id;
                let in_call = tree.is_in_call_context(*id);
                if flags.is_none() {
                    if in_call {
                        continue;
                    }
                    if is_row && is_create {
                        reset_sleepy_row();
                    }
                    process_node_props(*id, props, false, changed);
                    continue;
                }
                if is_row && is_create {
                    reset_sleepy_row();
                }
                if in_call {
                    continue;
                }
                let Some(flags) = flags else { continue };
                process_node_props(*id, props, flags.haptics, changed);
                if tree.hidden.contains(id) {
                    let Some(info) = tree.nodes.get_mut(id) else { continue };
                    apply_hide(props, info);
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
                while edit_cursor < edit_lists.len() && edit_lists[edit_cursor].0 < idx {
                    edit_cursor += 1;
                }
                let mut edit_slot = edit_lists
                    .get_mut(edit_cursor)
                    .filter(|(at, _)| *at == idx);
                let was_detached = tree.detached_parents.contains(&id);
                if flags.is_none() && !was_detached {
                    continue;
                }
                let list = match op {
                    Op::Children { ids, .. } => ids,
                    _ => edit_slot
                        .as_deref_mut()
                        .and_then(|(_, slot)| slot.as_mut())
                        .ok_or("quiet: missing child list; UI filtering off")?,
                };
                let original_len = list.len();
                if flags.is_some() && tree.can_detach_children(id) {
                    list.retain(|c| !tree.hidden.contains(c));
                }
                if list.len() < original_len {
                    tree.detached_parents.insert(id);
                } else if was_detached {
                    tree.detached_parents.remove(&id);
                } else {
                    continue;
                }
                if let Some((_, slot)) = edit_slot {
                    if let Some(ids) = slot.take() {
                        *op = Op::Children { id, ids };
                    }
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

    let mut extra_ops = Vec::new();
    if paths_changed {
        tree.restore_call_paths(&mut extra_ops, edit_budget)?;
    }
    if !revived.is_empty() {
        tree.restore_revived(&revived, &mut extra_ops);
    }
    let mut repair_parents = HashSet::new();
    for id in released {
        if tree.hidden.contains(&id) {
            continue;
        }
        if let Some(info) = tree.nodes.get_mut(&id) {
            emit_node_restore(id, info, &mut extra_ops);
            if let Some(parent) = info.parent {
                if tree.detached_parents.contains(&parent) && !rewritten_parents.contains(&parent) {
                    repair_parents.insert(parent);
                }
            }
        }
    }
    let mut repair_parents: Vec<_> = repair_parents.into_iter().collect();
    repair_parents.sort_unstable();
    for id in repair_parents {
        if let Some(mut ids) = tree.current_children(id) {
            if flags.is_some() && tree.can_detach_children(id) {
                ids.retain(|c| !tree.hidden.contains(c));
            }
            if ids.len() == tree.nodes[&id].children.len() {
                tree.detached_parents.remove(&id);
            }
            *edit_budget = edit_budget.checked_sub(ids.len())
                .ok_or("quiet: restored child lists over cap; UI filtering off")?;
            extra_ops.push(Op::Children { id, ids });
            rewritten_parents.insert(id);
        }
    }
    let sleepy_row = SLEEPY_ROW.load(Ordering::Acquire);
    if sleepy_row != -1 {
        for op in segment.iter_mut() {
            if let Op::Create { id, props, .. } | Op::Update { id, props } = op {
                if !tree.is_in_call_context(*id) && tree.is_descendant_of(*id, sleepy_row) {
                    *changed |= rename_sleepy_text(props);
                }
            }
        }
    }

    *changed |= !extra_ops.is_empty();
    if flags.is_none() {
        return Ok(extra_ops);
    }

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
        let Some(info) = tree.nodes.get_mut(&id) else { continue };
        let mut props = Vec::new();
        apply_hide(&mut props, info);
        extra_ops.push(Op::Update { id, props });
        *collapsed += 1;
        *changed = true;
    }

    let mut resync_ids: Vec<i32> = parents_to_resync.into_iter().collect();
    resync_ids.sort_unstable();
    for parent_id in resync_ids {
        // Earlier synthetic lists may have filled the detach budget.
        if !tree.can_detach_children(parent_id) || tree.has_stale_child(parent_id) {
            continue;
        }
        if let Some(raw) = tree.current_children(parent_id) {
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
    // A row rewrite can insert two props, even on a mirror-only pass.
    if props.len() > u16::MAX as usize - 2 {
        if sleepy_row() == Some(id) {
            reset_sleepy_row();
        }
        return;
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
        if is_sleepy_rewritten(props)
            || matches_sleepy_row(props, pressable(props))
            || has_sleepy_text(props)
        {
            *changed |= rewrite_sleepy_row(props);
        } else if has_prop(props, ACCESSIBILITY_ID) {
            reset_sleepy_row();
        }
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

// One sample per second per outcome. No node, slot, stream, prop, or
// payload data leaves the filter. Log outside the tree lock.
fn report_call_batch(explicit: bool, changed: bool, ops: usize, start: Instant) {
    static EPOCH: LazyLock<Instant> = LazyLock::new(Instant::now);
    static PASS: AtomicU64 = AtomicU64::new(0);
    static REPAIR: AtomicU64 = AtomicU64::new(0);
    let last = if changed { &REPAIR } else { &PASS };
    let second = EPOCH.elapsed().as_secs() + 1;
    if last.swap(second, Ordering::Relaxed) == second {
        return;
    }
    let source = if explicit { "marker" } else { "mirror" };
    let action = if changed { "repair" } else { "pass" };
    let us = start.elapsed().as_micros();
    info!("quiet: call UI source={source} action={action} ops={ops} us={us}");
}

fn lock_ui_tree() -> Option<std::sync::MutexGuard<'static, UiTree>> {
    match UI_TREE.lock() {
        Ok(guard) => Some(guard),
        Err(poisoned) => {
            let mut guard = poisoned.into_inner();
            stop_ui_filter(&mut guard, "quiet: UI tree lock poisoned; UI filtering off");
            None
        }
    }
}

/// All five UI switches off: do not mutate the mirror or child lists. Only the
/// Sleepy settings row needs a stateless text/id scan; batches that cannot
/// contain it stay on the fast path.
fn filter_settings_only(batch: &[u8]) -> Action {
    let mut ops = match decode_ops(batch) {
        Ok(ops) => ops,
        Err(err) => {
            reset_sleepy_row();
            warn!("quiet: {err}");
            return Action::Pass;
        },
    };
    // decode_ops intentionally returns only a prefix above the mirror cap.
    // Re-encoding that prefix would discard the end of the guest batch.
    if ops.len() > MAX_MIRROR_OPS {
        reset_sleepy_row();
        return Action::Pass;
    }
    let mut changed = false;
    for (index, segment) in ops.split_mut(|op| matches!(op, Op::Root { id: 0 })).enumerate() {
        if index != 0 {
            reset_sleepy_row();
        }
        // With the persistent mirror off, use only links established in
        // this segment. An unverified move cannot retain a press hook.
        let mut parents = HashMap::new();
        let mut surfaces = HashSet::new();
        for op in segment.iter() {
            match op {
                Op::Create { id, kind, props } => {
                    if kind == "video" || has_call_surface(props) {
                        surfaces.insert(*id);
                    }
                }
                Op::Update { id, props } if has_call_surface(props) => {
                    surfaces.insert(*id);
                }
                Op::Children { id, ids } => {
                    parents.extend(ids.iter().map(|c| (*c, *id)));
                }
                Op::ChildEdits { id, edits } => {
                    for (_, _, ids) in edits {
                        parents.extend(ids.iter().map(|c| (*c, *id)));
                    }
                }
                _ => {}
            }
        }
        let under = |mut id: i32, target: Option<i32>| {
            for _ in 0..=16 {
                if target.map_or_else(|| surfaces.contains(&id), |row| row == id) {
                    return true;
                }
                let Some(&next) = parents.get(&id) else { return false };
                id = next;
            }
            target.is_none()
        };
        if sleepy_row().is_some_and(|id| parents.contains_key(&id) || under(id, None)) {
            reset_sleepy_row();
        }
        for op in segment.iter_mut() {
            let create = matches!(op, Op::Create { .. });
            match op {
                Op::Create { id, props, .. } | Op::Update { id, props } => {
                    if create && sleepy_row() == Some(*id) {
                        reset_sleepy_row();
                    }
                    if !under(*id, None) {
                        process_node_props(*id, props, false, &mut changed);
                    }
                }
                Op::Delete { ids } if sleepy_row().is_some_and(|id| ids.contains(&id)) => {
                    reset_sleepy_row();
                }
                _ => {}
            }
        }
        if let Some(row) = sleepy_row() {
            for op in segment {
                if let Op::Create { id, props, .. } | Op::Update { id, props } = op {
                    if under(*id, Some(row)) && !under(*id, None) {
                        changed |= rename_sleepy_text(props);
                    }
                }
            }
        }
    }
    if changed {
        Action::Replace(encode_ops(&ops))
    } else {
        Action::Pass
    }
}

fn filter_ops_with_flags(batch: &[u8], flags: FilterFlags) -> Action {
    if UI_FILTER_OFF.load(Ordering::Acquire) {
        return Action::Pass;
    }
    if batch.len() > MAX_UI_BATCH {
        // Forwarding a batch the mirror cannot see would desync the host's
        // cached child lists; stop rewriting instead.
        let Some(mut tree) = lock_ui_tree() else {
            return Action::Pass;
        };
        let resync = stop_resync(&tree);
        return prepend_resync_and_stop(
            &mut tree,
            "quiet: UI batch over cap; UI filtering off until restart",
            resync,
            batch,
        );
    }
    let sleepy_row = SLEEPY_ROW.load(Ordering::Acquire);
    let all_off = !flags.declutter
        && !flags.pending
        && !flags.haptics
        && !flags.decorations
        && !flags.server_tags;
    if all_off {
        if sleepy_row == -1 && !has_ignore_ascii_case(batch, b"phoenix") {
            return Action::Pass;
        }
        return filter_settings_only(batch);
    }
    let start_time = Instant::now();
    let mut ops = match decode_ops(batch) {
        Ok(ops) => ops,
        Err(err) => {
            warn!("quiet: {err}");
            let Some(mut tree) = lock_ui_tree() else {
                return Action::Pass;
            };
            let resync = stop_resync(&tree);
            return prepend_resync_and_stop(
                &mut tree,
                "quiet: UI batch could not be mirrored; UI filtering off",
                resync,
                batch,
            );
        },
    };
    let Some(mut tree) = lock_ui_tree() else {
        return Action::Pass;
    };
    if ops.len() > MAX_MIRROR_OPS {
        let resync = stop_resync(&tree);
        return prepend_resync_and_stop(
            &mut tree,
            "quiet: UI batch over op cap; UI filtering off",
            resync,
            batch,
        );
    }

    // A hide or settings rewrite must fit the u16 prop count. Mirror
    // near-limit batches just like calls so the child caches stay in sync.
    let prop_headroom = HIDE_FLAGS.len() + SIZES.len() + ANIM_STOP_PROPS.len() + 2;
    let explicit = touches_call_surface(&ops);
    let call = explicit || touches_call_path(&ops, &tree);
    let op_count = ops.len();
    let mirror_only = call || op_count > MAX_FILTER_OPS
        || ops.iter().any(|op| {
            matches!(
                op,
                Op::Create { props, .. } | Op::Update { props, .. }
                    if props.len() > u16::MAX as usize - prop_headroom
            )
        });
    let mut changed = false;
    let mut collapsed = 0usize;
    let mut edit_budget = MAX_UI_BATCH / size_of::<i32>();
    // If a batch has a root reset and fails in a later segment, resync any
    // parents that were already detached before this batch began.
    let mut pre_batch_resync = if (!tree.detached_parents.is_empty() || !tree.hidden.is_empty())
        && ops.iter().any(|op| matches!(op, Op::Root { id: 0 }))
    {
        stop_resync(&tree)
    } else {
        Vec::new()
    };
    // Synthetic ops belong just before the next root reset.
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
                Err(err) => {
                    let resync = if start == 0 {
                        let mut ops = err.resync;
                        append_layout_resync(&tree, &mut ops);
                        ops
                    } else {
                        std::mem::take(&mut pre_batch_resync)
                    };
                    return prepend_resync_and_stop(&mut tree, err.reason, resync, batch);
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

    let action = if !changed {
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
            let Some(mut tree) = lock_ui_tree() else {
                return Action::Pass;
            };
            let resync = stop_resync(&tree);
            return prepend_resync_and_stop(
                &mut tree,
                "quiet: too many props in a filtered batch; UI filtering off",
                resync,
                batch,
            );
        }
        if collapsed > 0 {
            info!("quiet: collapsed {collapsed} UI node(s)");
        }
        Action::Replace(encode_ops(&ops))
    };
    if call {
        report_call_batch(explicit, changed, op_count, start_time);
    }
    action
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
    let header_len = 16usize.saturating_add(header);
    if header_len > batch.len() {
        return Action::Pass;
    }
    let mut at = header_len;
    let mut out: Option<Vec<u8>> = None;
    while at + 4 <= batch.len() {
        let len = u32::from_le_bytes(batch[at..at + 4].try_into().unwrap_or([0; 4])) as usize;
        let start = at + 4;
        let Some(end) = start.checked_add(len).filter(|&end| end <= batch.len()) else {
            return Action::Pass;
        };
        if press_node(&batch[start..end]) == Some(row) {
            if out.is_none() {
                let mut buf = Vec::with_capacity(batch.len());
                buf.extend_from_slice(&batch[..at]);
                out = Some(buf);
            }
        } else if let Some(buf) = &mut out {
            buf.extend_from_slice(&batch[at..end]);
        }
        at = end;
    }
    let Some(out) = out else {
        return Action::Pass;
    };
    if at != batch.len() {
        return Action::Pass;
    }
    launch_sleepy_settings();
    if out.len() == header_len {
        return Action::Drop;
    }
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
            "author-tag",
            "dm-start-tag",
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
        let guard = TEST_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        UI_FILTER_OFF.store(false, Ordering::Release);
        guard
    }

    struct ResetFilterOff;

    impl Drop for ResetFilterOff {
        fn drop(&mut self) {
            UI_FILTER_OFF.store(false, Ordering::Release);
        }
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

    // Exercise both versions of a mixed profile batch. With a voice tile
    // the whole batch must pass. With an ordinary player at that position
    // the other profile branches must still filter.
    fn filter_profile_with_and_without_call(data: &[u8]) -> Action {
        assert!(matches!(filter_ops(data), Action::Pass));
        let mut ops = decode_ops(data).unwrap();
        for op in &mut ops {
            if let Op::Create { kind, props, .. } = op {
                if kind == "video" {
                    assert!(has_prop(props, STREAM_ID));
                    *kind = "player".to_owned();
                    props.retain(|(key, _)| *key != STREAM_ID);
                }
            }
        }
        filter_ops(&batch(&ops))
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
        assert!(decode_ops(&[1, 13, 0, 0, 0, 0]).is_err());
        // A frame of one-byte ops stops at the cap instead of decoding the
        // whole 16 MiB into a multi-hundred-MB `Vec<Op>`.
        let mut flood = vec![1u8];
        flood.extend(std::iter::repeat_n(8u8, MAX_MIRROR_OPS + 1_000));
        assert_eq!(
            decode_ops(&flood).unwrap().len(),
            MAX_MIRROR_OPS + 1,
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
    fn preserves_child_subset_and_keeps_filtering_the_rest_of_the_batch() {
        // Opcode 12 has the Children layout but only marks handed-on rows, so
        // the sink keeps it untouched and still hides the gift button.
        let data = batch(&[
            view(1, "composer-controls-frame"),
            view(2, "gift-button"),
            Op::Children { id: 1, ids: vec![2, 3] },
            Op::ChildSubset { id: 1, ids: vec![2, 3] },
            view(3, "composer-text"),
        ]);
        let decoded = decode_ops(&data).unwrap();
        assert!(matches!(
            decoded.iter().find(|op| matches!(op, Op::ChildSubset { .. })),
            Some(Op::ChildSubset { id: 1, ids }) if ids == &[2, 3]
        ));
        assert_eq!(encode_ops(&decoded), data);
        let Action::Replace(out) = filter_ops(&data) else {
            panic!("the gift button in a ChildSubset batch should still hide");
        };
        let filtered = decode_ops(&out).unwrap();
        assert!(matches!(
            filtered.iter().find(|op| matches!(op, Op::ChildSubset { .. })),
            Some(Op::ChildSubset { id: 1, ids }) if ids == &[2, 3]
        ));
        assert!(is_node_hidden(&filtered, 2));
        // Out-of-range counts still reject the batch.
        assert!(decode_ops(&[1, 12, 2, 0, 0, 0, 0xff, 0xff, 0xff, 0x7f]).is_err());
    }

    #[test]
    fn hides_profile_dividers_and_composer_voice_controls() {
        let with_id = |id: &str| vec![(ACCESSIBILITY_ID, Value::Str(id.to_owned()))];
        for id in [
            "profile-details-divider",
            "user-popout-divider",
            "account-popout-divider",
            "acct-divider",
            "profile-voice-separator",
        ] {
            assert!(matches_promo(&with_id(id), false), "divider kept: {id}");
        }
        for id in [
            "actions-divider",
            "header-divider",
            "legacy-alert-divider",
            "forum-post-bar-divider",
            "profile-edit-list",
            "voice-messages",
            "voice-message-tooltip",
            "voice-message-playback",
            "settings.voice",
            "voice-user",
            "voice-panel",
            "voice-dock",
        ] {
            assert!(!matches_promo(&with_id(id), false), "ordinary node hid: {id}");
        }
        for id in ["voice-summary", "voice-summary-overflow"] {
            assert!(matches_promo(&with_id(id), false), "voice summary kept: {id}");
        }
        for id in [
            "voice-slot",
            "record-voice-message",
            "send-voice-message",
            "delete-voice-message",
            "composer.gift-button",
            "composer-gift",
            "gift-box",
            "voice-message-send",
            "composer-voice-message",
        ] {
            assert!(matches_promo(&with_id(id), true), "composer control kept: {id}");
            assert!(matches_promo(&with_id(id), false), "composer control kept: {id}");
        }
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
    fn protects_video_portal_and_tile_ids_without_matching_generic_media() {
        for id in [
            "tile-video-slot",
            "tile-video-fly",
            "TileVideoElsewhere",
            "tile-layers",
            "tile-overlays",
            "video-portal-covered",
            "voice-video-portal-target",
            "voice-video-portal-pip",
            "voice-chrome-slot",
            "voice-chrome-portal",
            "stage-stream-fullscreen",
            "stage-audience-tile",
            "voice-camera-zoom",
        ] {
            assert!(is_call_surface_id(id), "{id}");
            assert!(matches!(
                filter_ops(&batch(&[view(1, id), view(2, "gift-button")])),
                Action::Pass
            ));
        }
        for id in [
            "video-player",
            "video-quest",
            "tile-picker",
            "stream-card",
            "portal-settings",
            "voice-channel:3",
            "voice-participant:2",
            "profile-stage",
            "tile-videography",
        ] {
            assert!(!is_call_surface_id(id), "{id}");
        }
    }

    #[test]
    fn native_video_and_motion_portals_protect_the_batch_before_the_stream_binds() {
        // Literal prop numbers from the current sh/p2 table. The slot is
        // separate from the view that actually holds the video. Array-valued
        // portal props also bind ordinary animated views, so only the scalar
        // and string call bindings mark a call surface here.
        for (kind, props) in [
            ("video", vec![]),
            ("video", vec![(486, Value::Str("local".to_owned()))]),
            ("view", vec![(736, Value::Null)]),
            ("view", vec![(737, Value::Str("1".to_owned()))]),
        ] {
            let _g = serial();
            UI_TREE.lock().unwrap().clear();
            let ops = batch(&[
                view(1, "gift-button"),
                Op::Create { id: 2, kind: kind.to_owned(), props },
                Op::Children { id: 1, ids: vec![2] },
                view(3, "avatar-decoration"),
                Op::Motion { words: vec![1, 2, 3] },
            ]);
            assert!(matches!(super::filter_ops(&ops), Action::Pass), "{kind}");
            assert!(UI_TREE.lock().unwrap().call_surfaces.contains(&2));
            let follow = batch(&[
                Op::Update { id: 2, props: vec![(HEIGHT, Value::F64(32.0))] },
                view(4, "dm-quests"),
            ]);
            assert!(matches!(super::filter_ops(&follow), Action::Pass));
            assert!(UI_TREE.lock().unwrap().hidden.is_empty());
        }
    }

    #[test]
    fn markerless_switch_keeps_the_old_and_new_paths_intact() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        let first = batch(&[
            view(1, "container"),
            view(2, "voice-panel"),
            view(3, "member"),
            view(4, "content"),
            view(5, "footer"),
            Op::Children { id: 1, ids: vec![2] },
            Op::Children { id: 2, ids: vec![3] },
        ]);
        assert!(matches!(super::filter_ops(&first), Action::Pass));
        for op in [
            Op::Update { id: 3, props: vec![(HAPTIC[0], Value::Bool(true))] },
            Op::NodeOp11 { id: 2 },
            Op::Root { id: 1 },
            Op::Children { id: 1, ids: vec![] },
            Op::ChildEdits { id: 4, edits: vec![(0, 0, vec![2])] },
            Op::Update { id: 4, props: vec![(WIDTH, Value::F64(120.0))] },
            Op::Delete { ids: vec![2, 3] },
        ] {
            let change = batch(&[op, view(6, "gift-button")]);
            assert!(matches!(super::filter_ops(&change), Action::Pass));
        }
        let ordinary = batch(&[view(2, "gift-button"), Op::Children { id: 4, ids: vec![2, 5] }]);
        let Action::Replace(out) = super::filter_ops(&ordinary) else {
            panic!("the old path must be filterable after teardown");
        };
        assert_eq!(children_of(&decode_ops(&out).unwrap(), 4), Some(vec![5]));
    }

    #[test]
    fn a_stale_parent_cannot_reattach_the_tile_during_a_handoff() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        let first = batch(&[
            view(1, "container"),
            view(2, "voice-panel"),
            view(3, "content"),
            view(4, "overlay"),
            Op::Children { id: 1, ids: vec![2, 3] },
        ]);
        assert!(matches!(super::filter_ops(&first), Action::Pass));
        let moved = batch(&[Op::Children { id: 4, ids: vec![2] }]);
        assert!(matches!(super::filter_ops(&moved), Action::Pass));
        // The guest has not pruned the old parent's list yet. A synthetic
        // resync for sibling 3 must not take 2 back from the overlay.
        let sibling = batch(&[Op::Update {
            id: 3,
            props: vec![(NATIVE_ID, Value::Str("gift-button".to_owned()))],
        }]);
        let Action::Replace(out) = super::filter_ops(&sibling) else {
            panic!("an unrelated sibling can still hide in place");
        };
        let ops = decode_ops(&out).unwrap();
        assert!(is_node_hidden(&ops, 3));
        assert_eq!(children_of(&ops, 1), None);
        let prune =
            batch(&[Op::ChildEdits { id: 1, edits: vec![(0, 1, vec![])] }, view(5, "gift-button")]);
        assert!(matches!(super::filter_ops(&prune), Action::Pass));
        let tree = UI_TREE.lock().unwrap();
        assert_eq!(tree.nodes[&1].children, [3]);
        assert_eq!(tree.nodes[&2].parent, Some(4));
        assert!(tree.call_paths.contains(&4));
    }

    #[test]
    fn a_late_portal_restores_the_host_even_without_another_parent_list() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        let first = batch(&[
            view(1, "container"),
            Op::Create {
                id: 2,
                kind: "view".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("gift-button".to_owned())),
                    (WIDTH, Value::Str("fill".to_owned())),
                    (HEIGHT, Value::F64(40.0)),
                    (ON, Value::Arr(vec![Value::Str("press".to_owned())])),
                ],
            },
            view(3, "content"),
            Op::Children { id: 1, ids: vec![2, 3] },
        ]);
        let Action::Replace(out) = super::filter_ops(&first) else {
            panic!("expected an initially hidden child");
        };
        let ops = decode_ops(&out).unwrap();
        assert_eq!(children_of(&ops, 1), Some(vec![3]));
        let props = node_props(&ops, 2).unwrap();
        assert!(pressable(props));
        assert_eq!(prop_str(props, WIDTH), Some("fill"));
        let bind = batch(&[Op::Update {
            id: 2,
            props: vec![(737, Value::Str("7".to_owned())), (HEIGHT, Value::F64(80.0))],
        }]);
        let Action::Replace(out) = super::filter_ops(&bind) else {
            panic!("the host still has a shortened list and a hidden view");
        };
        let ops = decode_ops(&out).unwrap();
        assert_eq!(children_of(&ops, 1), Some(vec![2, 3]));
        let mut final_props = props.to_vec();
        for op in ops {
            if let Op::Update { id: 2, props } = op {
                for (key, value) in props {
                    set_prop(&mut final_props, key, value);
                }
            }
        }
        assert_ne!(prop_bool(&final_props, HIDDEN), Some(true));
        assert_ne!(prop_bool(&final_props, VISIBLE), Some(false));
        assert_ne!(prop_bool(&final_props, GONE), Some(true));
        assert_eq!(prop_str(&final_props, WIDTH), Some("fill"));
        assert_eq!(prop_f64(&final_props, HEIGHT), Some(80.0));
        assert!(pressable(&final_props));
        assert!(UI_TREE.lock().unwrap().detached_parents.is_empty());
        assert!(matches!(super::filter_ops(&batch(&[append_after_two()])), Action::Pass));
    }

    #[test]
    fn late_stream_binding_restores_the_guest_layout_of_an_exiting_ancestor() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        let first = batch(&[
            view(1, "container"),
            Op::Create {
                id: 2,
                kind: "view".to_owned(),
                props: vec![
                    (NATIVE_ID, Value::Str("gift-button".to_owned())),
                    (WIDTH, Value::I32(120)),
                    (HEIGHT, Value::I64(56)),
                    (HIDDEN, Value::Bool(true)),
                    (ACTIVE_HIDDEN, Value::Words(vec![1])),
                ],
            },
            view(3, "content"),
            Op::Children { id: 1, ids: vec![2] },
            Op::Children { id: 2, ids: vec![3] },
        ]);
        let Action::Replace(out) = super::filter_ops(&first) else {
            panic!("expected a hidden wrapper");
        };
        assert_eq!(children_of(&decode_ops(&out).unwrap(), 1), Some(vec![]));
        let bind = batch(&[
            Op::NodeOp11 { id: 2 },
            Op::Update { id: 3, props: vec![(486, Value::I32(1))] },
            view(4, "dm-quests"),
        ]);
        let Action::Replace(out) = super::filter_ops(&bind) else {
            panic!("revive alone cannot undo a host-side collapse");
        };
        let ops = decode_ops(&out).unwrap();
        assert_eq!(children_of(&ops, 1), Some(vec![2]));
        assert!(!is_node_hidden(&ops, 4));
        let restored = node_props(&ops, 2).unwrap();
        assert!(restored.iter().any(|p| matches!(p, (WIDTH, Value::I32(120)))));
        assert!(restored.iter().any(|p| matches!(p, (HEIGHT, Value::I64(56)))));
        assert_eq!(prop_bool(restored, HIDDEN), Some(true));
        assert!(!has_prop(restored, ACTIVE_HIDDEN));
        let unbind =
            batch(&[Op::Update { id: 3, props: vec![(486, Value::Null)] }, view(5, "gift-button")]);
        assert!(matches!(super::filter_ops(&unbind), Action::Pass));
    }

    #[test]
    fn a_hidden_animation_cannot_remove_a_word_list_used_by_a_later_patch() {
        let data = batch(&[
            Op::Create {
                id: 1,
                kind: "rive".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("avatar-decoration".to_owned())),
                    (ANIMS, Value::Arr(vec![Value::Words(vec![8, 9])])),
                ],
            },
            Op::Update { id: 2, props: vec![(706, Value::WPatch { list: 0, set: vec![(1, 42)] })] },
        ]);
        let Action::Replace(out) = filter_ops(&data) else {
            panic!("the decoration must still collapse");
        };
        let ops = decode_ops(&out).unwrap();
        assert!(is_node_hidden(&ops, 1));
        let props = node_props(&ops, 1).unwrap();
        assert!(props.iter().any(|p| matches!(p, (ANIMS, Value::Arr(a))
            if matches!(a.as_slice(), [Value::Words(w)] if w == &[8, 9]))));
        assert_eq!(batch(&ops[1..]), batch(&decode_ops(&data).unwrap()[1..]));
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
        tree.refresh_call_paths();
        assert!(tree.is_in_call_context(20));
        tree.upsert_props(1, Some(NodeKind::View), &[], false);
        tree.refresh_call_paths();
        assert!(!tree.is_in_call_context(20));
        tree.upsert_props(21, Some(NodeKind::View), &props, false);
        tree.set_children(20, vec![1]);
        tree.refresh_call_paths();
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
        assert!(is_node_hidden(&ops, 3));
        // Hide the sibling in place. Reissuing the shared list can move the drawer.
        assert_eq!(children_of(&ops, 1), None);
        assert!(UI_TREE.lock().unwrap().detached_parents.is_empty());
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
            "prejoin", "prejoin-sheet",
            "drawer-settings", "panel-drawer", "PictureInPicture", "calllist",
            "VideoParticipant", "callparticipant", "VoicePiP", "voice_scrim",
        ] {
            assert!(touches_call_surface(&[view(1, aid)]), "{aid}");
            assert!(is_call_surface_id(aid), "{aid}");
        }
        for aid in [
            "activity-feed", "activity-panel", "activity_panel", "drawer",
            "channel-list", "voice-channel",
        ] {
            assert!(!touches_call_surface(&[view(1, aid)]), "{aid}");
        }
    }

    #[test]
    fn standalone_prejoin_batches_forward_untouched() {
        // The decoration node is created before the host parents it, so
        // the tree cannot yet place it under the call surface: on the
        // cosmetic path it hides, and Pass here proves the batch was
        // forwarded, not merely left visible by the context check.
        for aid in ["prejoin", "prejoin-sheet"] {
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
    fn home_activity_panel_and_motion_portal_arrays_do_not_mark_a_call_batch() {
        let data = batch(&[
            Op::Create {
                id: 1,
                kind: "view".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("activity-panel".to_owned())),
                    (PORTAL_SLOT, Value::Arr(vec![Value::I32(1)])),
                ],
            },
            Op::Create {
                id: 2,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("dm-quests".to_owned()))],
            },
            Op::Children { id: 1, ids: vec![2] },
        ]);
        let Action::Replace(out) = filter_ops(&data) else {
            panic!("home activity panel must not disable filtering");
        };
        let ops = decode_ops(&out).unwrap();
        assert!(is_node_hidden(&ops, 2));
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
        let Action::Replace(out) = super::filter_ops(&reused) else {
            panic!("restore the missing child before another list arrives");
        };
        let restored = decode_ops(&out).unwrap();
        assert_eq!(children_of(&restored, 10), Some(vec![11, 12]));
        assert!(!is_node_hidden(&restored, 11));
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
    fn switching_with_motion_only_translates_the_outstanding_child_edit() {
        let _g = serial();
        shortened_parent();
        let mut ops = vec![
            Op::Create { id: 4, kind: "video".to_owned(), props: vec![] },
            append_after_two(),
            Op::Update { id: 4, props: vec![(737, Value::Words(vec![3, 5]))] },
            Op::Motion { words: vec![1, 2, 3] },
            Op::Update { id: 4, props: vec![(737, Value::WPatch { list: 0, set: vec![(0, 7)] })] },
            Op::ChildEdits { id: 1, edits: vec![(0, 1, vec![])] },
            view(5, "gift-button"),
        ];
        ops.resize(961, Op::RequestFrame);
        let Action::Replace(out) = super::filter_ops(&batch(&ops)) else {
            panic!("the first edit needs a complete list");
        };
        ops[1] = Op::Children { id: 1, ids: vec![2, 3, 4] };
        assert_eq!(out, batch(&ops));
        let tree = UI_TREE.lock().unwrap();
        assert_eq!(tree.nodes[&1].children, [3, 4]);
        assert!(tree.detached_parents.is_empty());
    }

    #[test]
    fn large_batches_keep_edit_indices_without_disabling_the_filter() {
        let _g = serial();
        shortened_parent();
        let mut ops = vec![Op::RequestFrame; MAX_FILTER_OPS];
        ops.extend([view(4, "content"), append_after_two(), view(5, "gift-button")]);
        let Action::Replace(out) = super::filter_ops(&batch(&ops)) else {
            panic!("an outstanding edit needs translation even over the cosmetic cap");
        };
        ops[MAX_FILTER_OPS + 1] = Op::Children { id: 1, ids: vec![2, 3, 4] };
        assert_eq!(out, batch(&ops));
        assert!(!UI_FILTER_OFF.load(Ordering::Acquire));
        let next = batch(&[Op::Update { id: 5, props: vec![] }]);
        let Action::Replace(out) = super::filter_ops(&next) else {
            panic!("normal filtering must resume");
        };
        assert!(is_node_hidden(&decode_ops(&out).unwrap(), 5));
    }

    #[test]
    fn a_root_reset_releases_call_ids_for_the_new_tree() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        assert!(matches!(super::filter_ops(&batch(&[view(1, "voice-panel")])), Action::Pass));
        let fresh = batch(&[Op::Root { id: 0 }, view(1, "gift-button")]);
        let Action::Replace(out) = super::filter_ops(&fresh) else {
            panic!("old call paths cannot classify ids in a new tree");
        };
        assert!(is_node_hidden(&decode_ops(&out).unwrap(), 1));
        assert!(UI_TREE.lock().unwrap().call_paths.is_empty());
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
            let call = batch(&[promote, view(4, "voice-dock-pip-overlay"), append_after_two()]);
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
            view(4, "voice-dock-pip-overlay"),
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
            if marker == "voice-panel" {
                // The next edit removes the hidden child. Even this transient
                // call list must use guest indices until the end of the batch.
                assert!(matches!(&ops[1], Op::Children { ids, .. } if ids == &[2, 3, 4]));
                assert!(matches!(&ops[2], Op::ChildEdits { .. }));
            } else {
                assert!(matches!(&ops[1], Op::Children { ids, .. } if ids == &[3, 4]));
                assert!(matches!(&ops[2], Op::Children { ids, .. } if ids == &[3, 4]));
            }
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
            let expected = if marker == "prejoin" { vec![2, 3, 4] } else { vec![3, 4] };
            assert_eq!(children_of(&ops, 1), Some(expected));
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
            filter_segment(
                ops,
                &mut tree,
                Some(FilterFlags {
                    declutter: false,
                    pending: false,
                    haptics: false,
                    decorations: false,
                    server_tags: false,
                }),
                &mut false,
                &mut 0,
                &mut budget,
            )
        };
        let ids = (2..=MAX_TRACKED_NODES as i32).collect();
        assert!(apply(&mut [Op::Children { id: 1, ids }], 0).is_ok());
        assert!(apply(&mut [Op::Update { id: 2, props: vec![] }], 0).is_ok());
        assert!(apply(&mut [Op::ChildEdits { id: 1, edits: vec![] }], 2).is_err());
        let overflow = Op::Children { id: 2, ids: vec![MAX_TRACKED_NODES as i32 + 1] };
        assert!(apply(&mut [overflow], 0).is_err());
    }

    #[test]
    fn overflow_after_detach_emits_host_resync_children() {
        let _g = serial();
        let _reset = ResetFilterOff;
        shortened_parent();
        // Adding MAX_TRACKED_NODES new child IDs pushes tree.nodes past the cap
        // after parent 1 was detached in the first segment/batch.
        let overflow_op = Op::Children {
            id: 99,
            ids: (100..100 + MAX_TRACKED_NODES as i32).collect(),
        };
        let overflow_batch = batch(&[overflow_op]);
        let Action::Replace(out) = super::filter_ops(&overflow_batch) else {
            panic!("overflow after detach must emit host resync Children before stopping");
        };
        let ops = decode_ops(&out).unwrap();
        assert!(matches!(
            &ops[0],
            Op::Children { id: 1, ids } if ids == &[2, 3]
        ));
        assert_eq!(ops.len(), 3);
        assert!(matches!(&ops[1], Op::Update { id: 2, props } if has_prop(props, HIDDEN)));
        assert!(!is_node_hidden(&ops, 2));
        assert!(matches!(&ops[2], Op::Children { id: 99, ids } if ids.len() == MAX_TRACKED_NODES));
        assert!(UI_FILTER_OFF.load(Ordering::Acquire));
        assert!(UI_TREE.lock().unwrap().detached_parents.is_empty());

        // When the resync itself exceeds the remaining budget, fall back
        // cleanly without emitting a partial resync.
        let mut tree = UiTree::default();
        let flags = FilterFlags {
            declutter: true,
            pending: false,
            haptics: false,
            decorations: false,
            server_tags: false,
        };
        let mut seg1 = [
            view(1, "container"),
            view(2, "dm-quests"),
            view(3, "content"),
            Op::Children { id: 1, ids: vec![2, 3] },
        ];
        let mut budget = 100usize;
        assert!(filter_segment(&mut seg1, &mut tree, Some(flags), &mut false, &mut 0, &mut budget).is_ok());
        assert!(tree.detached_parents.contains(&1));
        let mut tiny_budget = 1usize;
        let mut seg2 = [Op::ChildEdits { id: 1, edits: vec![(99, 0, vec![])] }];
        let err = filter_segment(
            &mut seg2,
            &mut tree,
            Some(flags),
            &mut false,
            &mut 0,
            &mut tiny_budget,
        )
        .expect_err("invalid child edit must error");
        assert!(err.resync.is_empty());
        assert!(tree.detached_parents.contains(&1));
    }

    #[test]
    fn overflow_mid_child_edits_resyncs_all_detached_parents() {
        let _g = serial();
        let _reset = ResetFilterOff;
        let flags = FilterFlags {
            declutter: true,
            pending: false,
            haptics: false,
            decorations: false,
            server_tags: false,
        };

        // Part 1: direct filter_segment check mid-ChildEdits with two detached
        // parents; first edit mutates parent 1, second edit overflows/errors.
        let mut tree = UiTree::default();
        let mut seg1 = [
            view(1, "container"),
            view(2, "dm-quests"),
            view(3, "content"),
            Op::Children { id: 1, ids: vec![2, 3] },
            view(10, "container"),
            view(11, "dm-quests"),
            view(12, "content"),
            Op::Children { id: 10, ids: vec![11, 12] },
        ];
        let mut budget = 1_000usize;
        assert!(filter_segment(&mut seg1, &mut tree, Some(flags), &mut false, &mut 0, &mut budget).is_ok());
        assert!(tree.detached_parents.contains(&1));
        assert!(tree.detached_parents.contains(&10));
        let hidden_before = tree.hidden.clone();
        let surfaces_before = tree.call_surfaces.clone();

        let mut seg2 = [
            Op::ChildEdits { id: 1, edits: vec![(2, 0, vec![4])] },
            Op::ChildEdits { id: 10, edits: vec![(99, 0, vec![13])] },
        ];
        let err = filter_segment(
            &mut seg2,
            &mut tree,
            Some(flags),
            &mut false,
            &mut 0,
            &mut budget,
        )
        .expect_err("second ChildEdits must fail");
        assert!(
            tree.detached_parents.is_empty(),
            "no parent may remain in detached_parents without a resync op"
        );
        assert_eq!(tree.hidden, hidden_before);
        assert_eq!(tree.call_surfaces, surfaces_before);
        assert_eq!(err.resync.len(), 2);
        assert!(matches!(&err.resync[0], Op::Children { id: 1, ids } if ids == &[2, 3]));
        assert!(matches!(&err.resync[1], Op::Children { id: 10, ids } if ids == &[11, 12]));

        // Part 2: end-to-end filter_ops mid-ChildEdits over cap emits pre-batch
        // resync Children before the original batch so host edits stay aligned.
        UI_TREE.lock().unwrap().clear();
        reset_sleepy_row();
        let setup = batch(&[
            view(1, "container"),
            view(2, "dm-quests"),
            view(3, "content"),
            Op::Children { id: 1, ids: vec![2, 3] },
            view(10, "container"),
            view(11, "dm-quests"),
            view(12, "content"),
            Op::Children { id: 10, ids: vec![11, 12] },
        ]);
        assert!(matches!(super::filter_ops(&setup), Action::Replace(_)));
        let mid_overflow = batch(&[
            Op::ChildEdits { id: 1, edits: vec![(2, 0, vec![4])] },
            Op::ChildEdits { id: 10, edits: vec![(0, 0, vec![13; MAX_TRACKED_NODES])] },
        ]);
        let Action::Replace(out) = super::filter_ops(&mid_overflow) else {
            panic!("overflow mid-ChildEdits must emit resync Children");
        };
        let ops = decode_ops(&out).unwrap();
        assert!(matches!(&ops[0], Op::Children { id: 1, ids } if ids == &[2, 3]));
        assert!(matches!(&ops[1], Op::Children { id: 10, ids } if ids == &[11, 12]));
        assert!(matches!(&ops[2], Op::Update { id: 2, props } if has_prop(props, HIDDEN)));
        assert!(matches!(&ops[3], Op::Update { id: 11, props } if has_prop(props, HIDDEN)));
        assert!(matches!(&ops[4], Op::ChildEdits { id: 1, .. }));
        assert!(matches!(&ops[5], Op::ChildEdits { id: 10, .. }));
        assert!(UI_FILTER_OFF.load(Ordering::Acquire));
        assert!(UI_TREE.lock().unwrap().detached_parents.is_empty());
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
        assert_eq!(children_of(&ops, 1), Some(vec![2, 3, 4]));
        assert!(UI_TREE.lock().unwrap().detached_parents.is_empty());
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
        let Action::Replace(out) = super::filter_ops(&move_child) else {
            panic!("reparenting needs to undo the previous visibility override");
        };
        let ops = decode_ops(&out).unwrap();
        assert_eq!(children_of(&ops, 4), Some(vec![2]));
        let restored = node_props(&ops, 2).unwrap();
        assert!(has_prop(restored, HIDDEN) && prop_bool(restored, HIDDEN) != Some(true));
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
        let Action::Replace(out) = super::filter_ops(&call) else {
            panic!("the host needs both its wrapper and its child list restored");
        };
        let restored = decode_ops(&out).unwrap();
        assert_eq!(children_of(&restored, 1), Some(vec![2]));
        assert!(has_prop(node_props(&restored, 1).unwrap(), HIDDEN));
        assert!(!is_node_hidden(&restored, 1));
        let size = batch(&[Op::Update {
            id: 1,
            props: vec![(HEIGHT, Value::F64(40.0))],
        }]);
        assert!(matches!(super::filter_ops(&size), Action::Pass));
        assert!(UI_TREE.lock().unwrap().hidden.is_empty());
    }

    #[test]
    fn forwarded_reuse_reparent_and_delete_disarm_the_settings_row() {
        let _g = serial();
        for replacement in [
            view(1, "voice-panel"),
            Op::Children { id: 2, ids: vec![1] },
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
            "VoicePanel",
            "voice-focused-card",
            "voice-focused-activity",
            "voice-focused-none",
            "voice-chat-tab",
            "voice-noise-suppression",
            "voice-gain",
            "voice-settings",
            "voice-controls-nux",
            "voice-thermal-alert-card",
            "voice-recording-start",
            "voice-warning-title",
            "voice-report-call",
            "voice-users",
            "voice-activity-a11y-summary-none",
            "call-accept",
            "call-decline",
            "call-card",
            "call-title",
            "call-faces-slot",
            "call-overflow",
            "call-bar",
            "incoming-avatar",
            "incoming-name",
            "drawer-voice",
            "drawer-processing",
            "panel-camera-flip",
            "panel-leave-stage",
            "panel-invite",
            "panel-raise-hand",
            "panel-video",
            "panel-controls",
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
    fn streaming_parent_preserves_its_children_and_their_props() {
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
        assert!(matches!(super::filter_ops(&data), Action::Pass));
        let tree = UI_TREE.lock().unwrap();
        assert_eq!(tree.nodes[&20].children, [21, 22]);
        assert!(tree.hidden.is_empty() && tree.detached_parents.is_empty());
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
    fn stripped_media_restored_when_entering_call_path() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        let hide_batch = batch(&[
            view(30, "container"),
            Op::Create {
                id: 31,
                kind: "image".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("avatar-decoration".to_owned())),
                    (SRC, Value::Str("res://deco.png".to_owned())),
                    (ARTBOARD, Value::Str("frame".to_owned())),
                    (HEIGHT, Value::F64(44.0)),
                ],
            },
            Op::Children { id: 30, ids: vec![31] },
        ]);
        let Action::Replace(out) = super::filter_ops(&hide_batch) else {
            panic!("expected cosmetic image to collapse");
        };
        let hidden_ops = decode_ops(&out).unwrap();
        let hidden_props = node_props(&hidden_ops, 31).unwrap();
        assert_eq!(prop_bool(hidden_props, GONE), Some(true));
        assert!(!has_prop(hidden_props, SRC));
        assert!(!has_prop(hidden_props, ARTBOARD));
        assert_eq!(children_of(&hidden_ops, 30), Some(vec![]));

        // Promoting the ancestor into a call path must restore SRC, ARTBOARD,
        // guest layout and the parent's child list.
        let promote = batch(&[Op::Update {
            id: 30,
            props: vec![(ACCESSIBILITY_ID, Value::Str("voice-panel".to_owned()))],
        }]);
        let Action::Replace(out) = super::filter_ops(&promote) else {
            panic!("expected call-path restore update");
        };
        let restored_ops = decode_ops(&out).unwrap();
        assert_eq!(children_of(&restored_ops, 30), Some(vec![31]));
        let restored_props = node_props(&restored_ops, 31).unwrap();
        assert_eq!(prop_str(restored_props, SRC), Some("res://deco.png"));
        assert_eq!(prop_str(restored_props, ARTBOARD), Some("frame"));
        assert!(restored_props
            .iter()
            .any(|p| matches!(p, (HEIGHT, Value::F64(v)) if (*v - 44.0).abs() < f64::EPSILON)));
        assert!(has_prop(restored_props, GONE) && prop_bool(restored_props, GONE) != Some(true));

        // Saved values are cleared once restored: another call update is a no-op.
        let repeat = batch(&[Op::Update {
            id: 30,
            props: vec![(WIDTH, Value::F64(100.0))],
        }]);
        assert!(matches!(super::filter_ops(&repeat), Action::Pass));
        let tree = UI_TREE.lock().unwrap();
        assert!(!tree.nodes[&31].host_hidden);
        assert!(tree.nodes[&31].stripped.is_empty());
    }

    #[test]
    fn stripped_media_restored_on_revive_without_clobbering_newer_props() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        // Part 1: standalone revive of a deleted hidden image restores both
        // stripped media and layout, and a repeat revive is idempotent.
        let first = batch(&[Op::Create {
            id: 35,
            kind: "image".to_owned(),
            props: vec![
                (ACCESSIBILITY_ID, Value::Str("avatar-decoration".to_owned())),
                (SRC, Value::Str("res://old.png".to_owned())),
                (URI, Value::Str("res://old-uri.png".to_owned())),
                (HEIGHT, Value::F64(32.0)),
            ],
        }]);
        assert!(matches!(super::filter_ops(&first), Action::Replace(_)));
        assert!(matches!(
            super::filter_ops(&batch(&[Op::Delete { ids: vec![35] }])),
            Action::Pass
        ));
        let Action::Replace(out) = super::filter_ops(&batch(&[Op::NodeOp11 { id: 35 }])) else {
            panic!("expected revive to restore stripped media and layout");
        };
        let ops = decode_ops(&out).unwrap();
        let restored = node_props(&ops, 35).unwrap();
        assert_eq!(prop_str(restored, SRC), Some("res://old.png"));
        assert_eq!(prop_str(restored, URI), Some("res://old-uri.png"));
        assert!(restored
            .iter()
            .any(|p| matches!(p, (HEIGHT, Value::F64(v)) if (*v - 32.0).abs() < f64::EPSILON)));
        assert!(matches!(
            super::filter_ops(&batch(&[Op::NodeOp11 { id: 35 }])),
            Action::Pass
        ));

        // Part 2: revive into a call path alongside a newer guest URI must
        // restore SRC without overwriting the newer guest URI.
        UI_TREE.lock().unwrap().clear();
        let setup = batch(&[
            view(34, "container"),
            Op::Create {
                id: 35,
                kind: "image".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("avatar-decoration".to_owned())),
                    (SRC, Value::Str("res://old.png".to_owned())),
                    (URI, Value::Str("res://old-uri.png".to_owned())),
                    (HEIGHT, Value::F64(32.0)),
                ],
            },
            Op::Children { id: 34, ids: vec![35] },
        ]);
        assert!(matches!(super::filter_ops(&setup), Action::Replace(_)));
        assert!(matches!(
            super::filter_ops(&batch(&[Op::Delete { ids: vec![34, 35] }])),
            Action::Pass
        ));
        let revive_into_call = batch(&[
            Op::NodeOp11 { id: 34 },
            Op::Update {
                id: 34,
                props: vec![(ACCESSIBILITY_ID, Value::Str("voice-panel".to_owned()))],
            },
            Op::Update {
                id: 35,
                props: vec![(URI, Value::Str("res://new-uri.png".to_owned()))],
            },
        ]);
        let Action::Replace(out) = super::filter_ops(&revive_into_call) else {
            panic!("expected call revive to emit restore update");
        };
        let ops = decode_ops(&out).unwrap();
        let updates: Vec<&[(u16, Value)]> = ops
            .iter()
            .filter_map(|op| match op {
                Op::Update { id: 35, props } => Some(props.as_slice()),
                _ => None,
            })
            .collect();
        assert_eq!(updates.len(), 2);
        assert_eq!(prop_str(updates[0], URI), Some("res://new-uri.png"));
        assert_eq!(prop_str(updates[1], SRC), Some("res://old.png"));
        assert!(
            !has_prop(updates[1], URI),
            "restore must not overwrite the newer guest URI"
        );
        assert!(updates[1]
            .iter()
            .any(|p| matches!(p, (HEIGHT, Value::F64(v)) if (*v - 32.0).abs() < f64::EPSILON)));
    }

    #[test]
    fn stripped_media_respects_unit_cap_fail_safe() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        let huge = Value::Arr(vec![Value::I32(1); MAX_STRIPPED_UNITS + 5]);
        let first = batch(&[Op::Create {
            id: 36,
            kind: "image".to_owned(),
            props: vec![
                (ACCESSIBILITY_ID, Value::Str("avatar-decoration".to_owned())),
                (SRC, Value::Str("res://keep.png".to_owned())),
                (REFERENCED_ASSETS, huge),
                (HEIGHT, Value::F64(28.0)),
            ],
        }]);
        let Action::Replace(out) = super::filter_ops(&first) else {
            panic!("expected cosmetic image to collapse");
        };
        let ops = decode_ops(&out).unwrap();
        let props = node_props(&ops, 36).unwrap();
        assert!(!has_prop(props, SRC));
        assert!(!has_prop(props, REFERENCED_ASSETS));
        {
            let tree = UI_TREE.lock().unwrap();
            assert_eq!(tree.nodes[&36].stripped.len(), 1);
            assert_eq!(tree.nodes[&36].stripped[0].0, SRC);
        }
        // Replacing SRC with an over-cap value drops both the oversized value
        // and the stale snapshot instead of restoring stale data later.
        let huge_src = "x".repeat(256 * (MAX_STRIPPED_UNITS + 2));
        let update = batch(&[Op::Update {
            id: 36,
            props: vec![(SRC, Value::Str(huge_src))],
        }]);
        assert!(matches!(super::filter_ops(&update), Action::Replace(_)));
        assert!(UI_TREE.lock().unwrap().nodes[&36].stripped.is_empty());

        // Promoting to a call path still restores layout cleanly.
        let promote = batch(&[Op::Update {
            id: 36,
            props: vec![(ACCESSIBILITY_ID, Value::Str("voice-panel".to_owned()))],
        }]);
        let Action::Replace(out) = super::filter_ops(&promote) else {
            panic!("expected layout restore on call promotion");
        };
        let restored_update = decode_ops(&out)
            .unwrap()
            .into_iter()
            .rev()
            .find_map(|op| match op {
                Op::Update { id: 36, props } => Some(props),
                _ => None,
            })
            .expect("expected synthetic restore update");
        assert!(!has_prop(&restored_update, SRC));
        assert!(!has_prop(&restored_update, REFERENCED_ASSETS));
        assert!(restored_update
            .iter()
            .any(|p| matches!(p, (HEIGHT, Value::F64(v)) if (*v - 28.0).abs() < f64::EPSILON)));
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
    fn invoke_config_flags_control_typing_and_analytics() {
        let defaults = Config::default();
        assert!(defaults.declutter_ui);
        assert!(defaults.block_analytics);
        assert!(!defaults.no_haptics);
        assert!(defaults.hide_pending_counts);
        assert!(defaults.silent_typing);
        assert!(defaults.hide_server_tags);
        assert!(defaults.hide_profile_decorations);
        assert!(defaults.server_boost);
        assert!(defaults.clear_urls);
        assert!(defaults.silenced.is_empty());
        assert!(defaults.blocked_stickers.is_empty());

        // The production constructor sets the same defaults on startup.
        let _ = CONFIG.set(Config::default());
        assert!(matches!(
            filter_invoke(b"https://discord.com/api/v9/users/@me/typing"),
            Action::Drop
        ));
        assert!(matches!(
            filter_invoke(b"https://discord.com/api/v9/science"),
            Action::Drop
        ));
        assert!(matches!(
            filter_invoke(b"https://firebaseinstallations.googleapis.com/v1/projects/1/installations"),
            Action::Pass
        ));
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
        // Push notification registration must reach Firebase Installations
        // and Remote Config; only the analytics hosts stay blocked.
        for url in [
            "https://firebaseinstallations.googleapis.com/v1/projects/1/installations",
            "https://firebaseremoteconfig.googleapis.com/v1/projects/1/namespaces/firebase:fetch",
            "https://mtalk.google.com/fcm/send",
        ] {
            assert!(
                matches!(filter_invoke(url.as_bytes()), Action::Pass),
                "push host was blocked: {url}"
            );
        }
        assert!(matches!(
            filter_invoke(b"https://firebaselogging-pa.googleapis.com/v1/firelog/ver"),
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
            "CheckpointUserStatusMenuItem",
            "CheckpointUserProfilePopoutCard",
            "Checkpoint2026ForwardPreview",
            "CheckpointCardTexture",
            "profile-wishlist-card",
            "profile-wishlist-item",
            "profile-wishlist-add-item",
            "profile-wishlist-remove",
            "profile-wishlist-edit",
            "edit-wishlist",
            "edit-wishlist-scroll",
            "wishlist-preview",
            "wishlist-public",
            "wishlist-suggestions-dismiss-wrap",
            "wishlist-viewer-coachmark",
            "WishlistItem",
        ] {
            assert!(matches_promo(&with_id(id), false), "{id} was kept");
        }
        for id in [
            "channel-shop-123",
            "channel-boosters",
            "checkpointed",
            "channel-wishlist",
            "channel-checkpoint",
            "dm-wishlist",
        ] {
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
    fn hides_the_nitro_gift_button_and_keeps_gift_pickers() {
        let with_id = |id: &str| vec![(ACCESSIBILITY_ID, Value::Str(id.to_owned()))];
        // Current live ids: `gift-button` (`wasm-app-premium/.../chat/
        // gift_button.rs`, `GiftButtonView`), its `gift-slot`, the
        // `gift_button` shop/analytics button and the gift-intent CTA.
        for id in [
            "gift-button",
            "gift_button",
            "giftbutton",
            "GiftButtonView",
            "gift-button-coachmark",
            "gift_icon_coachmark",
            "gift-slot",
            "gift-intent-card",
            "gift-intent-send-gift",
        ] {
            assert!(matches_promo(&with_id(id), true), "gift button kept: {id}");
            assert!(matches_promo(&with_id(id), false), "gift button kept: {id}");
        }
        // The same button carrying its id only as a native id still hides.
        let native_only = vec![(NATIVE_ID, Value::Str("gift_button".to_owned()))];
        assert!(matches_promo(&native_only, true));
        let generic_only = vec![(ID_PROP, Value::Str("gift-button".to_owned()))];
        assert!(matches_promo(&generic_only, true));
        // Pressable labels the current gift surfaces use.
        for label in [
            "Gift",
            "Gift Nitro",
            "Send gift",
            "Send a gift",
            "Gift Nitro Basic",
            "Gift a new Nitro membership",
        ] {
            let button = vec![
                (ACCESSIBILITY_LABEL, Value::Str(label.to_owned())),
                (ON, Value::Arr(vec![Value::Str("press".to_owned())])),
            ];
            assert!(matches_promo(&button, true), "gift label kept: {label}");
            assert!(!matches_promo(&button, false), "gift label hid: {label}");
        }
        // Gift pickers, settings and gift-named rows stay visible.
        for id in [
            "gift-intent-gif-modal",
            "gift-intent-gif-search",
            "settings.gift_inventory",
        ] {
            assert!(!matches_promo(&with_id(id), true), "gift surface hid: {id}");
        }
        for (aid, label) in [
            ("dm-row:123", "Gift"),
            ("navigation.channel:1", "Nitro gifts"),
            ("guild.123", "gift"),
            ("member-row:1", "nitro"),
        ] {
            let row = vec![
                (ACCESSIBILITY_ID, Value::Str(aid.to_owned())),
                (ACCESSIBILITY_LABEL, Value::Str(label.to_owned())),
                (ON, Value::Arr(vec![Value::Str("press".to_owned())])),
            ];
            assert!(!matches_promo(&row, true), "{label} row hid");
        }
        // Message content never hides, even with gift words.
        let message = vec![
            (
                ACCESSIBILITY_ID,
                Value::Str("message-content-1".to_owned()),
            ),
            (TEXT, Value::Str("send a gift".to_owned())),
        ];
        assert!(!matches_promo(&message, true));
    }

    #[test]
    fn hides_orb_wallet_and_upsell_surfaces_while_keeping_rows() {
        let with_id = |id: &str| vec![(ACCESSIBILITY_ID, Value::Str(id.to_owned()))];
        // Mobile display ids from libapp.so strings: profile `OrbsMenuFrame`,
        // orb wallet/checkout/challenge CTAs, quest orb tiles and CamelCase upsells.
        for id in [
            "OrbsMenuFrame",
            "orb-wallet-entry",
            "orb-wallet-balance",
            "orb-wallet-dot",
            "orb-wallet-retry",
            "you-orb-wallet-intro-coachmark",
            "orb-badge-collected",
            "orb-badge-collected-title",
            "orb-challenge-claim",
            "orb-challenge",
            "orb-challenge-prompt",
            "orb-checkout",
            "orb-wallet",
            "orb_wallet",
            "orb_wallet_entrypoint",
            "orb_wallet_primary_card",
            "orbs_balance",
            "orbs_delivered",
            "orbs_arcade",
            "quest-orbs-title",
            "quest-orbs-reward",
            "quest-orbs-animation",
            "quest-orbs-background",
            "quest-orb-multiplier-sheet",
            "GuildProfileCreateTagUpsell",
            "GuildProfileCreateTagUpsell-Disabled",
            "guild-upsell-card",
            "guild-upsell-menu",
            "guild-event-upsell-create",
            "guild-sheet-emoji-upsell",
            "customize-badges-upsell",
            "customize-badges-get-nitro",
            "favorites-upsell-get-nitro",
            "animated-avatar-upsell",
            "conjure-copy-widget-upsell",
            "profile-display-name-styles-promo",
            "profile-upsell",
            "server-tag-upsell",
        ] {
            assert!(matches_promo(&with_id(id), true), "promo kept: {id}");
            assert!(matches_promo(&with_id(id), false), "promo kept: {id}");
            assert!(matches_promo(&with_id(id), true), "promo kept: {id}");
        }
        // Ordinary rows, settings, and names containing Orb/Orbs/Upsell stay.
        for id in [
            "dm-row:123",
            "channel-list-123",
            "channel-row-456",
            "user-profile-123",
            "member-row-7",
            "guild.action:foo",
            "settings.gift_inventory",
            "guild-profile-create-tag",
        ] {
            assert!(!matches_promo(&with_id(id), true), "ordinary row hid: {id}");
        }
        for (id, label) in [
            ("channel-list-123", "Orbs"),
            ("guild-row-9", "Orbs Community"),
            ("member-row-7", "Upsell"),
            ("user-profile-123", "Orb Wallet"),
        ] {
            let row = vec![
                (ACCESSIBILITY_ID, Value::Str(id.to_owned())),
                (ACCESSIBILITY_LABEL, Value::Str(label.to_owned())),
                (ON, Value::Arr(vec![Value::Str("press".to_owned())])),
            ];
            assert!(!matches_promo(&row, true), "row named {label} hid");
        }
    }

    #[test]
    fn hides_gift_button_inside_the_protected_composer() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        let ops = batch(&[
            view(1, "composer-controls-frame"),
            Op::Create {
                id: 2,
                kind: "view".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("gift-button".to_owned())),
                    (ON, Value::Arr(vec![Value::Str("press".to_owned())])),
                ],
            },
            Op::Create {
                id: 3,
                kind: "text".to_owned(),
                props: vec![(TEXT, Value::Str("Message".to_owned()))],
            },
            Op::Children {
                id: 1,
                ids: vec![2, 3],
            },
        ]);
        let Action::Replace(out) = super::filter_ops(&ops) else {
            panic!("expected composer gift button to filter");
        };
        let decoded = decode_ops(&out).unwrap();
        assert!(is_node_hidden(&decoded, 2), "gift button should be hidden");
        assert!(!is_node_hidden(&decoded, 3), "composer text must remain");
        // The composer is an excluded subtree, so its child list is never
        // rewritten; the button is zeroed in place instead of detached.
        for op in &decoded {
            if let Op::Children { id, ids } = op {
                if *id == 1 {
                    assert!(ids.contains(&3), "composer text must remain");
                }
            }
        }
    }

    #[test]
    fn hides_server_tag_surfaces_and_keeps_management() {
        let with_id = |id: &str| vec![(ACCESSIBILITY_ID, Value::Str(id.to_owned()))];
        // Current display ids, including templated and chiplet forms.
        for id in [
            "server-tag-row-chiplet",
            "server-tag-123456789012345678",
            "guild-tag-123456789012345678-987654321098765432",
            "profile-user-tag",
            "profile-chiplet",
            "member-chiplet",
            "voice-chiplet",
            "chiplet",
            "chiplets",
        ] {
            assert!(matches_server_tag(&with_id(id)), "server tag missed: {id}");
        }
        assert!(is_bare_tag_compound_id("tag"));
        // A chiplet badge asset alone still marks the pill.
        let badge = vec![(
            URI,
            Value::Str("https://cdn.discordapp.com/assets/tag_chiplet_1.png".to_owned()),
        )];
        assert!(matches_server_tag(&badge), "chiplet asset missed");
        let hint = vec![(
            ACCESSIBILITY_HINT,
            Value::Str("Primary guild: DEV".to_owned()),
        )];
        assert!(matches_server_tag_hint(&hint), "primary guild hint missed");
        // Role, bot, forum and management/settings/picker surfaces stay.
        for id in [
            "bot-tag",
            "BotTag",
            "BotTagContainer",
            "connections-role-tag",
            "author-role-tag",
            "app-tag",
            "forum-tag-pill",
            "forum-tag-row",
            "server-tag-search",
            "server-tag-rows",
            "server-tag-list",
            "server-tag-sheet",
            "server-tag-adopt",
            "server-tag-retry",
            "server_tag_picker",
            "server_tag_admin",
            "profile-add-tag",
            "profile-add-tag-list",
            "guild-tag-create",
            "UserProfilePrimaryGuildEditButton",
            "UserPrimaryGuildListBottomSheet",
        ] {
            assert!(!matches_server_tag(&with_id(id)), "tag surface hid: {id}");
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
        let Action::Replace(out) = filter_profile_with_and_without_call(&with_cosmetics) else {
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
                props: vec![
                    (WIDTH, Value::F64(4.0)),
                    (HEIGHT, Value::F64(4.0)),
                ],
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
        assert_eq!(children_of(&ops, 1), Some(vec![2, 3, 6]));
        let tree = UI_TREE.lock().unwrap();
        assert!(!tree.detached_parents.contains(&1));
        assert!(tree.detached_parents.contains(&3));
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
                kind: "player".to_owned(),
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
                kind: "player".to_owned(),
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
                kind: "player".to_owned(),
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

        let Action::Replace(out) = filter_profile_with_and_without_call(&batch_data) else {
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
        // Wrappers can be reused by an overlay. Preserve their original fills.
        assert!(has_prop(node_props(&ops, 5).unwrap(), BACKGROUND_GRADIENT));
        assert!(has_prop(node_props(&ops, 13).unwrap(), BACKGROUND));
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
                    kind: "player".to_owned(),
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

    #[test]
    fn real_voice_user_sheet_stage_and_stream_ids_are_protected() {
        for aid in [
            "voice-user-sheet",
            "voice-user-sheet-more",
            "profile-voice-mute",
            "profile-voice-settings",
            "profile-stream-volume",
            "voice-focus-card",
            "stream-tile",
            "stream-tile-clip",
            "stream-quality-pill",
            "pip-handoff-arrival",
            "stage-speaker-tile",
            "stage-stream-full-screen",
            "StageStreamFullScreen",
            "stage-action-bar",
            "stage-settings-sheet",
            "stage-chat-input",
            "stage-section-speakers",
            "stage-audience-row-1",
            "drawer-stream-volume",
            "drawer-apps",
            "viewer-drawer-handle",
            "panel-mute-button",
            "panel-ptt",
            "dock-ptt-button",
            "dock-shown",
            "voice-stream-previews",
            "voice-video-background",
            "voice-disconnect",
            "soundboard-nitro-upsell",
            "go-live-upsell-two-step",
        ] {
            assert!(is_call_surface_id(aid), "expected call id {aid}");
        }
        for aid in [
            "voice-channel:1",
            "voice-participant:2",
            "channel-row:3",
            "profile-stage",
            "stage-section",
        ] {
            assert!(!is_call_surface_id(aid), "ordinary id {aid} matched");
        }
    }

    #[test]
    fn shared_presenter_and_camera_zoom_slot_mark_call_surfaces() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        reset_sleepy_row();
        let data = batch(&[
            Op::Create {
                id: 1,
                kind: "view".to_owned(),
                props: vec![(SHARED_PRESENTER, Value::Bool(true))],
            },
            Op::Create {
                id: 2,
                kind: "view".to_owned(),
                props: vec![(CAMERA_ZOOM_SLOT, Value::Str("z1".to_owned()))],
            },
            Op::Create {
                id: 3,
                kind: "view".to_owned(),
                props: vec![(SURFACE_VIEW, Value::Bool(true))],
            },
            Op::Create {
                id: 4,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("dm-quests".to_owned()))],
            },
        ]);
        assert!(matches!(super::filter_ops(&data), Action::Pass));
        let tree = UI_TREE.lock().unwrap();
        assert!(tree.call_surfaces.contains(&1));
        assert!(tree.call_surfaces.contains(&2));
        assert!(tree.call_surfaces.contains(&3));
        assert!(!tree.hidden.contains(&4));
    }

    #[test]
    fn delete_then_revive_preserves_call_surface_and_children() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        reset_sleepy_row();
        let first = batch(&[
            Op::Create {
                id: 1,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("voice-panel".to_owned()))],
            },
            Op::Create {
                id: 2,
                kind: "video".to_owned(),
                props: vec![(STREAM_ID, Value::Str("stream-1".to_owned()))],
            },
            Op::Create {
                id: 3,
                kind: "image".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("avatar-decoration".to_owned()))],
            },
            Op::Children { id: 1, ids: vec![2, 3] },
        ]);
        assert!(matches!(super::filter_ops(&first), Action::Pass));
        assert!(matches!(
            super::filter_ops(&batch(&[Op::Delete { ids: vec![1, 2, 3] }])),
            Action::Pass
        ));
        assert!(matches!(
            super::filter_ops(&batch(&[Op::NodeOp11 { id: 1 }])),
            Action::Pass
        ));
        let late = batch(&[Op::Update {
            id: 3,
            props: vec![(HEIGHT, Value::F64(40.0))],
        }]);
        assert!(matches!(super::filter_ops(&late), Action::Pass));
        let tree = UI_TREE.lock().unwrap();
        assert!(tree.call_surfaces.contains(&2));
        assert!(tree.call_paths.contains(&3));
        assert!(tree.hidden.is_empty());
    }

    #[test]
    fn all_filters_off_still_rewrites_sleepy_row_without_desync() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        reset_sleepy_row();
        let flags = FilterFlags {
            declutter: false,
            pending: false,
            haptics: false,
            decorations: false,
            server_tags: false,
        };
        let first = batch(&[
            Op::Create { id: 1, kind: "view".to_owned(), props: vec![] },
            Op::Create { id: 2, kind: "text".to_owned(), props: vec![(TEXT, Value::Str("general".to_owned()))] },
            Op::Children { id: 1, ids: vec![2] },
        ]);
        assert!(matches!(
            super::filter_ops_with_flags(&first, flags),
            Action::Pass
        ));
        let settings = batch(&[
            Op::Create {
                id: 10,
                kind: "view".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("app-settings".to_owned())),
                    (ACCESSIBILITY_LABEL, Value::Str("Phoenix, Early Access".to_owned())),
                    (TEXT, Value::Str("Phoenix".to_owned())),
                    (ON, Value::Arr(vec![Value::Str("press".to_owned())])),
                ],
            },
            Op::ChildEdits { id: 1, edits: vec![(1, 0, vec![10])] },
        ]);
        let Action::Replace(out) = super::filter_ops_with_flags(&settings, flags) else {
            panic!("expected the stateless settings rewrite");
        };
        let ops = decode_ops(&out).unwrap();
        let row = node_props(&ops, 10).unwrap();
        assert_eq!(prop_str(row, ACCESSIBILITY_LABEL), Some(SLEEPY_LABEL));
        assert_eq!(prop_str(row, ACCESSIBILITY_ID), Some(SLEEPY_ID));
        assert_eq!(SLEEPY_ROW.load(Ordering::Acquire), 10);
        assert!(!UI_FILTER_OFF.load(Ordering::Acquire));
        reset_sleepy_row();
    }

    #[test]
    fn sleepy_row_still_rewrites_while_in_active_call() {
        let _g = serial();
        UI_TREE.lock().unwrap().clear();
        reset_sleepy_row();
        let call = batch(&[
            Op::Create { id: 1, kind: "view".to_owned(), props: vec![] },
            Op::Create {
                id: 2,
                kind: "view".to_owned(),
                props: vec![(ACCESSIBILITY_ID, Value::Str("voice-panel".to_owned()))],
            },
            Op::Children { id: 1, ids: vec![2] },
        ]);
        assert!(matches!(super::filter_ops(&call), Action::Pass));
        let settings = batch(&[
            Op::Root { id: 1 },
            Op::Create {
                id: 10,
                kind: "view".to_owned(),
                props: vec![
                    (ACCESSIBILITY_ID, Value::Str("app-settings".to_owned())),
                    (ACCESSIBILITY_LABEL, Value::Str("Phoenix, Early Access".to_owned())),
                    (TEXT, Value::Str("Phoenix".to_owned())),
                    (ON, Value::Arr(vec![Value::Str("press".to_owned())])),
                ],
            },
            Op::Children { id: 1, ids: vec![2, 10] },
        ]);
        let Action::Replace(out) = super::filter_ops(&settings) else {
            panic!("expected settings row rewrite during call");
        };
        let ops = decode_ops(&out).unwrap();
        let row = node_props(&ops, 10).unwrap();
        assert_eq!(prop_str(row, ACCESSIBILITY_ID), Some(SLEEPY_ID));
        assert_eq!(SLEEPY_ROW.load(Ordering::Acquire), 10);
        assert!(!UI_FILTER_OFF.load(Ordering::Acquire));
        assert_eq!(children_of(&ops, 1), Some(vec![2, 10]));
        reset_sleepy_row();
    }

    #[test]
    fn mirror_only_child_edits_do_not_consume_edit_budget() {
        let mut tree = UiTree::default();
        let ids: Vec<i32> = (2..=501).collect();
        tree.set_children(1, ids);
        let mut changed = false;
        let mut collapsed = 0;
        let mut budget = 4usize;
        let mut ops = [Op::ChildEdits { id: 1, edits: vec![] }];
        assert!(filter_segment(&mut ops, &mut tree, None, &mut changed, &mut collapsed, &mut budget).is_ok());
        assert_eq!(budget, 4);
    }

    #[test]
    fn restore_call_paths_handles_detached_parent_with_deleted_sibling() {
        let mut tree = UiTree::default();
        for id in [1, 2, 3, 4] {
            tree.upsert_props(id, Some(NodeKind::View), &[], false);
        }
        tree.upsert_props(5, Some(NodeKind::Video), &[(STREAM_ID, Value::Str("s".to_owned()))], false);
        tree.set_children(1, vec![2, 3, 4, 5]);
        tree.remove(3);
        tree.detached_parents.insert(1);
        tree.refresh_call_paths();
        let mut out = Vec::new();
        let mut budget = 100;
        assert!(tree.restore_call_paths(&mut out, &mut budget).is_ok());
        let list = out.iter().find_map(|op| match op {
            Op::Children { id: 1, ids } => Some(ids.clone()),
            _ => None,
        });
        // Deleted id 3 stays in the list so gd.c's indexed edits keep
        // matching the guest's array length.
        assert_eq!(list, Some(vec![2, 3, 4, 5]));
        assert!(!tree.detached_parents.contains(&1));
    }

    fn review_reset() -> std::sync::MutexGuard<'static, ()> {
        let g = serial();
        UI_TREE.lock().unwrap().clear();
        reset_sleepy_row();
        g
    }
    fn review_ops(ops: &[Op]) -> Vec<Op> {
        let buf = batch(ops);
        match super::filter_ops(&buf) {
            Action::Replace(out) => decode_ops(&out).unwrap(),
            Action::Pass => decode_ops(&buf).unwrap(),
            _ => panic!("drop"),
        }
    }
    #[test]
    fn review_root_update() {
        let _g = review_reset();
        review_ops(&[view(1, "orb-wallet-entry"), Op::Root { id: 1 }]);
        let out = review_ops(&[Op::Update {
            id: 1,
            props: vec![(HEIGHT, Value::I32(300))],
        }]);
        assert!(!is_node_hidden(&out, 1));
        assert!(!UI_TREE.lock().unwrap().hidden.contains(&1));
    }
    #[test]
    fn review_root_late_synthetic() {
        let _g = review_reset();
        review_ops(&[view(1, "container"), Op::Root { id: 1 }]);
        let out = review_ops(&[
            view(2, "avatar-decoration"),
            Op::Children {
                id: 1,
                ids: vec![2],
            },
        ]);
        assert!(!is_node_hidden(&out, 1));
    }
    #[test]
    fn review_restore_followed_by_edit() {
        let _g = review_reset();
        shortened_parent();
        let out = review_ops(&[
            Op::Delete { ids: vec![2] },
            Op::Update {
                id: 3,
                props: vec![(PORTAL_SLOT, Value::Null)],
            },
        ]);
        assert_eq!(children_of(&out, 1), Some(vec![2, 3]));
        assert!(!UI_TREE.lock().unwrap().detached_parents.contains(&1));
        let edits = Op::ChildEdits {
            id: 1,
            edits: vec![(0, 1, vec![]), (1, 0, vec![4])],
        };
        let out = review_ops(&[view(4, "content"), edits]);
        assert!(out.iter().any(|op| matches!(op, Op::ChildEdits { id: 1, .. })));
        let tree = UI_TREE.lock().unwrap();
        assert_eq!(tree.nodes[&1].children, [3, 4]);
        assert!(!UI_FILTER_OFF.load(Ordering::Acquire));
    }
    #[test]
    fn hides_new_bloat_and_keeps_security_dialogs() {
        let with_id = |id: &str| vec![(ACCESSIBILITY_ID, Value::Str(id.to_owned()))];
        for id in [
            "guild-cap-upsell",
            "guild-profile-upsell",
            "guild-profile-upsell-get-nitro",
            "bounties-modal",
            "bounties-start-earning-footer",
            "powerups-perk-badge-packs",
            "quest-dock-frame",
            "quest-dock-title",
            "emoji-offer",
            "sticker-offer-get",
            "referral-banner-copy",
            "you-wishlist-coachmark",
            "you-referral-program-coachmark",
            "dns-styled-name",
        ] {
            assert!(matches_promo(&with_id(id), false), "bloat kept: {id}");
        }
        for id in [
            "passkey-upsell",
            "passkey-upsell-register",
            "connection-two-way-upsell",
            "activity-sharing-upsell-confirm",
            "nitro-plan-cancel",
            "nitro-plan-resubscribe",
            "settings-nitro-home",
        ] {
            assert!(!matches_promo(&with_id(id), false), "dialog hidden: {id}");
        }
        let native_row = vec![(NATIVE_ID, Value::Str("channel-shop".to_owned()))];
        assert!(!matches_promo(&native_row, false));
        let mixed_row = vec![
            (ACCESSIBILITY_ID, Value::Str("channel-row-123".to_owned())),
            (ID_PROP, Value::Str("orb".to_owned())),
        ];
        assert!(!matches_promo(&mixed_row, false));
        let voice_row = vec![
            (ACCESSIBILITY_ID, Value::Str("voice-channel:1".to_owned())),
            (NATIVE_ID, Value::Str("orbs_balance".to_owned())),
        ];
        assert!(!matches_promo(&voice_row, false));
    }
    #[test]
    fn masked_video_is_decorative_not_a_call_surface() {
        let _g = review_reset();
        let out = review_ops(&[
            view(1, "container"),
            Op::Create {
                id: 2,
                kind: "maskedVideo".to_owned(),
                props: vec![],
            },
            view(3, "server-tag-row-chiplet"),
            Op::Children {
                id: 1,
                ids: vec![2, 3],
            },
        ]);
        let tree = UI_TREE.lock().unwrap();
        assert!(tree.call_surfaces.is_empty());
        assert!(!tree.call_paths.contains(&1));
        drop(tree);
        assert!(is_node_hidden(&out, 3));
        for id in ["soundboard-upsell", "soundboard-upsell-content", "premium-upsell-stream-hero"] {
            assert!(super::is_call_surface_id(id), "call-related upsell unprotected: {id}");
        }
    }
    #[test]
    fn server_tags_hide_in_forum_channels_but_not_tag_pickers() {
        let _g = review_reset();
        let out = review_ops(&[
            view(1, "forum-channel-123"),
            view(2, "guild-tag-123-456"),
            Op::Children { id: 1, ids: vec![2] },
        ]);
        assert!(is_node_hidden(&out, 2));
        drop(_g);
        let _g = review_reset();
        let out = review_ops(&[
            view(1, "forum-tag-picker"),
            view(2, "forum-tag-pill"),
            Op::Children { id: 1, ids: vec![2] },
        ]);
        assert!(!is_node_hidden(&out, 2));
    }
    #[test]
    fn restore_keeps_paused_animation_flags() {
        let mut info = NodeInfo {
            kind: NodeKind::Image,
            ..NodeInfo::default()
        };
        let mut props = vec![(AUTOPLAY, Value::Bool(true)), (PAUSED, Value::Bool(false))];
        super::apply_hide(&mut props, &mut info);
        assert_eq!(prop_bool(&props, PAUSED), Some(true));
        let mut out = Vec::new();
        super::emit_node_restore(1, &mut info, &mut out);
        let Op::Update { props, .. } = &out[0] else { panic!("update") };
        assert_eq!(prop_bool(props, AUTOPLAY), Some(true));
        assert_eq!(prop_bool(props, PAUSED), Some(false));
        assert_eq!(prop_bool(props, MUTED), None);
    }

    fn off_flags() -> FilterFlags {
        FilterFlags {
            declutter: false, pending: false, haptics: false,
            decorations: false, server_tags: false,
        }
    }

    fn handed_on(id: i32, ids: &[i32]) -> Vec<u8> {
        // Independent of the Rust enum. qc names the last operation handedOn.
        let mut wire = vec![1, 12];
        w_i32(&mut wire, id);
        w_i32(&mut wire, ids.len() as i32);
        for &child in ids {
            w_i32(&mut wire, child);
        }
        wire
    }

    #[test]
    fn alpha5_handoff_is_not_a_child_list_or_an_edit() {
        let _g = review_reset();
        review_ops(&[
            Op::Create { id: 1, kind: "list".into(), props: vec![] },
            view(2, "content"), view(3, "content"),
            Op::Children { id: 1, ids: vec![2, 3] },
        ]);
        let wire = handed_on(1, &[3]);
        assert!(matches!(super::filter_ops(&wire), Action::Pass));
        assert!(!UI_FILTER_OFF.load(Ordering::Acquire));
        assert!(batch(&decode_ops(&wire).unwrap()) == wire);
        let empty = handed_on(1, &[]);
        assert!(batch(&decode_ops(&empty).unwrap()) == empty);
        let out = review_ops(&[view(4, "dm-quests"), append_after_two()]);
        assert!(is_node_hidden(&out, 4));
        let tree = UI_TREE.lock().unwrap();
        assert_eq!(tree.nodes[&1].children, [2, 3, 4]);
        assert_eq!(tree.nodes[&2].parent, Some(1));
    }

    #[test]
    fn alpha5_handoff_survives_reencode_and_does_not_orphan_a_late_root() {
        let _g = review_reset();
        shortened_parent();
        let handoff = handed_on(9, &[8]);
        let mut wire = batch(&[view(7, "dm-quests")]);
        wire.extend_from_slice(&handoff[1..]);
        let Action::Replace(out) = super::filter_ops(&wire) else { panic!("no rewrite") };
        assert!(!UI_FILTER_OFF.load(Ordering::Acquire));
        assert!(out.ends_with(&handoff[1..]));
        assert!(is_node_hidden(&decode_ops(&out).unwrap(), 7));
        let out = review_ops(&[Op::Root { id: 2 }]);
        assert!(node_props(&out, 2).is_some_and(|p| has_prop(p, HIDDEN)));
        assert!(!is_node_hidden(&out, 2));
    }

    #[test]
    fn alpha5_handoff_touching_video_keeps_other_edits_intact() {
        let _g = review_reset();
        review_ops(&[view(2, "voice-panel")]);
        let mut wire = handed_on(1, &[2]);
        wire.extend_from_slice(&batch(&[view(3, "dm-quests")])[1..]);
        assert!(matches!(super::filter_ops(&wire), Action::Pass));
        assert!(!UI_FILTER_OFF.load(Ordering::Acquire));
        let tree = UI_TREE.lock().unwrap();
        assert!(tree.nodes[&2].parent.is_none());
        assert!(!tree.nodes.contains_key(&1));
        assert!(tree.nodes.contains_key(&3));
        assert!(decode_ops(&handed_on(1, &[2])[..11]).is_err());
        assert!(decode_ops(&handed_on(1, &vec![0; MAX_TRACKED_NODES + 1])).is_err());
    }

    #[test]
    fn alpha5_all_off_never_truncates_a_large_settings_batch() {
        let _g = review_reset();
        let mut ops = vec![create(1, "Phoenix, Early Access")];
        ops.extend((0..MAX_MIRROR_OPS).map(|_| Op::RequestFrame));
        ops.push(view(2, "voice-panel"));
        ops.push(Op::Root { id: 2 });
        assert!(matches!(filter_ops_with_flags(&batch(&ops), off_flags()), Action::Pass));
        assert_eq!(sleepy_row(), None);
    }

    #[test]
    fn alpha5_settings_never_wraps_a_full_prop_count() {
        let _g = review_reset();
        let mut row = create(1, "Phoenix, Early Access");
        if let Op::Create { props, .. } = &mut row {
            props.resize(u16::MAX as usize, (1, Value::Null));
        }
        let bytes = batch(&[row]);
        for flags in [off_flags(), FilterFlags { declutter: true, ..off_flags() }] {
            assert!(matches!(filter_ops_with_flags(&bytes, flags), Action::Pass));
            assert_eq!(sleepy_row(), None);
        }
    }

    #[test]
    fn alpha5_all_off_disarms_reused_settings_id() {
        let _g = review_reset();
        for change in [
            Op::Root { id: 0 },
            Op::Create { id: 1, kind: "video".into(), props: vec![] },
            Op::Update { id: 1, props: vec![(PORTAL_SLOT, Value::Null)] },
            Op::Children { id: 2, ids: vec![1] },
        ] {
            let row = batch(&[create(1, "Phoenix, Early Access")]);
            assert!(matches!(filter_ops_with_flags(&row, off_flags()), Action::Replace(_)));
            assert_eq!(sleepy_row(), Some(1));
            let _ = filter_ops_with_flags(&batch(&[change]), off_flags());
            assert_eq!(sleepy_row(), None);
        }
    }

    #[test]
    fn alpha5_settings_rewrite_is_scoped_in_mixed_batches() {
        let _g = review_reset();
        let data = batch(&[
            create(1, "Phoenix, Early Access"),
            view(2, "voice-panel"),
            create(3, "Phoenix"),
            Op::Create { id: 4, kind: "text".into(), props: vec![(TEXT, Value::Str("Early Access".into()))] },
            Op::Children { id: 1, ids: vec![4] },
        ]);
        for flags in [off_flags(), FilterFlags { decorations: true, ..off_flags() }] {
            reset_sleepy_row();
            let Action::Replace(out) = filter_ops_with_flags(&data, flags) else { panic!("row") };
            let ops = decode_ops(&out).unwrap();
            assert_eq!(prop_str(node_props(&ops, 3).unwrap(), ACCESSIBILITY_LABEL), Some("Phoenix"));
            assert_eq!(prop_str(node_props(&ops, 4).unwrap(), TEXT), Some("Native filters"));
        }
    }

    #[test]
    fn alpha5_settings_cannot_claim_a_call_control() {
        let _g = review_reset();
        let mut row = create(1, "Phoenix, Early Access");
        if let Op::Create { props, .. } = &mut row {
            props.push((NATIVE_ID, Value::Str("incoming-call".into())));
        }
        assert!(matches!(filter_ops_with_flags(&batch(&[row]), off_flags()), Action::Pass));
        assert_eq!(sleepy_row(), None);
    }

    #[test]
    fn alpha5_portal_and_pip_hosts_do_not_collapse_on_a_late_badge() {
        let _g = review_reset();
        for aid in ["tile-overlay-portal", "main-tabs-screen-pip-host"] {
            review_ops(&[Op::Root { id: 0 }, view(1, aid)]);
            let out = review_ops(&[view(2, "avatar-decoration"), Op::Children { id: 1, ids: vec![2] }]);
            assert!(!is_node_hidden(&out, 1));
            assert!(!is_node_hidden(&out, 2));
            assert_eq!(children_of(&out, 1), Some(vec![2]));
        }
    }

    #[test]
    fn alpha5_revive_kept_slot_restores_call_ancestors() {
        let _g = review_reset();
        review_ops(&[view(1, "container"), view(2, "voice-panel"),
                     Op::Children { id: 1, ids: vec![2] }]);
        review_ops(&[Op::Delete { ids: vec![2] }]);
        // Keep the deleted slot in the edit base while the exit is running.
        review_ops(&[view(3, "content"), Op::ChildEdits { id: 1, edits: vec![(1, 0, vec![3])] }]);
        review_ops(&[Op::NodeOp11 { id: 2 }]);
        let out = review_ops(&[Op::Update {
            id: 1, props: vec![(ACCESSIBILITY_ID, Value::Str("dm-quests".into()))],
        }]);
        assert!(!is_node_hidden(&out, 1));
        assert!(UI_TREE.lock().unwrap().call_paths.contains(&2));
    }

    #[test]
    fn alpha5_revive_kept_slot_restores_android_visibility() {
        let _g = review_reset();
        shortened_parent();
        review_ops(&[Op::Delete { ids: vec![2] }]);
        review_ops(&[view(4, "content"), append_after_two()]);
        let out = review_ops(&[Op::NodeOp11 { id: 2 }, Op::Root { id: 2 }]);
        assert!(node_props(&out, 2).is_some_and(|p| has_prop(p, HIDDEN)));
        assert!(!is_node_hidden(&out, 2));
    }

    #[test]
    fn alpha5_exit_order_is_bounded_and_does_not_evict_a_new_generation() {
        let mut t = UiTree::default();
        for _ in 0..=MAX_EXITING {
            t.upsert_props(1, Some(NodeKind::Video), &[], false);
            t.remove(1);
            t.revive(1);
        }
        let bounded = t.exiting_order.len() <= MAX_EXITING;
        for id in 2..=MAX_EXITING as i32 {
            t.upsert_props(id, Some(NodeKind::View), &[], false);
            t.remove(id);
        }
        t.remove(1);
        t.upsert_props(-1, Some(NodeKind::View), &[], false);
        t.remove(-1);
        assert!(t.revive(1));
        assert!(t.call_surfaces.contains(&1));
        assert!(bounded);
    }

    #[test]
    fn alpha5_moving_media_keeps_new_playback_state() {
        let _g = review_reset();
        review_ops(&[Op::Create {
            id: 1, kind: "maskedVideo".into(),
            props: vec![(ACCESSIBILITY_ID, Value::Str("avatar-decoration".into())),
                        (MUTED, Value::Bool(true)), (LOOP, Value::Bool(true))],
        }]);
        assert!(UI_TREE.lock().unwrap().nodes[&1].host_hidden);
        let out = review_ops(&[Op::Update {
            id: 1, props: vec![(MUTED, Value::Bool(false)), (PORTAL_SLOT, Value::Null)],
        }]);
        let last = out.iter().rev().find_map(|op| match op {
            Op::Update { id: 1, props } if has_prop(props, MUTED) => Some(props),
            _ => None,
        }).unwrap();
        assert_eq!(prop_bool(last, MUTED), Some(false));
        assert!(out.iter().any(|op| matches!(op, Op::Update { props, .. }
            if prop_bool(props, LOOP) == Some(true))));
    }

    #[test]
    fn alpha5_chat_replaces_the_only_decoration_in_a_collapsed_wrapper() {
        let _g = review_reset();
        review_ops(&[view(10, "container"), Op::Root { id: 10 }]);
        review_ops(&[
            view(1, "container"),
            view(2, "avatar-decoration"),
            Op::Children { id: 1, ids: vec![2] }, Op::Children { id: 10, ids: vec![1] },
        ]);
        assert!(UI_TREE.lock().unwrap().nodes[&1].host_hidden);
        assert!(UI_TREE.lock().unwrap().detached_parents.contains(&10));
        let out = review_ops(&[view(3, "message-content"), Op::Children { id: 1, ids: vec![3] }]);
        let visible = node_props(&out, 1).is_some_and(|p| has_prop(p, HIDDEN));
        assert!(visible && !is_node_hidden(&out, 1));
        assert_eq!(children_of(&out, 10), Some(vec![1]));
        assert!(!UI_TREE.lock().unwrap().hidden.contains(&1));
    }

    #[test]
    fn alpha5_expanded_spacer_is_not_a_trailing_gap() {
        let _g = review_reset();
        review_ops(&[Op::Create {
            id: 2, kind: "view".into(),
            props: vec![(WIDTH, Value::I32(8)), (HEIGHT, Value::I32(8))],
        }]);
        let out = review_ops(&[
            view(1, "profile-header"), view(3, "avatar-decoration"),
            Op::Update { id: 2, props: vec![(WIDTH, Value::I32(300)), (HEIGHT, Value::I32(600))] },
            Op::Children { id: 1, ids: vec![2, 3] },
        ]);
        assert!(is_node_hidden(&out, 3));
        assert!(!is_node_hidden(&out, 2));
        assert_eq!(children_of(&out, 1), Some(vec![2]));
    }

    #[test]
    fn alpha5_hidden_spacer_can_become_a_fill() {
        let _g = review_reset();
        review_ops(&[
            view(1, "profile-header"), view(3, "avatar-decoration"),
            Op::Create { id: 2, kind: "view".into(),
                props: vec![(WIDTH, Value::I32(8)), (HEIGHT, Value::I32(8))] },
            Op::Children { id: 1, ids: vec![2, 3] },
        ]);
        assert!(UI_TREE.lock().unwrap().hidden.contains(&2));
        let out = review_ops(&[Op::Update { id: 2,
            props: vec![(FLEX, Value::I32(1)), (BACKGROUND, Value::I32(-1))],
        }]);
        assert!(out.iter().any(|op| matches!(op, Op::Update { id: 2, props }
            if has_prop(props, HIDDEN) && prop_bool(props, HIDDEN) != Some(true))));
        assert_eq!(children_of(&out, 1), Some(vec![2]));
    }

    #[test]
    fn alpha5_ordinary_voice_row_is_not_a_promo_by_secondary_id() {
        let _g = review_reset();
        for key in [NATIVE_ID, ID_PROP] {
            let mut row = create(1, "Nitro");
            if let Op::Create { props, .. } = &mut row {
                props.push((key, Value::Str("voice-channel".into())));
            }
            assert!(!is_node_hidden(&review_ops(&[row]), 1));
        }
    }

    #[test]
    fn alpha5_mirror_only_repeated_edits_pay_for_one_translation() {
        let _g = review_reset();
        shortened_parent();
        let mut edits = vec![append_after_two(), Op::ChildEdits { id: 1, edits: vec![(1, 1, vec![])] }];
        let mut budget = 3;
        let mut tree = UI_TREE.lock().unwrap();
        let ok = filter_segment(&mut edits, &mut tree, None, &mut false, &mut 0, &mut budget).is_ok();
        drop(tree);
        assert!(ok);
        assert!(matches!(edits[0], Op::Children { .. }));
        assert!(matches!(edits[1], Op::ChildEdits { .. }));
    }

    #[test]
    fn alpha5_overflow_clears_the_earlier_host_hide_before_root_promotion() {
        let _g = review_reset();
        let _reset = ResetFilterOff;
        shortened_parent();
        let mut ops = vec![Op::RequestFrame; MAX_MIRROR_OPS];
        ops.push(Op::Root { id: 2 });
        let Action::Replace(bytes) = super::filter_ops(&batch(&ops)) else { panic!("no repair") };
        // The decoder intentionally stops one op over its normal limit.
        let prefix = decode_ops(&bytes).unwrap();
        assert!(node_props(&prefix, 2).is_some_and(|p| has_prop(p, HIDDEN)));
        assert!(!is_node_hidden(&prefix, 2));
        assert!(bytes.ends_with(&batch(&ops)[1..]));
        assert!(UI_FILTER_OFF.load(Ordering::Acquire));
    }

    #[test]
    fn alpha5_reused_content_reenters_the_shortened_parent_without_a_guest_list() {
        let _g = review_reset();
        for change in [
            view(2, "chat-body"),
            Op::Update { id: 2, props: vec![(ACCESSIBILITY_ID, Value::Str("chat-body".into()))] },
        ] {
            shortened_parent();
            let out = review_ops(&[change]);
            assert!(!is_node_hidden(&out, 2));
            assert_eq!(children_of(&out, 1), Some(vec![2, 3]));
            assert!(!UI_TREE.lock().unwrap().detached_parents.contains(&1));
        }
    }

    #[test]
    fn alpha5_return_from_drawer_does_not_inherit_the_previous_promo() {
        let _g = review_reset();
        shortened_parent();
        review_ops(&[
            view(4, "voice-drawer-settings"),
            Op::Children { id: 1, ids: vec![3] },
            Op::Children { id: 4, ids: vec![2] },
            Op::Update { id: 2, props: vec![(ACCESSIBILITY_ID, Value::Str("chat-body".into()))] },
        ]);
        review_ops(&[Op::Children { id: 4, ids: vec![] }]);
        let out = review_ops(&[Op::Children { id: 1, ids: vec![2, 3] }]);
        assert!(!is_node_hidden(&out, 2));
        assert_eq!(children_of(&out, 1), Some(vec![2, 3]));
    }

    #[test]
    fn alpha5_call_activation_from_a_recycled_promo_must_not_rehide_its_contents() {
        let _g = review_reset();
        shortened_parent();
        let data = batch(&[
            Op::Update { id: 2, props: vec![(ACCESSIBILITY_ID, Value::Str("chat-body".into()))] },
            Op::Create { id: 4, kind: "video".into(), props: vec![] },
        ]);
        let Action::Replace(out) = super::filter_ops(&data) else { panic!("missing layout restore") };
        let ops = decode_ops(&out).unwrap();
        assert_eq!(children_of(&ops, 1), Some(vec![2, 3]));
        assert!(ops.iter().any(|op| matches!(op, Op::Update { id: 2, props }
            if has_prop(props, HIDDEN) && prop_bool(props, HIDDEN) != Some(true))));
        let out = review_ops(&[Op::Update { id: 2, props: vec![(HEIGHT, Value::I32(48))] }]);
        assert!(!is_node_hidden(&out, 2));
    }

    #[test]
    fn alpha5_recovery_reset_stays_first_when_the_mirror_stops() {
        let _g = review_reset();
        let _reset = ResetFilterOff;
        shortened_parent();
        let mut ops = vec![Op::Root { id: 0 }];
        ops.extend((0..MAX_MIRROR_OPS).map(|_| Op::RequestFrame));
        ops.extend([view(7, "voice-panel"), Op::Root { id: 7 }]);
        assert!(matches!(super::filter_ops(&batch(&ops)), Action::Pass));
        assert!(UI_FILTER_OFF.load(Ordering::Acquire));
        assert!(UI_TREE.lock().unwrap().nodes.is_empty());
    }

    fn assert_recycled_nested_content(change: Op) {
        review_ops(&[view(10, "container"), Op::Root { id: 10 }]);
        review_ops(&[
            view(1, "container"), view(2, "avatar-decoration"),
            Op::Children { id: 1, ids: vec![2] }, Op::Children { id: 10, ids: vec![1] },
        ]);
        assert!(UI_TREE.lock().unwrap().nodes[&1].host_hidden);
        let out = review_ops(&[change]);
        assert_eq!(children_of(&out, 10), Some(vec![1]));
        assert_eq!(children_of(&out, 1), Some(vec![2]));
        let tree = UI_TREE.lock().unwrap();
        assert!(!tree.nodes[&1].host_hidden && !tree.nodes[&2].host_hidden);
        assert!(tree.detached_parents.is_empty());
    }

    #[test]
    fn alpha5_recreating_the_only_decoration_reopens_both_lists() {
        let _g = review_reset();
        assert_recycled_nested_content(view(2, "message.content"));
    }

    #[test]
    fn alpha5_renaming_the_only_decoration_to_message_content_reopens_both_lists() {
        let _g = review_reset();
        assert_recycled_nested_content(Op::Update {
            id: 2,
            props: vec![(ACCESSIBILITY_ID, Value::Str("message.content".into()))],
        });
    }

    #[test]
    fn alpha5_all_switch_combinations_protect_calls_and_return_to_chat() {
        let _g = review_reset();
        for mask in 0u8..32 {
            reset_sleepy_row();
            UI_TREE.lock().unwrap().clear();
            let flags = FilterFlags {
                declutter: mask & 1 != 0, pending: mask & 2 != 0, haptics: mask & 4 != 0,
                decorations: mask & 8 != 0, server_tags: mask & 16 != 0,
            };
            for stage in ["incoming-call", "call-accept", "prejoin", "voice-panel-drawer-fill",
                "stage-speaker", "voice-activity", "main-tabs-screen-pip-host", "tile-overlay-portal"] {
                let start = batch(&[
                    Op::Root { id: 0 }, view(1, stage), view(2, "dm-quests"),
                    Op::Children { id: 1, ids: vec![2] }, Op::Root { id: 1 },
                ]);
                assert!(matches!(filter_ops_with_flags(&start, flags), Action::Pass), "{mask} {stage}");
                let update = batch(&[view(3, "avatar-decoration"),
                    Op::ChildEdits { id: 1, edits: vec![(1, 0, vec![3])] }]);
                assert!(matches!(filter_ops_with_flags(&update, flags), Action::Pass), "{mask} {stage}");
                let ret = batch(&[Op::Root { id: 0 }, view(1, "message.content"), Op::Root { id: 1 }]);
                assert!(matches!(filter_ops_with_flags(&ret, flags), Action::Pass));
                assert!(!UI_FILTER_OFF.load(Ordering::Acquire));
            }
        }
    }
}
