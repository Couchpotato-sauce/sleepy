# Android call switch, PiP and voice drawer, December 14, 2026

## Report

You join a call, tap another call, and the screen sometimes turns black
or the app stops responding; only the PiP window or the call notification
brings it back. Earlier the voice settings drawer also opened grey
instead of black.

The black screen recurred after the earlier fixes below. Start with the
[two live captures](#live-captures-at-194338-and-194533-cet) and the
[remaining checks](#check-the-handoff-on-the-phone). The new build is unsigned.

## Earlier findings

- You run Discord 360.0 Alpha (`360200`). Both activities in the decoded
  `AndroidManifest.xml` already set `supportsPictureInPicture="true"`,
  and no Sleepy patch edits `mb.h`/`mb.i`/`mb.l`, `MainActivity`
  or `ExternalPipModule` in this tree, so native PiP is stock.
- `libapp.so` names the live call UI with the `voice-panel-*`,
  `voice-dock-*`, `voice-drawer-*`, `voice-pip-*`, `voice-tiles`,
  `voice-overview-*`, `prejoin-*` and `activity-panel-*` families.
  Extract those ids with printable-string runs over `libapp.so`; the
  older `stage-call-*` family is only one of them.
- Before this fix the sink's `CALL_SURFACE_MARKERS` and
  `is_call_surface_id` in
  [lib.rs](../patches/native/quiet-src/src/lib.rs) covered tiles,
  stage and PiP names but none of the panel, dock, drawer, prejoin or
  hyphenated `voice-pip-*` names. A call-switch, dock or drawer batch
  therefore took the cosmetic filter path.
- That path can hide a node, detach its siblings from a `View`/`Scroll`
  parent, rewrite `Children`/`ChildEdits`, and walk the mirror on the
  UI thread. On a live call surface that can zero the tile or drawer
  fill, leave the host editing a shortened child list, and stall
  frequent speaking and video updates. It matches a black screen with
  working audio, recovery through PiP or the notification, and a grey
  drawer whose black fill batch was rewritten.

## Earlier fix

- Add the panel, dock, drawer, `voice-pip`, tiles, grid, header,
  overview, launcher, card, scrim, prejoin, activity-panel, pip-card
  and dock-pip families to `CALL_SURFACE_MARKERS` (84 markers) and to
  `is_call_surface_id`, including underscore and compact forms.
- Call, dock, drawer and prejoin batches now forward untouched and
  only mirror, exactly like tile and stage batches. A marker-less
  update under a mirrored drawer or panel node stays visible through
  `is_in_call_context`.
- Keep `voice-channel` and `voice-participant:*` channel-list rows
  outside the call set, so server tags in the channel list still hide.

## Audit follow-up

- Name `prejoin`, `activity` and `drawer` in the cheap root guard of
  `touches_call_surface`. A batch whose only call-family id was a
  standalone `prejoin`, an `activity-panel` or a `drawer-settings`
  carried none of the older roots, so the marker scan never ran and
  the batch took the cosmetic path. The full marker scan still
  decides, so a plain activity feed or drawer stays filterable.
- Flag `voice-sheet`, `voice-overlay`, `panel-drawer`,
  `drawer-settings` and singular `voice-tile` in
  `is_call_surface_id`, with token and compact matches. The byte
  markers already named them, but the tree flag did not, so a later
  marker-less update of their descendants was not protected by
  `is_in_call_context`.
- Clear stale `hidden` and `detached_parents` entries in
  `UiTree::upsert_props` when a node becomes a call surface. A
  `Create` that reuses an id with no `Delete` or Root 0 kept the old
  hide in the mirror; a forwarded call batch never cleared it, and a
  later child list could detach the live surface.
- Leave `com.discord.main.MainActivity` `configChanges` stock. It
  omits `density`, `layoutDirection`, `colorMode` and `fontScale`
  that `com.discord.nativeapp.MainActivity` declares, but tapping
  another call and opening the voice drawer are not configuration
  changes, so the omission cannot cause the black screen or the grey
  drawer on this path. Adding the flags without a matching
  `onConfigurationChanged` handler would keep stale density and font
  resources instead of recreating, so change it only with a device
  trace that shows a configuration change at the failure.

## Astra review follow-up

Codex GPT-6.3-Astra at max reasoning reviewed the fix and edited
`lib.rs`. It replaced compact substring matching with complete token-run
matching shared by the batch check and the persistent mirror, so names
such as `invoice-card` and `callListener` stay filterable while the call
families still match. It added a persistent call-surface set, tightened
child-edit, node-cap, prop-cap and list-translation handling, cleared
stale hides on reused surfaces and the Sleepy row on forwarded reuse or
deletion, and added regression tests for shortened-parent promotion,
intermediate edits, root resets, invalid edits, caps, near-limit props,
streaming parents and oversized prop batches. Astra hit its usage limit
during its own arm64 build step; the host suite and rebuild were completed
here.

## Earlier tests and build

- Add `voice_drawer_and_prejoin_batches_keep_their_fill_and_children`:
  a `voice-drawer-settings` batch with a black `BACKGROUND` fill and a
  decoration child, a `prejoin-drawer-settings` batch, and a later
  marker-less update all stay visible and unrewritten.
- Extend the forwarded-batch and id-detector tests with the new ids.
- Add six audit regression tests: the standalone root guard, a
  standalone `prejoin`/`activity-panel` forward with an unparented
  decoration node, the sheet, overlay, drawer and singular tile id
  set, marker-less updates under those nodes, stale-hide clearing on
  a reused id, and a recreated call surface staying in its parent's
  child list. Each fails on the unfixed sink.
- `cargo test -p quiet`: 84 passed. Hook tests: 6 passed. Strict Clippy
  passes, including the `--tests` pass.
- `discord/tools/build-quiet.sh` writes the sink template
  `b3af1a28…` (570,640 bytes).
- `discord/scripts/02-patch.sh discord/build/360200`: 64 applied, 27
  skipped, 0 failed. Gateway anchor `READY_SUPPLEMENTAL` at `0x80fb68`,
  host build `16d03aa86305`.
- `discord/scripts/03-build.sh discord/build/360200
  discord-alpha-360.0-patched` writes the unsigned APK
  `5f83cae0…` (241,457,798 bytes). Its packaged `libplg.so` is
  `4d48ee62…` (570,640 bytes) and contains the hardened matcher.
  `zipalign -c -P 16 4` and `check-no-js.sh` pass.
- Sleepy Signer signed the staged APK on the connected Pixel 10 Pro as
  `b7824508…` (242,644,536 bytes) with `CN=sleepy`; `adb install -r`
  installed it over `com.discord`, and `dumpsys package` reports
  `versionCode=360200`.

## Later gift button and server-tag rebuild

The same sink template and APK were rebuilt later on 2026-12-14 for the
Nitro gift button and residual server-tag pass described in the
[360200 note](android-360200-2026-12-14.md). That build used template
`15343b21…` (572,992 bytes), packaged sink
`1fcd5e05…` (572,992 bytes), unsigned APK `449ee7ed…` (241,460,150 bytes),
and phone-signed APK `2009ca1f…` (242,644,536 bytes) installed over
`com.discord` at `versionCode=360200`. The call-switch matcher and its
tests are unchanged.

## Live captures at 19:43:38 and 19:45:33 CET

The handoff's `logs/android-black-screen-2026-12-14/` and `followup-1945/`
cover the same process, PID 32560. Both window dumps show a visible,
focused main window with `HAS_DRAWN`. The app layer persists. The crash
buffer and exit history show no corresponding crash or ANR. Audio and
guest activity continue. The two `gfxinfo-summary.log` files show 93,550
and 96,598 frames, a gain of 3,048. These counters cannot tell you what
pixels reached the screen or whether taps reached the call controls.

| Time (CET) | What the filtered logs show |
| --- | --- |
| 19:42:30–32 | A tile reaches `Window` with `app_drawn=true`. Motion reports 16 and 44 delivered frames, all presented directly. |
| 19:42:33.373–.635 | Back navigation starts, the PiP source rectangle clears, the fallback reader closes and reopens, and a stream window detaches. Offscreen tracking starts. The 961-op channel switch takes 145 ms. H.264 output changes from `External` to `HardwareBuffer`. |
| 19:42:33.697–19:42:34.386 | Sleepy reports 22 and 8 collapses. The first is 64 ms after the switch timing line. The counts identify neither the views nor the affected batch. |
| 19:42:38.703–.708 | Three host surfaces report `Gone`, `hidden=false`, and `app_drawn=false`. |
| 19:43:08.805 onward | At least one stream binds again with `app_drawn=true`. At 19:43:14.161, one drawn frame plus 30 direct presentations account for all 31 deliveries. |
| 19:45:15–19 | Another visible binding, a decoder keyframe request, two direct presentation samples (15 and 41 frames), and reader teardown occur while you still see black. |

Across all ten distinct Motion samples, `drawn + presented_direct` equals
`delivered`. Direct presentation explains the zero draw counts. The
reader abandonment, unknown buffer, GraphicsTracker, and allocator errors
cluster around surface changes and teardown. They establish churn, but
do not establish a codec failure or a GPU hang. A tile going offscreen
can also be an expected part of leaving a call.

**Assessment.** The leading hypothesis is an interaction between a
Sleepy tree edit and Discord's video handoff. The sink defects below
reproduce in host tests. Confidence that one caused this particular
black screen is limited. The old diagnostics cannot link an edit to a
tile, and a stock overlay, renderer, or PiP transition remains possible.
A missing collapse line cannot rule out a previous hide or list rewrite.

## What changes in the unsigned build

- In the decoded 360200 host, `leyline/vc` creates a `voice/f6` for
  `video` before `sh/s1` sets the stream. `voice/f6` checks attachment,
  visibility, and the global visible rectangle. `leyline/s7` and `r7`
  can move the view to an overlay independently of its slot. The sink
  now recognizes `video`, `streamId` (486), `portalKey` (736),
  `portalSlot` (737), and the tile, portal, and stage IDs in `libapp.so`.
  This includes clearing a binding. Ordinary `player` media remains
  eligible for filtering.
- Before applying edits, the sink checks the previous call paths and
  both ends of a move, including a removal described only by indices.
  It mirrors the entire affected batch without applying new hides,
  haptic changes, or settings rewrites. A reparented settings row also
  loses its press interception. Root 0 releases the old tree.
- A late binding can arrive after Android has already applied
  `hidden=true` as `View.GONE` in `sh/g1`. Clearing a Rust flag leaves
  that view hidden. The sink restores its own visibility and size
  overrides from the latest guest values, including intentional hides.
  It preserves wrapper fills, constraints, and press handlers.
- A shortened list in `leyline/gd.c` needs the full guest list at the
  first affected edit. Subsequent edits use guest indices again. The
  sink skips cosmetic changes above 4,096 ops but still mirrors up to
  16,384 ops. It skips extra list repairs when a cached child has moved
  or been deleted. The old list stays available for the guest's own edit.
- `leyline/gd.k` numbers word lists across the batch. Removing a nested
  list can invalidate a later patch. The sink keeps these values in
  order even when suppressing decorative media.

The decoder, HWUI, PiP, voice signaling, and gateway hooks are unchanged.

## Host validation

The host build passes 97 quiet tests, 6 hook tests, and strict Clippy
for both the sink and its tests. The synthetic 961-op case checks that
only the outstanding child edit changes. It uses no captured payloads.
The patch stage reports 64 applied, 27 skipped, and 0 failed. It uses
`READY_SUPPLEMENTAL` at `0x80fb68` for host build `16d03aa86305` because
360200 lacks both message slots.

| Artifact | SHA-256 prefix | Bytes |
| --- | --- | ---: |
| Arm64 template | `ec9d7f48` | 583,840 |
| Configured `libplg.so` | `12c06ac7` | 583,840 |
| Unsigned APK | `cd95c267` | 241,470,998 |

Of the 12,926 APK entries, only `lib/arm64-v8a/libplg.so` differs from
`449ee7ed…`. It matches the configured sink. The archive passes CRC,
`zipalign -c -P 16 4`, and `check-no-js.sh`. Package and ABI checks
confirm `com.discord`, `360200`, and `arm64-v8a`. The previous phone
build `2009ca1f…` remains the last confirmed install.

## Check the handoff on the phone

1. On a later authorized run, switch A → B → A with audio only, then
   with multiple video tiles. Switch to chat and back. Try the drawer,
   back gesture, mute, and other call controls. Check the PiP button and
   the call notification separately. Confirm ordinary media and the
   gift and server-tag filters still work outside the call.
2. Record the tap time, whether audio and controls respond, and when
   the picture returns. If black persists, allow at least 30 seconds
   before trying recovery. Use the handoff's `logs/collect-android-logs.sh`
   to capture the interval from before the tap through recovery.
3. Keep only the timed technical evidence. Compare `ld-perf`, Motion
   delivery and presentation totals, host surface states, reader changes,
   UI manager errors, focus, and frame deltas with `quiet: collapsed`,
   `quiet: call UI`, and any UI filtering shutdown warning. Deduplicate
   repeated sink lines. Exclude frames, headers, tokens, screenshots,
   and conversation content.
4. If reproducible, repeat the same sequence after turning off
   `declutterUi`, `hidePendingCounts`, `hideProfileDecorations`,
   `hideServerTags`, and `noHaptics`. Restart between runs and restore
   your settings afterward. This isolates UI filtering while retaining
   the rest of the patch suite. If both runs fail, check the stock
   overlay and presentation lifecycle next.

The new `quiet: call UI` sample gives the source (`marker` or `mirror`),
action (`pass` or `repair`), input op count, and elapsed microseconds in
the sink. Each outcome emits at most one sample per second. A repair
undoes an earlier override or translates an outstanding edit. The
fast path with UI filters off can bypass sampling. No sample contains
view, stream, or account identifiers.
