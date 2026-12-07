# Android call-time taps and UI filter, December 6, 2026

## Symptoms

- Tapping channels in the channel list while in a voice call is broken.
- Black screens and UI freezes during calls; leaving the call resolves them.
  Rebooting the phone does not help.

## What codex verified

- The 358207 UI wire is still version 1 with a 12-entry table (opcodes 1-11);
  `revive` still carries one little-endian `i32`. The prop table appends seven
  keys (991-997) without renumbering `on`, `press`, `streamId` or the hide
  props. There is no new call-state opcode. An unknown opcode or value tag
  forwards the whole batch before touching the mirror.
- **Tap suspect:** the UI filter changes the tappable tree. `resolve_hidden`
  can hide wrappers and descendants; `apply_hide` clears `on`; a hidden ID
  stays hidden across partial updates, and `revive` was forwarded without
  reclassifying it. Pruning above 16,384 tracked or 8,192 hidden nodes could
  discard a live parent's child list, and a later filtered `ChildEdits` could
  rebuild from the incomplete list. `filter_invoke` does not handle touch.
- **Freeze suspect:** a freeze that clears on hangup in the same process is not
  the HWUI `AutoBackendTextureRelease` abort. The synchronous UI filtering
  (`UI_LOCK`/`UI_TREE`) can stall busy call batches, and the hide props zero
  opacity, alpha and scale, which can force an HWUI layer. The video/PiP
  RenderThread `SIGABRT` is a separate, process-fatal Android 17 DP11 failure;
  the blank-video workaround avoids it but leaves video/PiP black by design.

## Fixes shipped in the sink

- `NodeOp11` (`revive`) now clears the whole subtree's hidden and detached
  state, so descendants hidden by `collect_descendants_hidden` cannot keep a
  revived call surface blank.
- The UI filter forwards the batch and turns off UI filtering for the process
  when a batch exceeds 4,096 ops or the mirror exceeds 16,384 nodes / 8,192
  hidden. It no longer prunes a live tree into a partial child list.
- `OPACITY`, `ALPHA`, `ACTIVE_OPACITY`, `SCALE`, `SCALE_X` and `SCALE_Y` are
  no longer written by `hide_props`; hidden/gone and zero-layout props remain.
- Tests: 51 `quiet` + 6 `hook` pass; clippy clean. Sink template is
  `dd2d9ffd…` (556,840 bytes; packaged sink `6e0d8f98…`).

## Artifact

`discord/dist/discord-alpha-358.7-patched-unsigned.apk` is 271,932,236 bytes,
SHA-256 `e5d426b72b174ea78ea9597200cf3f6b4dbec67feabc76484d4e0abe829ed71f`.
It is unsigned; sign it with Sleepy Signer over `com.discord` and never
uninstall. ADB disconnected before this build could be installed; the phone
still has the earlier pre-gate build.

## Device checks

1. In a test guild, tap between two empty text channels before, during and
   after an audio-only call. Check the right channel is selected, scrolling,
   long-press and mute still respond. Minimize the call in Discord.
2. If taps still fail, turn off `declutterUi`, `hidePendingCounts`,
   `hideServerTags`, `hideProfileDecorations` and `noHaptics`; restart between
   calls. If that restores taps, re-enable one filtering rule at a time.
3. For the freeze, repeat audio-only, one video tile, then enter/exit PiP.
   Record the first failing transition, whether audio and controls respond,
   and whether hangup restores the same process or the app restarts. Do not
   collect screenshots, payloads, private content or raw logs.
4. If the fixed signature is `Fatal signal 6` with
   `AutoBackendTextureRelease`/`Invalid GrBackendTexture`, the blank-video
   workaround is the only documented stable fallback; it keeps video/PiP black.
