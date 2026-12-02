---
name: sleepy-android
description: Builds, signs and verifies Sleepy's patched Discord 358.2 Alpha (358200) Android APK, including the native libplg.so sink, SLEEPY_JS_ONLY tag stubs, OkHttp blocklist, SleepySettingsActivity and system-font patch. Use when changing Android patches, native filters, settings UI, APK resources, signing or device verification.
---

# Sleepy Android build

Builds and verifies Sleepy's patched Discord **358.2 Alpha (`358200`)** arm64 APK. Stock Discord plus Sleepy filters and privacy patches; no QuickJS host, no `.js` plugin bundle, and no dropped device/call workarounds. Run commands from the repository root.

## Hard rules

- Read `AGENTS.md` and `CLAUDE.md` before editing.
- **Never uninstall `com.discord`.** Sign with Sleepy Signer (`CN=sleepy`) on the phone and install over `com.discord` with `adb install -r` so login and the AndroidKeyStore key survive.
- **Do not reintroduce dropped device/call fixes or their options**: blank video views, nonblocking EGL, stock-video-surface flag, lower capture, React Compiler, incoming-call avatar block, bound-surface release, intl strip, camera-fps log strip, lower media loglevel, right-edge back, camera mirror, foreground-service type, `patch_3541_experiments`, `patch_blocking_ota_recovery`, or message toast switches.
- Video tiles and PIP use the stock `VideoStreamViewManager`. If an Android 17 DP11 HWUI `AutoBackendTextureRelease` RenderThread abort recurs, capture a device crash trace before changing anything.
- Never log, print or commit invoke frames, dispatch frames, HTTP headers, tokens, screenshots or private chat content. Test `phoenix.discord` writes against 404 paths only.
- Keep `quiet.json` flat and merged on save (preserving keys like `serverBoost`).

## Current state (2026-12-02)

- Target: **358.2 Alpha (`358200`)**.
- Current built APKs:
  - Unsigned: `discord-alpha-358.2-patched-unsigned.apk` — **277,594,264 bytes**, SHA-256 `352b9aee…`
  - Aligned-signed (test key): `discord-alpha-358.2-patched-aligned-signed.apk` — **278,781,363 bytes**, SHA-256 `05b1cd08…`
- The phone runs the security-fix phone-signed copy `f23ed727…` (279,088,560 bytes) over `com.discord`; the cold-start sample is 183 ms with 381,017 kB PSS and no crash or ANR.

## Build checklist

```text
Android progress:
- [ ] 1. Build libplg-arm64.so and helper dex (43 sink tests + clippy + cargo audit)
- [ ] 2. Patch 358.2 tree (blocklist if-ltz/hostOf, 13 SLEEPY_JS_ONLY tag targets)
- [ ] 3. Build APK and run smali-check.sh / check-no-js.sh / apksigner verify
- [ ] 4. Sign with Sleepy Signer (CN=sleepy) and adb install -r when phone is connected
- [ ] 5. Verify on device (versionCode=358200, logcat, SleepySettingsActivity)
- [ ] 6. Finish: TASKS.md, CHANGELOG.md, gates, AGY audit (if requested), publish
```

### 1. Native sink and helper dex

```sh
# Set ANDROID_NDK to the r28c tree if the bundled NDK is not found.
discord/tools/build-quiet.sh
(cd discord/tools/phoenix-unlock/plugin && cargo audit)   # 31 locked crates
```

`build-quiet.sh` syncs `discord/patches/native/quiet-src`, applies `patches/native/hook-open-settings.patch`, builds `phx.Sleepy` (`patches/native/helper/Sleepy.java`), runs **43 tests** (`cargo test -p quiet`) and `cargo clippy -p quiet --no-deps -- -D warnings`, compiles `aarch64-linux-android`, and writes `discord/patches/native/libplg-arm64.so`.

Sink hardening in place: `Reader::need` checked addition, length-prefixed allocations bounded by `remaining()`, strict UTF-8 validation, `Op::Root` resets `SLEEPY_ROW` and `hidden`, reentrant UI lock, `catch_unwind` guard (release builds use `panic = "unwind"`), 8192 hidden-node cap, `gateway::filter_event` checks all four UI flags before early return, and the install listens for `MESSAGE_CREATE` and `MESSAGE_UPDATE`, `clean_urls` depth limit, `rename_sleepy_text` excludes `guild` ids, `quiet.json` capped at 1 MiB. A bounded `UiTree` hides tag pills in DM rows, the channel list and the profile pop-out; bare `Tag*` ids are scoped to server-tag surfaces so bot/GIF/game/PayPal/stream-quality tags and short usernames stay. Decoration, nameplate, frame, effect and animation layers hide through decoration contexts while spinners, typing/voice animations, named activity widgets and opaque widgets stay. `gateway.rs` strips top-level-array cosmetics, DM recipient clan tags and collectibles.

### 2. Patch the 358.2 tree

```sh
# Use the tag-only pass for 358.2; the anonymous-function guard trusts the
# numeric ids, and the other JS tables are not re-derived for this bundle.
SLEEPY_JS_ONLY=GuildTagBadge,BaseGuildTagChiplet,GuildTagChiplet,VoiceGuildTagChiplet,useShouldDisplayGuildTag,shouldDisplayGuildTag,ensureUserPrimaryGuild,WrappedProfileEffect,Nameplate,ProfileFrame,parseAvatarDecorationData,GuildTag,GuildTagBadges \
  bash discord/scripts/02-patch.sh discord/build/358200

# The plain pass is only for a bundle whose JS tables were freshly remapped:
# bash discord/scripts/02-patch.sh discord/build/358200
```

The 13 `SLEEPY_JS_ONLY` tag and decoration targets on 358.2:
- `GuildTagBadge` (`48186`), `BaseGuildTagChiplet` (`48187`), `GuildTagChiplet` (`48188`), `GuildTag` (`51141`), `GuildTagBadges` (`70477`), `VoiceGuildTagChiplet` (`71781`), `WrappedProfileEffect` (`50601`), `Nameplate` (`50614`), `ProfileFrame` (`50658`), `parseAvatarDecorationData` (`27770`), `ensureUserPrimaryGuild` (`26628`) -> `null`
- `useShouldDisplayGuildTag` (`47787`), `shouldDisplayGuildTag` (`47788`) -> `false`

`blocklist.py` carries the `if-ltz` branch fix in `withoutQuery`, `pathOf` and `hostOf` (restoring all 81 `/api/` rules and preventing `StringIndexOutOfBoundsException`), authority-only host matching (53 hosts, one `bugsnag.com`), and application-list stats interceptor registration. `settings.py` compiles `SleepySettingsActivity.java` to `classes4.dex`; `system-font.py` hooks the single Typeface resolver.

### 3. Build and validate APK

```sh
bash discord/scripts/03-build.sh discord/build/358200 discord-alpha-358.2-patched
discord/tools/smali-check.sh path/to/changed.smali
discord/tools/check-no-js.sh discord/build/358200/out/discord-alpha-358.2-patched-aligned-signed.apk
discord/tools/jre17/bin/java -jar discord/tools/apksigner/apksigner.jar \
  verify --print-certs \
  discord/build/358200/out/discord-alpha-358.2-patched-aligned-signed.apk
```

Expect `CN=Discord Patched` on the aligned-signed build, zipalign, v2/v3 signatures, and `classes.dex`–`classes4.dex` only. Do **not** use `verify-stubs.py` as a gate until its target tables are re-derived for 358.2.

### 4. Phone sign and install

```sh
PATH=$HOME/.local/opt/platform-tools:$PATH \
  discord/tools/install-phone.sh \
  discord/dist/discord-alpha-358.2-patched-unsigned.apk
```

Requires local Sleepy Signer 3.15.9 (`versionCode 31519`) with `SignActivity`. Checks `CN=sleepy`, pulls to `discord/dist/`, and runs `adb install -r` over `com.discord`.

### 5. Verify on device

```sh
adb shell dumpsys package com.discord | grep -E 'versionCode|lastUpdateTime'
adb logcat -d -s PhoenixJS | tail -40
```

Expect `versionCode=358200`, `quiet: system font active`, `quiet: collapsed N promotion node(s)` (the line counts cosmetic hides too), `quiet: blocked /...`, and `quiet: N gateway events hooked`. The settings activity is `android:exported="false"`, so `adb shell am start` is denied; open Discord Settings, press **Sleepy settings**, and expect `quiet: opened Sleepy settings`.

## Where to change what

| Change | File |
| --- | --- |
| UI-op, promo/tag matching, haptics, pending counts, Sleepy row | `discord/patches/native/quiet-src/src/lib.rs` |
| Gateway filters (ClearURLs, SilenceUsers, StickerBlocker, cosmetics) | `discord/patches/native/quiet-src/src/gateway.rs` |
| OkHttp blocklist (`withoutQuery`, `pathOf`, `hostOf`) | `discord/patches/blocklist.py` |
| Settings layout, `quiet.json` merge, `AtomicReferenceArray` font cache | `discord/patches/settings/SleepySettingsActivity.java` |
| In-app Sleepy row opener (`phx.Sleepy.openSettings`) | `discord/patches/native/helper/Sleepy.java` |
| Typeface resolver, dex & manifest | `discord/patches/system-font.py`, `discord/patches/settings.py`, `discord/scripts/03-build.sh` |

`matches_promo` uses exact accessibility ids, family prefixes and multi-word labels only. Never add a single-word label like `Shop` (hides channels); exact Settings row **ids** (`shop`, `quests`, etc.) are safe.

## Finish

1. Update `TASKS.md` and `discord/CHANGELOG.md` (Keep a Changelog headings, one line per change, sentence case, second person; see `discord/reference/google-style.md`).
2. Confirm all validation gates pass (`cargo test -p quiet` [43 tests], `cargo clippy -p quiet --no-deps -- -D warnings`, `cargo audit`, `smali-check.sh`, `check-no-js.sh`, `apksigner verify`), and state clearly if ADB/phone signing is still pending.
3. When requested, run a final AGY audit (OWASP, CWE, RustSec, sink bounds/UTF-8/root-reset, smali branches, and doc-claim accuracy).
4. Publish to Couchpotato using the provided PAT without echoing it; remove any temporary credential helper and keep no token in the tree.

## References

- [references/ui-ops.md](references/ui-ops.md)
- [references/on-device.md](references/on-device.md)
- `discord/reference/android-cleanup-2026-12-02.md`
- `discord/reference/android-3582-video-tags-2026-12-02.md`
- `discord/OPTIONS.md`
