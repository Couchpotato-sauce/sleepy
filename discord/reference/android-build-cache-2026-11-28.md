# Android build cache and call audit — 2026-11-28

## Build cache

`03-build.sh` now keys apktool's staging tree to a content manifest of the
decoded tree. The manifest covers `smali*`, `res/`, `assets/` and the host
libraries; it excludes `build/` (apktool's output) and
`lib/arm64-v8a/libplg.so` (relinked by `native-sink.py`).

- An unchanged tree reuses `build/apk`, so only changed payloads are packed.
- A changed tree deletes the staging tree first, which keeps the old
  deleted-file hazard away: a file removed from `res/` cannot survive in
  `build/apk`.
- A libplg-only or settings-only change keeps the cache; apktool still imports
  the updated lib and `classes4.dex` is replaced after the build.

Measured on the 357.5 tree:

| Build | Time |
| --- | --- |
| First, empty staging | 32 s |
| Second, unchanged tree | 8 s |

The second run logs `decoded tree unchanged; reusing apktool staging`. A test
that appended a marker to the staged `libplg.so` while the cache was warm
showed the marker in the built APK, so a native-sink rebuild is not lost.

The manifest tool is `discord/tools/tree-manifest.py`.

## Call audit

A Pixel 10 Pro call on 2026-11-28 was captured with `adb logcat` and filtered
to system/voice tags. No message content was read or recorded.

### Voice connection

`libdiscord_gateway::voice_diag` timings for the join:

- `op4_sent` at 75.6 s
- `VOICE_STATE_UPDATE` at 75.8 s
- `VOICE_SERVER_UPDATE` at 75.9 s
- `voice dial opened` 488 ms later
- `voice dial connected` 904 ms after the dial started

The gateway answered in about 258 ms and the RTC dial completed in under a
second. The "Waiting for Voice Server" screen is Discord's status while it
waits for `VOICE_SERVER_UPDATE`; the sink does not listen to that event and
the native and Java blocklists never touch voice hosts. There is no local
constant or request to shorten the server allocation.

### Surface warnings

During the call start Android logged:

```
E Surface: Surface::createEvilTwin created. Previous surface was connected.
E ConsumerBase: [SurfaceTexture-...] abandonLocked: ConsumerBase is abandoned!
```

`createEvilTwin` is a `TextureView`-backed `Surface` reconnecting while an old
consumer is still connected. Discord's video tiles are `VideoStreamTextureView`,
so this is the same `DeferredLayerUpdater`/`TextureView` area as the
`AutoBackendTextureRelease` abort. The call did not abort in this capture.

### Audio

The audio HAL logged a non-stereo `AudioChannelLayout{layoutMask: 63}` and the
`Multichannel Downmix To Stereo` effect was rejected; `AudioFlinger` also
blocked a write for 651 ms once. These are system audio-path warnings, not a
sink filter.

### UI work

`guest-turns` reports `turn_us_p95` around 25–31 ms and `render_ms` around
3–4 s per 30 s. The native UI filter sees only a few dozen `ui:` events per
30 s in a call. No sink panic or JNI abort appears in the capture.

### In-call memory

`dumpsys meminfo com.discord` during the call, in kB:

| Bucket | PSS | RSS |
| --- | --- | --- |
| Native heap | 209,748 | 215,096 |
| Dalvik heap | 51,268 | 57,876 |
| Code | 119,104 | 295,116 |
| Graphics | 171,344 | 171,344 |
| **Total** | **617,051** | **834,084** |

`EGL mtrack` is 118,712 kB and `GL mtrack` 52,632 kB inside the graphics
figure. Swap is zero. The sink's own allocations are not visible as a
separate bucket; there is no growth signal in the 30 s `guest-turns` samples.
