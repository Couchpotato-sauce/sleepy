# Telemetry, reporting and logging sweep — 2026-11-28

## Desktop (Phoenix 2233, package 57, loader `dbe5c1a2`)

### Crash and error reporting

- The embedded Sentry DSN is patched to `@unresolved.invalid.invalid/` at
  package build; the crash handler receives the same DSN from the app.
- The app also embeds an errmon error-telemetry endpoint
  `phoenix-errmon.vibeyard.tools` with a client credential. Package 37 and the
  installed `/opt/discord-phoenix/usr/bin/discord-phoenix` now point that host
  at `unresolved.invalid.invalid.xx` (same length, no string offsets moved).
  NoTrack drops the errmon and external-reports hosts. Package 53 narrowed the
  earlier broad `vibeyard.tools` rule so the login and update hosts stay
  reachable.
- The crash handler child used to re-exec the app binary (80 MB RSS); package
  46 blocks that spawn. Both upload hosts are dead, and the launcher clears
  `crashes/sentry-queue` on every start.
- Local stores: the `analytics` table and
  `libdiscord.apex_tracked_exposures` /
  `libdiscord.system_analytics.hardware_detected_hash` are purged on every
  start when no instance is running. `perf-run.json` and `device_prefs.json`
  remain local bookkeeping; the HTTP gate covers the network side.

### Network

- NoTrack drops `/science`, `/analytics`, `/metrics`, `/track`, `/telemetry`,
  `sentry`, and the full-URL hosts `phoenix-errmon.vibeyard.tools`,
  `phoenix-external-reports.vibeyard.tools`, `sentry.io`, `sentry-cdn.com`,
  analytics hosts, Datadog, Spotify and the other listed tracker hosts.
- `/metrics` is replaced with `{}`. `notrack.disableAnalytics` is true and
  `allowBadgeTracking` is now false, so `/science` events are cleared before
  the request is replaced; re-enable badge progress with
  `discord-phoenix-quiet set notrack.allowBadgeTracking on`.

### Logging

- The launcher's `RUST_LOG` default is `error` with `video_jitter=warn`; it
  governs the **journal** sink. `cros_codecs`, `libdiscord_voice`, video,
  frame, Go Live, DAVE and video_pipeline stay at error there.
- The per-app file sink is separate: `libdiscord.log` is the media engine's
  debug logger and ignores `RUST_LOG`. After the 15:06 restart it wrote
  **23,959 lines in 5.5 minutes** (15,957 DEBUG, 7,964 WARN; mostly
  `cros_codecs` H.265) and rotated at 10 MB. The earlier "106 KB/12 min"
  reading was before the engine's buffer flushed; it was not proof of
  suppression.
- Package 38's loader interposes `open64`/`openat64` and redirects every open
  under `discord-phoenix/logs/` to `/dev/null`, covering `libdiscord.log`,
  `discord-desktop.log` and their rotations. The journal remains.
- Remaining: app errors and voice-jitter warnings in the journal, the
  loader's `quiet.log` pageout lines, and the historical log files on disk.

## Android (357.5.0-2, 357205)

- `discord/tools/telemetry_audit.py` on the unsigned 357.5 build reports
  **7 app-level call sites into watched sinks**, all the Sentry RN bridge
  (`com.discord.nativeapp.modules.tt.run`, `es.f`, `fs.c0`, `h1.d`, `hp.b`).
  No ungated Sentry-facade or WebRTC crash-reporting call sites were found.
- The `remove-crash-reporting` patch disables the Java and JavaScript Sentry
  SDKs, blanks every DSN and removes the native crash-reporting libraries.
  `remove-telemetry` stubs analytics, metrics, jank, NetStats, watchdog
  traces and the telemetry ring. `strip-phoenix-telemetry` forces the host
  telemetry gate off and silences the native logcat writer.
- The OkHttp blocklist answers `/science`, `/track`, `/analytics_sessions`,
  `/metrics`, `/telemetry`, `/reporting`, `/tracking`, `/attribution`,
  `/sentry` and `/external-reports`, plus the analytics and crash hosts
  (Firebase, Crashlytics, Sentry, AppsFlyer, Datadog, Amplitude, Segment,
  Adjust and the rest of the list).
- Phoenix's external-reports host `phoenix-external-reports.vibeyard.tools`
  is blocklisted and its host-library copy is patched by `phoenix.py` to
  `invalid.invali`. The Android tree has no errmon host; the desktop endpoint
  is separate.

## Project

- `discord/scripts/notify.sh` is manual only. It reads `$DISCORD_WEBHOOK` or
  the gitignored `discord/.webhook`, never echoes the URL and is not called
  by any build script.

## Verification

```sh
# Desktop binary: no live crash/error endpoint
grep -a -c 'phoenix-errmon.vibeyard.tools' /opt/discord-phoenix/usr/bin/discord-phoenix  # 0
grep -a -c 'unresolved.invalid.invalid.xx' /opt/discord-phoenix/usr/bin/discord-phoenix  # 1
grep -a -c 'o64374.ingest.us.sentry.io' /opt/discord-phoenix/usr/bin/discord-phoenix     # 0

# Local stores after the next start
sqlite3 -readonly ~/.local/share/discord-phoenix/store/*/cache.sqlite 'select count(*) from analytics;'  # 0
find ~/.local/share/discord-phoenix/crashes/sentry-queue -type f | wc -l                                # 2

# Journal: app targets only; no decoder/voice spam
journalctl --since -10min -o cat | grep -cE 'cros_codecs|golive_diag|libdiscord_voice'
```

## Caveats

- The running client (started 15:06) uses the package 37 loader and launcher:
  the loaded `/opt` binary is already patched for Sentry and errmon, and
  `RUST_LOG` is active, but the package 38 file-log redirect waits for the
  next launch. The current session's `libdiscord.log` keeps growing. The
  system pacman package is still 29; `/opt` is patched in place and package
  38 carries the same patch.
- The errmon client credential remains embedded in the binary. With the host
  dead and blocked it cannot be used; treat the binary as exposing it if it
  is ever shared.
- The 16 old crash envelopes are pruned to two at the next start. The
  historical log files (about 42 MB of rotated files, 20 MB on disk with
  compression, plus the current files) remain until they are deleted
  manually.
- `perf-run.json` and `device_prefs.json` are local only, not telemetry.

## Follow-up at 16:15 — local rows, credential and current writers

- The start-time purge is not enough: the running client re-created one
  `analytics` row and both tracking prefs (`apex_tracked_exposures`,
  `hardware_detected_hash`) after the 15:06 start. The launcher now deletes
  them on every start and installs `BEFORE INSERT` and `BEFORE UPDATE OF v`
  triggers that silently ignore new rows for those keys. The triggers were
  applied to the live DB; both counts read 0. A DB-copy test confirmed an
  ordinary pref still inserts.
- The errmon client credential is now replaced with same-length `x` filler by
  `patch-sentry.py`, alongside the host rewrite. The rebuilt package contains
  the scrubbed 91-character value. The installed `/opt` binary still has the
  old value until the package is reinstalled; the endpoint is already dead
  and blocked.
- The current constant writer is the message-cache WAL, not the app logs.
  `write_bytes` moved 5.2 MB in 45 s while the WAL grew 1.8 → 6.9 MB; the
  log files and the main database stayed static. The old loader (package 37)
  does not have the file-log redirect yet, but the journal filter and the
  quiet call kept the file logs flat in this sample. The WAL is the message
  cache, functional app data; package 40's call-mode store trim only drops
  its page-cache mappings, not the writes.
- Endpoints remain dead: the installed binary has the Sentry DSN and errmon
  host at `unresolved.invalid…`, and `grep` finds no original host.

## Package 42 — cache off the disk

The remaining constant writer was the message-cache WAL and its checkpoints
(about 14 MB/min at 16:53). The launcher now moves the whole SQLite store,
`quiet.log`, `crashes/` and `perf-run.json` to
`/dev/shm/discord-phoenix-$UID` (`0700`) and symlinks them. The journal keeps
errors and jitter warnings; `device_prefs.json` and the login files stay on
disk. The settings heartbeat still rewrites `device_prefs.json` about every
six seconds during a call (14 KB, about 56 KiB/min); it is local session
state, and the HTTP gate drops the matching analytics upload. See
`DESKTOP_DISK_2026-11-28.md`.

Package 43 also seeds the local voice-channel hoisting override in
`device_prefs.json` and keeps that file owner-only; the value contains no
telemetry.

## Package 44 — crash reporter result

The launcher set `CRASH_REPORTS=off`, but the app still started its
`Discord Phoenix Crash Handler` child. Package 45 removes the ignored switch.
The handler is app-native; the upload endpoints and the local queued
envelopes remain disabled by the Sentry and errmon patches. Disabling the
handler itself needs a client patch.

## Package 46 — spawn block

The app ignored the environment switch, so package 46 blocks only the
`Discord Phoenix Crash Handler` argv in `posix_spawnp` and `execvp`. The
helper process and its deferred queue no longer start; media and tool children
still spawn normally. The Sentry DSN and errmon endpoint stay scrubbed.

## Package 57 — parity with the original lists

The desktop host and API filters were checked against both the original
Sleepy blocklist (`DiscordBlocklistRules.kt`) and the Android
`blocklist.py`. Every original host is covered, including the PayPal
conversion and FraudNet hosts, Qualtrics, the Mux/Litix beacon, AppsFlyer,
Adjust, Braintree and the analytics SDKs. The API list now covers the Spotify
token, activity statistics, surveys, ads, debug temporal, game shop,
wishlist, perks, rewards and the checkout spellings. The Android list also
adds Google Tag Manager, DoubleClick and Google Syndication.

`patch-sentry.py` now patches `phoenix-external-reports.vibeyard.tools` as
well as the Sentry DSN and errmon endpoint. The package binary contains the
unresolvable replacement in both copies; the HTTP gate also drops the errmon and external-reports hosts. The other
vendor hosts stay reachable for login and updates. The installed `/opt` binary keeps the
original literal until pkgrel 57 is installed system-wide, but the running
filter blocks it.

The launcher clears `crashes/sentry-queue` on every start; queued envelopes
are telemetry even though the DSN is dead. `allowBadgeTracking` now defaults
off in the loader, matching `quietctl.py`; `/science` events are cleared
unless the setting is turned on.

The Android audit still reports seven RN Sentry bridge call sites. They reach
the disabled Sentry module; the JS DSN is nulled, the native providers are
removed and the bridge's init, breadcrumb and envelope methods are no-ops.
No live endpoint remains. The final staged APK is `shopboost7`
(`97b69653…`); the host library contains the external-reports replacement and
no Sentry native library is packaged.
