# Android telemetry audit, December 15, 2026

Muse Wonder 1.0 audited the 360200 patch suite and found the `libapp.so`
external-reports host and live Firebase Installations/datatransport
components. The raw report is archived outside the repository.

- **Handled on 360201:** `phoenix.py` rewrites the external-reports host in
  `libapp.so` as well as the wasm host; on 360205 the Firebase Installations
  and Remote Config hosts were removed from both blocklists so FCM token
  registration works, while Firebase analytics hosts stay blocked; the old EmojiCompat Google Fonts
  observer is no-op'd; `FrameTimingsObserver.frameMetricsListener$lambda$0`
  is no-op'd while the multiplexed `pf/b` `Lnn/d` branch stays stock; dead
  matcher rules and the direct `serde` dependency are removed; and
  `tools/test_telemetry_strings.py` plus `tools/check-upgrade.sh` assert
  the binary strings, blocklist hosts, manifest invariants and shape gates
  for the `mg/i`/`mg/e` video race and `q3.smali` ProductionWrite commits.
- **Deliberately left:** Firebase Installations' direct
  `HttpURLConnection` client (`fz/c`) is not rewritten because blocking
  it can break FCM push registration; keep the host rules as defense in
  depth. PlayCore AssetPacks font fetching, Leyline `x7` FrameMetrics and
  the three `q3.smali` ProductionWrite synchronous commits still run (the
  `FrameTrace` branch has no prefs commit calls); Sentry and AppsFlyer
  classes remain in the dex because removing them without the upstream R8
  pipeline risks verifier failures.
- **Residual Muse audit:** an archived residual report outside the repository
  records the five open freeze/telemetry items, the applied stripped-media
  snapshot and bounded overflow resync fixes, and the dependency/import
  sweep; see the [360201 note](android-360201-2026-12-15.md).
- **Upgrade coverage:** `discord/tools/check-upgrade.sh` fails on any
  `[FAIL]` log line, missing named `[OK]` features, a live external
  reports host, missing Firebase blocklist hosts, or manifest/shape
  regression.
