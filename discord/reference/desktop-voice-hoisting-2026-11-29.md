# Voice channel hoisting — 2026-11-29

Phoenix 0.1.0.2334 can move the voice channel you joined to the top of the
channel list and leave it there until you join another. The move is the guild
experiment `2025-12_voice_channel_hoisting`; it is not controlled by the
per-guild `channel_hoisting` setting that the gateway filter already forces
off.

## Evaluator

The experiment id appears once in the executable string table at file
`0x5352974`. One RIP-relative reference loads it from a generated evaluator at
file `0x17f7e3a1`:

```text
push rbx
sub rsp, 0x90
mov r8, rsi
mov rsi, rdi
lea rdx, [rip + disp]   ; 2025-12_voice_channel_hoisting
```

The evaluator looks the assignment up, reads its treatment at `+0x3c`, and
returns a pair of booleans: both flags for treatment 1, one flag for treatment
2, and `(false, false)` for no assignment or any other treatment. The
analytics path at `0x179836cf` is the only other reference to the id.

The loader finds the evaluator from the 17-byte prefix and checks that its
`lea` target holds the id. It writes `31 C0 31 D2 C3` (`xor eax, eax;
xor edx, edx; ret`) over the started prologue. The function returns a register
pair, so no hidden result pointer is involved, and the prologue never runs.
The patch is written once during prepare, before Discord's threads.

## Assignment filter

The gateway filter also removes any `2025-12_voice_channel_hoisting` entry
from `guild_experiments` or `experiments` in READY, READY_SUPPLEMENTAL and
per-guild settings updates, and the HTTP filter does the same for the
`/experiments` response. An absent assignment is the untreated path the
evaluator already has. The filter is a second layer; the evaluator patch does
not depend on where the assignment arrived.

An earlier launcher build wrote a `2025-12_voice_channel_hoisting` key into
the local `libdiscord.experiment_overrides` preference. That override did not
take effect and is believed to have disturbed the reaction experiment store.
The key is gone from `device_prefs.json` and its backup, and the cleanup block
is removed from the launcher.

## Validation

- `cargo test -p sleepy-quiet`: 51 passed.
- `cargo clippy -p sleepy-quiet --all-targets --all-features -- -D warnings`
  and the nightly workspace Clippy gate pass.
- `sigscan check`: the six known misses remain; every other locator passes.
- An isolated start logs `hoisting: voice channel experiment disabled` and
  exits without a fatal signal.
- Ten warm starts prepared in 3.61 ms median (3.53–3.74 ms). A cold scan took
  1.25 s. The new evaluator locator is in the shipped seed.
- The loader is
  `3e3731ec8c0bd5f6032090f665ec11938cdf170d9fb417f19967cd7fa28cd29b`,
  1,305,408 bytes. The seed is
  `675476c62db3efecfd0d3e57ef31f61c0c5d7cde521dbd3a4fb7791e2c8a7e8e`,
  23,038 bytes.

The running client keeps its earlier loader inode until the next start. A
logged-in visual check of the channel list is still pending.
