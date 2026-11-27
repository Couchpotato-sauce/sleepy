# Discord 357.0 Alpha (357200) — Phoenix build notes

This is the migration record for **Discord 357.0 Alpha (357200)**. The feature
set, signing procedure and patch behaviour are inherited from
[`PHOENIX_3567.md`](PHOENIX_3567.md); this file records what moved.

## Upstream pin

phoenix-unlock is still pinned to `f6d8498bc61867fa4e8672f9a71d4339eccfe9f0`.
It located the new host library structurally and did not need a new commit:

| Target | 356207 | 357200 |
| --- | --- | --- |
| access evaluator | `0x2aaf94c` | `0x2b14ce0` |
| `is_staff` | `0x1cfca90` | `0x1d4db5c` |
| plugin host build id | — | `d466816d18add3a85ababe9b30718e0b0adb1875` |
| gateway registry | — | `0x6014920` |

The unlock stage merged the same five splits (base, arm64_v8a, en, hdpi,
xxhdpi), forced PhoenixLaunch, and bundled Quiet Phoenix 1.7.2.

## Hermes re-map

The 357.0 bundle is HBC v98 and 46,579,252 bytes before patching (356.7 was
50,122,680). The 356.7 before-images are not valid, so the whole target set was
re-mapped from the pristine 356207 bundle:

- `remap_hermes.py`: unique-name and bytecode anchors.
- `remap_by_module.py`: 130 targets resolved through 70 module paths.
- `merge_remap.py --conflict name --write`: 183 targets, 130 agreed,
  53 name-only, **0 conflicts, 0 unresolved**.

`verify-stubs.py` passes **183/183 core** and **5/5 optional** targets in the
built 357.0 APK. The contact-sync CTA is deliberately not stubbed.

## Native host library

`patches/phoenix.py` was re-derived against the 99 MB 357.0 host library. The
telemetry flag is still at `[client + 0x5cc]`.

| Patch | Address | Bytes (before → after) |
| --- | --- | --- |
| telemetry flag at construction | `0x1eb3f74` | `6a321739` → `7f321739` |
| `client_telemetry` disabled gate | `0x1eb0e68` | `09020036` → `10000014` |
| `__android_log_write` PLT | `0x5e92a00` | `702100f0113240f9` → `00008052c0035fd6` |

Host strings rewritten in place (same-length replacements):

| Host | Offset | Replacement |
| --- | --- | --- |
| `phoenix-external-reports.vibeyard.tools` | `0x300f20`, `0x4fffca` | `phoenix-external-reports.invalid.invali` |
| `app.adjust.com` | `0xec9d0` | `invalid.invali` |
| `api.spotify.com` | `0x30eb5f` | `invalid.invalid` |

The optional OTA kill-switch patch has **not** been re-derived for 357.0. Do not
set `PHOENIX_ENABLE_OTA=1` for this build; the old `0x550061c` anchor belongs to
356207 and would fail the byte check.

## Smali / Java patches

The R8 names used by the OkHttp blocklist are unchanged in 357.0 (`ie/e`,
`g90/*`, `m90/e`), so `blocklist.py` rebuilt the interceptor without a profile
change. The rest of the suite reported **64 OK, 0 FAIL**, including:

- media-scope SupervisorJob and exception pre-handler;
- camera preview mirror off;
- right-edge back helper in `MainActivity.dispatchTouchEvent`;
- FGS eligibility and Sentry removal;
- incoming-call image fetch off the UI thread.

## Optional patches

The safe optional JS patches applied: static stickers, higher stream and video
upload tiers, masked-link bypass, blocked messages, list dividers. Outgoing
typing suppression and DM call-idle remain skipped because their string-only
targets are too broad. Quiet Phoenix keeps the six in-app switches, the
Add Friends protection and the profile decoration/badge filter.

## Build

- Unsigned: `build/357200/out/discord-alpha-357.0-patched-unsigned.apk`
  (`61a81da5eb13aecc21ed1fe5799f34974ec115d5b8e1d005017eea00abb852ea`).
- Desktop-signed: `dist/discord-alpha-357.0-patched-aligned-signed.apk`
  (`9c2bbddb9c21b5070f9b1817db051e0a7bbde425b3669f46545f97fb6cdab77a`).
- Phone-signed: `dist/discord-alpha-357.0-patched-phone-signed.apk`
  (`83205ebe0de8c0dddc3399b451764f9aa3bb14d64f93d0118214fd3131cb2225`).

The maintenance pair for this cycle:

| File | Version code | Use |
| --- | --- | --- |
| `sleepy-signer-3.15.9.apk` | 31509 | sign the APK with the phone key |
| `sleepy-restore-3.15.0-31510.apk` | 31510 | restore the original Sleepy code |

## Device pass

Installed over the existing 356.7 build on the Pixel 10 Pro on 2026-11-23 with
app data preserved:

- `versionCode=357200`, `versionName=357.0 - Alpha`, certificate
  `CN=sleepy, OU=Personal Patch`.
- libplg loaded `plugin quiet-phoenix` (bundle 14,784 bytes); Quiet Phoenix
  1.7.2 showed its six switches.
- Settings had no **Billing Settings** header and no Shop, Quests, Nitro, Orbs,
  Wishlist, Premium or Gift label.
- The Friends screen kept its **Add Friends** controls, and the Add Friends page
  opened from it. A DM loaded 3 message rows and a composer.
- No `FATAL EXCEPTION` or `VerifyError` after launch.
- Sleepy was restored to 3.15.0 (31510).
- The camera unmirror and right-edge helper are in the APK; the right-edge
  helper was not re-exercised in this pass, and the camera was not tested in a
  video call.
