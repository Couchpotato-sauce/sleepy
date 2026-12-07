# Desktop channel-list scroll and voice pin, December 6, 2026

## Symptoms

- The channel list keeps jumping/scrolling to the bottom.
- A voice channel pins to the top of the channel list after joining; it should
  stay in place and reverts after leaving.

## What was verified

- The running client mapped the installed loader at the time of the report;
  the gateway `channel_hoisting` false override and experiment strip were
  active.
- `claude-codex` and the [sidebar audit](desktop-sidebar-audit-2026-11-29.md)
  agree that writing `channel_hoisting: false` into a settings-looking object
  is not proof the native sidebar reads it. The 2334 trace shows the
  experiment controlling waveform and highlight; its default/control is `0`.
- The guild-experiment wire shape uses the Murmur3 hash `2268936098` in tuple
  slot 0. The old matcher only checked string names, so it missed the real
  `READY.d.guild_experiments` form.
- The channel sort rewrites any nested `channels` array on `READY`,
  `READY_SUPPLEMENTAL`, `GUILD_CREATE`, `GUILD_UPDATE` and `INITIAL_GUILD`.
  It cannot run on `VOICE_STATE_UPDATE` or `CHANNEL_UPDATE`. The live
  comparison tied it to the bottom jump: with the sort off the jump stopped.
- With the sort off, a joined voice channel still moves to the top and
  reverts on leave, so the pin is neither the sort nor the experiment. The
  store's 189 `user_guild_settings` blobs contain `guild_id`, `muted` and
  `message_notifications` but no `channel_hoisting` key, so 2498 does not
  persist that setting.

## Changes shipped

- The experiment matcher accepts the numeric hash in tuple slot 0 and in
  `id`/`experiment_id`, plus the `"2268936098"` map key. Tests cover the tuple
  and object forms.
- A flat `sortGuildChannels` quiet.json gate now defaults `false`; the sort
  caused the bottom jump, so set it to `true` only for a snapshot-reorder
  test. The `sort_guild_channels` function itself is unchanged.
- The gateway logs, at info level, when it rewrites channel order, forces
  `channel_hoisting` off or strips the voice-hoisting experiment. The lines
  contain the event name only.
- Loader `b9deb55e2a99ed6add10362c21ee3ac41a20ffd6c59f7b5469fedf0f9fbc5e65`
  (1,197,472 bytes) is installed with the default-off sort. The client that
  started at 12:26 still maps `4bf40679…`; restart to map the new build.

## Test steps

1. Restart Discord when you are not in a voice call.
2. Scroll test: confirmed. With `"sortGuildChannels": false` the bottom jump
   stopped. The key now defaults off, so no hand edit is needed after the
   restart.
3. Pin test: launch with `SLEEPY_LOG_PATH` pointing at a writable file. Join
   and leave a voice channel. Read only the `gateway:` lines:
   - `channel_hoisting forced off` and `voice hoisting experiment stripped`
     prove the filters ran.
   - If the pin remains while both lines appear, the native sidebar uses
     another path; the store evidence above already points there.
   - `channel order rewritten` no longer appears with the sort off.

## Open

The user has ruled out the experiment; `claude-codex` agrees it only styles
the waveform/highlight. The native Active Now path can contain a channel's
**only** row, so a `Div::id` hide or a branch flip is unsafe: it can remove the
row or its only click target.

The 2498 producer is at `0xbb3bcda`; it writes the grouping flag at
`0xbb3cb95` (model `+0x48`) and sets `+0x4a` from the accumulated flag. The
append helper called at `0xbb3ca62` and `0xbb3cb20` is `0xbbe0b4d` (an earlier
note wrote `0xbbe0f4d`). It appends candidates; the grouping decision also ORs
the flag with the candidate count, so clearing the flag alone is insufficient.
The renderer emits Active Now after the ordinary ranges, so the branch alone
does not explain a top pin. There are no verified replacement bytes.

`claude-codex` (December 6, second pass) found **no verified safe patch for
2498**. Keep the snapshot sort off. A `Div::id` hide or a renderer branch flip
can remove a channel's only click target. Clearing model `+0x48` alone fails
because the grouping predicate ORs it with a non-empty filtered candidate set,
and Active Now emits after the ordinary ranges, so that branch alone cannot
explain a top pin.

The opt-in trace, gated on build ID `d4213d3f…` and matching instructions:

- **Admission:** at `0xbb3c906` record only ZF from the `0xbb3c902` compare
  (`rax == [r14+0x58]`). Count the paths with `[rsp+0x448]` at `0xbb3c89d`,
  `al != 0` at `0xbb3c8b8`, and `[rsp+0x98]&1` at `0xbb3c8f0`. A skipped
  comparison is not a mismatch.
- **Candidates:** count appends at `0xbb3ca62` and `0xbb3cb20` separately;
  match `[rsi+0x90]` inside the helper; `[rdi+0x10]` is the pre-append length.
  At `0xbb3cba9` read booleans `[r12+0x48]` and `[r12+0x4a]`. At `0xbbe101c`
  (inside the `0xbbe0b4d` helper) record `bpl&1` and filtered count `r15`.
- **Renderer:** at `0xeda630a` record `A/B/C/N` from `[rsp+0x20]`, `rbp`,
  `[rsp+0x218]` and `[rsp+0x60]`; at `0xeda66f6` whether `[rsp+0x13c]` enables
  the tail. Ordinary ranges are `[0,A)` and `[B,C)`; Active Now is `[C,N)`.
- **Emission:** at `0xeda6983` inspect the final 24-byte descriptors at
  `[rsp+0xd8]`, length `[rsp+0xe0]`. Tags `0x06`/`0x0f` resolve `+8` against
  the `0xd8`-stride snapshots at `[rsp+0x70]`. Log only target counts by
  partition, order/category match, and whether the stored parent or position
  changed; never IDs, pointers or payloads.

Pass/fail: before, during and after joining, each eligible channel must appear
exactly once in its expected category and order, and its row must still select
or join the right channel. Zero ordinary copies plus one Active Now copy rules
out hiding it. If emission order is unchanged while the UI moves, trace the
viewport or alternate rendering instead.

The loader's channel sort is gated by `sortGuildChannels` (now default off)
and is set to `false` in the live config. The live test with it off confirmed
the pin is native.

`claude-codex` mapped the 100825 path: the producer is `0x15912916`, the
joined comparison `0x15913556`, the grouping helper `0x1590003d`, the append
`0x1590449b`, and the descriptor builder `0xd59f239`. Active Now is still a
tail, emitted after the ordinary ranges, so the branch alone does not explain
a top pin. Clearing the model flag alone cannot stop grouping. **No safe patch
was established.** The exact paired descriptor/admission probes and pass/fail
rules are in the [100825 hoist and scroll note](desktop-100825-hoist-2026-12-06.md).
The checked-in trace is [`desktop/trace/pin_trace.gdb`](../desktop/trace/pin_trace.gdb);
both `voice` and `scroll` groups pass offline on 100825 and reject 2498.

**Unresolved, December 7:** the Active Now guess was wrong. Setting
`ACTIVE_CHANNELS_REMOVED` stops that section from being built, but a joined
voice channel still moves to the top and the list still jumps. The partition
at `0x1591229c` only filters descriptors and cannot promote a row. AGY and
codex quota exhaustion stopped the binary trace before a verified promotion
path or patch was found, so no candidate ships. The trace and holder probes
above remain diagnostics for the viewport path only.
