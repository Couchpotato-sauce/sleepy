# Desktop camera artifacts — 2026-11-28

## Symptom

Some people's cameras freeze or show artifacts for about a second, sometimes,
while the rest of the call is fine. It is not tied to the local camera or to
the call's audio.

## Evidence

- The H.264 camera streams decode through OpenH264 at 1280x720 or 896x504.
  The `view-diag` counters show 0 lost packets, 0 decode errors, 0 dropped
  frames and under 7 ms jitter.
- The affected streams are H.265 and decode through `vulkan-video`. Their
  `view-diag` counters also show 0 decode errors and 0 dropped frames, so the
  frames decode; the losses happen earlier.
- The jitter buffer refuses some keyframes from the sender:
  `video_jitter::h26x_packet_buffer: H.265 keyframe refused: its parameter
  sets are not all in the frame, so no GoP starts`, with
  `missing=["VPS", "SPS", "PPS"]`. The following packets have no GoP, so
  `video_jitter::ref_finder::seq_num_only: Generic frame has no GoP, dropping
  frame` repeats until a keyframe is accepted. The receiver asks for a new
  keyframe after 200 ms and the stream resumes.
- Three such bursts happened in a 35 minute call: 21, 4 and 4 dropped frames,
  which is about 0.7 s, 0.13 s and 0.13 s at 30 fps plus the keyframe wait.
- The same sender's H.265 stream trips two `cros_codecs` warnings for every
  frame: the reference picture set (RPS) length does not match the decoded
  picture buffer (DPB) length, and a reference picture appears in more than
  one RPS list. The decoder reports this as against the H.265 specification
  and decodes anyway. The stream is non-compliant, not the decoder.
- A separate 38 s burst at 14:11:58–14:12:36 hit both H.265 camera tiles
  together when the call started. The main thread drew at about 1 fps
  (`main_draw_ms` about 530 ms); the H.264 tiles never stalled. This is the
  Vulkan-video frames reaching the host's CPU BGRA path at bind time, not a
  decode failure, and it settles once the call is up.

## Why the receiver cannot fix it

- The 2233 jitter buffer has an H.264 SPS/PPS tracker
  (`h264_sps_pps_tracker`) but no H.265 equivalent. It refuses a keyframe
  whose parameter sets are not in the frame instead of reusing the last ones.
- The 2334 media engine embeds the same `H.265 keyframe refused` and
  `Generic frame has no GoP` strings and has no H.265 parameter-set tracker,
  so a 2334 port would not change this path.
- There is no supported receive-codec switch. `LIBDISCORD_VIDEO_CODEC_PROBE`
  is a build-time path constant for the in-process encoder survey, and
  `DISCORD_DESKTOP_VIDEO_FORCE_UNSUPPORTED` is for the GStreamer video player.
  The codec probe's machine output lists encoders only. Hiding Vulkan Video
  would also remove the only working H.265 decoder on this host and does not
  change what the sender transmits.
- The engine has a codec denylist (`video_deny_codecs`,
  `set_video_codec_denylist`). The launcher now exports
  `LIBDISCORD_VIDEO_DENY_CODECS` when `excludeH265` is true in `quiet.json`;
  the engine's env reader loads that variable, and its codec parser accepts
  `H264`, `H265`, `HEVC`, `AV1`, `AVC` and `VP8`. The value's list delimiter
  and whether a denied decoder makes the sender negotiate H.264 are not yet
  verified on the live connection. The engine also has a built-in VA-API
  driver denylist, which is separate.

## Current evidence at 16:15

Since the 15:06 start the journal holds 245 `video_jitter` lines, 208
`Generic frame has no GoP` lines and 4 `H.265 keyframe refused` lines. In the
16:05–16:15 window alone there were 51 no-GoP drops and 9 keyframe requests,
so the fault was active during this audit. The count is intermittent: a later
five-minute window had none, consistent with the sender only sometimes
starting a keyframe without VPS/SPS/PPS.

## Opt-in H.265 receive experiment

`quiet.json` now accepts a top-level `excludeH265` key (default `false`). The
launcher exports `LIBDISCORD_VIDEO_DENY_CODECS=H265` for the next launch when
it is true. If the engine understands the value, the decoder advertisement
should omit H.265, the sender should negotiate H.264, and the no-GoP stalls
and the H.265 DPB VRAM should disappear. It is not enabled by default because
the value format and the fallback behaviour are unverified.

Test at the next restart:

```sh
# enable, restart when no call is active, then join a call with that camera
discord-phoenix-quiet set excludeH265 on
tr '\0' '\n' < /proc/$(pgrep -f '^/opt/discord-phoenix/usr/bin/discord-phoenix')/environ |
  grep '^LIBDISCORD_VIDEO_DENY_CODECS='
journalctl --since -15min -o cat | grep -cE 'Generic frame has no GoP|keyframe refused'
amdgpu_top -p | grep discord-phoenix
```

If the camera is black or the H.265 warnings persist, set it back to `off`,
restart, and keep the sender-side workaround. The setting costs quality and
bandwidth if H.264 is used for 1080p Go Live.

## Shipped mitigation

Package 35 adds `cros_codecs=error` and `libdiscord_voice=error` to the
launcher's `RUST_LOG`, which filters the **journal**. The per-app file sink is
separate: `libdiscord.log` is the media engine's debug logger and kept writing
(23,959 lines in 5.5 minutes at 15:12). Package 38's loader redirects opens
under `discord-phoenix/logs/` to `/dev/null`, so the file log cannot fill the
disk; the journal keeps errors and the voice-jitter warnings. Neither change
decoding; the short freezes remain until the sender's encoder includes the
parameter sets in every keyframe or Discord adds an H.265 parameter-set
tracker.

## Verification

```sh
journalctl --since -10min -o cat | grep -c cros_codecs
journalctl --since -10min -o cat | grep -c 'H.265 keyframe refused'
journalctl --since -10min -o cat | grep -c 'Generic frame has no GoP'
grep -E '^(Rss|Pss|Anonymous|Swap):' /proc/$(pgrep -f '^/opt/discord-phoenix/usr/bin/discord-phoenix')/smaps_rollup
```

Package 36 keeps `video_jitter` at `warn` while `cros_codecs` stays at
`error`, so the journal shows the keyframe and no-GoP warnings again. Package
38's loader discards the per-app file logs, where the per-frame decoder spam
was actually written; the journal greps remain valid. After the next restart
and a call with an H.265 camera, the `cros_codecs` count should stay at zero
(or true errors); the keyframe and no-GoP counts show whether the sender's
stream still has the fault.
