# Notifications — Discord native only

Sleepy no longer implements its own message notifications. Discord's own
notification system and notification sounds handle new messages on both
targets. This note records what was removed, why, and the on-device checks.

## Removed

- Desktop: the gateway toast, the in-process `libnotify` bridge, the
  `toastNotifications` / `toastDirectMessages` / `toastGroupMessages` /
  `toastFriendServers` / `toastIgnoreUsers` settings, the **Message
  notifications** and **Friend server notifications** rows, and the
  relationship/self/channel caches and startup `sqlite3` read that existed
  only for those toasts.
- Android: the in-app toast for direct and group messages, its
  `toastNotifications` / `toastFriendServers` settings, the two Sleepy
  settings switches, and the sink's `READY` / `RELATIONSHIP_ADD` hooks that
  fed the friend list.
- The old Sunbird `phoenix_ui_desktop` notification path is no longer linked
  into the loader; the `[notify]` message-text log line came from that path.

## Why

The custom toasts were silent and duplicated Discord's own notification
surface. Discord's native notifications already carry the notification sound
and follow the user's notification settings. Removing the custom path also
removes a second place that had handled message text.

## On-device checks

Android, package `com.discord`, `versionCode=357205`:

- Channels `messages` and `directMessages` report importance 4 with
  `mSound=content://settings/system/notification_sound` and
  `mUserLockedFields=0`.
- System `notification_sound` is set, Do Not Disturb is off, and
  `STREAM_NOTIFICATION` is unmuted at volume 5/7.
- The rebuilt APK was signed by Sleepy Signer (`CN=sleepy`) and installed
  with `adb install -r` over the existing app. Unsigned:
  `e7fa1a3b91b1006ecb0256c3bea1733a561c53a127026be9198f10c2c9f59031`;
  phone-signed:
  `27fe2cfc4152f4642f71ce49f1c70ed9834f732c65a59f64d2305b942195a474`.

Desktop, package `0.1.0.2233-70`:

- `device_prefs.json` has `sound_message` true and `disable_all_sounds`
  false.
- Package `c6e4506cc901d02139657d26b92ddfe6669a62032396f2f7bb855a24329db06f`,
  loader `62366c1f04982e9818f929771321ce9a567571c76c8188ed30aa85bfb3162dbc`.

## How to verify

Send a direct message from another account while Discord is not focused.
Discord's own notification should appear and play the configured system
notification sound. The Sleepy settings page no longer has notification rows;
Discord's own notification settings are in User Settings > Notifications.
