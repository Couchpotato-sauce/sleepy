# AGENTS.md

Sleepy patches the Discord Android client with a native Rust sink. The target
is Discord 358.2 Alpha (358200) on arm64. There is no JavaScript runtime and no
plugin catalog. Read this file before changing anything.

## Hard rules

- **No JavaScript runtime.** Do not add QuickJS, `libplg.js.so`, a `.js`
  plugin bundle or a second host. Filters are Rust in
  `discord/patches/native/quiet-src/`.
- **One signing key.** Sign only with Sleepy Signer on the phone (`CN=sleepy`)
  and install over `com.discord`. Never uninstall the app; that removes the
  login and the AndroidKeyStore key.
- **Privacy.** Never log, print or commit invoke frames, dispatch frames, HTTP
  headers, tokens, screenshots or private chat content. Test `phoenix.discord`
  writes against 404 paths only.
- **Settings stay flat.** The app reads `quiet.json` from its private `files/`
  directory at startup. Add a key when a filter needs it; do not add a
  database, daemon or webview.
- **Docs follow the project style.** Keep a Changelog headings, one line per
  change, sentence case, second person. See
  [`discord/reference/google-style.md`](discord/reference/google-style.md).
- **Android only.** Desktop work lives on the separate `desktop` branch.

## Layout

| Path | What |
| --- | --- |
| `discord/patches/` | APK patch suite: `core.py`, `blocklist.py`, `phoenix.py`, `keychain.py`, `native-sink.py`, `settings.py`, `system-font.py`, `manifest.json`. |
| `discord/patches/native/quiet-src/` | Native sink source, built into `libplg.so`. |
| `discord/patches/native/helper/Sleepy.java` | `phx.Sleepy.openSettings` helper dex. |
| `discord/patches/settings/SleepySettingsActivity.java` | AMOLED settings activity and system-font helper. |
| `discord/scripts/` | Pipeline: unlock, decode, patch, build. |
| `discord/tools/` | Portable toolchain and build helpers. |
| `discord/reference/` | Evidence, measurements and style rules. |
| `discord/SOURCE.md` | Source layout, external material and build steps. |
| `TASKS.md` | Current requests and delivered work. |

## Build

```sh
discord/tools/build-quiet.sh
discord/scripts/02-patch.sh discord/build/358200
discord/scripts/03-build.sh discord/build/358200 discord-alpha-358.2-patched
PATH=$HOME/.local/opt/platform-tools:$PATH \
  discord/tools/install-phone.sh \
  discord/dist/discord-alpha-358.2-patched-unsigned.apk
```

`build-quiet.sh` copies the sink source into the phoenix-unlock workspace,
applies `patches/native/hook-open-settings.patch`, rebuilds the helper dex,
runs `cargo test -p quiet` and `cargo clippy -p quiet --no-deps -- -D
warnings` unless `SLEEPY_SKIP_CHECK=1`, builds for
`aarch64-linux-android`, and writes `discord/patches/native/libplg-arm64.so`.
The default NDK is `.research/android-ndk/android-ndk-r28c`; set
`ANDROID_NDK`, `ANDROID_SDK` or `ANDROID_JAR` to override the paths.

The patch stage fills the sink's `PHXPLUG-CONFIG2` block with the host build
ID and the `MESSAGE_CREATE` registry anchor. A build ID mismatch runs without
gateway filters instead of patching the wrong bytes. `settings.py` compiles the
AMOLED settings activity, and `system-font.py` routes the single Typeface
resolver through `SleepySettingsActivity.systemFontTypeface`.

`03-build.sh` caches apktool's staging tree against a content manifest
(`tools/tree_manifest.py`); an unchanged decoded tree reuses it. The built APK
is cached too: an unchanged tree, sink and settings dex reuse the built and
signed APK, and a sink-only change rewrites `lib/arm64-v8a/libplg.so` in the
existing APK instead of running apktool again.

`install-phone.sh` pushes the unsigned APK to Sleepy Signer, checks the
`CN=sleepy` certificate, and installs over the existing app. The phone-signed
copy lands in `discord/dist/`.

## Device facts

- Phone: Pixel 10 Pro, Discord 358.2 Alpha (358200), arm64.
- ADB: `$HOME/.local/opt/platform-tools/adb` or
  `$HOME/portable-tools/android-sdk/platform-tools/adb`.
- Settings: `dev.sleepy.discord.SleepySettingsActivity` (launcher label
  "Sleepy settings", process `:sleepy`). The native Settings screen's
  "Phoenix, Early Access" row is relabeled **Sleepy settings** and opens the
  activity.
- System font: `SleepySettingsActivity.systemFontTypeface` loads Google Sans
  from `/product/fonts` (static first, Flex fallback). Restart after changing
  the switch.
- Logs: `adb logcat -s PhoenixJS`.
- Validation: `cargo test -p quiet`, `cargo clippy -p quiet --no-deps -- -D
  warnings`, `discord/tools/smali-check.sh` for one smali file, and
  `discord/tools/check-no-js.sh <apk>` for the built APK.
  `verify-stubs.py` reports 27/392 on the 357.6 tree; that is a pre-existing
  Hermes remap gap, not a passing gate.

## References

- [Android guide](discord/README.md)
- [357.6 rebase](discord/reference/android-3576-rebase-2026-11-29.md)
- [Android build cache](discord/reference/android-build-cache-2026-11-28.md)
- [Android UI stability](discord/reference/android-ui-stability-2026-11-28.md)
- [Google style](discord/reference/google-style.md)
