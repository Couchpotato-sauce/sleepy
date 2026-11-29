# Phoenix in Discord 356.7

Discord 356.7 Alpha (356207) ships Phoenix, a native Rust client, next to the
React Native client. Phoenix is gated: an access evaluator in the host library
decides whether the account may use it, and `PhoenixLaunch.i` decides whether
the process starts it.

This build runs [phoenix-unlock](https://github.com/mantikafasi/phoenix-unlock)
before the patch suite. That project removes both gates and optionally adds its
plugin host. Our suite then edits the same APK, so the privacy and call patches
are in the build that actually runs.

## Upstream pin

| | |
| --- | --- |
| Repository | <https://github.com/mantikafasi/phoenix-unlock> |
| Commit | `f6d8498bc61867fa4e8672f9a71d4339eccfe9f0` |
| Used by | `tools/phoenix-unlock.sh`, called from `scripts/00-unlock.sh` |
| Checkout | `tools/phoenix-unlock/` (downloaded, gitignored) |
| Runtime | `node`; upstream's patcher is JavaScript and has no other dependency |

The commit is pinned in the script. Move the pin only after a device pass; the
host-library anchors are the part that fails when Discord changes the build.

## What the unlock stage changes

- **Dex:** `PhoenixLaunch.i(ContextWrapper)` returns true, so the process starts
  Phoenix every launch.
- **Host library:** the access evaluator returns `Some(true)`, and the
  `is_staff` hook sets `flag_override = Some(STAFF)` on the shared state.
  The staff check is inlined in about 30 places; setting the shared field makes
  every copy agree, so the Staff Settings and DevTools pages stay enabled.
- **Manifest and resources:** split attributes are removed,
  `com.android.vending.splits.required` is set to false, and the density and
  language `resources.arsc` tables are merged into the base.
- **Plugin host (default):** `libplg.so`, `libshadowhook_nothing.so` and the JS
  bundle are added, and the host library's `DT_NEEDED` entry points at `libplg`.
  Set `PHOENIX_PLUGINS=` to build without it.

The upstream intermediate APK is signed with phoenix-unlock's public key. The
final build is re-signed with `build/signing.keystore`; see **Signing** below.

## Pipeline order

```text
00-unlock.sh   splits -> apk/unlocked.apk   (phoenix-unlock)
01-decode.sh   apk/unlocked.apk -> decompiled/base
02-patch.sh    our Java/native/Hermes patches
03-build.sh    apktool build + sign
```

Decoding happens **after** the unlock stage because apktool has to edit the
same APK that gets built. The host library is carried through as a stored file:
`apktool.yml` lists `so` in `doNotCompress`, and the manifest keeps
`android:extractNativeLibs="true"`, so install-time extraction still works.

## What our patch suite covers

| Patch group | Target | Under Phoenix |
| --- | --- | --- |
| Sentry, AppsFlyer, Google Analytics, Firebase Analytics, install referrer | Java/dex | Yes |
| TelemetryRing, jank modules, NetStats, watchdog, TTI | Java/dex | Yes |
| Permissions, contact read, installed-app probing, exported RPC service | manifest/dex | Yes |
| OkHttp blocklist (analytics, storefront, quests, billing, Spotify) | shared Java OkHttp clients | Yes for clients that use the stats interceptor |
| Phoenix telemetry gate and native logcat | `liblibdiscord_wasm_host.so` | Yes |
| Phoenix external reports, Adjust and Spotify native hosts | host library strings | Yes |
| Media broadcast scope supervisor | Java/dex `MediaEngineModule` | Yes |
| OTA kill switch (optional, `PHOENIX_ENABLE_OTA=1`) | host library `0x550061c` | Client check only; a Vibeyard token is still required |
| Quiet Phoenix promotion/divider filter | Phoenix UI op stream | Yes, via the plugin host |
| Foreground-service type, incoming-call image wait, camera stats log | Java/dex | Yes |
| Camera preview unmirrored | Java/dex `VideoTiles` | Yes |
| Intl cache strip, ExoPlayer alias restore, Sentry `.so` removal | resources/native libs | Yes |
| Promotions, dividers, stickers, typing, link warnings, RN experiments | Hermes bundle | React Native fallback only |

Phoenix draws its own screens. A patch that hides a React Native component does
not remove the equivalent Phoenix surface. Those edits are kept because the RN
client is still bundled and can run as a fallback, but do not expect them to
change Phoenix's UI. The Quiet Phoenix plugin covers part of Phoenix's UI; see
below for what it matches.

The 356.7 build enables the safe optional JS patches: static stickers, higher
stream and video upload tiers, masked-link bypass, blocked messages and list
dividers. Two string-only targets — outgoing typing and DM call-idle — resolve
to thousands of candidates and are skipped. `patch_js_extra` caps candidate
resolution at 200, so an optional RN stub is never guessed; the plugin's typing
switch covers the incoming indicator.

## Hermes re-map

The bundle still ships (`assets/index.android.bundle`, HBC v98) and our JS
stubs still matter for the fallback. Function IDs are per-bundle, so they were
re-derived against the pristine 356.7 bundle:

```bash
# old bundle: from downloads/tracker-354201/base.apk
# new bundle: unzip -p build/356207/apk/unlocked.apk assets/index.android.bundle
tools/remap_hermes.py old.bundle new.bundle --emit-json /tmp/remap_name.json
tools/remap_by_module.py extract old.bundle --out /tmp/remap_struct_map.json
tools/remap_by_module.py apply new.bundle --map /tmp/remap_struct_map.json \
    --out /tmp/remap_struct.json
tools/merge_remap.py --names /tmp/remap_name.json --struct /tmp/remap_struct.json \
    --conflict name --write
```

Result: 189 targets, 111 agreements, 66 name-only, six conflicts, six
unresolved. The six conflicts were resolved to the **name** match after
decompiling both candidates; in each pair the structure pass had landed on the
adjacent sibling (`_fetchCurrentQuests` at 51600, not 51599, and so on) and the
decompiled function name confirmed it. The suite then patched 150 unique
functions (Hermes stores identical bodies once, so one stub can cover several
table rows), and `verify-stubs.py` confirms all 183 rows in the built APK.

The six unresolved targets are the JavaScript metric aggregator (`add`,
`_flush`, `_captureMetrics`, `flush`). The 356.7 bundle has no
`captureAggregateMetrics`, `sanitizeMetricKey`, `getBucketKey` or
`bucketsTotalWeight` strings, so that code was removed rather than renamed.
Those stubs are retired.

`merge_remap.py` now **removes** unresolved rows unless `--keep-unresolved` is
passed. An old function ID still exists in the new bundle; it just names a
different function. The six retired IDs are a concrete example: in 356.7 they
had become the auth-app delete button, the notification settings press
handler, a profile avatar lookup, a guild lookup and a toast. Leaving the rows
in place would have stubbed those instead of skipping.

## Previously retired for 356.7

### Media-scope supervisor (restored)

354.1 built the media scope as `CoroutineScope(dispatcher)` and our patch added
a `SupervisorJob` plus a `CoroutineExceptionHandler`. 356.7 renamed the
coroutine package but kept the shape:

| 354.1 | 356.7 |
| --- | --- |
| `i40/t1` SupervisorJobImpl | `e80/r1` |
| `i40/e1` JobImpl | `e80/d1` |
| `j40/b` AndroidExceptionPreHandler | `f80/b` |
| `i40/z` scope factory | `e80/y` |
| `n40/d` CoroutineScope | `j80/d` |
| `z00/h` CoroutineContext | `v40/g` |

The context-plus method is `v40/g.i0`, not `z00/h.V`. `patches/core.py`
injects both elements at the `e80/y.b(context)` call in
`MediaEngineModule.<init>`. On SDK 37 the pre-handler is a no-op, so it
consumes the exception without printing or forwarding it. The old diagnostic
log line is deliberately not restored: this build stays de-logged.

### Native experiment pins

`patch_3541_experiments` looks for
`com/discord/native_experiments/NativeExperiments`. The class is not in 356.7;
the experiment code moved into obfuscated classes. The pin is skipped. The RN
Fabric flags it used to force (mounting mode, accumulated raw props, pull
model) are also irrelevant to Phoenix's native UI.

### Ten React Native body edits

`patch_js_feature_removal` applies stored HASM before/after pairs and refuses
when the target body has drifted. Ten edits no longer match the 356.7 bundle:

- the You and other-user profile tabs (Board and Wishlist)
- the markup-cache entry bound
- `useProfileTabIndices` (`wishlistTabIndex`)
- four Settings rows: Collectibles Shop, Nitro / Manage Nitro, Manage Plan,
  Manage Subscriptions
- the Server Boost row
- the guild-tag upsell

The patch reports each one as a skip instead of forcing the old after-image,
which would corrupt an unrelated function. These are React Native UI edits;
re-derive them against the 356.7 body if the fallback matters. They are not
visible in Phoenix.

### JavaScript metric aggregator

Covered above under **Hermes re-map**.

## Phoenix native telemetry and logs

Phoenix's native HTTP is Rust (`reqwest`), so the Java OkHttp blocklist does not
cover it. The host library gates telemetry with one byte in the client state,
`[client + 0x5cc]`. Four functions read it:

| Function | Address | Behaviour when the byte is 0 |
| --- | --- | --- |
| `client_telemetry` | `0x1e5dc84` | returns its "disabled" result (`-1`) |
| telemetry sender | `0x1e5b3dc` | skips (only proceeds when the byte is 1) |
| telemetry sender | `0x1e5c028` | skips (bit 0 clear) |
| telemetry sender | `0x1e61070` | skips (only proceeds when the byte is 1) |

The byte is stored once in the client constructor at `0x1e60da4` from the
constructor's first boolean argument. `patches/phoenix.py` replaces that store
with `strb wzr` and also turns `client_telemetry`'s bit-0 test into an
unconditional branch to its disabled path. Both instructions are checked byte
for byte before writing; a mismatch fails the build.

The same file replaces the PLT entry for `__android_log_write` (`0x5d56e10`)
with `mov w0, #0; ret`. That silences the host library's own logcat output.
Java logs and the plugin runtime's `PhoenixJS` log are separate paths and stay
available.

Three host names are rewritten in place to unresolvable names, so the native
Rust HTTP client cannot reach them:

| Host | Offsets | Replacement |
| --- | --- | --- |
| `phoenix-external-reports.vibeyard.tools` | `0x2fcef0`, `0x4f5a7a` | `phoenix-external-reports.invalid.invali` |
| `app.adjust.com` | `0xebaf4` | `invalid.invali` |
| `api.spotify.com` | `0x30ad87` | `invalid.invalid` |

Each replacement is the same length as the original, so no string-table offset
moves. A context check selects the external-reports copies and leaves the
`project-phoenix.vibeyard.tools` OTA host alone. The external-reports host is
also in the Java host blocklist.

These addresses are pinned to 356207, like the phoenix-unlock access and staff
anchors. A new Discord build needs them re-derived.

## Camera preview mirror

`com/discord/media/VideoTiles.v(JJZ)` forwards to
`nativeVideoTileSetMirror`. Both the React Native `mirrored` prop
(`lh/h1` → `k5.setMirrored`) and the native tile callback (`c6/j2.d`) end at
that method. `patches/core.py` forces the boolean argument to 0, so the local
camera preview is not mirrored. The outgoing video stream is unchanged; Discord
does not mirror it. This fixes left-right inversion, not a 180-degree rotation.

## Right-edge back gesture

`patches/rightedge/RightEdgeBack.smali` is copied into the host dex and called
first in `MainActivity.dispatchTouchEvent`. A horizontal swipe that starts in
the right 240 px and travels at least 150 px left clicks the visible
**Back** / **Navigate up** control; Phoenix screens do not act on the hardware
back key. A mostly vertical swipe, or a swipe that does not reach the
threshold, is released to the app, so DM swipe-to-reply and ordinary scrolling
keep working. The helper has no logging.

## Quiet Phoenix plugin

`discord/plugins/phoenix/quiet-phoenix.js` is bundled into
`lib/<abi>/libplg.js.so` by `00-unlock.sh`; disable that with `PHOENIX_JS=` or
`PHOENIX_PLUGINS=`. It adds a page under Settings → Phoenix with six switches:

- **Hide promotion surfaces** (on): matches accessibility ids and labels
  containing whole segments such as `nitro`, `shop`, `quest`, `orbs`,
  `wishlist`, `premium`, `gift`, `boost`, `subscription`, `billing` and
  `checkout`.
- **Hide profile decorations** (on): matches decoration, nameplate, profile
  frame, profile effect and badge ids and labels, including non-clickable
  images.
- **Quiet Super Reactions** (on): matches `super-reaction` ids.
- **Hide list dividers** (off): matches `view` nodes with no accessibility id
  and a height of 1.5 or less.
- **Hide typing indicators** (off): matches structural `typing-…` ids outside
  messages. A label match would also hide the **Typing Indicator** row on the
  Settings → Chat page, so labels are not used.
- **Verbose diagnostics** (off): logs batch/match detail to PhoenixJS.

It **neutralizes** a matched node rather than removing it: height, width and
their min/max bounds become 0, opacity 0, pointer events are disabled, the node
is hidden from accessibility, and its event subscriptions are cleared. The
layout slot is cleared as well — flex, flex basis, shrink, gap, margin and
padding — so a hidden flex child does not leave a blank gap beside the buttons
that remain. Removing nodes would break the `childEdits` that follow, because
Rust counts the Java child lists.

A `Billing Settings` section header has no accessibility id, so it is matched on
its visible text. The text node is hidden and its small header row is collapsed
with it. A large container is never hidden this way; it holds the rows that must
stay.

Matching runs on the accessibility id and label, and on visible text. All
matching is ignored inside a message subtree: every node id there starts with
`message` (`message-row`, `message.content:<id>`, `message.author:<id>`), so a
chat message that says "shop" is left alone. An accessibility-id match is
structural. A label-only match on a non-clickable node is trusted only when the
node is small (height or width of 200 or less); on a clickable node it is
trusted only when the node is not screen-sized (height under 600). A large
container can aggregate its children's labels, and hiding it would take
unrelated rows — an account sheet that contains Settings, for example — with it.

A promotion match collapses the node whether or not it is clickable, so
non-interactive containers (the `quest-dock-no-fill` dock, Orb chips,
storefront sections) are hidden too. Decorative images such as profile badges
are only collapsed when they are also actionable. When a text node matches, the
nearest actionable ancestor (the button or row that carries the press
subscription) is hidden with it, unless that ancestor is screen-sized (height
600 or more), which is how the screen container gets a press subscription for
back handling. Updates are re-checked as well, because Phoenix can set a label
after the create.

The **Verbose diagnostics** switch is off by default. When it is on, the plugin
logs `batch`/`seen`/`hide` lines to Settings → Phoenix → Console and
`adb logcat -s PhoenixJS`. Diagnostics never print message text: message
subtrees are skipped, and other text is logged as a character count only.

Add Friends, Find Friends and friend-request controls are never hidden: before
hiding a matched node, the filter checks the node and its subtree for those
strings and releases the node if one is present.

The filter is a UI heuristic, not an entitlement or network block; a surface
whose id, label and text do not match is left alone.

## External patch sources (Revenge, Valenced, Reseam)

The declutter list was reviewed against the earlier Valenced plugin checkouts
and Reseam's Discord patch set. No code was copied: the Phoenix filter is an
independent implementation over the UI op stream, and the smali targets are
ours.

- Reseam Discord patches:
  <https://git.reseam.app/reseam/patches/src/branch/main/apps/discord/patch/src/main/kotlin/app/reseam/patches/discord>
  (AGPL-3.0).
- Valenced plugin collections:
  <https://code.is-your.app/SheWhoReignsSupreme/valenced-plugins>,
  <https://github.com/Accentaro/Valenced-Plugins>,
  <https://github.com/kmmiio99o/valenced-plugins>,
  <https://github.com/k1ng0p/Valenced-Plugins-by-k1ng0p>,
  <https://github.com/bleelblep/bleel-bazinga-repo>,
  <https://github.com/WolfPlugs/valenced-plugins>,
  <https://github.com/OTKUSteyler/btmc727-s-Valenced-plugins->,
  <https://github.com/aeongdesu/slimplugins> (GPL-3.0).
- Revenge `declutter`: the collectible/decoration port is already in
  `patches/core.py`.

Covered here: promotion, Shop, Quest and Nitro surfaces; profile cosmetics;
list dividers; incoming typing indicators; static stickers; masked-link
warnings; blocked messages; Super Reactions; stream and upload quality. Local
typing recording is stubbed; outgoing typing and DM call-idle are skipped on
356.7 because their string-only targets are too broad to identify safely.

Reviewed but not ported: hide-call-buttons and hide-servers-drawer (they remove
functionality), chat utilities such as keep-deleted-messages, reveal-spoilers,
precise timestamps and colored names (outside the privacy/declutter scope),
and WolfPlugs sound, NSFW-blur and media utilities. The Valenced clones date
from October 2026; re-fetch before reusing an idea. These plugins run in a
Valenced runtime and do not run under Phoenix, so a feature must be
re-expressed in the Phoenix op filter or as a smali/Hermes target.

## OkHttp blocklist

356.7's R8 output renamed the OkHttp types again. The profile in
`patches/blocklist.py` was derived from the decoded tree and is verified by
`discover_okhttp` before anything is written:

| Role | 354.1 | 356.7 |
| --- | --- | --- |
| Response | `k50/j0` | `g90/q0` |
| Protocol | `k50/e0` | `g90/j0` |
| Request | `b5/a` | `g90/k0` |
| URL | `k50/w` | `g90/b0` |
| Headers | `k50/u` | `g90/a0` |
| Chain | `p50/e` | `m90/e` |
| Registered interceptor | `ng/b` | `ie/e` |

The 356.7 interceptor is `ie/e.a(Chain)Response`; it forwards to
`qj/b.b(chain, stats)`. The blocklist replaces `ie/e.a`, so the stats helper
itself stays stock and the synthetic 204 is built by
`com/discord/resource_usage/BlockedResponse`.

`ie/e.a` is an **instance** method: `p0` is the interceptor and the chain is
`p1`. The first build used `p0` (the 354.1 interceptor was static) and Android
rejected the class at verification with `cannot access instance field
m90.e.e`. The profile now carries `chain_reg: p1`; the device install confirmed
the fix. Do not move this back to `p0` when the profile is re-derived.

Two clients (`pb/c`, `af/o`) still add `ie/e` to the OkHttpClient.Builder's
network list (`g90/h0.d`) in stock 356.7. A network interceptor must call
`proceed()` exactly once, so a synthetic 204 there would throw
`IllegalStateException` on the dispatcher thread and kill the process.
`patch_interceptor_registration` moves those two registrations to the
application list (`g90/h0.c`). The other two clients already use the
application list.

This covers the Java OkHttp clients that install the stats interceptor. The
Phoenix host library also contains Rust HTTP code (`crates/http`,
`reqwest`). If Phoenix opens a connection without going through those clients,
it is not covered. That path has not been audited.

## Phoenix's own Sentry

The host library contains Sentry client code (`sentry_version=7`), and the
`Sentry` key is filled at runtime. The Java DSNs are blanked and the RN Sentry
SDK is disabled, but the native Phoenix path is not patched directly. Verify
that no crash envelope leaves the device after a forced test crash, or add a
native patch, before treating this path as closed.

The telemetry audit still lists two app-level call sites into
`RNSentryModuleImpl` (the screenshot and breadcrumb lambdas). Both sinks are
now inert: the screenshot lambda only settles its latch and captures nothing,
and the breadcrumb lambda is a no-op. The call sites remain because they are
two synthetic lambdas, not application code.

## OTA

`patch_ota_bundle` neutralises the React Native bundle updater and renames the
preference keys the updater reads. Phoenix has its own OTA client in the host
library:

- The update check reads a local kill-switch byte at `[config+0x1e4]`. The
  DevTools **OTA Test** page showed **Updates are off** and **Build Override
  Cookie: No** on the installed build.
- The manifest host is `https://project-phoenix.vibeyard.tools` with
  `/builds/v1/ota/{platform}/{channel}/{hostVersion}`. It is behind
  **Cloudflare Access**: a request without a token gets a 302 to the access
  login, and `client.vibeyard.tools` answers 401 `invalid_token`.
- `patches/phoenix.py` has an optional `PHOENIX_ENABLE_OTA=1` patch that turns
  the local kill-switch test at `0x550061c` into an unconditional branch, so
  the update check runs. It does **not** create a Vibeyard token.
- On the patched build the DevTools OTA Test page still reported **Updates are
  off**, **Manifest Source Unknown** and **Build Override Cookie: No**.
  Tapping **Check for Update & Reload** reloaded the app without an update.
  The status label is drawn from the same local flag and is not evidence that
  the check reached the server.

A client-side staff override (phoenix-unlock's `is_staff` hook) is not a
Vibeyard access token. Staff sign-in through the Phoenix Sign In flow is
required for the server to serve a manifest or a build override. Without it,
enabling the check only changes the status from "Updates are off" to an auth
failure. There is no client-side patch that can mint the token.

If a Vibeyard token is present, OTA can update the Phoenix guest. Our Java,
native host-library and plugin-host patches are in the APK, not the guest, so
they survive the update. The React Native Hermes edits are fallback-only and
are not needed for Phoenix; OTA does not touch them.

## Signing and install

phoenix-unlock signs every build with the public key in
`web/signing-key.json`, which lets its browser builds update each other. This
repository's desktop build is signed with `build/signing.keystore` instead.

- Uninstall a phoenix-unlock web build before installing a desktop-signed one.
- Updates between builds that share `build/signing.keystore` install in place.
- The package stays `com.discord`; it is not renamed to `com.discord.phoenix`,
  so it replaces the stock app rather than installing next to it.

Re-signing does not affect the plugin host: libplg's config block is bound to
the host library's build ID, which is content-based and unchanged.

### Installing over Sleepy's patched Discord

The Discord on Sleepy's phone is signed by a non-exportable EC P-256 key in
the phone's AndroidKeyStore (`CN=sleepy, OU=Personal Patch`). A desktop build
signed with `build/signing.keystore` is a different app identity and cannot
install over it. The build for this phone was therefore signed on-device:

1. A local Sleepy v3.15.1 adds `SignActivity`, which signs a file under its
   own external files directory with the same platform keystore identity the
   patcher uses. It is signed with the Sleepy release key, so it updates the
   installed Sleepy app without changing its UID; the AndroidKeyStore alias
   remains available.
2. `adb push <unsigned>.apk /sdcard/Android/data/dev.sleepy.app/files/`.
3. `adb shell am start -n dev.sleepy.app/.SignActivity --es input ... --es output ...`
4. Pull the signed file, check the certificate is `CN=sleepy, OU=Personal
   Patch`, then `adb install -r` it over `com.discord`.

If a run ends with `SIGN FAILED ... Job was cancelled`, force-stop
`dev.sleepy.app` and start one fresh run. A stale `SignActivity` instance from
an earlier run can be destroyed when the new one starts, which cancels its
signing coroutine. Delete the partial output before retrying.

The private key never leaves the phone. This path is specific to a device that
already has a Sleepy-patched Discord; a clean device can use the desktop
`build/signing.keystore` build after uninstalling the official app.

The two maintenance APKs are kept beside this workspace:

| File | Version code | Use |
| --- | --- | --- |
| `sleepy-signer-3.15.5.apk` | 31505 | install over the restored app when another APK needs signing |
| `sleepy-restore-3.15.0-31506.apk` | 31506 | install after signing to put the original Sleepy code back |
| `sleepy-signer-3.15.3.apk` | 31503 | previous signer |
| `sleepy-restore-3.15.0-31504.apk` | 31504 | previous restore |

The version codes must increase on every cycle. The signer's code comes from
the top `CHANGELOG.md` heading; the restore's comes from `apktool.yml`. Clear
the decoded `build/` directory before rebuilding a restore, or apktool reuses
the previous manifest and stamps the old code. The restored APK must be
zipaligned (`-p -f 4`) or signed with uber-apk-signer, which zipaligns, or
Android rejects the compressed or unaligned resource table.

Android refuses a version-code downgrade for a non-debuggable package;
`adb install -d` does not bypass it. That is why the signer and restore version
codes are bumped on every signing cycle instead of reinstalling the previous
pair. Build the signer from `intelligent-hopper` after adding a `CHANGELOG.md`
heading for the new code, and build the restore from the current restore APK
with `apktool.yml` bumped.

## Device pass

Verified on Sleepy's Pixel 10 Pro (Android 17, SDK 37, arm64) on 2026-11-22.
The first 356.7 build was installed over the existing 354.1 build with app data
preserved:

- Phoenix reached `com.discord/.nativeapp.MainActivity`; no **No Access** gate.
- libplg loaded `plugin quiet-phoenix`, and Settings → Phoenix showed the
  plugin page with its switches.
- The installed APK contains 183/183 core and 6/6 optional Hermes stubs, and
  the host library carries the telemetry flag, `client_telemetry`, log-stub and
  OTA-branch patches.
- No `FATAL EXCEPTION` or `VerifyError` after launch.
- The DevTools **OTA Test** page still showed **Updates are off**, **Manifest
  Source Unknown** and **Build Override Cookie: No**; its check reloaded the app
  without an update.

An intermediate Quiet Phoenix (1.2.0) exposed two device bugs:

- Hiding a promotion container also hid its nearest actionable ancestor. That
  ancestor can be the screen container, which blanked the app.
- `message-row` ids were not recognized as message content, so a message that
  mentioned a promo term could be hidden.

The final plugin (1.7.2) fixes both. A container match hides only the node, a
text match skips screen-sized ancestors, every node id starting with `message`
is excluded, a label-only match on a large container is refused, and the layout
slot is cleared. It also adds the typing-indicator switch and profile
decoration/badge filter. Add Friends, Find Friends and friend-request controls
are protected at the subtree level, so a promotion container that holds one is
never hidden.

The final v1.7.2 build is installed over the previous build with app data
preserved and verified on the same phone:

- libplg loaded plugin 1.7.2 (bundle 14,784 bytes); the plugin page showed all
  six switches with the plugin enabled.
- Settings had no **Billing Settings** header and no Shop, Quests, Nitro, Orbs,
  Wishlist, Premium or Gift label.
- The account sheet opened with **Settings**, and the completed-quest badge was
  no longer present.
- The Friends screen kept its **Add Friends** control, and the DM list kept its
  **Add Friends** button. The contact-sync CTA is intentionally live.
- A DM opened with 4 message rows and a composer. The main screen had no
  quest-dock node.
- The right-edge helper was verified on the phone; DM swipe-to-reply keeps its
  native behaviour.
- Startup completed in 1.9 seconds; no `FATAL EXCEPTION` or `VerifyError`.
- The camera mirror patch is in the APK but was not exercised in a video call.
- Sleepy was restored to 3.15.0 (31508) after signing.

Static checks on the final APK pass: plugin 1.7.2, 183/183 core and 5/5
optional Hermes stubs (the contact-sync CTA is deliberately not stubbed), the
media-scope supervisor, the camera mirror patch, the right-edge helper, both
external-reports host copies rewritten, Adjust and Spotify hosts rewritten, the
safe optional JS patches applied (static stickers, stream/video quality tiers,
masked-link bypass, blocked messages, list dividers), and only the two inert
Sentry bridge lambdas left in the telemetry audit. Outgoing typing suppression
and DM call-idle are skipped because their string-only targets are too broad.

The first install of the 356.7 build failed at class verification because the
blocklist used the 354.1 static interceptor's `p0` for the chain. The final
build uses `p1` and passes. That failure is why the `chain_reg` profile field
exists.

Checklist for another device:

1. Install `build/356207/out/discord-alpha-356.7-patched-aligned-signed.apk`.
2. Open Discord. Phoenix should reach its channel list without the **No Access**
   gate.
3. **Settings → Phoenix** should show the plugin page, with **Quiet Phoenix**
   and its six switches. **Settings → Staff Settings** should include
   **Show Dev Tools Widget**.
4. Open `discord://app/settings/devtools` and check **Experiments** is listed.
5. Turn **Hide promotion surfaces** off and on; open a screen with a Shop,
   Quest or Nitro surface and confirm the node collapses and returns.
6. Confirm the main screen, the account sheet and Settings are not blank.
   Settings should have no **Billing Settings** header, no Shop or Quests row,
   and no empty slot beside the settings icon. Open a message that contains
   "shop" and confirm it is still visible.
7. Check `adb logcat -s PhoenixJS` when a plugin loads. Native logcat from the
   host library is intentionally silent.
8. Run a call: background the app mid-call, then return. The call should stay
   connected and keep the microphone.
9. Receive a call and confirm the screen draws immediately, without the caller's
   avatar.
10. Verify the signer with `apksigner verify --print-certs`. A desktop build
    shows `CN=Discord Patched`; the phone-key build installed here shows
    `CN=sleepy, OU=Personal Patch`.
