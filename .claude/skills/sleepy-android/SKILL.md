---
name: sleepy-android
description: Build, sign and install Sleepy's patched Discord Android APK, including the native libplg sink and the Sleepy settings activity.
---

# Sleepy Android build

Use this when changing the Android patch suite, the native sink, the settings
activity or the APK. Do not add a JavaScript host, a second signing key or a
settings service.

1. **Build and check the native sink** from `discord/patches/native/quiet-src`:
   ```sh
   discord/tools/build-quiet.sh
   ```
   The script runs `cargo test -p quiet` and
   `cargo clippy -p quiet --no-deps -- -D warnings`, rebuilds the helper dex
   (`phx.Sleepy`) with `javac` + dx, builds the arm64 library and copies it to
   `discord/patches/native/libplg-arm64.so`. Set `ANDROID_NDK` if the bundled
   r28c NDK is not in `.research/android-ndk/`; set `ANDROID_SDK`/`ANDROID_JAR`
   if `android.jar` is elsewhere.
   The native Settings screen's "Phoenix, Early Access" row is relabeled
   **Sleepy settings**; its press is swallowed and opens the activity.
2. **Patch and build the APK** from the repo root:
   ```sh
   bash discord/scripts/02-patch.sh discord/build/357204
   bash discord/scripts/03-build.sh discord/build/357204 discord-alpha-357.4-patched
   ```
   `settings.py` compiles `patches/settings/SleepySettingsActivity.java` to
   `build/<ver>/out/classes4.dex`; `03-build.sh` adds it stored, so the dex
   list stays `classes.dex` … `classes4.dex`.
3. **Validate before installing:**
   ```sh
   discord/tools/jre17/bin/java -jar discord/tools/apksigner/apksigner.jar \
     verify --print-certs discord/build/357204/out/discord-alpha-357.4-patched-aligned-signed.apk
   ```
   Expect the build-key certificate. `verify-stubs.py` currently reports
   15/392 on the 357.4 Hermes table (the ids no longer match the bundle's
   function names); the native filters do not depend on the React Native
   fallback, so this is recorded as a remap gap, not a green gate.
4. **Sign on the phone and install over the existing app:**
   ```sh
   PATH=$HOME/.local/opt/platform-tools:$PATH \
     discord/tools/install-phone.sh discord/dist/discord-alpha-357.4-patched-unsigned.apk
   ```
   The script uses Sleepy Signer's `SignActivity`, checks `CN=sleepy`, and
   runs `adb install -r`. Never uninstall `com.discord`; that drops the login
   and the AndroidKeyStore key.
5. **Verify on the device:**
   ```sh
   adb shell dumpsys package com.discord | grep -E 'versionCode|lastUpdateTime'
   adb logcat -s PhoenixJS
   adb shell am start -n com.discord/dev.sleepy.discord.SleepySettingsActivity
   ```
   The sink logs `quiet: ... gateway events hooked` when the registry anchor
   matched. Toggle a switch, restart Discord, and check the effect.

Settings keys are read at process start. `silenceUsers` and `blockStickers`
are whitespace-separated snowflake IDs; the sink ignores tokens shorter than
15 digits.
