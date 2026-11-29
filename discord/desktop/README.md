# Desktop Phoenix

The desktop entry and the `discord-phoenix` command start the current Phoenix
tree. The 2233 package is no longer installed; `arch/` holds the current
launcher, desktop entry and icon.

| Path | Purpose |
| --- | --- |
| `arch/` | Current launcher, desktop entry, icon and Sentry patch helper |
| `native/libphoenix.so` | release native loader (access gate, gateway, HTTP, GPUI row hide, pending counts) |
| `native/quiet-locators.json` | locator seed for the current tree |
| `native/sleepy-quiet-src/` | loader source; a workspace crate from the Sunbird fork |
| `native/sunbird-quiet.patch` | earlier loader, sigs and hook changes against upstream `10f30b3` |
| `layer/libsleepy_hide.so` + `layer/VK_LAYER_sleepy_hide.json` | optional native Vulkan paint layer |
| `layer-src/` | layer source; build inside an Erebus checkout |
| `install-user.sh` | rootless install under `~/.local` |

The shipping path is the loader's GPUI `Div::id` hooks: they set
`display: none` on `dm-nitro-row`, `dm-shop-row`, `dm-quests` and
`dm-family-center`, the server boost surfaces (`guild-powerups-*`,
`guild-boosting-*`, `tab-boost`, …), the Guild Shop surfaces
(`guild-shop*`, `server-shop*`, `tab-shop`, …) and the channel-list
`game-shop-*` action rows, so the rows leave layout completely. The
`serverShop` switch also removes the shop guild features (`GUILD_PRODUCTS`,
`CREATOR_STORE_PAGE`, subscription features) from guild and READY payloads,
which removes the Server Shop row next to Browse Channels at its source. The
current build builds the Server Boosts header and row in one section builder
that returns an sret buffer, so the loader does not hook its `Div::id`; it
forces the builder's own no-header and empty-row branches instead. The
`Server Boosts` header is never constructed, and the gateway filter normalizes
live guild premium fields. The Vulkan layer is a painted fallback and is off
unless `visualHide` is true.

The loader also injects a native **Sleepy** tab into User Settings page 24.
Its Mana switches write `quiet.json` directly; the filters reload it. The page
uses only Discord's own `Div`, `TextBlock` and `Switch` builders, so it adds no
webview, server or JavaScript runtime. The tab includes the pending
friend/message request count switches, which hook the badge and count builders
natively, plus **Server boosts**, **Server shop**, **Server tags**, **Profile
decorations**, **Not Staff tag** and **System font**. Notifications stay with
Discord's own notification settings and sounds. The settings-label locator
still misses, so the row may keep its stock label; the section locator and the
switches otherwise load.

The system-font switch rewrites `StyleRefinement.text.font_family` on every
hooked `Div` and `TextBlock` to the desktop family from
`fc-match -f %{family[0]} sans-serif`. Set `SLEEPY_SYSTEM_FONT` to override it.
The family is cached in `$XDG_CACHE_HOME/discord-phoenix/font-family` with a
fontconfig stamp, so later starts skip the lookup until a font changes.
The family is read once at launch; toggle the switch and restart Discord.

The loader releases its temporary locator index and returns free allocator
pages once at startup. The install ships a locator seed next to the loader, so
the first start after an install is much shorter than a full scan (about
4–30 ms, depending on the font lookup) instead of scanning the 459 MiB
binary; the loader still revalidates
every hit before using it.

The loader is Linux x86_64 only. Windows and macOS host paths were removed
from it; the offline `sigscan` and `patcher` parsers retain PE and Mach-O
behind their own feature gate, and the Android shadowhook stays Android-only.
Linux manages page reclaim and swap after that. The
loader no longer forces periodic pageout or drops live file mappings: the
working set faulted back in, and the mapping checks could not prove that a
private copy was safe to discard. For measurements and trade-offs, see the
[desktop memory and safety audit](../reference/DESKTOP_SAFETY_2026-11-29.md).

The launcher keeps login, store and cache on disk under
`~/.local/share/discord-phoenix`, so the store does not use tmpfs. The loader
discards the app's `perf-run.json` writes; its `device_prefs.json` heartbeat
about 56 KiB/min during a call is kept. The launcher enables the six
Performance settings once and keeps the settings and login files `0600`.

The loader log is discarded by default: the launcher exports
`SLEEPY_LOG_PATH=/dev/null`, `open_log` returns `None` for that path, and the
logger is set to `Off`, so no record is formatted. The launcher also sends the
app's stdout and stderr to `/dev/null`; the loader redirects app log files,
`voice-logs/`, the crash queue and `perf-run.json` opens to `/dev/null`. Set
`SLEEPY_LOG_PATH` to a file, or set `QUIET_STDERR=1`, when debugging. The
SQLite store, `device_prefs.json`, the login files and the app locks still
write; they are required for chat cache, settings and single-instance login.

The loader drops the hidden mana-html scrollbar declaration in memory so menus
keep their default visibility; `SLEEPY_NO_SCROLLBAR_PATCH=1` opts out.

The launcher reads `quiet.json` at launch for `excludeH265`. When it is
true, the launcher exports `LIBDISCORD_VIDEO_DENY_CODECS=H265` so senders
negotiate H.264; this is an opt-in experiment for H.265 keyframes that omit
VPS/SPS/PPS, and it costs quality and bandwidth. It takes effect on the next
launch. Set it with
`discord-phoenix-quiet set excludeH265 on`; see
[`reference/DESKTOP_CAMERA_2026-11-28.md`](../reference/DESKTOP_CAMERA_2026-11-28.md).

`quiet.json` is created with mode `0600`; the launcher also tightens an
existing file at start. No `quiet.log` is created by default. The
loader blocks the Sentry, errmon and external-reports hosts at the transport.
The launcher clears queued crash files on every start.

Build the loader from the Sunbird workspace and copy the stripped library:

```sh
cd .research/sunbird
cargo build -p sleepy-quiet --release
strip --strip-all target/release/libsleepy_quiet.so
cp target/release/libsleepy_quiet.so ../../discord/desktop/native/libphoenix.so
cp -a crates/sleepy-quiet/src/. ../../discord/desktop/native/sleepy-quiet-src/src/
```

Regenerate `native/quiet-locators.json` when the sigs sources or a
loader-local scan change: delete
`~/.local/share/discord-phoenix/cache/discord-phoenix/quiet-locators.json`,
run the launcher once, copy the regenerated cache into
`native/quiet-locators.json`, and reinstall. The loader revalidates every
seed hit before use.

A fresh checkout of upstream `10f30b3` also needs the sigs and hook changes
the loader uses. `native/sunbird-quiet.patch` does not track the current package and lacks the `SegmentBytes`, trampoline, and registry-validation changes; build
from the `.research/sunbird` worktree until the patch is regenerated.

Run `discord/desktop/install-user.sh` to install the current launcher, loader
and seed under `~/.local`. It requires `build/desktop-current/root`, which
points at the extracted tree. There is no package build for the current tree.
