# AGENTS.md

Sleepy is the owner's Discord client work: a patched Android APK and a native

Launch new subagents with model `sonnet`; do not resume an old agent pinned to a retired model.
Desktop Phoenix loader. Both targets are deliberately minimal. Read this file
before changing anything; it records the rules that cost time to learn.

## Hard rules

- **No JavaScript runtime.** The Android APK has no QuickJS host and no
  `libplg.js.so`. The desktop package has no `.js` plugins. Filters are Rust
  (`discord/tools/phoenix-unlock/plugin/quiet/` on Android,
  `discord/desktop/native/sleepy-quiet-src/` on desktop).
- **One signing key per target.** Android builds install over `com.discord`
  only when Sleepy Signer signs them on the phone with the
  AndroidKeyStore key; never uninstall the app. Desktop packages use the build
  keystore through `uber-apk-signer`/`makepkg` only for verification.
- **Privacy.** Never log, print or commit invoke frames, dispatch frames, HTTP
  headers or tokens. Captures and screenshots of the phone show private chats;
  do not quote or commit them. Test `phoenix.discord` writes against paths that
  return 404, never against a real account or channel.
- **Settings stay flat.** Android reads `quiet.json` from the app's private
  `files/` directory at process start. Desktop reloads `quiet.json` while it
  runs. Add a key when a filter needs it; do not add a database, daemon,
  webview or plugin catalog.
- **Docs follow the project style.** Keep a Changelog headings, one line per
  change, sentence case, second person. See
  [`discord/reference/GOOGLE_STYLE.md`](discord/reference/GOOGLE_STYLE.md).

## Layout

| Path | What |
| --- | --- |
| `discord/patches/` | Android APK patch suite: `core.py`, `blocklist.py`, `phoenix.py`, `keychain.py`, `native-sink.py`, `settings.py`, `system-font.py`, `manifest.json`. |
| `discord/tools/phoenix-unlock/plugin/quiet/` | Android native sink (`libplg.so`), gateway and UI filters. |
| `discord/desktop/native/sleepy-quiet-src/` | Desktop loader source, copied from `.research/sunbird` as a workspace crate. |
| `discord/desktop/arch/` | Reference 2233 package and launcher source; not installed. The shipping loader is `native/libphoenix.so`. |
| `.research/sunbird` | Upstream research checkout and the `quiet-2233` branch. Research only; never push it. |
| `CLAUDE.md` | Daily commands and the fast path; `AGENTS.md` remains the hard-rule source. |
| `TASKS.md` | Current requests and delivered work. Update it when a request starts or finishes. |

## Android

The sink source lives in `discord/patches/native/quiet-src/` and is built with:

```sh
discord/tools/build-quiet.sh
```

The script copies the source into the phoenix-unlock plugin workspace, applies
`patches/native/hook-open-settings.patch`, rebuilds the helper dex from
`patches/native/helper/Sleepy.java` (needs `javac` and an Android SDK
`android.jar`), runs `cargo test -p quiet` and `cargo clippy -p quiet
--no-deps -- -D warnings` unless `SLEEPY_SKIP_CHECK=1`, builds for
`aarch64-linux-android`, and writes `discord/patches/native/libplg-arm64.so`.
The default NDK is `.research/android-ndk/android-ndk-r28c`; set `ANDROID_NDK`,
`ANDROID_SDK` or `ANDROID_JAR` to override the toolchain paths.

The patch stage fills the sink's `PHXPLUG-CONFIG2` block with the host build
ID and the `MESSAGE_CREATE` registry anchor. A build ID mismatch runs without
gateway filters instead of patching the wrong bytes. `settings.py` compiles the
AMOLED settings activity, and `system-font.py` routes the single Typeface
resolver through `SleepySettingsActivity.systemFontTypeface`; the switch is in
`quiet.json`.

```sh
discord/scripts/02-patch.sh discord/build/357206
discord/scripts/03-build.sh discord/build/357206 discord-alpha-357.6-patched
PATH=$HOME/.local/opt/platform-tools:$PATH \
  discord/tools/install-phone.sh discord/dist/discord-alpha-357.6-patched-unsigned.apk
```

`03-build.sh` caches apktool's staging tree against a content manifest
(`tools/tree-manifest.py`); an unchanged decoded tree reuses it, while a
changed or deleted file clears it. `libplg.so` and `build/` are outside the
key, so a native-sink rebuild still repacks. The built APK is cached too: an
unchanged tree, sink and settings dex reuse the built and signed APK (1 s),
and a sink-only change rewrites `lib/arm64-v8a/libplg.so` in the existing APK
(3 s) instead of running apktool (26 s).

`install-phone.sh` pushes the unsigned APK to Sleepy Signer, checks the
`CN=sleepy` certificate, and installs over the existing app. The phone-signed
copy lands in `discord/dist/`.

- Settings: `dev.sleepy.discord.SleepySettingsActivity` (launcher label
  "Sleepy settings", process `:sleepy`). The native Settings screen's
  "Phoenix, Early Access" row is relabeled **Sleepy settings** and its press
  opens the activity; keep both entries working. It writes `quiet.json`;
  restart Discord to apply. The page is AMOLED black with Discord-dark cards
  and includes server-tag, profile-decoration and silent-typing switches.
  Notifications use Discord's own notification settings and sounds.
- System font: `SleepySettingsActivity.systemFontTypeface` is called from the
  patched `k9.e` Typeface resolver. It loads Google Sans from `/product/fonts`
  (static first, Flex fallback). The first call logs
  `quiet: system font active` and `quiet: Google Sans loaded`; restart after
  changing the switch.
- Logs: `adb logcat -s PhoenixJS`.
- Validation: `cargo test -p quiet`, `cargo clippy -p quiet --no-deps -- -D
  warnings`, and `discord/tools/smali-check.sh` for a single smali file.
  `verify-stubs.py` currently fails its Hermes table on the 357.6 tree
  (27/392) because the target ids no longer match the bundle's function names;
  the native filters do not use that fallback. Do not report it as passing.

## Desktop

```sh
cd .research/sunbird
cargo build -p sleepy-quiet --release
cargo clippy -p sleepy-quiet --all-targets -- -D warnings
cargo test -p sleepy-quiet
strip --strip-all target/release/libsleepy_quiet.so
cp target/release/libsleepy_quiet.so ../../discord/desktop/native/libphoenix.so
discord/desktop/install-user.sh
```

Sync `crates/sleepy-quiet/src` into `discord/desktop/native/sleepy-quiet-src/`
after a loader change, then run `discord/desktop/install-user.sh`. The loader
contains no `.js` files and no QuickJS runtime. The loader
also writes the desktop's default family (from
`fc-match -f %{family[0]} sans-serif`, or `SLEEPY_SYSTEM_FONT`) into every
hooked GPUI style when `systemFont` is on. The detected family is cached in
`$XDG_CACHE_HOME/discord-phoenix/font-family` with a fontconfig stamp, so only
a first start or a font change runs `fc-match`. The loader releases its temporary
locator index and free allocator pages at startup. Leave page reclaim to
Linux: don't use `MADV_DONTNEED` on live file mappings or reset process-wide
reference bits to force swap. See the [desktop memory and safety audit](discord/reference/DESKTOP_SAFETY_2026-11-29.md).
The launcher keeps its login, store and cache on disk under
`~/.local/share/discord-phoenix`, so the message-cache WAL and
checkpoints are not kept in tmpfs. The loader log is discarded to `/dev/null`;
set `SLEEPY_LOG_PATH` to a file when debugging. The loader discards
`perf-run.json`; the `device_prefs.json` heartbeat is about 56 KiB/min during
a call. The launcher enables the six Performance settings
once and keeps the settings and login files `0600`. The loader forces
`channel_hoisting=false` in READY and settings updates. The
loader also drops the mana-html hidden scrollbar declaration with an invalid
`visibl` value so menus keep their scrollbar without hover;
`SLEEPY_NO_SCROLLBAR_PATCH=1` keeps the stock rules. The loader blocks only
the exact `Discord Phoenix Crash Handler` spawn through
`posix_spawnp`/`execvp`; every other child passes. The launcher sets `RUST_LOG`
to `error` and keeps `video_jitter` at `warn`, silencing the
per-frame video/frame/DAVE/Go Live, H.265 decoder (`cros_codecs`) and
`libdiscord_voice` diagnostics in the journal; the loader also redirects
opens under `discord-phoenix/logs/` to `/dev/null` because the media engine's
file sink ignores `RUST_LOG`. The video and decoder lines ran on or contended
with the main thread.

## Device facts

- Phone: Pixel 10 Pro, Discord 357.6 Alpha (357206), arm64.
- ADB: `$HOME/.local/opt/platform-tools/adb` (or
  `$HOME/portable-tools/android-sdk/platform-tools/adb`).
- `uiautomator dump` sometimes reports "could not get idle state" while a call
  or animation is active; retry after the screen settles.
- Discord's Settings overview rows use the visible label as the
  accessibility id. `Shop`, `Quests`, `Nitro`, `Premium`, `Orbs`, `Wishlist`,
  `Boost` and `Boosts` are promo rows and are hidden; `My Subscriptions` and
  `Gift Inventory` stay. Channel rows use navigation ids, so a channel named
  `Shop` still renders.
- The external SignActivity only exists in the local Sleepy 3.15.9 build
  (`versionCode 31519`).