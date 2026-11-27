# AGENTS.md

Sleepy is the owner's Discord client work: a patched Android APK and a native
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
| `discord/desktop/arch/` | Pacman package. The shipping loader is `native/libphoenix.so`. |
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
discord/scripts/02-patch.sh discord/build/357204
discord/scripts/03-build.sh discord/build/357204 discord-alpha-357.4-patched
PATH=$HOME/.local/opt/platform-tools:$PATH \
  discord/tools/install-phone.sh discord/dist/discord-alpha-357.4-patched-unsigned.apk
```

`install-phone.sh` pushes the unsigned APK to Sleepy Signer, checks the
`CN=sleepy` certificate, and installs over the existing app. The phone-signed
copy lands in `discord/dist/`.

- Settings: `dev.sleepy.discord.SleepySettingsActivity` (launcher label
  "Sleepy settings", process `:sleepy`). The native Settings screen's
  "Phoenix, Early Access" row is relabeled **Sleepy settings** and its press
  opens the activity; keep both entries working. It writes `quiet.json`;
  restart Discord to apply. The page is AMOLED black with Discord-dark cards
  and includes server-tag, profile-decoration, silent-typing and friend-server
  notification switches.
- System font: `SleepySettingsActivity.systemFontTypeface` is called from the
  patched `k9.e` Typeface resolver. It loads Google Sans from `/product/fonts`
  (static first, Flex fallback). The first call logs
  `quiet: system font active` and `quiet: Google Sans loaded`; restart after
  changing the switch.
- Logs: `adb logcat -s PhoenixJS`.
- Validation: `cargo test -p quiet`, `cargo clippy -p quiet --no-deps -- -D
  warnings`, and `discord/tools/smali-check.sh` for a single smali file.
  `verify-stubs.py` currently fails its Hermes table on the 357.4 tree
  (15/392) because the target ids no longer match the bundle's function names;
  the native filters do not use that fallback. Do not report it as passing.

## Desktop

```sh
cd .research/sunbird
cargo build -p sleepy-quiet --release
cargo clippy -p sleepy-quiet --all-targets -- -D warnings
cargo test -p sleepy-quiet
strip --strip-all target/release/libsleepy_quiet.so
cp target/release/libsleepy_quiet.so ../../discord/desktop/native/libphoenix.so
discord/tools/desktop-refresh.sh
```

Sync `crates/sleepy-quiet/src` into `discord/desktop/native/sleepy-quiet-src/`
after a loader change. The package must contain no `.js`, no QuickJS strings
and no crash-handler binary; `desktop-refresh.sh` checks all three. The loader
also writes the desktop's default family (from
`fc-match -f %{family[0]} sans-serif`, or `SLEEPY_SYSTEM_FONT`) into every
hooked GPUI style when `systemFont` is on.

## Device facts

- Phone: Pixel 10 Pro, Discord 357.4 Alpha (357204), arm64.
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
