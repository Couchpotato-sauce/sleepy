---
name: sleepy-android
description: Builds, patches, signs, and verifies Sleepy's patched Discord Android arm64 APK with the native Rust sink. Use when bumping the target in discord/patches/manifest.json or versionCode, changing an APK patch or patch script, editing quiet-src filters or quiet.json flags, running build-quiet.sh or check-all.sh, or signing and installing on the phone.
---

# Sleepy Android

Build and verify the Discord Android target pinned in
`discord/patches/manifest.json` (`target`), patched with Sleepy's native
Rust sink. Run commands from the repository root. Read `AGENTS.md` for the
full layout and device facts.

## Hard rules

- Work on Android arm64 only. Desktop work stays on the `desktop` branch.
- Add no JavaScript runtime: no QuickJS, `libplg.js.so`, `.js` plugin
  bundle, webview, daemon, or second host. Write filters in Rust under
  `discord/patches/native/quiet-src/`.
- Sign only with Sleepy Signer on the phone (`CN=sleepy`) and install over
  `com.discord`. Never uninstall the app or clear its data; that removes
  the login and the AndroidKeyStore key.
- Never log, print, or commit invoke frames, dispatch frames, HTTP
  headers, tokens, screenshots, or private chat content. Test
  `phoenix.discord` writes against 404 paths only.
- Keep `quiet.json` flat in the app's private `files/` directory. Add a
  key only when a filter needs it, and preserve unknown keys (for example
  `serverBoost`) on save. Add no database, daemon, or webview.
- Do not restore dropped device or call workarounds: blank video, EGL,
  capture, RenderThread, camera, edge-back, incoming-call image,
  foreground-service, experiment, OTA recovery, or in-app toast changes.
  Video and PIP use the stock `VideoStreamViewManager`. If Android 17
  DP11 aborts in `AutoBackendTextureRelease`, collect a privacy-safe
  crash trace before touching the renderer.
- Take the generic Android target from `discord/patches/manifest.json`
  and patch the decoded tree at `discord/build/android`. Fail closed on
  any build ID or anchor mismatch.

## Build

```sh
discord/tools/build-quiet.sh
discord/scripts/02-patch.sh discord/build/android
discord/scripts/03-build.sh discord/build/android
```

- `build-quiet.sh` copies the sink source into the phoenix-unlock
  workspace, applies the tracked workspace and hook patches under
  `discord/patches/native/`, rebuilds the helper dex, and runs the locked
  sink tests and strict Clippy unless `SLEEPY_SKIP_CHECK=1`. It builds for
  `aarch64-linux-android` and writes
  `discord/patches/native/libplg-arm64.so`. Set `ANDROID_NDK`,
  `ANDROID_SDK`, or `ANDROID_JAR` to override the bundled paths.
- `02-patch.sh` runs `core.py`, `blocklist.py`, `phoenix.py`,
  `keychain.py`, `libapp-gate.py`, `build-expiry.py`, `native-sink.py`,
  `settings.py`, and `system-font.py`. `native-sink.py` fills
  `PHXPLUG-CONFIG2` with the host build ID and gateway anchor from the
  manifest target (falling back to `READY_SUPPLEMENTAL` when
  `MESSAGE_CREATE` is absent). `settings.py` compiles the settings
  activity into the next free `classesN.dex`. Run
  `discord/tools/smali-check.sh <file>` on every changed smali file.
- `03-build.sh` builds the unsigned APK in `discord/build/android/out/`.
  Set `ZIPALIGN` if it cannot find a recent Android SDK `zipalign`.
- Stage the verified unsigned APK in `discord/dist/`. Do not sign
  locally.

Install on the phone only when ADB lists it (see the
[device checklist](references/on-device.md)):

```sh
PATH="$HOME/.local/opt/platform-tools:$PATH" \
  NAME=discord-patched-phone-signed.apk \
  discord/tools/install-phone.sh \
  discord/dist/discord-patched-unsigned.apk
```

## Validate with check-all.sh

Run the full harness after a target bump and before signing:

```sh
discord/tools/check-all.sh discord/build/android
```

- Stage 1 runs `build-quiet.sh` with `SLEEPY_CHECK_ONLY=1`: the locked
  tests (147 quiet + 6 hook) and strict Clippy, without building the
  sink.
- Stage 2 runs `discord/tools/check-upgrade.sh`, which runs
  `test_telemetry_strings.py` and `test_patch_suite.py`, asserts the
  patch logs, and checks the built APK for JavaScript
  (`check-no-js.sh`), DEX invariants (`verify_dex.py`), and fresh
  `libapp.so`, `liblibdiscord_wasm_host.so`, and `libplg.so` entries.
- `test_patch_suite.py` covers all 12 manifest patches, the 9 patch
  scripts, 11 `quiet.json` flags, and 11 filter features, including
  Python blocklist and target checks, and reports every failure in one
  pass. Keep it in sync: when you add a manifest patch, a patch script,
  a `quiet.json` flag, or a filter feature, add its checks and native
  tests there in the same change.
- For single checks, use `cargo test -p quiet`,
  `cargo clippy -p quiet --no-deps -- -D warnings`,
  `discord/tools/smali-check.sh <file>`, and
  `discord/tools/check-no-js.sh <apk>`.

## Where to change what

| Change | File |
| --- | --- |
| Manifest target and patch list | `discord/patches/manifest.json`, read through `discord/patches/target.py` |
| UI wire, cosmetic and promo matches, Sleepy settings row | `discord/patches/native/quiet-src/src/lib.rs` |
| Gateway, message, and cosmetic delta filters | `discord/patches/native/quiet-src/src/gateway.rs` |
| Leyline class and native dispatcher | `discord/patches/native/hook-leyline-bridge.patch` |
| Native chat cosmetic flags and getters | `discord/patches/native/hook-chat-cosmetics.patch`, `discord/patches/core.py` |
| OkHttp interceptor | `discord/patches/blocklist.py` |
| Settings activity and flat config | `discord/patches/settings/SleepySettingsActivity.java`, `discord/patches/settings.py` |
| System font routing | `discord/patches/system-font.py` |
| Harness coverage for patches, flags, and features | `discord/tools/test_patch_suite.py` |

See the [UI wire notes](references/ui-ops.md) for opcodes, prop keys,
press dispatch, and matching rules. Use exact promo ids, family
prefixes, or multi-word labels. Never hide a single-word label such as
`Shop`.

## Finish

Update `TASKS.md`, the changelog, and the release evidence in
`discord/reference/`. Separate host-side checks from phone validation
and report hashes, byte sizes, version code, and remaining checks. Do
not publish without a user request.
