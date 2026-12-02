# Android device checklist

## Paths and facts

- Phone: Pixel 10 Pro, arm64, Discord **358.2 Alpha (`versionCode 358200`)**.
- Current build status (2026-12-02): **installed over `com.discord`** with `versionCode=358200`; startup logs show the expected filters and no crash-buffer entry.
  - Phone-signed APK (installed, second pass): `discord-alpha-358.2-patched-phone-signed.apk` (`c71fe653…`, 278,994,352 bytes).
  - Unsigned APK (third pass, pending install): `discord-alpha-358.2-patched-unsigned.apk` (`e75a1a8d…`, 277,515,668 bytes).
  - Local test-key APK (third pass): `discord-alpha-358.2-patched-aligned-signed.apk` (`b3629061…`, 278,699,443 bytes).
- ADB: `$HOME/.local/opt/platform-tools/adb` (fallback `$HOME/portable-tools/android-sdk/platform-tools/adb`).
- Signer: local Sleepy 3.15.9 (`versionCode 31519`) with `SignActivity` (`CN=sleepy`). Store builds without `SignActivity` cannot sign.
- Discord launcher: `com.discord/com.discord.main.MainActivity`; Settings deep link: `discord://app/settings`.

## Sign and install

```sh
PATH=$HOME/.local/opt/platform-tools:$PATH \
  discord/tools/install-phone.sh \
  discord/dist/discord-alpha-358.2-patched-unsigned.apk
```

Pushes to `/sdcard/Android/data/dev.sleepy.app/files/discord-unsigned.apk`, launches `dev.sleepy.app/.SignActivity`, checks `CN=sleepy`, pulls to `discord/dist/`, and runs `adb install -r`. **Never uninstall `com.discord`**; the phone key is not exportable.

## Verify

```sh
adb shell dumpsys package com.discord | grep -E 'versionCode|lastUpdateTime'
adb logcat -c
adb shell am start -W -n com.discord/com.discord.main.MainActivity
adb logcat -d -s PhoenixJS | tail -40
```

Expect:
- `versionCode=358200`
- `quiet: system font active` (`classes4.dex` loaded and Typeface helper returned device font)
- `quiet: collapsed N promotion node(s)` (UI-op matcher active)
- `quiet: blocked /...` (host-call gate active)
- `quiet: N gateway events hooked` (build id and `MESSAGE_CREATE` registry anchor matched)

Check Settings overview: `Shop` and `Quests` rows are hidden while `My Subscriptions` and `Gift Inventory` stay; a channel named `Shop` still renders.

The settings activity is `android:exported="false"`, so `adb shell am start -n com.discord/dev.sleepy.discord.SleepySettingsActivity` is denied. Open `discord://app/settings`, scroll to **Sleepy settings**, press it, and expect `quiet: opened Sleepy settings` in logcat. Do not tap rows in private chats.

If a UI dump is needed, use `adb shell uiautomator dump /sdcard/sleepy.xml` and read only the Sleepy row bounds; do not print private message or channel text.

Expect an AMOLED black page, Privacy/Interface cards, the **Use the system font** switch, and merged `quiet.json` writes preserving keys like `serverBoost`.

## Failure modes

| Symptom | Cause | Fix |
| --- | --- | --- |
| `adb shell` returns quickly, UI unchanged | Keyguard or shade | `adb shell wm dismiss-keyguard`; retry |
| `cmd package resolve-activity` returns `ResolverActivity` | Multiple launcher aliases | Launch `com.discord/com.discord.main.MainActivity` |
| `classes4.dex` already in APK | Stale staging tree | `03-build.sh` checks `tree_manifest.py`; clear stale `out/` |
| No gateway filtering | Host build id mismatch | Re-run `native-sink.py` against 358.2 `liblibdiscord_wasm_host.so` |
| System font not active | Helper hook or `classes4.dex` missing | Run `system-font.py` and `settings.py`, then rebuild |
| Server tags still visible | Unmatched native tag id or unpatched JS chip | Check UI dump id; verify `SLEEPY_JS_ONLY` 13 tag targets |
| Profile pop-out tag text remains after its icon hides | Tag text is treated as a row name or sits outside the pill | Open follow-up; see `android-cleanup-2026-12-02.md` |
| Profile card still plays effects | Effect layer not matched by id/asset/anim context | Open follow-up; see `android-cleanup-2026-12-02.md` |
| Video/PIP RenderThread abort | Android 17 DP11 HWUI `AutoBackendTextureRelease` | Capture device crash trace before adding any workaround |
| Requests without `?` throw or `/api/` not blocked | Stale blocklist smali | Ensure `blocklist.py` has `if-ltz` and `hostOf` and passes `smali-check.sh` |

`uiautomator dump` can report "could not get idle state" during a call or animation; wait and retry instead of guessing coordinates.
