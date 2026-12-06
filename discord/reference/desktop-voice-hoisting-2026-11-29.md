# Voice channel hoisting — 2026-11-29

> Superseded by
> [`desktop-voice-hoisting-2026-12-05.md`](desktop-voice-hoisting-2026-12-05.md).
> The experiment only styles the row, but the per-guild `channel_hoisting`
> setting is the ordering switch. The loader now forces that setting off and
> removes the experiment assignment, and keeps the snapshot position sort.

## Symptom

Joining a custom voice channel can show that channel at the top of the guild's
channel list. The client draws the list in the order it receives.

## Experiment

The public `VoiceChannelHoistingExperiment.tsx` source and the 2334 binary
agree that `2025-12_voice_channel_hoisting` only supplies
`enableWaveformIcon` and `enableHighlight`. The generated evaluator at file
`0x17f7e3a1` returns those two flags, and the row view reads them for styling.
The experiment does not order the list, so the loader does not patch it.

The only other reference to the id is the exposure logger at `0x179836cf`.
The earlier `libdiscord.experiment_overrides` value did not take effect; it is
gone from `device_prefs.json` and its backup.

## Channel order

A separate `GuildOptInSections` path builds the **Voice Channels** section and
can add an Active Now section. The sidebar's builder at `0xcf17b28` receives a
pre-ordered `Vec` of `0xd8`-byte channel snapshots; no local comparison of the
active channel against the list was found. `CHANNEL_CREATE` and
`CHANNEL_UPDATE` decode a full channel, and an omitted `position` becomes `0`,
so removing the field does not preserve an earlier position.

The current filter keeps the server's positions and sorts each guild
snapshot's `channels` array by `position`, with the channel id as a stable
tiebreak, in READY, READY_SUPPLEMENTAL, `GUILD_CREATE`, `GUILD_UPDATE` and
`INITIAL_GUILD`. This neutralizes an array reorder that leaves positions
unchanged. It cannot undo a server-side position change; that remains a
server order and needs a logged-in observation to distinguish the two cases.

## Validation

- `cargo test -p sleepy-quiet`: 49 passed.
- `cargo clippy -p sleepy-quiet --all-targets --all-features -- -D warnings`
  and the nightly workspace Clippy gate pass.
- An isolated start logs `boosting: section kind skipped`, the builder patches
  (`section rows skipped`, `section header skipped`, `label blanked`) and exits
  without a fatal signal; `SLEEPY_NO_BOOST_KIND=1` exercises the builder layer
  alone.
- `sigscan check` still reports the five known misses; every other locator
  passes, including the host allocator.
- The loader is
  `2e2c7758881611d868dfcf2508d88576197c015226d3f256587b1d01e3369be6`,
  1,303,008 bytes. The seed key is version 6 and the seed is
  `0ee96e898b00094db116dcf044ce6795d4c971d728927d3190ced1fd8056569c`,
  22,685 bytes.

The running client keeps its earlier loader inode until the next start. A
logged-in visual check of the channel list is still pending.
