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
sudo pacman -U discord-phoenix-*.pkg.tar.zst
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

- **The desktop target in `discord/desktop/target.conf` is the only supported build.**
  The tree is `discord/build/desktop` (the current extracted Phoenix tree). `target.conf` records the upstream version, build ID, binary
  size and hashes; the loader build and package derive from it and refuse any
  other build. The loader is `discord/desktop/native/libphoenix.so` with seed
  `discord/desktop/native/quiet-locators.json`. See the
  [desktop target note](discord/reference/desktop-target-2026-12-18.md) and
  [upstream review](discord/reference/desktop-upstream-2026-12-18.md). The
  access gate locator scans the four `[state+0x158] == 3` checks
  (`83 BE 58 01 00 00 03 75`), agrees on one evaluator with entry head
  `41 56 53 48 83 EC 38`, and copies `mov al,2; ret` over it. The
  message-badge builder is found by its prologue and `out+0x1d0` copy, the
  `NamedInteger` hook accepts up to three monomorphizations, and
  `reply-badge` hides server tags in reply previews.
  The Div-id, ElementId, gateway, expiry, font, stream, media, va-scaler and
  message-row hooks install, including the HTTP transport, host allocator,
  and the store-persist recipe,
  pending and relationship counts, and the page-25 settings tab. The page
  label keeps its stock 11-byte length and is padded to `Sleepy`, so the
  shared length store no longer blanks the voice settings rows; the page
  header uses the forms label helper at `TextBlock::new` (`0x1173_618b`,
  452 bytes), tied to its stock caller GOT slot at `0x1b59_4960`. The
  section renderer reads the active page from the state offset past 0x100 and
  the visibility guard changes its limit so page 25 stays visible. The style
  layout is 0x280 bytes (`display 0x277`, `gap 0x1b8/0x1c0`); the `Switch` is
  0x260 bytes with `on_change 0x248`. The header map moves with `rep movsq`
  (12 qwords), and the allocator shims name a guard static before the
  implementation static. The poll result streams its body: `u64::MAX` is
  pending, `2` is an error, and a success carries a stream at `+0x178`. The
  loader wraps that `dyn Stream`, collects up to 16 MiB, runs the response
  filters at the end and yields one filtered chunk; larger bodies pass
  through, and `SLEEPY_NO_STREAM_FILTER=1` leaves streamed bodies untouched.
  The GPUI builders are verified by exact bounds and entry bytes: `Div::new`
  `0x1674_9d00` (364 bytes), `Div::flex` `0x1678_ea80`, `Div::flex_col`
  `0x1678_eda0`, `Div::style_mut` `0x1676_eae0`, `Div::child` `0x165e_f930`,
  `Div::into_any_element` `0x1678_ef30`, `TextBlock::new` `0x1173_618b`
  (452 bytes), `Switch::new` `0x1282_2f1a` (400 bytes), `Switch::into_div`
  `0x0afe_ed21` (210 bytes), `alloc_or_oom` `0x0fb9_1855` (95 bytes), caller
  Location `lea` `0x0aff_b868` / `0x1ab7_0430`, and `Div::new` call
  `0x0aff_b874`. The twelve server-tag no-badge branches are in
  `tag_badges/linux.rs`: Friends `0x12120f2c`, tag list detail
  `0x0f087bb1`, DM row `0x0bdbe93f`, DM header `0x0bdb705d`, user tag record
  `0x1649482c`, ClanTag render `0x0c738891`, message badge `0x0c818aaa` and
  preview `0x0c818091`, reply preview `0x110f3559`, reply tag resolve
  `0x19fdc6e0`, native message tag `0x110fa9f2` and slot `0x1128640a`. The
  `TextBlock` staff label hooks at `0x1173_618b`, and the composer gift
  locator still reports `gift button stores no Some` (button stays stock).
  The voice adapter takes its inactive snapshot and cleanup branches at
  `0x0eec_853c` and `0x0eec_92ab` inside `0x0eec_8311..0x0eec_99fe`, and
  the visibility helper selects immediate height at `0x0d9d_6094` inside
  `0x0d9d_5fa6..0x0d9d_6174`. Shared scrollbars, reveal calls, and layout
  callbacks stay stock. Set `SLEEPY_NO_CHANNEL_FIX=1` to opt out. The menu
  renderer `0x1501_af30..0x1502_2223` skips automatic pointer reveals on
  check items such as **Mute** (gate `0x1501_f9ee`, activate reveal
  `0x14f5_40d7`, hover reveal `0x14f5_45c8`), skips the no-target frame-state
  scroll-target setter at `0x1502_02e7` (`eb 20` -> `eb 36`), and the
  ContextMenuView host `0x14e1_57a0..0x14e1_9537` redirects its
  selection-anchor attach block at `0x14e1_65a5` (`+0x360`) to the skip arm.
  Set `SLEEPY_NO_MUTE_SCROLL_FIX=1` to opt out independently. The account
  popup card dividers come from the account menu `FlatMap::next` at
  `0x0bd0_fb05..0x0bd0_ff2b`; the hook resets its `+0xd0` count while
  `profileDividers` is on (`SLEEPY_NO_PROFILE_DIVIDERS=1` opts out), and the
  profile divider component takes its empty exit at `0x0bce_7dbb` in
  `0x0bce_7d11..0x0bce_7ee8`. The server dropdown's **Server Boost** and
  **Server Tag** items are dropped in the list builder at
  `0x1002_da13..0x1002_eff4` (boost anchor `0x1002_de7b`), with predicate
  `0x11d8_29ca..0x11d8_29fe` as a backstop; the boost and tag item drops are
  `0x0ff7_fa76..0x0ff7_fad2` and `0x0ff7_9ddf..0x0ff7_9e31`. Boost Goal is
  suppressed at selector `0x1639_e7a0..0x1639_e91d`, which returns `None`
  while `serverBoost` is on (`SLEEPY_NO_BOOST_GOAL=1` opts out). The boost
  badge sites are Favorites `0x1005_eabf` (`0x1005_e59c..0x1005_f9f8`),
  sidebar `0x122b_3aec` (`0x122b_3a0f..0x122b_4b02`), and tooltip
  `0x0c8f_d222` (`0x0c8f_d1e4..0x0c8f_d2fc`) (`SLEEPY_NO_BOOST_BADGE=1`
  opts out). Each patch validates its own sites on every start.
  The `voiceSummary` rule hides `voice-summary` channel rows but leaves the
  Voice & Video settings `voice-category-anchor-0`..`-6` wrappers visible.
  The gateway still forces `channel_hoisting` off and strips the visual
  experiment assignment. The Guild Powerups sidebar header is skipped when
  `declutter.serverBoost` is on (`SLEEPY_NO_BOOST_HEADER=1` opts out, site
  `0x11da_c85e` in `0x11da_c396..0x11da_cb54`), and `profile-checkpoint-`
  promo ids and `profile-*-divider` ids are hidden by the Div rules.
  `sigscan check` reports five known misses; `check-fixture.sh` accepts
  desktop target only.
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
  Guild Powerups card uses, the two-string label helper at `0x1173_618b`, the
  GPUI style offsets, the pending-count builders, the gateway and the HTTP
  transport. The old
  boost-section and card patches are gone; boost, shop and promo rows are
  hidden by their Div ids and the gateway's premium-field normalization,
  with separate hooks for the server menu item, the Boost Goal selector and
  the account popup dividers. The Guild Powerups sidebar header takes the
  renderer's own no-header branch when `declutter.serverBoost` is on. `sigscan check` reports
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
  source allocation owned by the store; the patches check the exact desktop target
  build and apply at startup. Message badges take the message-badge branch at
  `0x0c818aaa` and preview branch at `0x0c818091`, reply previews take the
  native reply branch at `0x110f3559`, the reply tag resolve at `0x19fdc6e0`
  and the two native message tag branches at `0x110fa9f2` and `0x1128640a`,
  the shared `ElementId::Name` builder hides the tag Div, and the
  `Div::id((&str, u64))` entries handle the stack-built `NamedInteger` ids. The `ElementId`
  decoder reads inline (tag 0..=23), heap (0x19) and static (0x18) SmolStr
  names, so generated `server-tag-…` ids take the hide rules too. Text blocks that contain a color emoji use the
  system font; the old host-font exemption is gone. The GPUI builders no
  longer form one call-order chain, so the desktop target recipe verifies each exact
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
  `declutter.serverBoost`, `declutter.serverShop` and the rules in
  `divhide.rs`. `promoRows` covers mid-name upsell/promotion ids, coachmarks,
  nagbars, offer/trial cards and hosted CamelCase promo surfaces too. The
  server dropdown **Server Boost** item (`guild-header-popout-premium-subscribe`)
  and **Server Tag** item (`guild-header-popout-guild-tag`) are dropped by the
  list builder at `0x1002_da13` (and its predicate hook at `0x11d8_29ca`), gated
  by `serverBoost` and `serverTags`; the guild-header boost/Nitro badge and its
  reserved slot are skipped at `0x1005_eabf` and `0x122b_3aec` with the rail
  tooltip at `0x0c8f_d222` (removing its icon, wrapper, tooltip and gap),
  while `serverBoost` is on (`SLEEPY_NO_BOOST_BADGE=1` opts out). The gateway
  filter normalizes live guild premium fields and strips promo popup fields.
  The old Server Boosts section, header and goal patches are gone; boost rows
  and the `bp-` powerups family are hidden by their Div ids, the Boost Goal
  selector at `0x1639_e7a0` returns `None` while `serverBoost` is on
  (`SLEEPY_NO_BOOST_GOAL=1` opts out), and the sidebar header takes the
  renderer's own absent path (`SLEEPY_NO_BOOST_HEADER=1` opts out at
  `0x11da_c85e`).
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
- The release profile builds all crates at `opt-level = "z"`. `build.sh`
  builds std with nightly `build-std` (`std,panic_unwind`,
  `-Zbuild-std-features=panic-unwind`) to drop the std backtrace/symbolizer
  crates while keeping `catch_unwind`, and links with lld
  `--icf=all -O2 -z pack-relative-relocs` when `ld.lld` exists (RELR needs
  glibc 2.36 or newer). A missing nightly `rust-src` or
  `SLEEPY_STABLE_BUILD=1` falls back to stable std, which is larger. The
  stripped loader is 884,712 bytes (27.7% below 1,223,840). A small custom
  instruction formatter replaced the iced Intel formatter and its `intel`
  feature. `-Zlocation-detail=none`, path remapping, `release_max_level_info`
  and the obsolete iced decoders trim the loader further. A seeded sandbox
  prepare is 3.4–3.7 ms reusing 19 locators; the cold prepare is about 1.08 s.
  See the
  [loader size note](discord/reference/desktop-loader-size-2026-12-15.md).
- The source coalesces Phoenix's store persist actor on desktop target:
  the dirty debounce moves from 2 s to 120 s and the SQLite page cache from
  2,000 KiB to 8,192 KiB. Clean shutdown and a >20,000-item backlog still
  flush immediately; a hard crash can lose up to 120 s of cached updates,
  including drafts and local prefs. `SLEEPY_NO_STORE_COALESCE=1` opts out,
  `SLEEPY_STORE_PERSIST_SECS` overrides the interval (1–3600) and
  `SLEEPY_SQLITE_CACHE_KIB` sets the page cache (512–65,536; 16,384
  restores the older, larger cache).
- The shipped seed is keyed to the desktop target build
  (`35:desktop:66e88c38f9c81158:462960816:15064391166675235997`, 31,604 bytes,
  `1555eda0…`, 19 entries), so a normal start reuses every entry and
  revalidates every hit. The `div_push_any` and `str_into_any` fields are
  diagnostics only; the desktop target recipe leaves them empty and the runtime hooks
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
  ../../build/desktop/root/usr/bin/discord-phoenix check
./check-fixture.sh ../../build/desktop/root/usr/bin/discord-phoenix
SLEEPY_LOCATOR_BENCH="$PWD/../../build/desktop/root/usr/bin/discord-phoenix" \
  cargo test --locked --release -p sleepy-quiet --features file-bench -- ui_patch:: channel_fix:: mute_scroll::
```

`check-fixture.sh` accepts the desktop target fixture with five known misses
(Wayland frame, message body, message context menu, native text fields and
emoji check). On desktop target the access gate, HTTP
transport and host allocator, store persist, counts, settings page and GPUI
layout resolve; the rest should pass.

## Skills

- `desktop-equicord-update`: build, install and verify the desktop loader;
  references the GPUI and sigscan notes.
