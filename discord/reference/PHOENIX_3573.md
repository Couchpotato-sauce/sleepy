# Discord 357.3 Alpha (357203) — Phoenix build notes

This is the migration record for **Discord 357.3 Alpha (357203)**. The feature
set, signing procedure and patch behaviour are inherited from
[`PHOENIX_3570.md`](PHOENIX_3570.md); this file records what moved. No device
pass was run for this build (no adb).

## Upstream pin

phoenix-unlock is still pinned to `f6d8498bc61867fa4e8672f9a71d4339eccfe9f0`.
It located the new host library structurally and did not need a new commit:

| Target | 357200 | 357203 |
| --- | --- | --- |
| access evaluator | `0x2b14ce0` | `0x2ef1ac8` |
| `is_staff` | `0x1d4db5c` | `0x20ba73c` |
| plugin host build id | `d466816d18add3a85ababe9b30718e0b0adb1875` | `535834384a9f795b8b1db8415703b66d4671ca1c` |
| gateway registry | `0x6014920` | `0x676d090` |

The unlock stage merged the same five splits (base, arm64_v8a, en, hdpi,
xxhdpi), forced PhoenixLaunch, and bundled Quiet Phoenix 2.1.0
(`libplg.js.so`, 22,758 bytes).

## Hermes re-map

The 357.3 bundle is HBC v98 and 46,780,928 bytes before patching
(sha256 `3bbd9870e7e756a205a60c7b01a266d55e0b9ae9716491b4109b19f477869bf3`).
The 357.0 before-images are not valid, so the whole target set was re-mapped
from the pristine 357200 bundle:

- `remap_hermes.py`: unique-name and bytecode anchors.
- `remap_by_module.py`: 126 targets recorded through 67 module paths; the
  structure pass left 2 duplicated `OrbsPriceTag` rows unresolved.
- `merge_remap.py --conflict name --write`: 183 targets, 124 agreed,
  59 name-only, **0 conflicts, 0 unresolved**.

`verify-stubs.py` passes **392/392 core** and **5/5 optional** targets in the
built 357.3 APK. The contact-sync CTA is deliberately not stubbed. Eight
sleepy targets are deliberately absent from the tables because their bodies are
shared with unrelated functions or the mapped id is ambiguous:
`closeSocialLayerStorefrontGiftModal`, `closePasskeyUpsellPromoSheet`,
`BadgesCoachmarkRiveWithBoundary`, `AuthorizeFormSeparator`, both mismatched
`usePredicate` rows, `getIsEligibleForQuests`, and `getICYMIEnabled`.

## Native host library

`patches/phoenix.py` was re-derived against the 111,701,832-byte 357.3 host
library. The telemetry flag is still at `[client + 0x5cc]`.

| Patch | Address | Bytes (before → after) |
| --- | --- | --- |
| telemetry flag at construction | `0x2228390` | `6a321739` → `7f321739` |
| `client_telemetry` disabled gate | `0x2225284` | `09020036` → `10000014` |
| `__android_log_write` PLT | `0x65cf6b0` | `d0240090112242f9` → `00008052c0035fd6` |

Host strings rewritten in place (same-length replacements):

| Host | Offset | Replacement |
| --- | --- | --- |
| `phoenix-external-reports.vibeyard.tools` | `0x345da8`, `0x54b32b` | `phoenix-external-reports.invalid.invali` |
| `app.adjust.com` | `0x102d96` | `invalid.invali` |
| `api.spotify.com` | `0x353cf7` | `invalid.invalid` |

The optional OTA kill-switch patch has **not** been re-derived for 357.3. Do not
set `PHOENIX_ENABLE_OTA=1` for this build; the old `0x550061c` anchor belongs to
356207 and would fail the byte check.

## Smali / Java patches

357.3 changed the R8 names of the OkHttp model classes and of several Sentry
targets. The suite now uses:

- Responses `j90/o0`, protocol `j90/h0`, requests `j90/i0`, URLs `j90/y`,
  headers `j90/x`, and chain `o90/e` (request field `w`).
- The stats interceptor is `ke/e`; its method takes the Chain interface
  (`j90/z`), so the rebuilt body casts the argument to `o90/e` before reading
  the request. The blocklist rebuilt with 22 host + 68 API entries.
- `CrashReporting` moved its event-type parameters: `captureMessage` now takes
  `i`/`h`, and `addBreadcrumb` takes `g`.
- TelemetryRing moved from `com/discord/crash_reporting/u` to `s`; its init
  parameter is `y`.
- The RNSentry breadcrumb lambda takes `io/sentry/x0`.
- The media scope moved to `h80/r1` (SupervisorJobImpl), `h80/d1` (JobImpl),
  `i80/b` (AndroidExceptionPreHandler), `h80/y` (job factory) and `y40/g`
  (CoroutineContext, plus is `g0`).
- The camera-mirror forwarder was renamed `q(JJZ)V`; the patch now finds it by
  the `nativeVideoTileSetMirror` call instead of by name.
- The permanent logcat reader moved into `qd/c.t()J`. The suite locates the
  method by its `/system/bin/logcat` command (no `-d`) and returns 0 from it;
  the caller treats that as an immediate exit and stops after ten tries.
- The contacts helper moved to `nd/h`; it is still located by its
  ContactsContract use. `getContactsMap` returns an empty map and both photo
  helpers return null.

A clean-room decode, patch and build pass reported **0 failures**. The core
stage runs twice: the first pass applies most targets and defers shared-body
stubs, and the second settles them, reporting only the genuinely shared or
ambiguous rows as skips. The optional call-idle patch applies; outgoing typing
suppression remains skipped for the React Native bundle because its string-only
target resolves to 65,704 candidates.

## Phoenix plugin 2.0.1

Quiet Phoenix is now the runtime mod layer, not just a promotion filter. Its
settings page under Settings → Phoenix carries:

- **Silent typing** — rewrites the host library's `/typing` route back and
  forth at runtime. The APK patch writes `/typinX` by default, so the switch can
  restore `/typing`; the plugin checks the current bytes before writing and does
  nothing on a build whose offset does not match. Removing the plugin leaves the
  APK's default in place (silent typing on).
- **Hide games friends are playing** — filters `PRESENCE_UPDATE`, `READY` and
  `GUILD_CREATE` so activity type 0 (Playing) is removed before Phoenix stores
  it.
- **Hide Wishlist and Board tabs**, **Hide message cards**, **Hide app-rating
  prompts**, **Hide the ICYMI feed**, **Hide the jump-to-present button**,
  **Hide call-screen extras**, and **Hide Conjure AI shortcuts** — UI-op
  filters alongside the existing promotion, decoration, Super Reaction,
  divider and typing filters.

The existing promotion, decoration, Super Reaction, divider, and incoming
typing filters remain. Message-card matching is structural (accessibility ids),
not message text.

2.0.1 fixes a regression in 2.0.0: the promo-text filter was also matching
channel rows and channel headers. A channel named `boosts`, `shop` or `gifts`
lost its title while the row itself stayed, and a matching channel header could
lose its title. Channel-list rows (`navigation.channel`,
`navigation.category`), server icons (`navigation.server`) and the channel
header (`dm.header`, `guild.menu`, search and invite) are now exempt from every
match. The message-card matcher is also restricted to explicit
`message.reaction`/`reply`/`embed`/`gift`/`activity` ids instead of matching
the word `card` anywhere.

The plugin settings apply to Phoenix only; the APK's
`DISCORD_SLEEPY_MODS` option applies the equivalent constant stubs to the
React Native fallback.

Some Sleepy mods are not exposed by API v2 (profile gestures, reply mention
defaults, swipe actions) and are not in this plugin. They remain APK-level or
unported.

## Build

Current artifacts after the 2026-11-26 toolkit trim:

- Unsigned: `dist/discord-alpha-357.3-patched-unsigned.apk`
  (`253382a29a55289538f31cedcfd7b04be914c4d0cd00c1ce6b4cccfc9b5d628e`).
- Desktop-signed: `dist/discord-alpha-357.3-patched-aligned-signed.apk`
  (`ed3a1c7336ff3d7f0485d6e4a9ea34841101b3555bf48c237216ff9ca799ad17`).
- Phone-signed: archived as
  `dist/archive/discord-alpha-357.3-patched-phone-signed-2.1.0-superseded.apk`.
  Re-sign `dist/discord-alpha-357.3-patched-aligned-signed.apk` on the phone to
  update the installed copy. The unsigned copy is not page-aligned for native
  libraries.

The earlier 2.1.0 build's hashes are kept in the rebuild section below.

The phone-signed APK was produced with the on-device Sleepy signer. The
installed Sleepy build is 3.15.0 (31510), so the signer APK (31509) could not
be installed as a downgrade. It was rebuilt with versionCode 31511 and signed
with `new-sleepy-release.keystore`; the restore APK was rebuilt as 31512 and
signed the same way. Installing both as updates keeps the same UID and the
AndroidKeyStore signing alias. Sleepy is back on the 3.15.0 code as
`3.15.0.1` (31512).

`verify-stubs.py` exits 0. `telemetry-audit.py` reports seven app-level call
sites into the Sentry RN bridge (`nq`, `es.i`, `f2.d`, `h1.d`, `hp.b`); the Java
`RNSentryModuleImpl` methods they reach are stubbed, so the bridge is inert.

## Device pass

Installed over the existing 357.0 build on the Pixel 10 Pro on 2026-11-25 with
app data preserved:

- `versionCode=357203`, `versionName=357.3 - Alpha`, certificate
  `CN=sleepy, OU=Personal Patch`.
- libplg loaded `plugin quiet-phoenix` (bundle 22,758 bytes) and hooked 89
  gateway events.
- MainActivity resumed with no `FATAL EXCEPTION` in the crash buffer.
- The 2.0.1 chrome fix was verified on the Socialize server: the `boosts`
  channel row shows its title again, and opening it shows the `boosts` header.
- Other plugin switches were exercised only by the existing Quiet Phoenix
  filters; the message-card and profile-tab switches were not individually
  device-tested.
- Sleepy was restored to `3.15.0.3` (31514), the 3.15.0 code.

## Known limits

- The ten React Native body edits remain retired. Their stored before-images do
  not match the 357.3 bundle, and they affect the RN fallback only.
- Sleepy's message-card, swipe-action, reply-mention, profile-tab and cache-bound
  body edits are not ported to the React Native bundle. The Phoenix plugin
  covers the profile-tab and message-card surfaces at the UI layer; the RN
  fallback still shows them.
- The outgoing-typing JavaScript patch remains skipped for the RN bundle; the
  plugin's typing switch hides incoming indicators, and the native route patch
  plus the plugin's silent-typing switch cover Phoenix.
- The Phoenix native telemetry, log and host-string patches are pinned to
  357203; a version bump must re-derive the addresses in `patches/phoenix.py`.
  The plugin's silent-typing route offset (`0xE6E0A`) is pinned the same way;
  it refuses to write unless the bytes at that offset match `/typing` or
  `/typinX`.

## 2026-11-26 rebuild — Quiet Phoenix 2.1.0

The APK was rebuilt with Quiet Phoenix 2.1.0, which ports the Equicord plugins
Phoenix can support. The gateway filters add link cleaning, silenced users,
sticker blocking, message toasts and voice-join messages; the UI pass adds
pending-badge, clan-tag, username-style, Library/Family Center and adopt-tag
matchers. The mapping and the parts that are not portable are in
[`EQUICORD_PORT_2026-11-26.md`](EQUICORD_PORT_2026-11-26.md).

Phoenix Toolkit 1.0.0 is bundled next to it. It ports the portable Valenced,
Revenge, Reseam and desktop plugin-set features: pronouns, read-only ReviewDB, community
badges, deleted-message logging, spoiler and text-replace rules, embed fixes,
DeArrow, translation, raw view, dashless names, blocked-message hiding and
send latency. The full cross-set matrix is in
[`PLUGIN_UNION_2026-11-26.md`](PLUGIN_UNION_2026-11-26.md).

A device pass ran on the Pixel 10 Pro on 2026-11-26. The phone-signed APK
(`ff8a273b689ce9b5af27f896a5ffdc259e9040de435ed6016026d50f43ed8106`) was
installed over the existing `com.discord` with app data preserved
(`firstInstallTime` 2026-10-12 unchanged). Its certificate is
`CN=sleepy, OU=Personal Patch`, SHA-256
`409d4c209f46dc4fca0692cd9f701e797370d8b1a63eba7a34987c0b3e36d8c2`.

`libplg` reported 89 gateway events hooked and a 65,338-byte plugin bundle;
both `phoenix-toolkit` and `quiet-phoenix` loaded, and the launch produced no
`FATAL EXCEPTION`. The composer toggle is split: Gift and Apps have their own
switch, and the voice-message button has a separate switch that is off by
default. The new UI matchers and the toolkit's live network paths were not
individually exercised.

## 2026-11-26 toolkit trim

Phoenix Toolkit 1.1.0 removes the ports of Equicord plugins that the backup has
disabled: pronouns, custom timestamps, send latency, Translate, ReviewDB,
community badges, the deleted-message log with edit history, text replacement,
DeArrow and blocked-message hiding. Spoiler mode, the X/Instagram/TikTok embed
fixer and dashless channel names remain. The bundle is 44,282 bytes;
`verify-stubs.py` still reports **392/392 core** and **5/5 optional** targets.

The unsigned and desktop-signed APKs are rebuilt. The on-device phone key is
required to install over `com.discord`; re-sign
`dist/discord-alpha-357.3-patched-aligned-signed.apk` with Sleepy Signer. The
unsigned copy is not page-aligned for native libraries. The previous
phone-signed APK is archived as
`dist/archive/discord-alpha-357.3-patched-phone-signed-2.1.0-superseded.apk`.
