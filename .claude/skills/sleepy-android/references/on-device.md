# Android device checklist

## Sign and install

Target: Pixel 10 Pro, arm64, Discord **358.4 Alpha (`358204`)**. You need Sleepy Signer with `dev.sleepy.app/.SignActivity` and the existing phone key. No phone was available for the December 4 build. Do not sign locally or uninstall `com.discord`.

From the repo root, after ADB lists the phone as ready:

```sh
PATH="$HOME/.local/opt/platform-tools:$PATH" \
NAME=discord-alpha-358.4-patched-phone-signed.apk \
discord/tools/install-phone.sh \
  discord/dist/discord-alpha-358.4-patched-unsigned.apk
```

The script checks `CN=sleepy`, runs `adb install -r`, and stores the signed APK in `discord/dist/`. The fallback ADB binary is `$HOME/portable-tools/android-sdk/platform-tools/adb`.

## Verify after install

```sh
adb shell dumpsys package com.discord | grep -E 'versionCode=|lastUpdateTime='
adb logcat -d -s PhoenixJS | grep -E '(bridge: nativeDispatch re-bound|quiet: (system font active|Google Sans loaded|opened Sleepy settings|collapsed [0-9]+ promotion node\(s\)|[0-9]+ gateway events hooked; [0-9]+ message slots, [0-9]+ cosmetic slots filtered))$'
```

Confirm `versionCode=358204` and a fresh update time. Open **Settings > Sleepy settings** and confirm the AMOLED screen opens. The activity is not exported, so don't try to launch it with `am start`. If the font switch is on, verify Google Sans on a phone that supplies the fonts. Restart Discord after you change a setting.

Follow the [358204 rebase note](../../../../discord/reference/android-358204-2026-12-04.md) for all five cosmetic surfaces, protected content, independent setting checks, and crash/ANR status. Never collect screenshots, full UI dumps, raw payloads, or private content.

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| No gateway filtering | Check the packaged `PHXPLUG-CONFIG2` build ID and registry anchor against the 358204 host. |
| No UI filtering | Check the Leyline bridge startup and verify the build includes support for opcode 11. |
| Settings or font missing | Check `classes5.dex`, then run `settings.py` and `system-font.py` through `02-patch.sh`. |
| Server tag text or profile effects stay | Record the affected surface and settings only. Separate Phoenix, the native message binder, and stock React Native fallback before changing matchers. |
| Video/PIP RenderThread abort | Collect a privacy-safe `AutoBackendTextureRelease` crash trace before changing the stock video surface. |
