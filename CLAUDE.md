# CLAUDE.md

Sleepy is the owner's patched Discord client for two targets: a native Android

Launch new subagents with model `sonnet`; do not resume an old agent pinned to a retired model.
APK (Discord 357.6 Alpha, 357206) and a native Linux desktop loader (Phoenix
2233). Both are deliberately minimal: no JavaScript runtime, no plugin catalog,
no daemon, no webview. Read `AGENTS.md` for the hard rules and device facts;
this file is the fast path for daily work.

## Non-negotiables

- **No JavaScript runtime.** Android uses the Rust `libplg.so` sink; desktop
  uses `libphoenix.so`. Do not add QuickJS, `.js` plugins or a second host.
- **Android signing.** Sign only with Sleepy Signer on the phone
  (`CN=sleepy`) and install over `com.discord`. Never uninstall; that drops the
  login and the AndroidKeyStore key.
- **Privacy.** Never log, print, commit or quote invoke frames, dispatch
  frames, HTTP headers, tokens, screenshots or private chat content. Test
  `phoenix.discord` writes against 404 paths only.
- **Flat settings.** Android reads `quiet.json` at process start; desktop
  reloads it live. Add a key when a filter needs it; keep the settings page
  small.
- **Docs.** Keep a Changelog headings, one line per change, sentence case,
  second person. See `discord/reference/GOOGLE_STYLE.md`.
- **Track requests.** Update `TASKS.md` when a request starts and when it
  ships. Put durable evidence in `discord/reference/`, not in chat.

## First commands

```sh
# Android native sink, helper dex and tests
discord/tools/build-quiet.sh

# Android APK (from the decoded 357.6 tree)
bash discord/scripts/02-patch.sh discord/build/357206
bash discord/scripts/03-build.sh discord/build/357206 discord-alpha-357.6-patched

# Phone signing and install over the existing app
PATH=$HOME/.local/opt/platform-tools:$PATH \
  discord/tools/install-phone.sh discord/dist/discord-alpha-357.6-patched-unsigned.apk

# Desktop loader, tests and current install
cd .research/sunbird
cargo test -p sleepy-quiet
cargo clippy -p sleepy-quiet --all-targets -- -D warnings
cargo build -p sleepy-quiet --release
strip --strip-all target/release/libsleepy_quiet.so
cp target/release/libsleepy_quiet.so ../../discord/desktop/native/libphoenix.so
cd ../.. && discord/desktop/install-user.sh
```

`02-patch.sh` runs `core.py`, `blocklist.py`, `phoenix.py`, `keychain.py`,
`native-sink.py`, `settings.py` and `system-font.py`. The last two compile
`classes4.dex` and patch Phoenix's Typeface resolver.

## Layout

| Path | What |
| --- | --- |
| `discord/patches/native/quiet-src/` | Android sink source: UI-op, host-call and gateway filters. |
| `discord/patches/settings/SleepySettingsActivity.java` | AMOLED settings activity and the system-font helper. |
| `discord/patches/system-font.py` | Patches `k9.e` to call the helper; idempotent. |
| `discord/patches/native/helper/Sleepy.java` | `phx.Sleepy.openSettings` helper dex. |
| `discord/desktop/native/sleepy-quiet-src/` | Desktop loader source, mirrored from `.research/sunbird`. |
| `discord/desktop/native/quietctl.py` | Desktop settings defaults and CLI. |
| `discord/desktop/arch/` | Current launcher, desktop entry, icon and Sentry patch helper. |
| `.research/sunbird` | Upstream research checkout. Never push it. |
| `discord/reference/` | Evidence, migration notes and the Google style rules. |

## Android specifics

- The sink verifies the host build ID and the `MESSAGE_CREATE` registry anchor
  in `PHXPLUG-CONFIG2`. A mismatch runs without gateway filters.
- UI promos are matched by exact accessibility id, family prefix or a
  multi-word label. Never add a single-word label like `Shop`; it hides real
  channels. Single-word *ids* such as `Shop`/`Quests` are the Settings rows.
- The native Settings row `Phoenix, Early Access` is rewritten to **Sleepy
  settings** (`sleepy.settings`); its press opens the activity through
  `nativeDispatch`.
- The activity writes `quiet.json` atomically. The Google Sans switch is read
  once per process by `SleepySettingsActivity.systemFontTypeface`; it loads
  `/product/fonts/GoogleSans-Regular.ttf` (Flex fallback).
- Video tiles render through a plain `View` while `DISCORD_BLANK_VIDEO_VIEWS`
  is on (default). Android 17 DP11 aborts the RenderThread in
  `AutoBackendTextureRelease` when HWUI releases Discord's video TextureView
  layer, and forcing the stock frames path wedges the window buffer queue.
  Audio calls, chat and the rest of the UI are unaffected.
- Notifications are Discord's own. The sink does not show in-app toasts or
  hook `READY`/`RELATIONSHIP_ADD`; Discord's notification channels carry the
  sound. Do not add a second notification path.
- `03-build.sh` keys apktool's staging tree to
  `tools/tree-manifest.py`; an unchanged decoded tree reuses it, while a
  changed or deleted file clears it. `libplg.so` and `build/` are not in the
  key.
- `verify-stubs.py` reports 27/392 on 357.6: a pre-existing Hermes remap gap,
  not a regression and not a passing gate.

## Desktop specifics

- `~/.local/bin/discord-phoenix` runs the extracted tree with a disk-backed
  data directory. The 2233 package is no longer installed. The seed is
  `native/quiet-locators.json`; six locators still miss on the current build.
  `install-user.sh` installs the launcher, loader and seed.
- The loader hooks `Div::id`, `TextBlock::new`, the GPUI style offsets, the
  pending-count builders, the gateway and the HTTP transport. `sigscan check`
  must report every locator `ok`.
- The loader caches the locators it uses in
  `$XDG_CACHE_HOME/discord-phoenix/quiet-locators.json`, keyed to the Discord
  file's size and build id, `locs::VERSION` and `phoenix_sigs::SOURCE`, and
  rebases the addresses to the new ASLR base. The user install ships
  `quiet-locators.json` next to `libphoenix.so`; the first start copies it into
  the user cache, so no launch pays the 1 s cold scan. The cache also covers
  the pending count's indirect slot. `SLEEPY_NO_LOCATOR_CACHE=1` forces a
  fresh scan. Bump `locs::VERSION` when a loader-local scan changes, since
  misses are cached too.
  `SLEEPY_PROFILE=1` logs each prepare stage and the RSS delta; stages over
  5 ms and `quiet: prepare took …` are always logged.
- The loader returns its temporary locator index and free allocator pages once
  at startup. It does not force page reclaim or swap; Linux owns that. See the
  [desktop memory and safety audit](discord/reference/DESKTOP_SAFETY_2026-11-29.md).
- The launcher exports `SLEEPY_LOG_PATH=/dev/null` by default and sends the
  app's stdout/stderr to `/dev/null`. `open_log` skips that path without
  opening it, and the logger is `Off` unless `QUIET_STDERR` is set. The loader
  also redirects app log files, `voice-logs/`, the crash queue and
  `perf-run.json` opens to `/dev/null`. Set `SLEEPY_LOG_PATH` to a file, or
  `QUIET_STDERR=1`, when debugging. Missing `HOME`/XDG variables fall back to
  the runtime directory, never `/tmp`.
- The system font comes from `fc-match -f %{family[0]} sans-serif`, overridable
  with `SLEEPY_SYSTEM_FONT`; the loader writes `font_family` into every hooked
  style. The family is cached in
  `$XDG_CACHE_HOME/discord-phoenix/font-family` with a fontconfig stamp, so
  later starts skip the lookup.
- Notifications are Discord's own `os_notifications` and
  `notification_sounds` paths. The loader has no toast, `libnotify` bridge or
  relationship/channel cache; keep it that way.
- Boost/shop/promo hiding is gated by `declutter.promoRows`,
  `declutter.serverBoost`, `declutter.serverShop` and the upsell prefixes in
  `divhide.rs`. The gateway filter normalizes live guild premium fields. The
  current build's Server Boosts section is built in one sret-returning
  function, so `Div::id` never sees it; the loader forces the builder's own
  no-header and empty-row branches. `SLEEPY_NO_BOOST_HEADER=1` leaves the
  header branch stock.
- There is no trim thread. `malloc_trim` runs once after the startup scans.
  Do not add `MADV_DONTNEED` over live file mappings or reset process-wide
  reference bits to force swap: the mapping checks cannot prove a private page
  is safe to discard, and the refaults made the interface stutter. The
  launcher keeps its login, store and cache on disk under
  `~/.local/share/discord-phoenix` and enables the six Performance settings
  once. The loader discards `perf-run.json`; the `device_prefs.json`
  heartbeat is about 56 KiB/min during a call. The launcher
  keeps the settings and login files `0600`. The loader forces
  `channel_hoisting=false` in READY and settings updates. The loader drops the
  mana-html hidden scrollbar declaration with an
  invalid `visibl` value so menus keep their scrollbar without hover;
  `SLEEPY_NO_SCROLLBAR_PATCH=1` keeps the stock rules. The loader also blocks
  only the exact `Discord Phoenix Crash Handler` spawn through
  `posix_spawnp`/`execvp`; every other child passes.
- The launcher sets `RUST_LOG` to `error`, with `video_jitter` at `warn`, for
  the video, frame, Go Live, DAVE, H.265 decoder (`cros_codecs`) and
  `libdiscord_voice` targets. That filter governs the journal; the loader
  also redirects opens under `discord-phoenix/logs/` to `/dev/null` because
  the media engine's file sink ignores `RUST_LOG`. The decoder and paint
  lines ran on or contended with the main thread. The exported `open64`,
  `openat64`, `posix_spawnp` and `execvp` interposers act only in the client
  process, identified once at startup; children inherit the library and pass
  through.
- The loader is Linux x86_64 only. Windows and macOS host paths are gone;
  offline `sigscan` and `patcher` file parsers still handle other formats.
- The release profile builds dependencies at `opt-level = "z"` and
  `sleepy-quiet` at `opt-level = "s"`. A full `z` build saves another 56 KB
  but raises warm prepare to 17 ms; `s` keeps it at 3.2–3.5 ms. The stripped
  loader is 1,296,152 bytes, down from 1,586,272 (18%).
- A running Discord keeps the old loader mapping; restart to apply.

## Validation gates

```sh
cargo test -p quiet && cargo clippy -p quiet --no-deps -- -D warnings   # in plugin workspace
cargo test -p sleepy-quiet && cargo clippy -p sleepy-quiet --all-targets -- -D warnings
cargo test --release -p phoenix-hook -p phoenix-sigs
# The current build misses six locators: host allocator, Wayland frame, settings label,
# message body, message context menu and native text fields. The rest are ok.
target/release/sigscan discord/build/desktop-current/root/usr/bin/discord-phoenix check
python3 -I discord/patches/system-font.py discord/build/357206/decompiled/base  # [SKIP] on a patched tree
```

On device: check `versionCode=357206`, `adb logcat -s PhoenixJS`, the
`quiet: system font active` line, `quiet: collapsed N promotion node(s)`, and
that **Settings > Sleepy settings** opens the AMOLED activity.

## Skills

- `sleepy-android`: build, sign and verify the APK; references the UI wire
  format and on-device checklist.
- `desktop-equicord-update`: build, install and verify the desktop loader;
  references the GPUI and sigscan notes.