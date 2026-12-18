---
name: sleepy-android
description: Builds and verifies Sleepy's patched Discord Android target arm64 APK. Use when changing Android patches, native filters, settings, APK resources, phone signing, or device verification.
---

# Sleepy Android build

Build and verify the current Discord Android target (pinned in `discord/patches/manifest.json`) with Sleepy's native Rust sink. Run commands from the Android repo root.

## Hard rules

- Read `AGENTS.md` and `CLAUDE.md` before editing. Work only on Android.
- Sign only with Sleepy Signer (`CN=sleepy`) on the phone and install over `com.discord` with `adb install -r`. Never uninstall or reset the app; preserve the login and AndroidKeyStore key.
- Do not add a JavaScript runtime, QuickJS host, `libplg.js.so`, or a `.js` plugin. Discord's stock Hermes fallback is not a Sleepy plugin.
- Do not restore dropped device or call workarounds: blank video, EGL, capture, RenderThread, camera, edge-back, incoming-call image, foreground-service, experiment, OTA recovery, or in-app toast changes. Video and PIP use the stock `VideoStreamViewManager`. If Android 17 DP11 aborts in `AutoBackendTextureRelease`, collect a privacy-safe crash trace before changing the renderer.
- Never log, print, or commit invoke frames, dispatch frames, HTTP headers, tokens, screenshots, or private chat content. Test `phoenix.discord` writes against 404 paths only.
- Keep `quiet.json` flat and preserve undisplayed keys such as `serverBoost` on save.

## Build and validate

1. Start with the arm64 APK and splits for the current target. The [target note](../../../discord/reference/android-target-2026-12-18.md) records the verified input and output hashes and the outstanding device checks. If you already have `build/android/apk/unlocked.apk`, decode it if needed with `discord/scripts/01-decode.sh discord/build/android`.
2. Build the sink and helper dex. Set `ANDROID_NDK` to the Android NDK r28c directory if the bundled path is absent.

   ```sh
   discord/tools/build-quiet.sh
   (cd discord/tools/phoenix-unlock/plugin && cargo audit)
   ```

   Expect the native unit tests, strict Clippy, and the AArch64 release build to pass. The build applies the tracked workspace and hook patches, uses the locked dependencies, and writes `discord/patches/native/libplg-arm64.so`.
3. Run the full patch suite. Require zero failures. Skip the earlier Hermes stub tables; do not set `SLEEPY_JS_ONLY` or reuse numeric IDs from `358200`.

   ```sh
   discord/scripts/02-patch.sh discord/build/android
   discord/tools/smali-check.sh path/to/changed.smali
   ```

   Run the smali check on every changed or added file. `native-sink.py` fills `PHXPLUG-CONFIG2` with the host build ID and the gateway registry anchor (anchor and event from `manifest.json` target). `settings.py` generates `classes5.dex`.
4. Build and verify the **unsigned** APK. Set `ZIPALIGN` to a recent Android SDK `zipalign` if it is not discovered.

   ```sh
   discord/scripts/03-build.sh discord/build/android
   discord/tools/check-no-js.sh \
     discord/build/android/out/discord-patched-unsigned.apk
   ```

   Check `com.discord`, the target `versionCode` from `patches/manifest.json`, arm64, `classes.dex` through `classes5.dex`, and `zipalign -c -P 16 4`. Stage the verified unsigned APK in `discord/dist/`. Do not sign locally.
5. Follow the [device checklist](references/on-device.md) when ADB lists the phone. If the phone is unavailable, stop at the unsigned APK and give the exact signing command.
6. Update `TASKS.md`, the changelog, and the release evidence in `discord/reference/`. Separate host-side checks from phone validation and report hashes, byte sizes, version code, and remaining checks. Do not publish without a user request.

## Where to change what

| Change | File |
| --- | --- |
| UI wire, cosmetic and promo matches, and the Sleepy settings row | `discord/patches/native/quiet-src/src/lib.rs` |
| Gateway, message, and cosmetic delta filters | `discord/patches/native/quiet-src/src/gateway.rs` |
| Leyline class and native dispatcher | `discord/patches/native/hook-leyline-bridge.patch` |
| Native chat cosmetic flags and getters | `discord/patches/native/hook-chat-cosmetics.patch`, `discord/patches/core.py` |
| OkHttp interceptor | `discord/patches/blocklist.py` |
| Flat config, typeface, and settings activity | `discord/patches/settings/SleepySettingsActivity.java`, `discord/patches/system-font.py` |

See the [UI wire notes](references/ui-ops.md). Use exact promo IDs, family prefixes, or multi-word labels. Never hide a single-word label such as `Shop`. Bare `Tag*` node names need local server-tag evidence, and an opaque animation without a clear cosmetic marker might be an activity widget.
