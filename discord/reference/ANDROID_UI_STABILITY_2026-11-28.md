# Android channel list, views and call rendering — 2026-11-28

## Symptoms

- The channel list sometimes stops scrolling or updating.
- Other views occasionally bug out.
- During a call, parts of the screen go dark and the app stops responding
  until the call ends; joining another call clears it.
- After leaving a call, "Waiting for Voice Server" can be seen before the next
  call connects.

## UI-op fixes

- **Direct applyOps calls were not serialized with the UI-op path.**
  `w_call_void_method_a` filtered `GuestHost.applyOps` batches and called the
  original without `UI_LOCK`, while `GuestHost.invoke` UI batches and the
  native `apply_ops` helper take that lock. Two threads could mutate
  UIManager's tree at once. The direct path now holds the same lock for the
  apply call, including the unchanged path.
- **Collapsed nodes are remembered.** A promo row is created in one batch and
  updated later with only a subset of its props; the old per-batch set
  forgot the decision and the row could become visible again or be left
  half-hidden. `HIDDEN_NODES` keeps the decision until the node is deleted or
  a new root replaces the tree.
- **Hidden nodes no longer get `opacity: 0`.** Opacity on Android forces an
  offscreen HWUI layer. The hide props now use hidden/visible, zero layout and
  an empty press list only, so hiding a view does not allocate a layer for it.
- **Video and call rows are not matched by the fallback.** The row exclusion
  now covers `voice`, `stage`, `thread`, `call`, `guild.action:` and `guild-`
  ids; single-word labels are only hidden for nodes that are not a channel,
  DM, user, guild, call, stage or thread.
- **Video tiles keep Discord's direct renderer.** Discord's
  `2026-03-surface-direct-renderer` experiment is enabled and the view hands
  WebRTC a Surface built from the TextureView's SurfaceTexture while the
  TextureView consumer is still connected. Android logs
  `Surface::createEvilTwin ... unsupported and undefined`, but the call
  remains smooth. Forcing `setUseSurfaceDirectRenderer(false)` with
  `DISCORD_STOCK_VIDEO_SURFACE=True` (23:04 build) wedged the renderer in the
  next call: HWUI logged
  `dequeueBuffer failed, error = -110; switching to fallback` every 4 s, each
  frame waited out the dequeue timeout, and the system raised an
  input-dispatch ANR. The option is now off by default and a previously
  patched tree is restored on the next patch pass.

The unit tests still cover the Settings promo rows, a channel named Shop or
Store, the gift and billing Settings rows, and the pending badges. A test
helper clears `HIDDEN_NODES` between cases because the set is production
state.

## The RenderThread abort

`adb logcat -b crash` shows the crash is not a Rust panic:

```
Fatal signal 6 (SIGABRT) in RenderThread
Abort message: frameworks/base/libs/hwui/AutoBackendTextureRelease.cpp
  Invalid GrBackendTexture. Width==63, height==63, format==1, usage==0x300
#04 libhwui AutoBackendTextureRelease::AutoBackendTextureRelease
#05 libhwui DeferredLayerUpdater::apply
```

This is Android's HWUI releasing a deferred `TextureView` layer. Discord's
video tiles are `VideoStreamTextureView` (a `TextureView`), so a call with
video is one trigger. The other was the old hide props, which set
`opacity: 0` on every collapsed row and so created an offscreen HWUI layer
for each one. Hiding now uses layout and visibility only; the abort has not
recurred since. `Surface::createEvilTwin` appears in both renderer modes and
is not a reliable signal for the abort. The device is on an Android 17 DP11
build (`blazer:17/DP11.261030.003`); the loader cannot intercept a system
`abort()`, so if the abort still happens the safe workaround is to avoid
video tiles until the OS or Discord fixes the HWUI release path.

## Waiting for voice server

The status is `CONNECTION_STATUS_WAITING_FOR_VOICE_SERVER` in
`liblibdiscord_wasm_host.so`; the app is waiting for the gateway's
`VOICE_SERVER_UPDATE` after the voice-state op. The sink does not listen to
`VOICE_SERVER_UPDATE` and the native/Java blocklists never touch voice hosts
or paths, so the loader adds no delay there. There is no local constant or
request that can safely shorten the server allocation; the UI-lock fix keeps
the wait from blocking the view tree while it resolves.

## Verification

- Android sink: 19 tests passed; clippy `-p quiet -- -D warnings` clean.
- The 23:04 build (`e7fa1a3b…`) forced the stock renderer and froze; the
  corrected APK `50306bfb…` restores the experiment and was phone-signed and
  installed over `com.discord` at 23:16, `versionCode=357205`.
- The frozen process was replaced by the install; the HWUI abort logs above
  are from the earlier build.
