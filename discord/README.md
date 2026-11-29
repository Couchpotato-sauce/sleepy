# Discord Android — patched builds

Reproducible, portable pipeline for de-Googling, de-telemetrising and
improving a Discord Android APK. Everything runs from this directory: the
toolchain bundles its own JRE and every tool is a self-contained CLI binary or
jar. The Phoenix unlock stage needs `node`, because
[phoenix-unlock](https://github.com/mantikafasi/phoenix-unlock)'s patcher is
JavaScript.

Current build: **Discord 357.6 Alpha (357206)**, release 357.6.0-2. It runs Discord's Phoenix
native client, unlocked with phoenix-unlock. See [`CHANGELOG.md`](CHANGELOG.md)
for what changed and [`OPTIONS.md`](OPTIONS.md) for the build options.

Phoenix is a native Rust client; the React Native client is still bundled. The
privacy, network and call patches edit the Android host app and its shared
OkHttp clients, so they apply to both. React Native UI patches apply to the RN
fallback only; they do not draw Phoenix's screens. See
[`reference/PHOENIX_3575.md`](reference/PHOENIX_3575.md). The 357.4, 357.0 and
356.7 notes remain in [`reference/PHOENIX_3574.md`](reference/PHOENIX_3574.md),
[`reference/PHOENIX_3570.md`](reference/PHOENIX_3570.md) and
[`reference/PHOENIX_3567.md`](reference/PHOENIX_3567.md).

## Layout

```
discord/
  dist/                  built, signed APKs (archive/ holds older versions)
  build/
    signing.keystore     the key every build is signed with
    357206/              per-version working tree (apk, decompiled, out)
  patches/               the patch suite — the source of truth
    manifest.json        patch metadata and option defaults
    hasm/                before/after images for Hermes body edits
    native/              prebuilt native UI/host-call sink (libplg.so)
  desktop/               Phoenix 2233 native loader, optional layer and package
  tools/phoenix-unlock/plugin/quiet/  native sink source
  options.json           your saved option selection (optional)
  scripts/               the pipeline (unlock → decode → patch → build)
  tools/                 portable toolchain (see below)
  tools/phoenix-unlock/  pinned upstream checkout (downloaded, gitignored)
  reference/             logs and legacy material, not needed to build
```

## Toolchain

All tools live in `tools/` and resolve their own paths, so this tree can be
moved anywhere. `node` is the one system package; it is used only by the
unlock stage.

| Tool | Purpose |
| --- | --- |
| `jre17/` | bundled Temurin JRE 17 (no system Java needed) |
| `jadx` | dex → readable Java |
| `apktool` | resources + smali decode/rebuild (the patching target) |
| `procyon`, `vineflower`, `cfr` | extra Java decompilers (need a jar from `dex2jar`) |
| `dex2jar` | dex/APK → `.class` jar for the decompilers |
| `uber-apk-signer` | zipalign + APK Signature v2/v3 |
| `apksigner/` | certificate inspection (`apksigner verify --print-certs`) |
| `ecj` | Eclipse Java compiler — validates regex rules on the real JVM |
| `hermes-decomp` | Hermes bytecode (HBC) disassembler/decompiler/patcher |
| `hermes-test/` | executes candidate bytecode stubs in a real Hermes VM |
| `asc` | portable [droidasc](https://github.com/MG1937/ASC) — whole-APK reference search, runs from a venv in `tools/` |
| `telemetry-audit.py` | every app-level call site into a telemetry sink, across all dex |
| `remap_hermes.py` | re-map the Hermes target IDs in `patches/core.py` for a new bundle |
| `verify-stubs.py` | check the stubs landed, in the *built APK* rather than in the patcher's report |
| `patches.py` | list, set, and document build options; `edit` is an interactive selector |
| `phoenix-unlock.sh` | fetch the pinned phoenix-unlock checkout and run its Phoenix APK patcher (needs `node`) |
| `node` | JavaScript runtime; used only by the unlock stage |

`tools/verify.sh` smoke-tests the whole set. `source tools/env.sh` puts
`tools/bin` and the bundled JRE on `PATH`.

### Working on a new Discord version

```bash
tools/phoenix-unlock.sh build/<ver>     # splits -> apk/unlocked.apk
tools/remap_hermes.py <old>.bundle <new>.bundle --emit-json /tmp/remap_name.json
tools/remap_by_module.py extract <old>.bundle --out /tmp/map.json
tools/remap_by_module.py apply <new>.bundle --map /tmp/map.json \
    --out /tmp/remap_struct.json
tools/merge_remap.py --names /tmp/remap_name.json \
    --struct /tmp/remap_struct.json --conflict name --write
tools/telemetry-audit.py <apk>          # what still reaches a telemetry sink
tools/verify-stubs.py <built>.apk       # gate: exit code is the failure count
```

`tools/phoenix-unlock.sh` pins the upstream commit in the script. Move that pin
only after a device pass: the host-library anchors are the part that fails when
Discord changes.

`remap_hermes.py` wants the **pristine** old bundle, not the patched tree —
by the time a version bump happens the old bodies are already stubs in the
copy, so there is nothing left to compare against.

Hermes function IDs are per-bundle, so every release shifts all of them and
the whole `TARGETS` set stops matching at once. The remapper resolves them by
name where the name is unique, then by id position against the bundles'
shared unique-name anchors, then by bytecode similarity inside the implied id
window.

`hermes-decomp` deserves a note: it supports HBC v40–v99 (this build's JS
bundle is v98) and is the only tool found that can both read **and**
rewrite that bytecode. Its `patch-function` path is verified working on
v98; `inject-stub` reports success but does not actually change the body,
and its `decompile` writes a multi-hundred-MB `*.hdcache` sidecar next to
the bundle, which the patch suite deletes before packaging. It rewrites a
function *body* only — it does not grow the register file or inline-cache
region in the function header — so the stubs are kept within the original
footprint, and the promise-shaped one is executed in a real Hermes VM first
(`tools/hermes-test/`).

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
automatically. A per-build `build/<version>/options.json`, when present, takes
precedence over `discord/options.json`. `tools/patches.py docs --write`
regenerates [`OPTIONS.md`](OPTIONS.md) from the manifest.

## Native UI filter (Phoenix)

The build no longer ships a JavaScript plugin host. `libplg.so` is a native Rust
library built from `patches/native/quiet-src` with
[`tools/build-quiet.sh`](tools/build-quiet.sh). It reads Phoenix's UI-op wire
format and collapses promotion and upsell nodes — Nitro, Shop, Quests, Orbs,
wishlist, gift promos, boost, billing, trials, storefronts and collectibles —
to zero layout size, hides the pending request badges, and removes haptic props
when the switch is on. It also drops analytics, shop, quest and promotion host
calls, and filters message events on the gateway for ClearURLs, silenced users
and blocked stickers. Message notifications stay with Discord's own
notification system and sounds. The Settings overview's `Shop`, `Quests`,
`Nitro`, `Premium`, `Orbs`, `Wishlist`,
`Boost` and `Boosts` rows are hidden; `My Subscriptions` and `Gift Inventory`
stay. Server Boosts, the Boost tab and the Guild Shop surfaces are also hidden.
The native Settings screen's Phoenix row becomes **Sleepy settings**, and the
launcher entry still opens the same activity. The activity is AMOLED black and
writes `quiet.json`; the filters read it at process start. The Interface
section also has server-tag, profile-decoration and silent-typing switches.
A **Use Google Sans**
switch routes Phoenix's Typeface resolver through Google Sans with
`patches/system-font.py`. See [`reference/PHOENIX_3574.md`](reference/PHOENIX_3574.md).

## Desktop Phoenix (desktop build)

Desktop Phoenix runs the same native filters without any JavaScript runtime. The
installed client is Discord Phoenix **0.1.0.2334**; the old 2233 package is
removed.

| Path | What |
| --- | --- |
| `~/.local/bin/discord-phoenix` | current launcher with `--secrets file` |
| `~/.local/lib/discord-phoenix/libphoenix.so` | native access gate, gateway and HTTP hooks |
| `~/.local/share/discord-phoenix/` | login, store and cache on disk |
| `~/.config/discord-phoenix/quiet.json` | filter and paint settings, live-reloaded |

There are no `.js` plugins. The loader hooks the access gate, all 175 gateway
handlers and the HTTP send/poll transport; its filters cover Declutter, NoTrack,
ClearURLs, the embed fixer, SilentTyping, the Equicord extras and FakeNitro's Go
Live quality bypass. It also hooks GPUI's `Div::id` and removes the Nitro, Shop,
Quests and Family Center rows from layout, so no blank space remains. The
paint-layer source remains optional and is not installed.

A native **Sleepy** tab is injected into User Settings page 24. Its switches
write `quiet.json`; no webview, local server or JavaScript runtime is added.

The settings are deliberately small: `declutter.promoRows`, `declutter.quests`,
`declutter.orbs`, `declutter.promotions`, `declutter.shop`,
`declutter.boostInfo`, `declutter.serverBoost`, `declutter.serverShop`,
`declutter.serverTags`, `declutter.profileDecorations`, `declutter.staffTag`,
`notrack.disableAnalytics`, `systemFont`, `clearUrls`, `silentTyping`,
`extras.*`, `fakenitro.streamQualityBypass`, and `visualHide`. Use
`discord-phoenix-quiet list` / `set` / `toggle`; the filters reload live and the
launcher-only keys apply on the next start. Never add an option that needs a
bundled runtime or extra process.

Linux manages desktop page reclaim and swap. The loader returns free allocator
pages after startup scans but does not force pageout or discard the client's
live file mappings. See the [desktop memory and safety audit](reference/DESKTOP_SAFETY_2026-11-29.md).

The launcher keeps its login, store and cache on disk under
`~/.local/share/discord-phoenix`, so the message-cache WAL and checkpoints
write to disk and do not use tmpfs. The loader discards `perf-run.json`; the
settings heartbeat writes `device_prefs.json` about 56 KiB/min during a call. The launcher enables the six Performance settings
once and keeps login and settings files `0600`. The loader forces
`channel_hoisting=false` in READY and settings updates. The loader log is
discarded to `/dev/null`; set `SLEEPY_LOG_PATH` to a file when debugging. The loader drops
the hidden mana-html scrollbar declaration so menu scrollbars keep their
default visibility. The launcher sets `RUST_LOG` for the journal, and the
loader discards the per-app media logs.

The user install is `desktop/install-user.sh`; it requires the extracted
`build/desktop-current/root` tree. Once ADB is connected, `tools/install-phone.sh`
pushes the unsigned APK to Sleepy Signer, verifies the on-device certificate and
installs the result. The 2233 migration, the HTTP layout fix and the
remaining limits are in [`reference/NATIVE_REWRITE_2026-11-26.html`](reference/NATIVE_REWRITE_2026-11-26.html)
and [`reference/PHOENIX_3574.md`](reference/PHOENIX_3574.md).

## Building a version

```bash
# 0. merge the splits and apply phoenix-unlock (needs node)
scripts/00-unlock.sh build/<ver>

# 1. decode apk/unlocked.apk into build/<ver>/decompiled/
scripts/01-decode.sh build/<ver>

# 2. apply the patch suite (reads options.json, if present)
scripts/02-patch.sh build/<ver>

# 3. rebuild + zipalign + sign into build/<ver>/out/
scripts/03-build.sh build/<ver>
```

`01-decode.sh` uses `apk/unlocked.apk` when it exists. Without that file it
falls back to decoding and merging the raw splits, which is useful for
inspecting a build before the unlock stage.

`00-unlock.sh` runs with `PHOENIX_PLUGINS=` in this build, so no QuickJS plugin
host or plugin bundle is added. The native `libplg.so` from
`tools/phoenix-unlock/plugin/quiet` is built for `aarch64-linux-android` and
packaged instead; see [`reference/PHOENIX_3574.md`](reference/PHOENIX_3574.md).

Phoenix's update check is off behind a local kill switch. Build with
`PHOENIX_ENABLE_OTA=1` in the patch stage to bypass it. The manifest host is
behind Cloudflare Access, so the check still needs a Vibeyard staff token; the
local patch cannot grant server-side access. See
[`reference/PHOENIX_3573.md`](reference/PHOENIX_3573.md).

Every script is idempotent and prints `[OK]` / `[SKIP]` / `[FAIL]` per
target, so a Discord version bump tells you exactly which hook moved.

The APK to install is `build/<ver>/out/*-aligned-signed.apk`; `dist/` holds
the current 357.6 copy. A build signed with `build/signing.keystore` cannot
update an existing Discord signed by the phone's AndroidKeyStore key. With ADB
connected, run `tools/install-phone.sh`: it pushes the unsigned APK to Sleepy
Signer, waits for the signed output, checks `CN=sleepy`, and installs over
`com.discord`. The pipeline itself never invokes `adb`.

## The patch suite

| Script | What it does |
| --- | --- |
| `core.py` | manifest cleanup, Sentry (native + JS), AppsFlyer, Analytics, NetStats, Systrace, resource monitors, log noise, privacy cuts, Hermes bytecode stubs |
| `blocklist.py` | rebuilds the shared OkHttp interceptor: host + API-path request blocklist |
| `phoenix.py` | turns off the Phoenix host library's native telemetry gate and silences its logcat writer |

The suite also exposes optional patches — opening links in the system browser,
removing promotion surfaces, quieting media logs, and so on. See
[`OPTIONS.md`](OPTIONS.md) or run `tools/patches.py list`.

## Verifying a build

```bash
tools/jre17/bin/java -jar tools/apksigner/apksigner.jar \
    verify --print-certs dist/discord-alpha-357.6-patched-aligned-signed.apk
```

The upstream APK is authentic Discord if the signer is
`CN=Jason Citron, O=Hammer and Chisel`. A patched build shows the custom
key from `build/signing.keystore` instead — that is expected.

On a phone whose Discord was patched by Sleepy, the installed app uses the
phone's AndroidKeyStore key instead. `tools/install-phone.sh` pushes the
unsigned APK to the local Sleepy 3.15.9 build's `SignActivity`, verifies the
`CN=sleepy, OU=Personal Patch` certificate and installs it; a desktop-signed
APK cannot install over it. The signed copy is
`dist/discord-alpha-357.6-patched-phone-signed.apk`.

## X

X is not patched by this repository. For the current X build
(12.39.0-prod.01), use the maintained Morphe-compatible **Piko NewX** bundle:
<https://github.com/crimera/piko-newx/releases>. The legacy X bundle is at
<https://github.com/crimera/piko/releases>.

## Known limits

- Phoenix draws its own screens. The React Native UI stubs (promotions,
  dividers, stickers, typing, link warnings) are still applied to the bundled
  fallback, but they do not change Phoenix. Ten surgical RN body edits are
  retired because the bundle drifted. See
  [`reference/PHOENIX_3573.md`](reference/PHOENIX_3573.md).
- The media scope is the stock one: the supervisor and exception-handler edit
  is off by default after the 357.6 camera regression. Set
  `DISCORD_LEGACY_CALL_FIXES=on` to restore the legacy media-scope, EGL-stats
  and camera-stats edits.
- The camera frame-rate log patch is off by default; it only applies with the
  legacy call fixes.
- One optional JavaScript patch is skipped for 357.6: outgoing typing
  suppression. Its string-only target resolves to thousands of candidate
  functions, so the suite skips it instead of guessing. Phoenix silent typing
  is handled by the native route patch and the plugin switch; the plugin's
  typing switch hides incoming indicators. The DM call-idle patch applies again.
- Sleepy's message-card, swipe-action, reply-mention, profile-tab and
  cache-bound body edits are not ported to the React Native bundle. The Phoenix
  plugin covers profile tabs and message cards at the UI layer; the RN fallback
  still shows them.
- Eight Sleepy stubs are reported as skips because their bodies are shared with
  unrelated functions or the mapped id is ambiguous; the rest of the catalog
  applies.
- The camera unmirror patch fixes left-right inversion. A 180-degree rotation
  is a separate camera-orientation issue.
- The Phoenix native telemetry and log patches are pinned to 357206, like the
  phoenix-unlock access and staff hooks. Re-derive the addresses on a version
  bump; `patches/phoenix.py` fails the build if an anchor moved.
- The optional OTA kill-switch patch has not been re-derived for 357.6. Do not
  set `PHOENIX_ENABLE_OTA=1` for this build; the old anchor is from 356207.
- The native UI filter is a heuristic. It matches accessibility ids, labels,
  short visible text and icon names, not entitlements or network paths, so a
  promotion node with a new id is left alone.
- The Equicord port is partial. Link cleaning covers message links only; the
  silence and sticker filters run on `MESSAGE_CREATE` only; voice-join
  messages are one-to-one DM features. Notifications and their sounds stay
  with Discord. Voice rejoin, scheduled
  messages, voice transcription, embed fixes and the desktop-only plugins have
  no Phoenix equivalent. See
  [`reference/EQUICORD_PORT_2026-11-26.md`](reference/EQUICORD_PORT_2026-11-26.md).
- The new Equicord UI matchers (pending badge, clan tag, username style,
  Library/Family Center rows, adopt-tag prompt) are not device-tested. They use
  accessibility ids that were not captured from 357.6; a matcher that does not
  fire is inert, not a crash.
- Phoenix Toolkit was removed with the QuickJS host. Valenced and Revenge
  plugins target their own APIs and have no equivalent in this build. Themes, chat bubbles, native voice effects, file uploaders,
  multi-account switching, image editors and the other native plugins have no
  equivalent. See
  [`reference/PLUGIN_UNION_2026-11-26.md`](reference/PLUGIN_UNION_2026-11-26.md).
- Toolkit limits: spoiler mode covers text but not attachments, the embed
  fixer rewrites X, Instagram and TikTok links you send, and dashless names
  apply to text channels only.
- Desktop Phoenix 2233 removes the DM Nitro, Shop, Quests and Family Center
  rows in GPUI layout, so no blank space or hit targets remain. The optional
  paint layer is off unless `visualHide` is true. NoTrack covers the science,
  analytics, metrics, track and telemetry paths, and crash reporting is gone:
  the DSN, errmon and external-reports hosts are rewritten, the crash handler
  is removed, queued Sentry envelopes are cleared, and local analytics rows
  are purged with insert triggers on every start. See
  [`reference/NATIVE_REWRITE_2026-11-26.html`](reference/NATIVE_REWRITE_2026-11-26.html).
- The installed client runs Phoenix 0.1.0.2334; six locators that miss on that
  build are still being re-derived. See
  [`reference/PHOENIX_2334_2026-11-29.md`](reference/PHOENIX_2334_2026-11-29.md).
- Experiment pinning is retired for 356.7; the central experiment class was
  removed. The JavaScript metric-aggregator stubs are retired too: the class is
  no longer in the bundle.
- Hermes function IDs change with every Discord release. Re-map the whole target
  set with `tools/remap_hermes.py`, `tools/remap_by_module.py`, and
  `tools/merge_remap.py` before patching a new bundle. A conflict between the
  two remaps is reported; resolve it by decompiling both candidates, not by
  trusting either tool. Unresolved targets are removed from the tables: an old
  ID points at unrelated code in a new bundle, so leaving it would stub the
  wrong function.
- Discord ships an R8-obfuscated dex for internal classes. A patch that named a
  class directly is now located by a method descriptor or a string; one whose
  target was removed is reported as retired instead of failing the build.
- Discord's debug log screen renders an in-memory JavaScript buffer. Native
  telemetry, breadcrumbs and NetStats are killed at the source, but a generic
  app-level debug line can only be removed by patching the JavaScript function
  that emits it.
- A Hermes body edit that changes the body's length invalidates every jump
  target after the change. Read
  [`reference/HBC_BODY_EDIT_HAZARD.md`](reference/HBC_BODY_EDIT_HAZARD.md)
  before writing one.
- The network blocklist covers the shared Java OkHttp interceptor. Phoenix's
  native Rust HTTP path is not covered by it; the known reporting, Adjust and
  Spotify hosts are rewritten at the string level, but other native requests
  are not filtered.
- Phoenix's OTA manifest host (`project-phoenix.vibeyard.tools`) is behind
  Cloudflare Access. Enabling the local check does not grant Vibeyard access;
  without a staff token the server does not serve a manifest or a build
  override.
- Builds are signed with `build/signing.keystore`, not phoenix-unlock's public
  key. Uninstall a phoenix-unlock web build before installing this one.

## Documentation

Write for the reader, not for the author.

- [`CHANGELOG.md`](CHANGELOG.md) follows
  [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). One line per change,
  grouped under `Added`, `Changed`, `Deprecated`, `Removed`, `Fixed`, and
  `Security`. State what changed, not how it was found.
- [`CHANGES.md`](CHANGES.md) is the reader-facing summary of what this build
  does differently.
- [`OPTIONS.md`](OPTIONS.md) describes each build option as a setting: what it
  does, whether it is on by default, and what to watch for.
- Everything in this file, `CHANGES.md` and `OPTIONS.md` follows the
  [Google developer documentation style guide](https://developers.google.com/style):
  second person, present tense, active voice, sentence case.
- Analysis, measurements and dead ends belong in `reference/`, not in the
  changelog. Link to them.

A changelog entry answers "what is different in this build?" in one line. If it
needs a paragraph, it belongs in `reference/`.
