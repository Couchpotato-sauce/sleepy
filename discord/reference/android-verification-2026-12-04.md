# Android 358.3 tag and cosmetic verification — 2026-12-04

Read-only static review of the shipped APK
`discord/dist/discord-alpha-358.3-patched-unsigned.apk`
(`90c16cdc…`, 263,901,105 bytes, versionCode 358203) and the patch tree. No
phone install and no runtime test.

## Result

The APK identity and the patch logs match the build tree. The final APK is
**not proven to hide server tags and animated profile cosmetics on every
surface**. Several high-severity gaps remain.

## What is evidenced

- The OkHttp URL blocklist is rebuilt and present (`BlockedResponse` in the
  replay smali; 49 hosts + 1 path + 81 API entries in the build log).
- The native sink is installed: `libplg.so` is in the APK and the gateway
  anchor was patched for `arm64-v8a` (build `186f7db58439`).
- Phoenix host hardening applies: telemetry, beaker, external reports,
  Adjust/Spotify hosts, typing route and client telemetry endpoints.
- Five `com.discord.chat.bridge.Message` getters are null-gated by
  `SleepySettingsActivity.nativeCosmeticFlags`: clan tag, clan badge URL,
  clan tag guild id, avatar decoration URL and display-name styles.
- Gateway and UI-sink sources strip `primary_guild`, `server_tag`,
  `guild_tag`, `clan_tag`, avatar decoration, nameplate, profile effect,
  profile frame and display-name-style fields and hide matching UI nodes.

## Remaining gaps

| Severity | Gap |
| --- | --- |
| High | The 358203 build explicitly skips the legacy Hermes stub tables (`core.py:3871-3885`, `patch-core.log`). JS/RN tag and cosmetic components therefore rely on the native sink and the five Message getters. |
| High | HTTP response bodies are not scrubbed; the blocklist only matches URLs and returns a synthetic 204. Non-blocked REST responses can still populate stores. |
| High | `cache.sqlite` and rebuilt local caches are not cleaned by the Android sink. |
| Medium | The Message getter patch covers only five getters; profile popouts, member rows, Friends, search results and profile cards may use other models or surfaces. |
| Medium | The UI sink is heuristic/token/asset based and can miss renamed or non-tokenized surfaces; it also protects some container types. |
| Medium | Runtime gateway-hook success is not proven in-session; a missing anchor or build mismatch degrades to unfiltered traffic by design. |
| Unknown | The embed-title overlap seen in the user's screenshot has no matching patch in the Android tree; system-font substitution is a possible contributor but is not proven. |

## Evidence boundary

APK entry-level hashes were not re-extracted in this pass; containment is
supported by the identical dist/build APK hash, the replay smali tree and the
build logs. Treat the APK as targeted hardening with documented gaps, not as
a blanket guarantee.
