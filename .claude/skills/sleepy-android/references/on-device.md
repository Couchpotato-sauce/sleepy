# Android device checklist

## Paths and facts

- Phone: Pixel 10 Pro, arm64, Discord 357.4 Alpha (`versionCode 357204`).
- ADB: `$HOME/.local/opt/platform-tools/adb` (fallback
  `$HOME/portable-tools/android-sdk/platform-tools/adb`).
- Signer: local Sleepy 3.15.9 (`versionCode 31519`) with the external
  `SignActivity`. A store build without it cannot sign.
- Discord launcher: `com.discord/com.discord.main.MainActivity`. The Settings
  deep link is `discord://app/settings`.

## Sign and install

```sh
PATH=$HOME/.local/opt/platform-tools:$PATH \
  discord/tools/install-phone.sh \
  discord/build/357204/out/discord-alpha-357.4-patched-unsigned.apk
```

The script pushes to
`/sdcard/Android/data/dev.sleepy.app/files/discord-unsigned.apk`, starts
`dev.sleepy.app/.SignActivity`, waits for a stable file, checks `CN=sleepy`,
pulls to `discord/dist/`, and runs `adb install -r`. Never uninstall
`com.discord`; the phone key is not exportable.

## Verify

```sh
adb shell dumpsys package com.discord | grep -E 'versionCode|lastUpdateTime'
adb logcat -c
adb shell am start -W -n com.discord/com.discord.main.MainActivity
adb logcat -d -s PhoenixJS | tail -40
```

Expected lines:

- `quiet: system font active` — `classes4.dex` loaded and the Typeface helper
  returned the device font.
- `quiet: collapsed N promotion node(s)` — the UI-op matcher hid upsells.
- `quiet: blocked /...` — the host-call gate is active.
- `quiet: N gateway events hooked` — the registry anchor matched.

Check the Settings overview: `Shop` and `Quests` rows are gone, while
`My Subscriptions` and `Gift Inventory` remain. A channel named `Shop` must
still render; only the Settings row uses that exact accessibility id.

Open the activity directly:

```sh
adb shell am start -W -n com.discord/dev.sleepy.discord.SleepySettingsActivity
adb shell uiautomator dump /sdcard/sleepy.xml
```

The page is AMOLED black, has Privacy/Interface/Messages cards and a **Use the
system font** switch.

To exercise the in-app row, open `discord://app/settings`, scroll to **Sleepy
settings**, press it, and expect `quiet: opened Sleepy settings` in logcat.
Do not tap rows in private chats.

## Failure modes

| Symptom | Cause | Fix |
| --- | --- | --- |
| `adb shell` command returns quickly and the UI does not change | keyguard or notification shade | `adb shell wm dismiss-keyguard`; retry |
| `cmd package resolve-activity` returns `ResolverActivity` | several launcher aliases | launch `com.discord/com.discord.main.MainActivity` |
| `am start` says the activity does not exist | wrong alias or a stale package | use `com.discord/com.discord.main.MainActivity` |
| `classes4.dex` already in the APK | a previous build was not cleared | `03-build.sh` clears the staging tree; delete the stale output |
| no gateway filtering | host build id mismatch | check `native-sink.py` output and the `PHXPLUG-CONFIG2` anchor |
| system font not active | helper call absent or classes4 missing | run `system-font.py` on the decoded tree, then rebuild |
| promotion rows return | the matcher no longer sees the id | capture the node's `resource-id` with a UI dump; add the exact id |

`uiautomator dump` can report "could not get idle state" during a call or an
animation. Wait and retry; do not guess coordinates.
