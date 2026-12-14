# CLAUDE.md

Sleepy is the owner's patched Discord Phoenix client for Linux x86_64. The
loader is a small `LD_PRELOAD` library with no JavaScript runtime and no
second host. Read `AGENTS.md` for the hard rules; this file is the fast path
for daily work.

## Non-negotiables

- **No JavaScript runtime.** Do not add QuickJS, `.js` plugins, a webview, a
  daemon or a second host. The filters are Rust in `libphoenix.so`.
- **Privacy.** Never log, print, commit or quote invoke frames, dispatch
  frames, HTTP headers, tokens, screenshots or private chat content. Test
  `phoenix.discord` writes against 404 paths only.
- **Flat settings.** `quiet.json` reloads while Discord runs. Add a key when a
  filter needs it; keep the settings page small.
- **Docs.** Keep a Changelog headings, one line per change, sentence case,
  second person. See `discord/reference/google-style.md`.
- **Track requests.** Update `TASKS.md` when a request starts and when it
  ships. Put durable evidence in `discord/reference/`, not in chat.
- **Linux only.** Do not add Android, Windows or macOS targets.

## First commands

```sh
# Loader tests, lint, release build and the user install
discord/desktop/source/build.sh
discord/desktop/install-user.sh

# System package from the extracted tree
cd discord/desktop/arch
makepkg -f
sudo pacman -U discord-phoenix-0.1.0.101605-1-x86_64.pkg.tar.zst
```

## Layout

| Path | What |
| --- | --- |
| `discord/desktop/source/` | Buildable loader workspace and all four crates. |
| `discord/desktop/native/libphoenix.so` | The shipped stripped loader. |
| `discord/desktop/native/quiet-locators.json` | Locator seed for the current tree. |
| `discord/desktop/native/quietctl.py` | Settings defaults and CLI. |
| `discord/desktop/arch/` | Launcher, desktop entry, icon and `PKGBUILD`. |
| `discord/desktop/install-user.sh` | Rootless install under `~/.local`. |
| `.research/sunbird` | Upstream research checkout. Never push it. |
| `discord/reference/` | Evidence, measurements and the Google style rules. |
| `TASKS.md` | Current requests and delivered work. |

## Desktop specifics

- **Phoenix 2.0.101605 (Canary) is the only supported desktop build.** The
  tree is `discord/build/desktop-current -> desktop-101605` (version
  `0.1.0-dev.20261214063354.g5ce1ff3`, build ID `6a356f29…`, 452,569,872
  bytes, binary SHA-256 `65bd4a54…`). The loader refuses any other build;
  the 101441, 101368, 101081, 2498 and 100825 recipes and build trees are
  removed. The loader is `fdb79bd8…` (1,201,072 bytes) with seed `7528bf3c…`
  (31,947 bytes, 19 entries, key
  `32:multi:b86ed2cd10953b1f:452569872:13299331460953377833`).
  See the [voice UI checks](discord/reference/desktop-voice-ui-101605-2026-12-14.md) for the current offline
  build and the [101605 port](discord/reference/desktop-101605-2026-12-14.md)
  for the initial build. The access
  gate is the evaluator at `0xffdb67a`; the locator scans the four
  `[state+0x158] == 3` checks (`83 BE 58 01 00 00 03 75`) and copies
  `mov al,2; ret` over the entry. The message-badge builder is found by its
  prologue and `out+0x1d0` copy, the `NamedInteger` hook accepts up to three
  monomorphizations, and `reply-badge` hides server tags in reply previews.
  The Div-id, ElementId, gateway, expiry, font, stream, media, va-scaler and
  message-row hooks install, including the HTTP transport at
  `0x18ef4593`/`0x18ed01dc`, host allocator `0xffc636c`/`0xffc63c8`,
  store-persist debounce/cache at `0x17339690`/`0x17e35583`, pending and
  relationship counts at `0x195b22c0`/`0x195b1a90` and the page-25 settings
  tab. The page label keeps its stock 11-byte length and is padded to
  `Sleepy`, so the shared length store no longer blanks the voice settings
  rows; the page header uses the forms label helper at `0xaa8d547`, tied to
  its stock GOT edge at `0x1abc68e8`. The section renderer is at `0xaa8ac1f`
  with the active page at `+0x3d0`, and the visibility immediate at
  `0x137928bc` changes `0x10` to `0x0f`. The style layout is 0x280 bytes
  (`display 0x277`, `gap 0x1b8/0x1c0`); the `Switch` is 0x260 bytes with
  `on_change 0x248`. The header map moves with `rep movsq` (12 qwords),
  and the allocator shims name a guard static before the implementation
  static. The poll result streams its body: `u64::MAX` is pending, `2` is an
  error, and a success carries a stream at `+0x178`. The loader wraps that
  `dyn Stream`, collects up to 16 MiB, runs the response filters at the end
  and yields one filtered chunk; larger bodies pass through, and
  `SLEEPY_NO_STREAM_FILTER=1` leaves streamed bodies untouched. The nine
  server-tag no-badge branches are at their 101605 functions; the
  `TextBlock` staff label hooks at `0xaa8d547`, and the composer gift button
  stays stock. The voice adapter takes its inactive snapshot and cleanup
  branches at `0xe9d9133` and `0xe9d9eb3`. The visibility helper selects
  immediate height at `0xdab0a37`. Shared scrollbars, reveal calls, and
  layout callbacks stay stock. Set `SLEEPY_NO_CHANNEL_FIX=1` to opt out.
  The menu renderer at `0x14753630` skips automatic pointer reveals on
  check items such as **Mute**. Set `SLEEPY_NO_MUTE_SCROLL_FIX=1` to opt
  out independently. Each patch validates its own sites on every start.
  The `voiceSummary` rule hides `voice-summary`
  channel rows but leaves the Voice & Video settings
  `voice-category-anchor-0`..`-6` wrappers visible. The gateway still forces
  `channel_hoisting` off and strips the visual experiment assignment. The
  Guild Powerups sidebar header is skipped when `declutter.serverBoost` is
  on (`SLEEPY_NO_BOOST_HEADER=1` opts out), and `profile-checkpoint-` promo
  ids and `profile-*-divider` ids are hidden by the Div rules. `sigscan
  check` reports five known misses; `check-fixture.sh` accepts 101605 only.
- `~/.local/bin/discord-phoenix` runs the extracted Phoenix tree with a
  disk-backed data directory. `install-user.sh` installs the launcher, loader
  and seed. The system package installs the same files under `/usr` and the
  app tree at `/opt/discord-phoenix`; the dock entry uses
  `/usr/bin/discord-phoenix`. The launcher passes `--in-window-popups` so
  right-click menus draw inside the main toplevel; COSMIC rejects an exported
  `xdg_popup` surface through `zxdg_exporter_v2` with `exported surface had an
  invalid role` and drops the Wayland connection.
- The launcher waits for an exiting client only when a profile still needs the
  cache migration, then copies the root-owned package seed into the user cache
  so the loader can read it and run the tag cleanup on the first clean start.
- The loader hooks `Div::id`, including the `ElementId` monomorphization the
  Guild Powerups card uses, the two-string label helper at `0xaa8d547`, the
  GPUI style offsets, the pending-count builders, the gateway and the HTTP
  transport. The old
  boost-section, boost-goal and card patches are gone; boost, shop and promo
  rows are hidden by their Div ids and the gateway's premium-field
  normalization. The Guild Powerups sidebar header takes the renderer's own
  no-header branch when `declutter.serverBoost` is on. `sigscan check` reports
  five known misses (Wayland frame, message body, message context menu, native
  text fields and emoji check). The
  host allocator locator follows the ELF GOT shim, so HTTP response bodies can
  be replaced and fetched tags and cosmetics are stripped. **Server tags** (`serverTags`,
  with legacy `clanTags` accepted) is on by default and covers gateway
  updates, fetched bodies, tag Div ids and each profile's `cache.sqlite`.
  For the Friends and DM rows built from compressed streamed user bodies, the
  loader takes the client's own no-badge or empty paths in the row builders,
  tag lists, clan tag variants, the DM row's absent-tag path and the shared
  user record's absent tag field, which removes the whole pill and leaves the
  source allocation owned by the store; the patches check the exact 101605
  build and apply at startup. Message badges take the message-badge and
  preview gates at `0xc6ff056` and `0xc6fe644`, the shared
  `ElementId::Name` builder hides the tag Div, and the
  `Div::id((&str, u64))` entries handle the stack-built `NamedInteger` ids. The `ElementId`
  decoder reads inline (tag 0..=23), heap (0x19) and static (0x18) SmolStr
  names, so generated `server-tag-…` ids take the hide rules too. Text blocks that contain a color emoji use the
  system font; the old host-font exemption is gone. The GPUI builders no
  longer form one call-order chain, so the 101605 recipe verifies each exact
  builder address by function bounds and entry bytes, and reads the style and
  `Switch` layouts from the verified functions.
- **Profile cosmetics.** `declutter.profileDecorations` (default on) nulls
  decoration, nameplate, effect, frame, style, and banner fields through the
  HTTP, gateway and Div-id filters. The old exact asset-literal and branch
  patch list is removed; streamed asset URLs are not rewritten. The banner
  tab-slot lookup stays stock. The HTTP and
  Div-id fallbacks can also hide guild banners and cosmetic controls. Turn
  **Profile decorations** off and restart to undo the filter changes. The
  one-time `.cosmetics-media-v1` purge clears old media keyed by asset identity
  rather than request URL. Delete the marker to force another purge.
- The loader copies the Alpha `build_expiry` state function's own
  "not expiring" return over its entry. `SLEEPY_NO_EXPIRY=1` leaves the
  shipped check in place.
- The loader caches the locators it uses in
  `$XDG_CACHE_HOME/discord-phoenix/quiet-locators.json`, keyed to the Discord
  file's size and build id, `locs::VERSION` and `phoenix_sigs::SOURCE`, and
  rebases the addresses to the new ASLR base. The user install ships
  `quiet-locators.json` next to `libphoenix.so`; the first start copies it into
  the user cache. `SLEEPY_NO_LOCATOR_CACHE=1` forces a fresh scan. Bump
  `locs::VERSION` when a loader-local scan changes.
  `SLEEPY_PROFILE=1` logs each prepare stage and the RSS delta.
- The loader returns its temporary locator index and free allocator pages
  once at startup. The gateway also trims once after `READY`
  (`SLEEPY_NO_READY_TRIM=1` opts out) and then at most once per
  `SLEEPY_TRIM_SECS` (default 600, `0` disables). It does not force page
  reclaim or swap and there is no trim thread. Do not add `MADV_DONTNEED`
  over live file mappings or reset process-wide reference bits to force
  swap.
- The launcher exports `SLEEPY_LOG_PATH=/dev/null` by default and sends the
  app's stdout/stderr to `/dev/null`. Set `SLEEPY_LOG_PATH` to a file, or
  `QUIET_STDERR=1`, when debugging. The loader also redirects app log files,
  `voice-logs/`, the crash queue and `perf-run.json` opens to `/dev/null`.
- The system font comes from `fc-match -f %{family[0]} sans-serif`,
  overridable with `SLEEPY_SYSTEM_FONT`; the loader swaps `gg sans` and
  `ABC Ginto` families in `Font.family` on entry to
  `TextSystem::resolve_font`, before GPUI's caches, so embed title runs
  measure and paint with one family. Heap-backed (`0x19`) `SharedString`
  families are left untouched so the loader never leaks or frees the host
  Arc; the matching families are short inline values. `gg sans mono` stays
  stock so code blocks stay monospaced. The `Div` and `TextBlock` styles
  stay stock. The family is cached in
  `$XDG_CACHE_HOME/discord-phoenix/font-family` with a fontconfig stamp, so
  later starts skip the lookup.
- Notifications are Discord's own `os_notifications` and
  `notification_sounds` paths. The loader has no toast, `libnotify` bridge or
  relationship/channel cache.
- Boost, shop and promo hiding is gated by `declutter.promoRows`,
  `declutter.serverBoost`, `declutter.serverShop` and the upsell prefixes in
  `divhide.rs`. The gateway filter normalizes live guild premium fields. The
  old Server Boosts section, header and goal patches are gone; boost rows and
  the `bp-` powerups family are hidden by their Div ids, and the sidebar
  header takes the renderer's own absent path (`SLEEPY_NO_BOOST_HEADER=1`
  opts out).
- The gateway can sort each guild snapshot's `channels` array by `position`
  with the channel id as a stable tiebreak, but `sortGuildChannels` now
  defaults off: the rewrite made the channel list jump to the bottom. Set the
  key to `true` only to test snapshot reorder handling. The
  gateway still forces the per-guild `channel_hoisting` user setting off in
  `READY`, `READY_SUPPLEMENTAL` and `USER_GUILD_SETTINGS_UPDATE`, and the HTTP
  filter does the same on `GET /users/@me/guilds/settings`; that setting is not
  persisted, so the gateway and `GET /guilds/{id}/channels` filters also set
  `ACTIVE_CHANNELS_REMOVED` (bit 2) on guild channels. `hideActiveNow`
  (default on) stops the Active Now section from being built, but it does not
  keep a joined voice channel in its ordinary position. The
  `2025-12_voice_channel_hoisting` experiment assignment is removed; that
  experiment only styles the row. Server position changes control the ordinary
  order.
- The launcher re-enforces five Performance settings on idle launches when the `desktop.performance` object exists (deleting it opts out) and keeps animated media unfrozen so animated emojis keep working; it also keeps
  `device_prefs.json` and its backup at `0600`; the loader creates `quiet.json`
  at `0600` and ignores a copy with group or other permission bits.
- The launcher skips `quietctl.py _prepare` while a client is running and
  reuses `$data/.prepare-stamp` on idle launches. A changed helper,
  `quiet.json`, `device_prefs.json`, profile set or missing migration marker
  re-runs it; delete the stamp to force maintenance.
- The gateway host handler and HTTP poll run inside `catch_unwind`; more than two Div hook candidates leave the hooks stock; code patches clear execute permission while writable. See the [Muse audit](discord/reference/desktop-muse-audit-2026-12-09.md).
- The loader and `sigscan` are Linux x86_64 only. The offline PE, Mach-O, iOS
  and Android parsers are removed.
- The release profile builds dependencies at `opt-level = "z"` and
  `sleepy-quiet` at `s`. A full `z` build saved about 56 KB but raised the
  2383 warm prepare to 17 ms; `s` kept it around 4.9 ms. `build.sh` links
  with lld's `--icf=all` when `ld.lld` exists, which folded about 7.4 KB. The
  stripped loader is 1,201,072 bytes. A small custom instruction formatter
  replaced the iced Intel formatter and its `intel` feature. The earlier seeded
  sandbox reused 19 locators and prepared in 8.6 ms after a 1.40 s cold
  scan. These are not desktop measurements.
- The source coalesces Phoenix's store persist actor on 101605:
  the dirty debounce moves from 2 s to 120 s and the SQLite page cache from
  2,000 KiB to 8,192 KiB. Clean shutdown and a >20,000-item backlog still
  flush immediately; a hard crash can lose up to 120 s of cached updates,
  including drafts and local prefs. `SLEEPY_NO_STORE_COALESCE=1` opts out,
  `SLEEPY_STORE_PERSIST_SECS` overrides the interval (1–3600) and
  `SLEEPY_SQLITE_CACHE_KIB` sets the page cache (512–65,536; 16,384
  restores the older, larger cache).
- The shipped seed is keyed to the 101605 build
  (`32:multi:b86ed2cd10953b1f:452569872:13299331460953377833`, 31,947 bytes,
  `7528bf3c…`, 19 entries), so a normal start reuses every entry and
  revalidates every hit. The `div_push_any` and `str_into_any` fields are
  diagnostics only; the 101605 recipe leaves them empty and the runtime hooks
  never read them.
- The launcher copies the packaged seed only when the cache is missing or
  older, and checks the settings helper with `-maxdepth 0`. The
  `settings_section` cache validator uses the in-place `cmp`. `gpui_style`
  refuses a `Div` whose constructor writes past the 0x100-byte runtime buffer.
- A running Discord keeps the old loader mapping; restart to apply. Never
  restart or replace the mapped loader while Sleepy is in a voice call.

## Validation gates

```sh
cd discord/desktop/source
cargo test -p sleepy-quiet
cargo clippy -p sleepy-quiet --all-targets -- -D warnings
cargo test --release -p phoenix-hook -p phoenix-sigs
cargo clippy --release -p phoenix-sigs -p sigscan -- -D warnings
target/release/sigscan \
  ../../build/desktop-current/root/usr/bin/discord-phoenix check
./check-fixture.sh ../../build/desktop-current/root/usr/bin/discord-phoenix
SLEEPY_LOCATOR_BENCH="$PWD/../../build/desktop-current/root/usr/bin/discord-phoenix" \
  cargo test --locked --release -p sleepy-quiet --features file-bench -- ui_patch:: channel_fix:: mute_scroll::
```

`check-fixture.sh` accepts the 101605 fixture with five known misses
(Wayland frame, message body, message context menu, native text fields and
emoji check). On 101605 the access gate, HTTP
transport and host allocator, store persist, counts, settings page and GPUI
layout resolve; the rest should pass.

## Skills

- `desktop-equicord-update`: build, install and verify the desktop loader;
  references the GPUI and sigscan notes.
