# Desktop and Android telemetry audit, December 15, 2026

Muse Wonder 1.0 audited the desktop 101605 loader and the Android 360200
patch suite for providers beyond Discord's first-party science endpoints.
This note records the disposition; the raw report is archived outside the
repository.

## Desktop

- **Fixed or covered here:** the stream collector's quadratic reserve;
  Firebase Installations/Remote Config hosts and regression tests for
  the error-reporting proxy, regional Sentry ingest and PayPal logger;
  dirfd-relative crash/perf opens; the launcher exports
  `DISCORD_DESKTOP_CRASH_REPORTS=0` (Phencord #12) by default; and a
  reproducible upgrade gate (`discord/desktop/source/check-upgrade.sh`).
- **Residual, documented rather than silently claimed fixed:** Sentry
  0.49.5 owns a separate reqwest/tokio transport; errmon, Datadog APM,
  updater analytics and Spotify dealer/media-fetch paths do not all
  traverse the single hooked `ReqwestTransport::send`. Their hosts are
  still dropped if they do reach it, but collection and alternate
  transports remain. Experiment evaluation and local analytics rings
  still run; the voice-hoisting assignment is stripped, not every
  assignment. In-process crash dumps and breadcrumbs can still stage
  between a crash and the next maintenance launch.
- **Recommended next anchors:** neutralize Sentry init at the
  `set_clips_sentry_config` caller, stub errmon aggregator flush and
  external-reports hooks entry, and widen the gateway experiment strip
  behind a flat key after a live compatibility check.

## Android

- **Fixed here:** `libapp.so` now rewrites the external-reports host
  alongside the wasm host (offset `0x320748` on 360201); Firebase
  Installations and Remote Config hosts are in the OkHttp blocklist and
  the native sink invoke host table; the manifest regressions are
  asserted by `discord/tools/test_telemetry_strings.py`; and
  `discord/tools/check-upgrade.sh` checks the patched tree and APK.
- **Residual:** Firebase Installations still uses a direct
  `HttpURLConnection` client (`fz/c`), deliberately not rewritten because
  blocking it can break FCM push registration; PlayCore AssetPacks font
  fetching, the extra FrameMetrics/FrameTrace listeners and synchronous
  FrameTrace preference commits remain stock. Unused Sentry/AppsFlyer
  classes remain in the dex because removing them safely needs the
  upstream R8 pipeline.

## Upgrade tests added

- Desktop: `boost_badge` ELF verification, server-menu Server Tag
  stripping tests, HTTP host/path tests, relative crash/perf redirect
  tests, the launcher suite (including the crash-report env check), and
  `check-upgrade.sh` combining fixture, file-bench, unit, launcher and
  Clippy gates.
- Android: 104 quiet-sink tests including real 360201 call/user-sheet
  ids, shared-presenter/camera-zoom slots, delete/revive protection,
  all-toggles-off stateless settings, settings in an active call,
  edit-budget and stale-sibling restoration; plus
  `test_telemetry_strings.py` and `check-upgrade.sh`.
