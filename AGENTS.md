# AGENTS.md

Sleepy patches the Discord Android client with a native Rust sink. The target
is Discord 360.0 Alpha (360200) on arm64. There is no added JavaScript runtime and no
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
| `discord/patches/` | APK patch suite: `core.py`, `blocklist.py`, `phoenix.py`, `keychain.py`, `libapp-gate.py`, `libapp-gate.mjs`, `native-sink.py`, `settings.py`, `system-font.py`, `manifest.json`. |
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
discord/scripts/02-patch.sh discord/build/360200
discord/scripts/03-build.sh discord/build/360200 discord-alpha-360.0-patched
# Only when ADB lists the phone:
PATH="$HOME/.local/opt/platform-tools:$PATH" \
  NAME=discord-alpha-360.0-patched-phone-signed.apk \
  discord/tools/install-phone.sh \
  discord/build/360200/out/discord-alpha-360.0-patched-unsigned.apk
```

`build-quiet.sh` copies the sink source into the phoenix-unlock workspace,
applies the tracked workspace and hook patches under `patches/native/`,
rebuilds the helper dex, and runs the locked sink tests and strict Clippy
unless `SLEEPY_SKIP_CHECK=1`. It builds for
`aarch64-linux-android`, and writes `discord/patches/native/libplg-arm64.so`.
The default NDK is `.research/android-ndk/android-ndk-r28c`; set
`ANDROID_NDK`, `ANDROID_SDK` or `ANDROID_JAR` to override the paths.

The patch stage fills the sink's `PHXPLUG-CONFIG2` block with the host build
ID and a gateway registry anchor. A build ID mismatch runs without gateway
filters instead of patching the wrong bytes; 360200 has no `MESSAGE_CREATE`
slot, so the anchor falls back to `READY_SUPPLEMENTAL`. `settings.py` compiles the
AMOLED settings activity, and `system-font.py` routes the single Typeface
resolver through `SleepySettingsActivity.systemFontTypeface`.

`03-build.sh` caches apktool's staging tree against a content manifest
(`tools/tree_manifest.py`); an unchanged decoded tree reuses it. Unchanged
inputs reuse the aligned unsigned APK. A sink-only change rewrites
`lib/arm64-v8a/libplg.so` and realigns the APK without apktool. Set `ZIPALIGN`
if the build cannot find a recent Android SDK `zipalign`.

`install-phone.sh` pushes the unsigned APK to Sleepy Signer, checks the
`CN=sleepy` certificate, and installs over the existing app. The phone-signed
copy lands in `discord/dist/`.

## Device facts

- Target phone: Pixel 10 Pro, arm64. The last confirmed install was 359209
  (`com.discord`, `CN=sleepy`, 2026-12-11); the 360200 unsigned APK
  `ce6b1e96…` is staged for Sleepy Signer. ADB listed no device on
  2026-12-14.
- ADB: `$HOME/.local/opt/platform-tools/adb` or
  `$HOME/portable-tools/android-sdk/platform-tools/adb`.
- Settings: `dev.sleepy.discord.SleepySettingsActivity` (launcher label
  "Sleepy settings", process `:sleepy`). The native Settings screen's
  "Phoenix, Early Access" row is relabeled **Sleepy settings** and opens the
  activity.
- System font: `SleepySettingsActivity.systemFontTypeface` loads Google Sans
  from `/product/fonts` (static first, Flex fallback). Restart after changing
  the switch.
- Logs: filter `PhoenixJS` to known fixed diagnostics; never print raw bridge data.
- Validation: `cargo test -p quiet`, `cargo clippy -p quiet --no-deps -- -D
  warnings`, `discord/tools/smali-check.sh` for one smali file, and
  `discord/tools/check-no-js.sh <apk>` for the built APK.

## References

- [Android guide](discord/README.md)
- [360200 rebase](discord/reference/android-360200-2026-12-14.md)
- [Android build cache](discord/reference/android-build-cache-2026-11-28.md)
- [Android UI stability](discord/reference/android-ui-stability-2026-11-28.md)
- [Google style](discord/reference/google-style.md)
