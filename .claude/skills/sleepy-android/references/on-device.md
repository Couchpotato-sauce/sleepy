# Android device checklist

## Sign and install

Target: Pixel 10 Pro, arm64, the current Discord Android target. You need Sleepy Signer with `dev.sleepy.app/.SignActivity` and the existing phone key. Do not sign locally or uninstall `com.discord`.

Run `discord/tools/check-all.sh discord/build/android` before signing. From the repo root, after ADB lists the phone as ready:

```sh
PATH="$HOME/.local/opt/platform-tools:$PATH" \
NAME=discord-patched-phone-signed.apk \
discord/tools/install-phone.sh \
  discord/dist/discord-patched-unsigned.apk
```

The script checks `CN=sleepy`, runs `adb install -r`, and stores the signed APK in `discord/dist/`. The fallback ADB binary is `$HOME/portable-tools/android-sdk/platform-tools/adb`.

## Verify after install

```sh
adb shell dumpsys package com.discord | grep -E 'versionCode=|lastUpdateTime='
adb logcat -d -s PhoenixJS | grep -E '(bridge: nativeDispatch re-bound|quiet: (system font active|Google Sans loaded|opened Sleepy settings|collapsed [0-9]+ UI node\(s\)|[0-9]+ gateway events hooked; [0-9]+ message slots, [0-9]+ cosmetic slots filtered))$'
```

Confirm the target `versionCode` from `patches/manifest.json` and a fresh update time. Open **Settings > Sleepy settings** and confirm the AMOLED screen opens. The activity is not exported, so don't try to launch it with `am start`. If the font switch is on, verify Google Sans on a phone that supplies the fonts. Restart Discord after you change a setting.

Follow the [target note](../../../../discord/reference/android-target-2026-12-18.md) for the cosmetic surfaces, protected content, independent setting checks, and crash/ANR status. Never collect screenshots, full UI dumps, raw payloads, or private content.

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| No gateway filtering | Check the packaged `PHXPLUG-CONFIG2` build ID and registry anchor against the host build ID and anchor in `patches/manifest.json`. |
| No UI filtering | Check the Leyline bridge startup and verify the build includes support for opcodes 11 and 12 (`ChildSubset`). |
| Notifications do not arrive | Confirm Firebase Installations and Remote Config are reachable in both the OkHttp interceptor and the sink host table, and the manifest keeps `PhoenixPushService` and `FirebaseMessagingService`. |
| Settings or font missing | Check the next-free `classesN.dex` from `settings.py`, then run `settings.py` and `system-font.py` through `02-patch.sh`. |
| Server tag text or profile effects stay | Record the affected surface and settings only. Separate Phoenix, the native message binder, and stock React Native fallback before changing matchers. |
| Video/PIP RenderThread abort | Collect a privacy-safe `AutoBackendTextureRelease` crash trace before changing the stock video surface. |
| Black screen / freeze on call switch | Apply `discord/reference/android-blackscreen-probe.patch` to a decoded trace build only, collect the fixed `SleepyProbe` markers, and keep payloads/content out of logs. |
