# Android call-stage black screen and gate fallback, December 12, 2026

## Symptom and device logs

Switching calls on 359.9 (`359209`) still sometimes turned the screen black
while taps kept animating; leaving via the notification or PiP restored it.
The phone is on the Android 17 DP11 build.

A logcat capture at the black-screen moment showed:

- `DiscordMedia`: a second video decoder (`stream=472`, 1280x720, native
  HardwareBuffer path) was created and its `ImageReader` was abandoned
  immediately.
- The `JNISurfaceTextureContext` native thread exited, the main thread
  logged `Surface::createEvilTwin ... Previous surface was connected ...
  undefined`, and a later `SurfaceTexture` consumer was abandoned.
- `DiscordMedia` marked the tile `visible=false reason=shell`, and three
  seconds later `GraphicsTracker` reported `Tried to deallocate non dequeued
  buffer` with a failed `Codec2-GraphicBufferAllocator` deallocate.
- The app stayed alive: no ANR, no `com.discord` tombstone, the window was
  `HAS_DRAWN`/`shown`, and `dumpsys gfxinfo` kept counting presented frames.
  `UIManager.applyOps failed` never appeared.

So the app did not crash and the host kept applying batches; the call stage
lost its video surface while the UI tree was rewritten.

## Cause

`lib/arm64-v8a/libapp.so` names the call stage with the `stage-call` family:
`stage-call-title`, `stage-call-grid`, `stage-call-body`, `stage-call-drawer`,
`stage-call-camera`, `voice-stage`, `call_stage`, `callstage` and
`conjure-pip-under-stage-call`. None of those were in the sink's
`CALL_SURFACE_MARKERS` or `is_call_surface_id`; the batch prefilter listed
`stage` as a cheap root but no marker used it.

A batch carrying only stage ids therefore reached the normal filter path.
Hiding a tag or decoration under the stage could rewrite its child lists or
detach a node, the shell then considered the video tile invisible, and the
surface was released while the stage stayed on screen. That matches the black
call view with working input.

## Sink fix

- Added nine markers to `CALL_SURFACE_MARKERS`: `stage-call`, `stage_call`,
  `stagecall`, `call-stage`, `call_stage`, `callstage`, `voice-stage`,
  `voice_stage`, `voicestage`.
- Added the `stage call`, `call stage`, `voice stage` and `voice call` token
  sequences and the compact `stagecall`, `callstage`, `voicestage`,
  `voicecall` needles to `is_call_surface_id`.
- `profile-stage`, `stage-section`, `stage-channel` and
  `voice-participant:33` stay non-call, so profile decoration and settings
  hides are unchanged.

Tests: 62 `quiet` + 6 `hook` pass with strict Clippy. The sink template is
`db93eab5…` (578,944 bytes); the 359209 patch suite applies 66 targets with
0 failures. The unsigned APK is `235eba99…` (249,360,672 bytes), and its
`libplg.so` contains the new markers. Installation is held until the phone is
out of its voice call; replacing the app during a call is not allowed.

## Inline access-gate fallback

The same pass ported astral-app/astral #1073 to `patches/libapp-gate.mjs`.
When the `0xcdc364` evaluator prologue changes, the patcher now looks for the
inlined grant: `ADRP+ADD` to an access experiment string, a `B.EQ` to that
reference, `mov w8,#2` and a nearby `strb w8,[xN]`, then NOPs the one branch.
Zero or more than one match fails closed. `--self-test` covers the decoders
and a synthetic grant. On the stock and patched 359209 `libapp.so` the scan
finds exactly one real branch at `0x217b86c`; the evaluator patch still runs
first, so this build is unchanged.

## Second black screen on the installed build

The phone had `235eba99…` installed; its `libplg.so` hashes to `b226582e…` and
contains the stage markers. At 17:02:52 the call bound a new video tile
(`stream=2980`) and the screen went black again. The capture shows:

- Tiles 16 through 20 bound and detached every 3 to 15 seconds, each binding
  reconfiguring MediaCodec output surfaces.
- `ImageReader_JNI: Unable to acquire a buffer item ... more than maxImages
  buffers` every 5 seconds on the main thread, followed by a full-screen
  `ImageReader-1080x2411f1m1` abandon.
- `Surface::createEvilTwin` on the new tile, plus `GraphicsTracker` and
  `Codec2-GraphicBufferAllocator` deallocate failures.
- No ANR or tombstone, the window stayed `HAS_DRAWN`, and the UI filter logged
  no collapse, rewrite or warning during the window.

So the sink was not filtering the stage. The full-screen reader belongs to the
PiP snapshot/overlay path, and the call UI still tried PiP while the manifest
forbids it: 177 `setPictureInPictureParams` aborts (`Current activity does not
support picture-in-picture`) in the session. `fb.h` was already a no-op, but
`fb.j` still reached `fb.i` from `onResume`, `onStop` and
`onWindowFocusChanged`, and `fb.l` still updated the params. `fb.i` builds the
snapshot/cover that can stay opaque when the PiP entry fails.

**Fix.** The first attempt no-oped `fb.i` and `fb.l` alongside `fb.h`, but a
device test of the native PiP button and the call notification showed native
PiP is expected to work, and both still went black. The final build restores
the stock PiP path instead: both activities set
`supportsPictureInPicture="true"`, and `fb.h`/`fb.i`/`fb.l` and
`ExternalPipModule` are stock again. The snapshot/cover diagnosis above is
why the PiP-disabled build could not enter PiP. The video tile churn and
ImageReader exhaustion themselves stay in the stock media engine.

The rebuilt unsigned APK is `2e3d489c…` (249,431,836 bytes), with the sink
unchanged at `b226582e…`. Installation and the PiP button, notification and
call-switch checks are pending.

## Follow-up

After the install, switch calls and confirm the stage stays drawn. If a black
screen still appears, capture the same logcat window and check whether the
filter logged `collapsed` nodes in a `stage-call` batch; if it did not, the
remaining failure is in the stock video/HWUI path, not the sink.
