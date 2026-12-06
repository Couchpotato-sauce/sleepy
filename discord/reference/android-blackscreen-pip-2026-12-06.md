# Android black-screen and PIP audit, December 6, 2026

## Scope and method

Read-only review of the native sink, UI hiding, video and call paths for the
358207 tree. A free Tinsel Alpha run returned early traces and the free Flint
1.1 retries returned full reports; their findings are below. The early traces
confirmed that the manifest keeps `supportsPictureInPicture=true` on the main
activity and that no Sleepy patch touches the PiP entry or
`VideoStreamViewManager`. No device was attached; no APK was signed or
installed by this audit.

## Findings

1. **The PiP black screen matches the Android 17 DP11 HWUI failure.** The
   RenderThread aborts in `AutoBackendTextureRelease` when HWUI releases
   Discord's video `TextureView` layer. `VideoStreamViewManager.smali:521-534`
   creates `Ldg/h`, which extends `TextureView`; the tree uses the stock
   manager and the old blank-video/EGL workaround is not in the patch source.
   This is a ROM/renderer failure, not a Sleepy edit.
2. **No Sleepy patch disables PiP.** The manifest flag is present. The call
   activity and the video view are stock; the patch suite changes the settings
   activity, telemetry, network and UI filters, not the PiP activity.
3. **Black screens at launch or channel switch are not explained by the video
   path.** The known channel-list freeze is a mix of the old UI-lock hazards
   (fixed: reentrant lock, panic guard, hidden-node cap) and the stock client's
   GC/buffer-queue ANR on Android 17. A device trace is still needed for a
   specific launch/channel black screen.
4. **The AMOLED settings activity and the UI hiding rules can blank a surface
   only when a matched view is the surface root.** The 358207 patch suite does
   not add a new blank-video or EGL edit; any such case needs the sanitized
   `SLEEPY_LOG_UI` id to identify the matched component.
5. **The UI hide props zeroed opacity, alpha and scale, which can force an
   HWUI layer.** `hide_props` wrote `OPACITY`/`ALPHA`/`ACTIVE_OPACITY`/`SCALE*`
   to zero and `apply_hide` wrote those props.
   `android-ui-stability-2026-11-28.md` notes that opacity forces an offscreen
   HWUI layer and the old `opacity: 0` hide props were a second abort trigger.
   Fixed in the December 6 rebuild: those writes are gone; hidden/gone and
   zero-layout remain. This is UI-filter hardening, not a verified PiP fix.
   See the [call UI note](android-call-ui-2026-12-06.md).
6. **MainActivity `configChanges` lacks density, layoutDirection, colorMode
   and fontScale.** `AndroidManifest.xml:166` lists keyboard, keyboardHidden,
   orientation, screenLayout, uiMode, screenSize and smallestScreenSize; the
   nativeapp activity at `:497` also lists the four missing entries. A config
   change outside the list can recreate the activity and its TextureViews,
   which can re-surface the abort as a black or failed PiP. Confidence: low;
   adding the four entries is a low-risk candidate but unvalidated. Do not
   change without a trace.
7. **No Sleepy patch blanks or finishes the call view.** No
   `createViewInstance`, `onDropViewInstance`, `setVisibility(GONE/INVISIBLE)`,
   `removeAllViews` or `finish()` match in the patch scripts; the sink protects
   stream ids and never emits `Delete`. Audio focus and call state are also
   untouched; the notification reflects channel membership, not media health.

## Device-check leads

- `IncomingCallActivity` does `runBlocking` on the UI thread at three sites
  (`anr-audit-3485.md:26-46`).
- `MediaEngineNativeConnections` duplicate registration can kill the media
  scope; the supervisor-job fix is unverified on hardware
  (`anr-audit-3485.md:48-64`, `:229-231`).
- `MarkupParsers` uses an `Infinity` LRU age (`anr-audit-3485.md:66-81`).
- JS media callbacks swallow `Throwable` (`call-disconnect.md:94-121`).

These are device-diagnosis leads, not verified 358207 regressions.

## Recommendations

- Capture a device crash buffer and a frame trace for a PiP failure before
  changing code. If the trace is the HWUI `AutoBackendTextureRelease` abort,
  the only stable fallback is the documented blank-video workaround, which
  keeps video tiles blank; do not treat it as a fix.
- Verify 358207 on the phone with a voice call, then a video call, then PiP.
  The 358207 build does not change the video path, so a new failure is most
  likely in the Discord host or the ROM.
- For a launch/channel black screen, collect the sanitized UI ids and the
  crash/ANR status; do not collect screenshots, private content or raw logs.
- The MainActivity `configChanges` gap is a candidate; do not add the four
  entries without a crash/recreation trace.
- `claude-codex` agreed: no video-path change is justified without an
  on-device 358207 crash/frame trace for PiP and sanitized UI ids plus
  crash/ANR status for a launch or channel-switch black screen. The rebuilt
  sink applies the separate UI-filter fixes from the
  [call UI note](android-call-ui-2026-12-06.md); it does not change the video
  or PiP path.
