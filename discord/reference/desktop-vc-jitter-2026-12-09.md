# Desktop VC-list jitter review, December 9, 2026

## Symptom

In a guild with many voice channels, the 101081 channel list moves slightly
when people join or leave a VC. It is a small vertical shift, not the older
jump to the bottom.

## What is shipped

`declutter.voiceSummary` (default on) hides Div ids that start with
`voice-summary` or `voice-category-anchor`, the voice-waveform summary and the
retained list's voice-category anchors. The loader also NOPs the joined-channel
forced-include in the channel-list producer at `0x1588_85ff` (function
`0x1588_79bb`), so joining a VC no longer adds a hoisted copy above its
category. The gateway still forces `channel_hoisting` off, strips the
`2025-12_voice_channel_hoisting` assignment and sets
`ACTIVE_CHANNELS_REMOVED`; `sortGuildChannels` stays off. Loader `433f4076…`
(1,198,896 bytes) carries the changes; the running client maps the older
loader until the next restart. The hides and the NOP are measured hypotheses
and are not live-confirmed yet.

## Model reviews

- AGY Claude Sonnet 5.5 returned `RESOURCE_EXHAUSTED` (429, third-party
  quota) before it produced a report. The quota reset was about 4.8 hours
  away.
- The free stealth Crux pass read the loader and binary and reported:
  `voice-category-anchor-*` is present in the 101081 binary and is not
  matched by any loader rule; the residual movement is most likely the
  retained channel list's voice-anchor reflow on `VOICE_STATE_UPDATE`, not
  the gateway sort, the hoisting experiment or the Active Now build. It
  proposed extending the voice hide to the exact prefix
  `voice-category-anchor`. That prefix now ships under the same
  `declutter.voiceSummary` key. The anchor may still be a required reveal or
  scroll target, so the live check must confirm that selecting and joining a
  channel still scrolls correctly; the pass could not inspect 101081 offsets
  or run the client.
- The free Flint retry was still running at the time of this note.

## Verification

Restart only after any voice call ends and run with `SLEEPY_LOG_UI=1` and a
real `SLEEPY_LOG_PATH`. The loader logs each hidden id with digits replaced,
for example `ui id: voice-summary hidden=true`, and no channel ids or chat
content. Reproduce a join and leave in a guild with several occupied VCs.
Pass: the list stays still, the summary area is gone, every channel still
appears once in category order, and selecting or joining a channel still
works. If the summary hide is ineffective or the list jumps, revert the key
and trace the 101081 retained-list viewport per the
[100825 hoist note](desktop-100825-hoist-2026-12-06.md); do not add a
scroll-writer patch from the older offsets.
