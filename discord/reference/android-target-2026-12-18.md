# Android target port, December 18, 2026

## Inputs

The base and splits came from
`https://tracker.vendetta.rocks/tracker/download/360205/` and are stored
under `downloads/android/` with `SHA256SUMS`:

| File | Bytes | SHA-256 |
| --- | ---: | --- |
| `base.apk` | 72,422,182 | `81fe92b8a1791fc4c7fc912b9076ded654945b45cfe40cd144aa22bd7016db22` |
| `config.arm64_v8a.apk` | 146,128,712 | `a771d06b3f0e1b065e6f11dba0909e1c039a8d34c826dbaa9d10880fe3cd4ab5` |
| `config.en.apk` | 45,465 | `bfdb77c319271c7aa880d630b7fe116658069a4994e251a496c0e882dbd1753c` |
| `config.hdpi.apk` | 3,592,549 | `f1f4982a9fa224ed03b427038dbd626f580175d36b471daae700bdd38441327c` |
| `config.xxhdpi.apk` | 5,146,096 | `a97f7b1291b3ac702dd7f02f920eab1ad6bbd3895c8340e8e3d0e24cb8ec534` |

`discord/build/android/apk/unlocked.apk` is 232,152,023 bytes, SHA-256
`ebbde10869c6e3a4bdf347130315e1c27eb1272a498ea91469af35f655629151`;
`01-decode.sh` decoded it into `discord/build/android/decompiled/base`
(`versionCode: 360205`, `versionName: 360.5 - Alpha`, 45 libs, 6,574 res).
The `libapp.so` build ID is
`4b7bfe730c4605ef4cdb3ba3d21d9cbd771948ab`; the wasm host build ID is
`cd80e8312de0cf2a6c67e680c61f3aa9c432f8c4`. The gateway anchor is
`0x7ab9b0` (`READY_SUPPLEMENTAL`; `MESSAGE_CREATE`/`MESSAGE_UPDATE` stay
absent), the inline access gate is at `0x32224ec` (`0x54000140` -> NOP),
and the external-reports host is at `0x348048` in `libapp.so` and `0xbbef6`
in the wasm host. The old 360201 tree, tracker download and dist artifacts
are removed; dated 360201 notes stay as history.

## Unlock and build gates

- The tracked dex patch is renamed to
  `patches/native/phoenix-unlock-dex.patch`; `tools/phoenix-unlock.sh`
  applies it to pinned commit `5bda2a9107d93db9f0b45667f1265d84b76678b0`.
  The patcher reports `PhoenixLaunch forced on`, 2 split attributes removed
  and 3 config split tables merged. 360.5 split the old log anchor across
  `q(Context)Z`; the patch now forces both `PhoenixLaunch` `(Context)Z`
  launch gates (the manifest check and the `launch_client`/crash-loop check)
  to `const/4 v0, 1; return v0`, padding remaining code units with `nop` so
  the Android 17 verifier accepts the method. Both the foreground launcher
  and `PhoenixPushService` then take the Phoenix path.
- The sink's `Module::build_id` note parser reads `namesz`, `descsz` and
  `type` at 4-byte word offsets again, so the in-memory GNU build ID matches
  `PHXPLUG-CONFIG2` and the gateway filters install instead of disabling
  themselves on a false mismatch.
- Call-surface detection no longer treats ordinary 360.5 home nodes as call
  surfaces: `activity-panel` tokens are not unconditional markers, array-valued
  `portalKey`/`portalSlot` Motion bindings do not mark call surfaces, and the
  generic `voice-dock` shell is not a call marker (specific `voice-dock-*`
  children keep their tokens). Without this, the first 728-op home batch ran
  mirror-only and left server tags, Orbs and Quests buttons visible.
- `core.py`, `blocklist.py`, `phoenix.py`, `libapp-gate.mjs` and
  `build-expiry.py` accept only the `manifest.json` target.
- `blocklist.py` uses the rebuilt `n90`/`s90`/`oe` OkHttp profile with four
  registered stats interceptors (`s9/p`, `z3/x`, `gf/m`, `jh/j`), 51 host,
  1 path and 72 API entries, and a new `BlockedResponse.smali`.
- `libapp-gate.mjs` skips the single inline grant branch at `0x32224ec`.
- `phoenix.py` rewrites the external-reports host in both libraries.

## Notifications

Push registration was broken because both the Java OkHttp blocklist and the
native sink host table blocked `firebaseinstallations.googleapis.com` and
`firebaseremoteconfig.googleapis.com`. Both hosts are removed from
`HOST_BLOCKLIST` and from `HOSTS_DOTTED` in the sink; Firebase Analytics
hosts such as `firebaselogging-pa.googleapis.com` stay blocked. The manifest
keeps `POST_NOTIFICATIONS`, `RECEIVE_BOOT_COMPLETED`, `PhoenixPushService`,
`FirebaseInstanceIdReceiver` and `FirebaseMessagingService`, and
`FirebaseMessaging.getToken()` stays stock. `test_telemetry_strings.py`
asserts both host tables no longer block Installations or Remote Config and
that the push components remain; the sink's `blocks_analytics_host_calls`
test asserts the three push hosts pass while Firebase logging is dropped.

## Build expiry

Ported from astral-app/astral #1215. 360205 changed the log literal to
`build expired: disconnecting (reconnect)` and inlined the disconnect caller,
so astral's xref walk no longer locates the state function. The 360205 leaf
expiry state function is at `0xdcec84` (function byte-verified by build ID
and a 28-byte entry anchor): it compares the age against 14-day and 7-day
windows and stores a state tag through `x8`. `build-expiry.py` overwrites its
entry with `str wzr, [x8]; ret` and skips libraries without the expiry log
(the wasm host has none). `check-upgrade.sh` and `test_telemetry_strings.py`
assert the patched bytes.

## Sink changes

- **Wire op 12 (`ChildSubset` / handedOn).** 360205 adds opcode 12 with the
  `Children` layout (`id i32`, count, ids). `qc/hd` and `modules/gq` send it
  as `handedOn`; it marks a subset of rows and does not replace the edit base
  or parent links. The sink decodes, re-encodes and preserves it untouched
  instead of returning `unknown op` and disabling UI filtering, and treats a
  subset that names a call path as touching the call surface in the pre-scan.
- **Desktop declutter parity.** Under the existing Declutter switch the sink
  now also hides profile/account popout dividers (`profile-details-divider`,
  `user-popout-*divider`, `acct-*divider`, profile separators) while leaving
  ordinary list, banner and alert dividers visible; hides the composer gift
  and voice-message controls (`voice-slot`, `record-voice-message`,
  `send-voice-message`, `delete-voice-message`, `composer.gift*`,
  `gift-box`, `voice-message-send`, `composer-voice-message`) while keeping
  voice-message playback; and hides `voice-summary` channel-row summaries
  while keeping voice users and call panels.
- **Astra sink hardening (GPT-6.3-Astra, max reasoning).** The review added 26
  tests (25 regressions that failed on earlier sink snapshots plus one
  all-switch coverage test); the corrected sink passes all 145 quiet tests:
  - `piphost` and `tileoverlayportal` are call surfaces, so late badges do not
    collapse PiP hosts or video tile overlay portals.
  - Layout-collapse state is tracked and released when a former spacer or
    all-cosmetic wrapper becomes a fill or gains real content on chat return;
    per-prop animation-stop bits restore only the flags actually stopped and
    never overwrite newer guest playback state; revive keeps the exiting slot
    and removes stale exit-order entries in bounded time.
  - An explicit new primary id clears a recycled node's old promo/pending
    classification; hidden content does not stay hidden when a recycled promo
    becomes a call view.
  - Stop paths append layout resync for nodes left with host-side `GONE`/size
    overrides, so a permanent pass-through does not leave a blank view.
  - All-switches-off settings handling no longer re-encodes a truncated
    over-cap prefix, wraps a full `u16` prop count, disarms the wrong id, or
    leaves the Sleepy row hook on call controls/reused ids; mirror-only repeated
    edits pay for one list translation.
  - A node re-entering an excluded subtree (message content or settings)
    clears stale cosmetic/tag hidden flags, recreating or renaming the only
    decoration in a collapsed wrapper re-opens both affected child lists, and
    a stop recovery no longer prepends a resync before a batch that starts with
    `Root(0)` because the reset discards the old tree.

## Black-screen investigation (Astra)

Astra inspected the 360205 call/video/PiP paths and the 360201 captures
without new device access (ADB was disconnected). In 360205 the PiP and
volume/teardown classes moved to `voice/qb`, `voice/l2`, `voice/c0`, the
surface attach is `ag/w0` calling
`VideoTiles;->N(JJLandroid/view/Surface;)Z`, and the EGL handoff is `hg/e`.
The review could not justify a stock renderer patch from old captures, so it
produced `android-blackscreen-probe.patch` with fixed `SleepyProbe`
logs around snapshot/cover visibility, surface attach/detach/closed, native
clear/rebind completion, tile handoff/visibility, PiP entry/exit, EGL and
renderer waits, root finish state and recovery (41 fixed events, summarized
by `android-blackscreen-watch.py`; all 13 smali files passed the
assembler check). The optional `android-blackscreen-control.patch`
turns the UI sink routes into pass-through for a matched A/B phone build,
and the full matrix and interpretation guide are in the
[review report](android-blackscreen-2026-12-18.md) and
[phone A/B plan](android-blackscreen-phone-2026-12-18.md). Apply the
probe only to a decoded trace build; keep it out of release builds. The
verified sink fixes above cover concrete 360205 black-screen/freeze paths;
the phone now launches Phoenix to first frame cleanly, and the on-device
probe and call-switch matrix remain the next manual check.

## Upstream review

Checked sunbird, astral, phencord, ProtonDev-sys, discord-phoenix-lite,
re-discord-phoenix-rust, protonncord-phoenix and DiscordPhoenixPatcher on
December 18, 2026. Ported astral #1280 (`ChildSubset` / opcode 12) and #1215
(mobile build expiry). Astral #1297's OkHttp response-shape check matches the
rebuilt 360205 profile; #1308/#1327 and sunbird #772 are reference-only
because the sink already uses its own JNI/`dl_iterate_phdr` paths. Sunbird
PR #757's twin expiry state is desktop-only (101978 exposes one state); its
Spotify Free Listen Along change stays unported because Android blocks
Spotify. Phencord's GOT/emoji locator hardening and the other repositories'
URL-guard changes add nothing to the exact-build 360205 recipes.

## Patch suite and artifacts

Fresh decode with `--no-debug-info` reports **79 applied, 19 skipped, 0
failed** (`CORE DONE: 61 OK, 0 FAIL`); an idempotent rerun reports 68
applied, 27 skipped, 0 failed. `build-expiry.py` reports the libapp state
skipped at `0xdcec84`. `settings.py` builds `classes5.dex` (13,324 bytes)
and `system-font.py` hooks `q7.smali`.

| Artifact | Bytes | SHA-256 |
| --- | ---: | --- |
| `patches/native/libplg-arm64.so` template | 566,448 | `509c4f7c2034bd59f26e5da7fbf02df8c041f9a98f886522d2b990aabc7897e8` |
| packaged `lib/arm64-v8a/libplg.so` | 566,448 | `b60c11ae1b3405443c7782db5edeb70e44080ecdf93c4bb1b4f6b7c258a7f5a8` |
| `dist/discord-patched-unsigned.apk` | 238,004,519 | `30bf54af5e2e61f349a3f678e8e46be5e22381e6a356cc8331c0a6da4fd8ce8e` |
| `dist/discord-patched-phone-signed.apk` | 239,195,449 | `fc1cff0a6fe07dc54be7bbc96da565d02a0e2bf083e7690109450ff652c2b2b4` |

Validation: `build-quiet.sh` passes **146 quiet + 6 hook tests** and strict Clippy;
`check-upgrade.sh`, `check-no-js.sh`, `verify_dex.py` and
`test_telemetry_strings.py` pass; the fresh patch run reports 0 failures.
`aapt2 dump badging` reports `com.discord`, `versionCode=360205`,
`versionName=360.5 - Alpha`, native code `arm64-v8a`, and
`extractNativeLibs="false"`; `zipalign -c -P 16 4` passes and the APK carries
stored `classes.dex` through `classes5.dex` (13,324 bytes) plus the
566,448-byte `libplg.so`. See the [audit note](android-audit-2026-12-18.md).
Sleepy Signer signed the final build on the Pixel 10 Pro with `CN=sleepy` and
`adb install -r` replaced `com.discord` at `versionCode=360205` without
clearing app data.

## Device checks

- **Final build launch and filters:** after installing `30bf54af…` as
  `fc1cff0a…`, the app launched `com.discord/.nativeapp.MainActivity` at
  `versionCode=360205`. Startup logged `bridge: JNI table patched`, `91
  gateway events hooked`, `quiet: config declutter=true tags=true
  decorations=true pending=true haptics=false`, `native UI, host-call and
  gateway filters installed`, `nativeDispatch re-bound`, system font and
  Google Sans active, `collapsed 37 UI node(s)` for the first home batch and
  `blocked /promotion`; there were no `call UI source=marker`, `UI filtering
  off` or host build ID mismatch lines. The phone locked while ADB was
  attached, so the remaining Wishlist/Checkpoint IDs were recovered from the
  360205 `libapp.so` strings (`profile-wishlist-card`, `profile-wishlist-item`,
  `profile-wishlist-add-item`, `profile-wishlist-remove`,
  `profile-wishlist-edit`, `edit-wishlist`, `edit-wishlist-scroll`,
  `wishlist-preview`, `wishlist-public`, `wishlist-suggestions-*`,
  `wishlist-viewer-coachmark`, `WishlistItem`, `CheckpointUserStatusMenuItem`,
  `CheckpointUserProfilePopoutCard`, `CheckpointCardTexture`) and covered by
  unit tests. Unlocking the phone should confirm the profile/popout surfaces
  are gone.
- **Earlier 360205 launch and filters:** after installing `4abb3117…` as
  `314a500a…`, the app reopened `com.discord/.nativeapp.MainActivity` at
  `versionCode=360205`; startup logged the same hooks and `collapsed 37 UI
  node(s)` with later batches collapsing 4 and 7 more nodes, and no filter
  warnings.
- **Earlier build launch and hooks:** the app opens `com.discord/.nativeapp.MainActivity`,
  loads `liblibdiscord_wasm_host.so` and `libplg.so`, logs
  `bridge: JNI table patched`, `quiet: 91 gateway events hooked; 0 message
  slots, 1 cosmetic slots filtered`, `quiet: config declutter=true tags=true
  decorations=true pending=true haptics=false`, `quiet: native UI, host-call
  and gateway filters installed`, `bridge: nativeDispatch re-bound`,
  `quiet: system font active` and `quiet: Google Sans loaded`. There are no
  `UI filtering off` or host build ID mismatch lines, and the client reaches
  `core:first_frame +215ms` / fully loaded at 1526 ms. The 360205 registry
  still lacks `MESSAGE_CREATE` and `MESSAGE_UPDATE` slots; gateway filtering
  uses the available cosmetic event while native UI and HTTP filters handle
  the rest.
- **Notifications:** `POST_NOTIFICATIONS` is granted, the call and message
  channels are registered, and the client logs `push token handed to the
  client`. Firebase Installations and Remote Config stay unblocked in the
  Java and native host tables.
- **Still to test on device:** a real background push delivery, the
  Sleepy settings row, and the call-switch/PiP black-screen matrix with the
  A/B or probe builds. Never print tokens, headers or private content.
