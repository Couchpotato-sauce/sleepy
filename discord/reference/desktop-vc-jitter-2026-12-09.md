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

## Three-branch fix, later on December 9

The earlier NOP at `0x1588_85ff` only covered the joined-id admission. The
101081 producer at `0x1588_79bb` appends **every** channel to its ordinary
snapshot vector first (`call 0x1584f107`, destination `[rsp+0xd0]`), and then
appends a second copy to the hoisted vector (`Vec::push` at `0xb3331d2`,
destination `[rsp+0xf0]`) through three branches:

| RVA | Stock bytes | Meaning | Patch |
| --- | --- | --- | --- |
| `0x1588_85a1` | `75 15` | paired selected/active flag is set | `90 90` |
| `0x1588_85b6` | `74 2f` | active-set test missed; go to the joined check at `0x1588_85e7`, else push | `eb 2f` (skip the push; the joined check follows) |
| `0x1588_85ff` | `74 b7` | channel id equals the joined id | `90 90` |

`sigscan ... dis 0x15888590 48` confirms the shape: `cmp byte ptr
[rsp+4a8h],0; jne 0x158885b8` at `0x15888599`/`0x158885a1`, `test al,al; je
0x158885e7` at `0x158885b4`/`0x158885b6`, `mov rax,[rsp+4a0h]; cmp
rax,[r14+58h]; je 0x158885b8` at `0x158885f3`–`0x158885ff`, the shared push
block `lea rdi,[rsp+f0h]; call 0xb3331d2` at `0x158885b8`, and the skip target
`jmp 0x158885ce` at `0x15888601`. The enclosing function is
`0x158879bb`–`0x15888b5b` (4512 bytes). All three sites and the bounds match
the patch guards.

`voice_pin.rs` now checks the 101081 build, the enclosing function, the exact
stock bytes at all three sites, and writes the three patches in one
`write_code_batch`. Every channel is already in the ordinary vector, so
skipping the hoisted admissions leaves each row once, in category order, and
stops the repartition that shifted the list when other members joined or left
active voice channels. `SLEEPY_NO_VOICE_PIN=1` keeps the stock branches.

Sandbox start logged `voice pin: hoisted voice rows disabled @ 3 branches`
and reused all 17 locators. Loader `eea0693b…` (1,203,056 bytes), package
`0.1.0.101081-9` (`49425c56…`, 362,456,995 bytes), installed to the system and
rootless paths. The live join/leave check is pending the next restart outside
a voice call. The check must distinguish a row **order** change (the hoisted
vector, fixed here) from a viewport **reveal** of the joined row: if the row
keeps its category position but the list still scrolls it into view, the next
target is the reveal path at the retained list, not this producer. Also verify
that the explicit **Pin to top** context action still moves its channel to the
top; it is expected to use a separate path, and `SLEEPY_NO_VOICE_PIN=1`
restores all three stock branches if the two behaviors turn out to share one.


## Emitter and reveal, later on December 9

The three producer admissions only empty the hoisted-pointer vector; the
visible top-of-category promotion is the emitter's active-row path. The
101081 emitter at `0xd50f440` reads snapshot byte `+0xcb` at `0xd50f864`
(`45 8a be cb 00 00 00`) to choose the category/active row builder. The loader
now writes `45 31 ff 90 90 90 90`, so the marker reads zero and the row takes
the normal path. The scheduled reveal in `0xd5abfbf` builds the
`channel-list-scroll` key and calls the seek at `0xd5ac1f5`
(`ff 15 a5 a3 19 0b`), now six NOPs; the secondary registration at
`0xd5ad22c` takes its null-result path (`74 46` to `eb 46` at `0xd5ad293`).
All sites are guarded by the exact build ID, the enclosing function, the
stock bytes and one `write_code_batch`; `SLEEPY_NO_VOICE_PIN=1` keeps the
stock code. Loader `eea0693b…` (1,203,056 bytes), seed `35590fc9…` and
package `0.1.0.101081-9` (`49425c56…`, 362,456,995 bytes) are installed; the
joined-row and scroll checks remain for the next restart. The Div filter also
covers the new `guild-badge` family ids for the server tags that reappeared in
messages and the DM/Friends list.

## Result

The owner confirmed the channel-list jitter is gone after the emitter and
reveal patches. The top-of-category pin was the client's category-follow
setting, not a loader patch, so it needs no code. The three producer sites and
the two reveal sites stay on; `SLEEPY_NO_VOICE_PIN=1` still restores stock.
Loader `d9d1d005…` (1,209,760 bytes), seed `31b13f4f…` and package
`0.1.0.101081-14` (`e610a772…`) carry the same voice patches.
