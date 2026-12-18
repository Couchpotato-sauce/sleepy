# CLAUDE.md

Sleepy patches the Discord Android client with a native Rust sink. The target
is the current Android build pinned in `discord/patches/manifest.json`
(arm64). Read `AGENTS.md` for the hard rules; this file is the fast path for
daily work.

## Non-negotiables

- **No JavaScript runtime.** The APK has no QuickJS host and no `.js` plugins.
  Filters are Rust in `libplg.so`.
- **Android signing.** Sign only with Sleepy Signer on the phone
  (`CN=sleepy`) and install over `com.discord`. Never uninstall; that drops
  the login and the AndroidKeyStore key.
- **Privacy.** Never log, print or commit invoke frames, dispatch frames, HTTP
  headers, tokens, screenshots or private chat content. Test `phoenix.discord`
  writes against 404 paths only.
- **Flat settings.** The app reads `quiet.json` at process start. Add a key
  when a filter needs it; keep the settings page small.
- **Docs.** Keep a Changelog headings, one line per change, sentence case,
  second person. See `discord/reference/google-style.md`.
- **Track requests.** Update `TASKS.md` when a request starts and when it
  ships. Put durable evidence in `discord/reference/`, not in chat.
- **Android only.** Desktop work lives on the separate `desktop` branch.

## First commands

```sh
# Native sink, helper dex, tests and lint
discord/tools/build-quiet.sh

# Unsigned APK from the decoded target tree
discord/scripts/02-patch.sh discord/build/android
discord/scripts/03-build.sh discord/build/android

# Only with the phone connected: sign and install over the existing app
PATH="$HOME/.local/opt/platform-tools:$PATH" \
  NAME=discord-patched-phone-signed.apk \
  discord/tools/install-phone.sh \
  discord/dist/discord-patched-unsigned.apk
```

`02-patch.sh` runs `core.py`, `blocklist.py`, `phoenix.py`, `keychain.py`,
`libapp-gate.py`, `build-expiry.py`, `native-sink.py`, `settings.py` and `system-font.py`. Target metadata lives in `manifest.json` (`target`) and is read through `target.py`. `settings.py` compiles
the settings activity into the next free `classesN.dex`; `system-font.py` patches Phoenix's
Typeface resolver.

## Layout

| Path | What |
| --- | --- |
| `discord/patches/native/quiet-src/` | Native sink source: UI-op, host-call and gateway filters. |
| `discord/patches/settings/SleepySettingsActivity.java` | AMOLED settings activity and system-font helper. |
| `discord/patches/system-font.py` | Patches the single Typeface resolver to call the helper; idempotent. |
| `discord/patches/native/helper/Sleepy.java` | `phx.Sleepy.openSettings` helper dex. |
| `discord/scripts/` | Unlock, decode, patch and build pipeline. |
| `discord/tools/` | Portable toolchain and build helpers. |
| `discord/reference/` | Evidence, measurements and style rules. |
| `discord/SOURCE.md` | Source layout, external material and build steps. |
| `TASKS.md` | Current requests and delivered work. |

## Android specifics

- The sink verifies the host build ID and the gateway registry anchor in
  `PHXPLUG-CONFIG2`; the target manifest records the current anchor and its
  event (`READY_SUPPLEMENTAL` when `MESSAGE_CREATE` is absent). A mismatch
  runs without gateway filters.
- UI promos are matched by exact accessibility id, family prefix or a
  multi-word label. Never add a single-word label such as `Shop`; it hides real
  channels. Single-word ids such as `Shop` and `Quests` are the Settings rows.
- The native Settings row `Phoenix, Early Access` is rewritten to **Sleepy
  settings** (`sleepy.settings`); its press opens the activity through
  `nativeDispatch`.
- The activity writes `quiet.json` atomically. The Google Sans switch is read
  once per process by `SleepySettingsActivity.systemFontTypeface`; it loads
  `/product/fonts/GoogleSans-Regular.ttf` with a Flex fallback.
- Video tiles use the stock `VideoStreamViewManager`; the blank-view and EGL
  workarounds are removed from the patch source. Android 17 DP11 can still
  abort the RenderThread in `AutoBackendTextureRelease` when HWUI releases
  Discord's video TextureView layer. If that returns, capture a device trace
  before restoring a workaround.
- Notifications are Discord's own FCM path. Firebase Installations and
  Remote Config hosts stay reachable, absent from both the OkHttp interceptor
  blocklist and the sink host blocklist, and the manifest keeps
  `POST_NOTIFICATIONS`, `PhoenixPushService` and `FirebaseMessagingService`.
  The gateway hooks `READY` and `RELATIONSHIP_ADD` only to strip cosmetic
  fields; the sink shows no in-app toasts.
- `03-build.sh` keys apktool's staging tree to `tools/tree_manifest.py`; an
  unchanged decoded tree reuses it, while a changed or deleted file clears it.
  `libplg.so` and `build/` are not in the key.

## Validation gates

```sh
discord/tools/check-all.sh discord/build/android
# Or run individual stages:
cargo test -p quiet
cargo clippy -p quiet --no-deps -- -D warnings
discord/tools/smali-check.sh <file.smali>
discord/tools/check-no-js.sh <apk>
discord/tools/check-upgrade.sh discord/build/android
```
`check-all.sh` runs the sink tests and Clippy in check-only mode, then
`check-upgrade.sh`. That runs `test_telemetry_strings.py`,
`test_patch_suite.py` (all manifest patches, scripts, `quiet.json` flags and
filter features), patch-log assertions, no-JS and DEX checks.

On device: check the target `versionCode`,  allowlisted `PhoenixJS` diagnostics,
`quiet: system font active`, `quiet: collapsed <N> UI node(s)`, and that
**Settings > Sleepy settings** opens the AMOLED activity.

## Skill

- `sleepy-android`: build, sign and verify the APK; references the UI wire
  format and on-device checklist.
