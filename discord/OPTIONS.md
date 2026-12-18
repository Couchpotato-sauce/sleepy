# Options

This is the option list for the current Android target (`com.discord`).

Change an option with the patch manager. It writes `options.json`; the next `scripts/02-patch.sh` run applies it:

```bash
tools/patches.py edit                 # interactive list
tools/patches.py set EXTERNAL_BROWSER off
scripts/02-patch.sh build/android
scripts/03-build.sh  build/android
```

`tools/patches.py list` prints the same list without the detail.
Core patches are always enabled; if a target moved, the patch log
reports a skip instead of guessing.

A per-build `build/android/options.json`, when present, takes
precedence over `discord/options.json`.

## Quick reference

### Interface

What the app shows and how it opens links.

| Patch | Default | Current | Risk | Option |
| --- | --- | --- | --- | --- |
| Open links in your browser | On | Off | safe | `EXTERNAL_BROWSER` |

## Core patches

These are always applied.

- **Remove crash reporting** (safe). Sentry's Java and JavaScript SDKs are disabled, every DSN is blanked, and the native crash-reporting libraries are removed.
- **Remove telemetry and analytics** (safe). Analytics events, metrics, jank reports, NetStats, watchdog traces, and the telemetry ring are stubbed.
- **Turn off Phoenix telemetry and native logs** (safe). The Phoenix host library's external-reports endpoint is rewritten to an unreachable name, and the native sink replaces the plugin host.
- **Disable ad and attribution SDKs** (safe). AppsFlyer, Google Analytics, Firebase Analytics, Install Referrer, and the advertising ID are disabled.
- **Close privacy side channels** (safe). No address-book read, no installed-app enumeration, no exported Discord RPC service, and dead permissions removed.
- **Block tracking and storefront endpoints** (safe). A rebuilt OkHttp interceptor answers analytics, storefront, quest, promotion, and Spotify requests with a local 204.
- **Keep the patched JavaScript bundle** (safe). Discord cannot replace the patched Hermes bundle with an over-the-air download.
- **Remove Shop, Quests, Orbs, and Nitro surfaces** (safe). Storefront and engagement screens are hidden or nulled, and their entry points stop rendering.
- **Remove the Spotify integration** (safe). Spotify calls and track rendering are blocked; a friend's already-cached activity row can still appear.
- **Reduce startup and background work** (safe). Debug logging, logcat capture, resource monitors, and dead startup loads are removed.
- **Keep expired builds running** (safe). Discord's build-expiry state function returns the not-expiring tag, so the client keeps running after 14 days.

## Option details

### Interface

#### Open links in your browser

`EXTERNAL_BROWSER` · default **on** · currently **off** · safe

Web links open in your default browser instead of Discord's in-app tab.

Discord already ships the external-browser path. Nothing new runs; the app does not select the in-app tab.
