# Android call switch, PiP and voice drawer, December 14, 2026

## Report

You join a call, tap another call, and the screen sometimes turns black
or the app stops responding; only the PiP window or the call notification
brings it back. Earlier the voice settings drawer also opened grey
instead of black.

## Fresh evidence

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

## Fix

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

## Tests and build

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

## Still unverified

- The phone-signed copy `b7824508…` is installed over `com.discord` at
  `versionCode=360200`; do not uninstall.
- On the phone, join a call, tap another call, open the voice settings
  drawer, and use the PiP button and the call notification. A black
  screen with no `quiet: collapsed` line in that window points at the
  stock video or HWUI path, not this filter.
