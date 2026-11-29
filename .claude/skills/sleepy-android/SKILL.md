---
name: sleepy-android
description: Builds, signs and installs Sleepy's patched Discord Android APK, including the native libplg sink, the AMOLED Sleepy settings activity, the system-font patch and on-device verification. Use when changing Android patches, native filters, the settings UI, APK resources, signing or phone verification.
---

# Sleepy Android build

Use this when changing the Android patch suite, the native sink, the settings
activity or the APK. The target is Discord 357.4 Alpha (357204), arm64, with no
JavaScript host.

## Before you start

- Read `AGENTS.md` for the hard rules and `CLAUDE.md` for the daily commands.
- Never uninstall `com.discord`; install over it with the phone key.
- Never print invoke frames, dispatch frames, headers, tokens, screenshots or
  private chat content. Test writes against 404 paths only.
- Keep the settings flat. A new filter gets one `quiet.json` key, not a service.

## Build checklist

Copy this and check off each step:

```
Android progress:
- [ ] 1. Build the native sink and helper dex
- [ ] 2. Patch the decoded tree
- [ ] 3. Build and verify the APK
- [ ] 4. Sign and install on the phone
- [ ] 5. Verify settings, logs and promo hiding
```

**Step 1: native sink**

```sh
discord/tools/build-quiet.sh
```

The script copies `discord/patches/native/quiet-src` into the
`phoenix-unlock` plugin workspace, applies `patches/native/hook-open-settings.patch`
if needed, rebuilds `phx.Sleepy` from `patches/native/helper/Sleepy.java`, runs
`cargo test -p quiet` and `cargo clippy -p quiet --no-deps -- -D warnings`,
builds `aarch64-linux-android`, and writes
`discord/patches/native/libplg-arm64.so`. Set `ANDROID_NDK`, `ANDROID_SDK` or
`ANDROID_JAR` only when the bundled tools are elsewhere.

**Step 2: patch the tree**

```sh
bash discord/scripts/02-patch.sh discord/build/357204
```

This is idempotent. It runs the core, blocklist, phoenix, keychain,
native-sink, settings and system-font scripts. `settings.py` compiles
`SleepySettingsActivity.java` to `build/357204/out/classes4.dex`;
`system-font.py` injects the helper call into the single Typeface resolver.

**Step 3: build and verify**

```sh
bash discord/scripts/03-build.sh discord/build/357204 discord-alpha-357.4-patched
discord/tools/jre17/bin/java -jar discord/tools/apksigner/apksigner.jar \
  verify --print-certs \
  discord/build/357204/out/discord-alpha-357.4-patched-aligned-signed.apk
```

Expect `CN=Discord Patched`, zipalign, and v2/v3 signatures. The dex list must
be exactly `classes.dex` through `classes4.dex`. `verify-stubs.py` reports
15/392 on 357.4; that is a known Hermes remap gap, never report it as passing.

**Step 4: sign on the phone**

```sh
PATH=$HOME/.local/opt/platform-tools:$PATH \
  discord/tools/install-phone.sh \
  discord/build/357204/out/discord-alpha-357.4-patched-unsigned.apk
```

Sleepy Signer must be the local 3.15.9 build with `SignActivity`
(`versionCode 31519`). The script checks `CN=sleepy` and runs `adb install -r`.
The phone-signed copy lands in `discord/dist/`.

**Step 5: verify on device**

```sh
adb shell dumpsys package com.discord | grep -E 'versionCode|lastUpdateTime'
adb logcat -d -s PhoenixJS | tail -40
adb shell am start -n com.discord/dev.sleepy.discord.SleepySettingsActivity
```

Expect `quiet: system font active`, `quiet: collapsed N promotion node(s)`, and
a working **Sleepy settings** row in Discord Settings. The activity page is
AMOLED black with Discord-dark cards and a system-font switch.

## Where to change what

| Change | File |
| --- | --- |
| Promo/upsell matching, haptics, pending counts, Sleepy row | `discord/patches/native/quiet-src/src/lib.rs` |
| Gateway filters (ClearURLs, SilenceUsers, StickerBlocker, toasts) | `discord/patches/native/quiet-src/src/gateway.rs` |
| Settings layout, colors, system-font helper | `discord/patches/settings/SleepySettingsActivity.java` |
| In-app Sleepy row opener | `discord/patches/native/helper/Sleepy.java` |
| Typeface resolver patch | `discord/patches/system-font.py` |
| Dex and manifest assembly | `discord/patches/settings.py`, `discord/scripts/03-build.sh` |

`matches_promo` matches exact accessibility ids, family prefixes and
multi-word labels. Do not add a single-word label like `Shop`; it hides real
channels. The Settings rows use single-word **ids** such as `Shop` and
`Quests`, which is safe.

## References

- UI-op wire format, prop ids and press dispatch: [references/ui-ops.md](references/ui-ops.md)
- Signing, logs and device failure modes: [references/on-device.md](references/on-device.md)
- Changelog and docs style: `discord/reference/google-style.md`
