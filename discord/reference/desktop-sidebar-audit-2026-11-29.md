# Phoenix 2334 sidebar audit — 2026-11-29

> Final state: the loader uses the kind branch below and sorts guild
> `channels` by position with an id tiebreak. It does not rewrite or remove
> positions. Voice ordering remains server-position-driven for real server
> moves. The later [hoisting fix](desktop-voice-hoisting-2026-12-05.md) forces
> the per-guild `channel_hoisting` setting off and removes the experiment
> assignment; the sort stays.

This audit starts at loader commit `13360ac` and distinguishes later working
copy changes from that commit. The stock Linux x86-64 Phoenix 0.1.0.2334 ELF
has build ID `cbe4ba16fbcb47d4653b5a666f7dd6f65bcbb825`. Addresses below are
ELF virtual addresses; `.text` and `.rodata` addresses also equal file offsets
in this build. You can reproduce the trace with `sigscan`, `objdump`, and
`readelf` against `discord/build/desktop-2334/root/usr/bin/discord-phoenix`.

## Server Boosts

The section builder at `0xd1115d7` uses an output pointer. Its writes at
`0xd111d33` and `0xd111d38` copy two halves of one 32-byte optional child to
output `+0x18`. The construction paths include an icon, a number badge, and a
`NEW` label; those writes do not identify the exact gem drawn on screen. The
header child at `+0x40` and `boosts-row` ID at `+0x60` are separate. Blanking the
label or returning an absent child does not remove a layout row.

The `13360ac` detour zeroes the owned child without running its host destructor,
which can leak it on every rebuild. Its non-unwinding `extern "C"` boundary
also cannot safely pass a host unwind, and its prologue-only locator does not
verify the output layout. The working copy removes this detour.

### Registration is not row production

- The descriptor at `0x1a4fcaa0` (file `0x1a4fbaa0`) has relocated callbacks
  `+0x00 → 0xd110fed`, `+0x08 → 0xd1115d7`, and `+0x10 → 0xd110f08`. Its
  kind at `+0x20` is `0x0a`.
- The call at `0xd0c3947` resolves through GOT slot `0x1ade2fc8` to
  `0xcf2d401`. The registrar appends one `0x28`-byte descriptor. The caller
  ignores its return and sets up the next registration separately. Registry
  enumeration at `0xe5c4e98` uses the actual vector length. Missing-kind lookup
  at `0xe5c4f5b` returns `0xff` at descriptor `+0x20`. The renderer checks that
  sentinel at `0xcefd3d6` and follows an optional-child fallback at `0xcefd548`.
- But the sidebar calls the independent kind producer at `0xcf181d8` through
  `0x17f6a71a` to `0x17f682fe`. At `0x17f68588` the producer tests `AL & 8`;
  when set, `0x17f68594` appends kind `0x0a` to its byte vector. The collection
  step at `0xceb6257` filters only kind `0x01`. At `0xcf18da0`–`0xcf18dc8`, the
  sidebar turns each surviving byte into a 24-byte row before the renderer
  performs the descriptor lookup. Omitting registration alone can therefore
  leave an empty slot even though the lookup handles the missing descriptor.

### Omit the kind before layout

On this build, use the unique anchor at `0x17f68588`:

```text
A8 08 74 0D 48 8D 7C 24 10 6A 0A 5E E8 72 66 7C F1
```

At `0x17f6858a`, change `74 0D` (`je`) to `EB 0D` (`jmp`). Both branch forms
land at `0x17f68599`, the stock path that does not append the boost kind. The
skipped call targets the byte-vector append at `0x972ec0b`. It increments the
vector length only when called. The following kinds, registry entries, stack,
and Rust-owned return fields stay intact. Guard the exact bytes and reject
ambiguous matches. The fixed `site + 17 - (site + 2 + 2)` arithmetic is not an
independent target check; if you add one, decode the actual displacement and
verify the destination is in the same function.

The working copy uses this branch instead of the registration skip. An isolated
startup reported the new patch; you still need a logged-in visual check for the
label, icon, and slot. The independently produced `boost-goal` row is not kind
`0x0a`; verify it separately. Legacy builder edits are not needed to omit this
kind and do not substitute for the producer patch if it misses. The producer
patch is startup-only; a live setting toggle cannot restore the omitted kind.

## Voice channel ordering

The stub at `0x17f7e3a1` returns the host's untreated `(false, false)` pair in
`AL` and `DL`, without a hidden result pointer. The caller at `0xcf17d3b`
stores the flags at view `+0x55c` and `+0x55d`; the first gates the waveform
style helper. The traced consumers use the flags for waveform and highlight
presentation. This is not a verified ordering fix.

A separate `GuildOptInSections` path builds the **Voice Channels** section.
The helper at `0x17f703b3`, called at `0xcf1805f`, appends filtered `0xd8`-byte
candidates and derives a flag from the candidate count and model `+0x48`. The
branch at `0xcf19348` gates `divider-active-now`, `active-now-header`, and
channel rows. The ordinary list already honors the partition boundaries at
`0xcf18fc1` and `0xcf192d3`. Do not force the late branch or early-return false
from the helper: either change can break row membership. The producer lead
`0x17f824e6` writes those model fields, but the trace does not establish which
join drives that producer or identify a stock path that keeps every row in
order. A split-string reference to `channel_hoisting` is part of the experiment
name comparison, not proof of a typed per-guild settings read.

### Gateway position is not a partial update

- `CHANNEL_CREATE` and `CHANNEL_UPDATE` both enter `0x19c1b110` and decode a
  full channel before branching on the name. The JSON map visitor at
  `0x1a01c290` maps `position` to tag 5 via `0x1a00ed65`. Its case stores the
  integer at `0x1a01d48f` and sets a presence flag. With no position, the
  finalizer at `0x1a01e606`–`0x1a01e618` chooses zero. The converter copies the
  result into typed `Channel.position` at `+0xb8` (`0x1a1235bc`).
- The voice type (`2`) does not take the old-state path guarded by `0x4000a`
  at `0x19c1be84`. The ordinary channel reducer at `0x19a9b840` passes the full
  object to the store at `0x19a9c0c3`; the existing-entry path at `0x19a51077`
  swaps the complete `0xc0` bytes. Removing a zero `position` does not preserve
  an earlier nonzero one.
- The signed position comparator at `0x17f66e50` orders `9999` after smaller
  positions when it is used in the ordinary ascending sort. That does not
  bypass category or active-section grouping, preserve old placement, or
  distinguish a bot update from a legitimate administrator move. Do not use
  `9999` as an unconditional rewrite for all voice channels.
- The [Modify Guild Channel Positions endpoint](https://discord.com/developers/docs/resources/guild#modify-guild-channel-positions)
  documents that bulk reorders emit multiple `CHANNEL_UPDATE` events. READY
  and `GUILD_CREATE` can repopulate from guild snapshots; do not assume a
  normal live move takes that path or that a bot caused the reported behavior.
  Distinguish an existing channel gaining an active-section row from a newly
  created channel or an actual server position change before choosing a fix.

## Loader review

- The evaluator locator at `hoisting.rs:29` accepts the first function with a
  matching literal prefix. The stock call passes ID length `0x1e` at
  `0x17f7e3b9`. Check that full identity and require one match before patching
  new builds. `locs::VERSION` is still `4`; bump it when shipping changed
  loader-local scans and regenerate the seed. An old cache can otherwise miss
  the new key and scan even when the packaged seed has a hit.
- The named experiment matcher at `filters/gateway.rs:157` in `13360ac` does
  not match a [guild experiment tuple](https://docs.discord.food/topics/experiments)
  whose first field is the numeric Murmur3 hash `2268936098`. Tests that supply
  only string names do not cover the wire shape. Keep the match scoped to
  experiment containers rather than deleting matching keys in unrelated
  objects. Writing `channel_hoisting: false` into a settings-looking object
  is not evidence the native sidebar uses it.
- The response replacement at `http.rs:552` needs the host allocator. The
  current seed resolves `alloc 0x970e711` and `dealloc 0x97113f9`, and a live
  probe validated the allocation, so response bodies can be replaced. A seed
  that records a miss must still be treated as request-only; do not introduce
  unverified allocator ownership.
- The launcher diff only indents the existing `fi` and `chmod` lines. Their
  scope is unchanged, and `bash -n` passes. The existing path-based backup and
  `chmod` follow symlinks; treat the same-user data directory as trusted, or
  harden the file opens separately. No new imports are unused under Clippy.

## Upstream and checks

- Sunbird `096e1b5..036e89d` contains Android icon-alias and Frida packaging
  fixes, not a Linux loader update. [Sunbird PR #262](https://github.com/sunbird-tools/sunbird/pull/262)
  at `e64cdf453a53ae39059f5c566c6290bed8c82b01` shows bounded FIFO eviction,
  first-seen deduplication, revision-checked publication, and coalesced
  repaint. Its 256-dequeue limit caps a batch, not the queue. The sidebar fix
  does not need a worker or a cache.
- [Zed/GPUI](https://github.com/zed-industries/zed/tree/a36d4850f3c087bfef8a3552e2e15d72d97efdf4)
  conditionally adds whole children, and `UniformList` reserves space based
  on the item count. Keep activation separate from canonical item order.
  These are design references, not a source of Phoenix offsets.
- The baseline passed 51 loader tests, six release tests each for `phoenix-hook`
  and `phoenix-sigs`, both Clippy gates, and `bash -n`. Offline `sigscan check`
  exited 1 for the five documented misses. `sigscan scan` found one boost kind
  anchor, in `0x17f682fe` at `+0x28a`.

The audit did not start, attach to, restart, or install the user client and did
not read live dispatch data. Logged-in validation is pending.
