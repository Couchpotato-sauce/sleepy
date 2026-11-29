# Voice channel hoisting — 2026-11-29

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
- An isolated start logs `boosting: section kind skipped` and exits without a
  fatal signal; the fallback builder path was exercised with
  `SLEEPY_NO_BOOST_KIND=1`.
- `sigscan check` still reports the six known misses; every other locator
  passes.
- The loader is
  `e6412b1787ed07068f77f262111c651e0489441826ac9643da9d93fa330d5052`,
  1,301,648 bytes. The seed key is version 5 and the seed is
  `5c68454c3b091a885a84cab3a0c4a831af24cb07856eac465e4c1bbabb37b700`,
  22,627 bytes.

The running client keeps its earlier loader inode until the next start. A
logged-in visual check of the channel list is still pending.
