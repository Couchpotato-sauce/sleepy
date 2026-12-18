# AGENTS.md

Sleepy patches the Discord Android client with a native Rust sink. The target
is the current Android build pinned in `discord/patches/manifest.json`
(arm64). There is no added JavaScript runtime and no plugin catalog. Read
this file before changing anything.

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
| `discord/patches/` | APK patch suite: `core.py`, `blocklist.py`, `phoenix.py`, `keychain.py`, `libapp-gate.py`, `libapp-gate.mjs`, `build-expiry.py`, `native-sink.py`, `settings.py`, `system-font.py`, `target.py`, `manifest.json` (target metadata). |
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
discord/scripts/02-patch.sh discord/build/android
discord/scripts/03-build.sh discord/build/android
# Only when ADB lists the phone:
PATH="$HOME/.local/opt/platform-tools:$PATH" \
  NAME=discord-patched-phone-signed.apk \
  discord/tools/install-phone.sh \
  discord/dist/discord-patched-unsigned.apk
```

`build-quiet.sh` copies the sink source into the phoenix-unlock workspace,
applies the tracked workspace and hook patches under `patches/native/`,
rebuilds the helper dex, and runs the locked sink tests and strict Clippy
unless `SLEEPY_SKIP_CHECK=1`. It builds for
`aarch64-linux-android`, and writes `discord/patches/native/libplg-arm64.so`.
The default NDK is `.research/android-ndk/android-ndk-r28c`; set
`ANDROID_NDK`, `ANDROID_SDK` or `ANDROID_JAR` to override the paths.

The patch stage reads the current target from `discord/patches/manifest.json`
(`target`). It verifies the host library build ID, fills the sink's
`PHXPLUG-CONFIG2` block with that build ID and gateway anchor (falling back
to `READY_SUPPLEMENTAL` when `MESSAGE_CREATE` is absent), and fails closed on
any mismatch. `build-expiry.py`, `libapp-gate.mjs` and `blocklist.py` read
their build IDs, addresses and profiles from the same target object;
`target.py` holds the shared loader. `settings.py` compiles the
AMOLED settings activity, and `system-font.py` routes the single Typeface
resolver through `SleepySettingsActivity.systemFontTypeface`.

`discord/tools/check-all.sh discord/build/android` runs the full patch and
plugin harness: sink tests and Clippy in check-only mode, `check-upgrade.sh`
and `test_patch_suite.py` (every manifest patch, patch script, `quiet.json`
flag and filter feature). Run it after a target bump.

`03-build.sh` caches apktool's staging tree against a content manifest
(`tools/tree_manifest.py`); an unchanged decoded tree reuses it. Unchanged
inputs reuse the aligned unsigned APK. A sink-only change rewrites
`lib/arm64-v8a/libplg.so` and realigns the APK without apktool. Set `ZIPALIGN`
if the build cannot find a recent Android SDK `zipalign`.

`install-phone.sh` pushes the unsigned APK to Sleepy Signer, checks the
`CN=sleepy` certificate, and installs over the existing app. The phone-signed
copy lands in `discord/dist/`.

## Device facts

- Target phone: Pixel 10 Pro, arm64. The phone-signed artifact is
  `discord/dist/discord-patched-phone-signed.apk` (`fc1cff0a…`, 239,195,449
  bytes, versionCode 360205, `CN=sleepy`, pinned cert `409d4c20…`). The
  staged unsigned copy is `discord/dist/discord-patched-unsigned.apk` (`30bf54af…`,
  238,004,519 bytes; template sink `509c4f7c…`, 566,448 bytes; packaged sink
  `b60c11ae…`, 566,448 bytes), with 147 quiet and 6 hook tests. Install the
  phone-signed copy over `com.discord` when ADB reconnects. Phoenix
  launches on `com.discord/.nativeapp.MainActivity` with 91 gateway events
  hooked, system font and Google Sans active, `collapsed 37 UI node(s)` on the
  first home batch, and no `UI filtering off` or `call UI source=marker` lines.
  A real background push, the Sleepy settings row and the visual
  call-switch/black-screen matrix remain pending on device.
- ADB: `$HOME/.local/opt/platform-tools/adb` or
  `$HOME/portable-tools/android-sdk/platform-tools/adb`.
- Settings: `dev.sleepy.discord.SleepySettingsActivity` (process `:sleepy`, no launcher
  icon). The native Settings screen's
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
- [Current Android target](discord/reference/android-target-2026-12-18.md)
- [Astra black-screen review](discord/reference/android-blackscreen-2026-12-18.md)
- [Previous 360201 notes](discord/reference/android-360201-2026-12-15.md)
- [Android build cache](discord/reference/android-build-cache-2026-11-28.md)
- [Android UI stability](discord/reference/android-ui-stability-2026-11-28.md)
- [Google style](discord/reference/google-style.md)
