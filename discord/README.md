# Discord Android — patched builds

Reproducible, portable pipeline for de-Googling, de-telemetrizing and
improving a Discord Android APK. Everything runs from this directory: the
toolchain bundles its own JRE and every tool is a self-contained CLI binary or
jar. The Phoenix unlock stage needs `node`, because
[phoenix-unlock](https://github.com/mantikafasi/phoenix-unlock)'s patcher is
JavaScript.

The current target is pinned in [`patches/manifest.json`](patches/manifest.json),
which records the package version, build IDs and obfuscated profiles, so a
Discord bump updates the target metadata instead of scripts, paths and docs. The current
unsigned build (`dist/discord-patched-unsigned.apk` with its `.sha256`
sidecar) is staged with the access gate, external-reports host, build-expiry
bypass, Firebase push-host fix, server-tag and decoration filters, profile
dividers, composer voice controls and `Op::ChildSubset` handling. A previous
phone-signed build is still installed on the Pixel 10 Pro until ADB is
reconnected and the staged APK is signed over `com.discord`. See the
[target note](reference/android-target-2026-12-18.md),
[changelog](CHANGELOG.md), and [build options](OPTIONS.md).

Phoenix is a native Rust client; the React Native client is still bundled. The
privacy, network and call patches edit the Android host app and its shared
OkHttp clients, so they apply to both. React Native UI patches apply to the RN
fallback only; they do not draw Phoenix's screens. Older notes remain as
historical evidence only; the patch suite accepts the current target only.

## Layout

```
discord/
  dist/                  staged unsigned APK (phone-signed copy after on-device signing)
  build/
    android/             current working tree (apk, decompiled, out)
  patches/               the patch suite — the source of truth
    manifest.json        patch metadata and option defaults
    native/              prebuilt native UI/host-call sink (libplg.so)
    native/quiet-src/    native sink source
  options.json           your saved option selection (optional)
  scripts/               the pipeline (unlock → decode → patch → build)
  tools/                 portable toolchain (see below)
  tools/phoenix-unlock/  pinned upstream checkout (downloaded, gitignored)
  reference/             current evidence, audits and legacy material; see reference/README.md
```

## Toolchain

The bundled tools resolve their own paths. Install `node` for phoenix-unlock
and the patch stage's libapp gate patch, a JDK and NDK for the native sink, and
an Android SDK with `zipalign` that supports `-P`. Set `ZIPALIGN` to the
binary's path if `03-build.sh` cannot find it.

| Tool | Purpose |
| --- | --- |
| `jre17/` | bundled Temurin JRE 17 (system JDK `javac` still required for `build-quiet.sh`) |
| `jadx` | dex → readable Java |
| `apktool` | resources + smali decode/rebuild (the patching target) |
| `procyon`, `vineflower`, `cfr` | extra Java decompilers (need a jar from `dex2jar`) |
| `dex2jar` | dex/APK → `.class` jar for the decompilers |
| Android SDK `zipalign` | align the unsigned APK before phone signing |
| `apksigner/` | certificate inspection (`apksigner verify --print-certs`) |
| `ecj` | Eclipse Java compiler — validates regex rules on the real JVM |
| `asc` | portable [droidasc](https://github.com/MG1937/ASC) — whole-APK reference search, runs from a venv in `tools/` |
| `telemetry_audit.py` | every app-level call site into a telemetry sink, across all dex |
| `patches.py` | list, set, and document build options; `edit` is an interactive selector |
| `phoenix-unlock.sh` | fetch the pinned phoenix-unlock checkout and run its Phoenix APK patcher (needs `node`) |
| `node` | host-side JavaScript runtime for unlock and registry scanning |

`tools/verify.sh` smoke-tests the whole set. `source tools/env.sh` puts
`tools/bin` and the bundled JRE on `PATH`.

### Working on a new Discord version

```bash
tools/phoenix-unlock.sh build/android   # splits -> apk/unlocked.apk
tools/telemetry_audit.py <apk>          # what still reaches a telemetry sink
```

`tools/phoenix-unlock.sh` pins the upstream commit in the script. Move that pin
only after a device pass: the host-library anchors are the part that fails when
Discord changes.

The patch suite has no Hermes function stubs on the current target; the native sink and the
length-preserving Sentry DSN edit are the only JS-adjacent changes.

## Choosing options

The patch list and its options live in `patches/manifest.json`. Use the patch
manager to inspect or change them:

```bash
tools/patches.py list       # grouped patch list with defaults
tools/patches.py edit       # interactive selector (space toggles, s saves)
tools/patches.py set EXTERNAL_BROWSER off
tools/patches.py reset      # back to manifest defaults
```

Your choices are written to `options.json`. `02-patch.sh` picks that file up
automatically. A per-build `build/android/options.json`, when present, takes
precedence over `discord/options.json`. `tools/patches.py docs --write`
regenerates [`OPTIONS.md`](OPTIONS.md) from the manifest.

## Native UI filter (Phoenix)

The build no longer ships a JavaScript plugin host. `libplg.so` is a native Rust
library built from `patches/native/quiet-src` with
[`tools/build-quiet.sh`](tools/build-quiet.sh). It reads Phoenix's UI-op wire
format and collapses promotion and upsell nodes — Nitro, Shop, Quests, Orbs,
wishlist, gift promos, boost, billing, trials, storefronts and collectibles.
It hides pending request badges and removes haptic props when you enable
those switches. Batches that touch a call, video, or PiP path skip cosmetic
changes. The sink can still restore a previously hidden view or repair a
shortened child list during the handoff. It also drops
analytics, shop, quest and promotion host calls, and filters message events on
the gateway for ClearURLs, silenced users and blocked stickers. Message notifications stay with Discord's own
notification system and sounds. The Settings overview's `Shop`, `Quests`,
`Nitro`, `Premium`, `Orbs`, `Wishlist`,
`Boost` and `Boosts` rows are hidden; `My Subscriptions` and `Gift Inventory`
stay. Server Boosts, the Boost tab and the Guild Shop surfaces are also hidden.
The native Settings screen's Phoenix row becomes **Sleepy settings**, and that
row opens the activity; the activity is `exported="false"` and has no launcher
icon of its own. The activity is AMOLED black and
writes `quiet.json`; the filters read it at process start. The Interface
section has **Hide server tags**, **Hide profile decorations** and
**Silent typing** switches; all three are on by default. Declutter also
hides profile and account dividers, composer gift and voice-message controls,
and the voice-participant summary through the same switch.
A **Use Google Sans**
switch routes Phoenix's Typeface resolver through Google Sans with
`patches/system-font.py`.


## Building a version

```bash
# 0. merge the splits and apply phoenix-unlock (needs node)
scripts/00-unlock.sh build/android

# 1. decode apk/unlocked.apk into build/android/decompiled/
scripts/01-decode.sh build/android

# 2. build the Rust sink and apply the patch suite
#    The patch suite reads options.json, if present.
tools/build-quiet.sh
scripts/02-patch.sh build/android

# 3. rebuild and align the unsigned APK in build/android/out/
scripts/03-build.sh build/android
```

`01-decode.sh` uses `apk/unlocked.apk` when it exists. Without that file it
falls back to decoding and merging the raw splits, which is useful for
inspecting a build before the unlock stage.

`00-unlock.sh` runs with `PHOENIX_PLUGINS=` in this build, so no QuickJS plugin
host or plugin bundle is added. The native `libplg.so` from
`patches/native/quiet-src` is built for `aarch64-linux-android` with
[`tools/build-quiet.sh`](tools/build-quiet.sh) and packaged instead. See the
[branch audit](reference/android-branch-audit-2026-12-09.md).

`core.py` neutralizes the React Native Hermes OTA bundle: it renames the
bundle preference key and points the Hermes OTA host at a reserved `.invalid`
domain. There is no enable option for that pin. Phoenix's separate Vibeyard
OTA manifest host is behind Cloudflare Access, so a stock client still needs a
Vibeyard staff token before that server serves a manifest or build override.

Every script is idempotent and prints `[OK]` / `[SKIP]` / `[FAIL]` per
target, so a Discord version bump tells you exactly which hook moved.

Stage `build/android/out/discord-patched-unsigned.apk` in `dist/` for handoff. With the phone
connected, run [`tools/install-phone.sh`](tools/install-phone.sh) with the
unsigned APK path and a matching `NAME` for the phone-signed copy. It checks
`CN=sleepy` and installs over `com.discord`. The build itself never signs or
invokes `adb`; see the [target note](reference/android-target-2026-12-18.md).

## Sizes and tests

These figures are from the current target tree:

| Artifact | Result |
| --- | ---: |
| Staged unsigned APK | 238,004,407 bytes (227.0 MiB) |
| Native sink template `libplg.so` | 566,336 bytes |
| Packaged sink `libplg.so` | 566,336 bytes |
| Sink host tests | 146 quiet + 6 hook tests pass |

The cache is keyed to the decoded tree by `tools/tree_manifest.py`; `libplg.so`
and `build/` are outside the key.

## The patch suite

| Script | What it does |
| --- | --- |
| `core.py` | manifest cleanup, Sentry, Analytics, NetStats, log noise, privacy cuts, OTA bundle pin, dead startup work |
| `blocklist.py` | rebuilds the shared OkHttp interceptor: host and API-path request blocklist |
| `phoenix.py` | points the Phoenix host library's external-reports host at an unreachable name |
| `keychain.py` | keeps the secure-storage data key stable across AndroidKeyStore resets |
| `libapp-gate.py` | skips the inline Phoenix access grant in `libapp.so` using the target manifest; the staff check stays stock |
| `build-expiry.py` | writes the target `libapp.so` expiry state return using the target manifest |
| `native-sink.py` | renames the host's `DT_NEEDED` entry and installs `libplg.so`; no `libplg.js.so` |
| `settings.py` | compiles the Sleepy settings activity into the next free `classesN.dex` and the manifest |
| `system-font.py` | routes Phoenix's native `Typeface` lookup through the Sleepy system-font helper |

The only option is opening links in the system browser. See
[`OPTIONS.md`](OPTIONS.md) or run `tools/patches.py list`.

## Verifying a build

```bash
tools/check-no-js.sh dist/discord-patched-unsigned.apk
```

Check `com.discord`, the target `versionCode` from `patches/manifest.json`, and `arm64-v8a` with `aapt2 dump badging`. The staged unsigned APK has no certificate. After Sleepy Signer runs on the phone, use `apksigner verify --print-certs` on the phone-signed copy; expect `CN=sleepy`. For the upstream, unmodified base and splits, expect `CN=Jason Citron, O=Hammer and Chisel`.


## Known limits

- JavaScript bundle edits are skipped on the current target; the native sink covers the
  visible promo, shop, quest, Orb, wishlist and pending-badge surfaces. If
  Phoenix falls back to its bundled React Native UI, those edits are absent.
- The native UI filter is a heuristic. It matches accessibility ids, labels,
  short visible text and icon names, not entitlements or network paths, so a
  promotion node with a new id is left alone. The matcher also splits
  CamelCase and underscore ids so whole tokens such as `Orbs`, `Upsell`,
  `Promo` and `Nitro` are hidden without matching ordinary rows; `check-upgrade.sh`
  asserts the native `Message` tag accessors stay gated by `nativeCosmeticFlags`. The [call-switch checks](reference/android-call-switch-drawer-2026-12-14.md#check-the-handoff-on-the-phone)
  still need a device pass.
- The media scope is stock. The legacy media-scope, EGL-stats and camera-stat
  edits are removed.
- The Phoenix native host patch matches the external-reports string;
  `patches/phoenix.py` fails the build if the string moved.
- `core.py` pins the OTA bundle preference key and host; there is no enable
  option.
- Discord ships an R8-obfuscated dex for internal classes. A patch that named
  a class directly is located by a method descriptor or a string; a target
  that was removed is reported as retired or skipped instead of failing the
  build.
- Discord's debug log screen renders an in-memory JavaScript buffer. Native
  telemetry, breadcrumbs and NetStats are killed at the source; a generic
  app-level debug line can only be removed by patching the JavaScript that
  emits it.
- The network blocklist covers the shared Java OkHttp interceptor. Phoenix's
  native Rust HTTP path is not covered; the known reporting, Adjust and
  Spotify hosts are rewritten at the string level, but other native requests
  are not filtered.
- The OTA manifest host (`project-phoenix.vibeyard.tools`) is behind
  Cloudflare Access. The local bundle pin does not grant Vibeyard access;
  without a staff token the server serves no manifest or build override.
- The Equicord port is partial. Link cleaning covers message links only; the
  silence and sticker filters run on message create and update events; voice-join
  messages are one-to-one DM features. Notifications and their sounds stay
  with Discord. Voice rejoin, scheduled messages, voice transcription and
  embed fixes have no Phoenix equivalent.
- The pending-badge, clan-tag, username-style, Library/Family Center and
  adopt-tag matchers use accessibility ids captured on earlier builds and
  checked against the current target; a matcher that
  does not fire is inert, not a crash. The profile-tag check passed on device;
  the remaining visual and tap checks are pending.
- Phoenix Toolkit was removed with the QuickJS host. Valenced and Revenge
  plugins target their own APIs and have no equivalent in this build. Themes,
  chat bubbles, native voice effects, file uploaders, multi-account switching,
  image editors and other native plugins have no equivalent.
- You can update only a `com.discord` install signed by the same phone key.
  If the certificates differ, stop. Do not uninstall Discord or clear its
  data; that would remove the login and AndroidKeyStore key.

## No JavaScript runtime

The sink is Rust in `libplg.so`; the APK contains no `libplg.js.so`, QuickJS
host or Sleepy `.js` plugin. Discord's own React Native fallback remains in
the stock APK. Verify a build with `tools/check-no-js.sh <apk>`.

## Documentation

Write for the reader, not for the author.

- [`SOURCE.md`](SOURCE.md) lists the source, external material and build steps.
- [`CHANGELOG.md`](CHANGELOG.md) follows
  [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). One line per change,
  grouped under `Added`, `Changed`, `Deprecated`, `Removed`, `Fixed`, and
  `Security`. State what changed, not how it was found.
- [`OPTIONS.md`](OPTIONS.md) describes each build option as a setting: what it
  does, whether it is on by default, and what to watch for.
- Everything in this file and `OPTIONS.md` follows the
  [Google developer documentation style guide](https://developers.google.com/style):
  second person, present tense, active voice, sentence case.
- Analysis, measurements and dead ends belong in `reference/`, not in the
  changelog. Link to them.

A changelog entry answers "what is different in this build?" in one line. If it
needs a paragraph, it belongs in `reference/`.
