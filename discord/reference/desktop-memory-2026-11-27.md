# Desktop memory — 2026-11-27

This note records the in-call measurements and the trim decisions for the
native Phoenix 2233 loader. It is evidence for the settings in
`quietctl.py`; do not restart the client during a call.

## Measurements

| Build | State | RSS | Anonymous | File-backed | Heap arena | In use |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Package 29 | in a voice call | 397–416 MiB | 184–195 MiB | 201–230 MiB | 123–135 MiB | 112–118 MiB |
| Package 30 | in a call after restart | 382–431 MiB (308 after a text trim) | 176–187 MiB | 192–250 MiB | 104–108 MiB | 99–104 MiB |
| Package 31 | after the 22:30 restart, first trim | 406 MiB | 137 MiB | 269 MiB | 94 MiB | 79 MiB |

`malloc_trim` reports only 4–17 MiB free in the arena. The rest is live
allocation: the heap and the allocator's other arena, not pages the loader can
drop. The launcher already sets `MALLOC_ARENA_MAX=2`,
`MALLOC_MMAP_THRESHOLD_=131072`, `MALLOC_TRIM_THRESHOLD_=131072` and
`MALLOC_TOP_PAD_=65536`.

The largest resident mappings on package 29 were:

| Mapping | Resident |
| --- | ---: |
| client executable | 181 MiB |
| anonymous heap | 81 MiB |
| second anonymous arena | 35 MiB |
| message cache (`cache.sqlite`) | 19.5 MiB |
| graphics libraries | 20 MiB |
| other shared libraries | 41 MiB |

Client code and the message cache refault after a trim. A text trim measured
394 MiB → 308 MiB → 376 MiB within eight seconds while the file-backed part
went 214 MiB → 128 MiB → 196 MiB. Shortening the text interval therefore
changes the instantaneous reading, not the steady-state working set.

## What the trim thread does

- Reads `/proc/self/smaps` once per cycle and uses that snapshot for the file,
  library, rodata and text passes. Package 30 read it up to four times; package
  31 reads it once.
- Runs `malloc_trim(0)` and the file/library passes every
  `SLEEPY_HEAP_TRIM_SECONDS` (60 s), and the text passes every
  `SLEEPY_TEXT_TRIM_SECONDS` (120 s).
- Pages one cold anonymous mapping to swap every
  `SLEEPY_PAGEOUT_SECONDS` (300 s), up to `SLEEPY_PAGEOUT_MAX_KB` (64 MiB).
  The default skips the main `[heap]`; `SLEEPY_PAGEOUT_HEAP=1` includes it.
  `SLEEPY_NO_PAGEOUT=1` disables the pass.
- Clears the kernel's referenced bits immediately before each pageout pass and
  waits two seconds before reading them. Without that, a page touched once
  during startup stays referenced forever and the 70% cold threshold never
  matches. Six live samples put the 64 MiB arena at 35–40% referenced at +2 s
  and 42–49% at +10 s, so 2 s/70% selects it and 10 s/40% would reject it.
- Starts a block at every four-character permission field, including the
  `---p` guard after an arena. The first live pass found no candidate because
  the parser accepted only `r*` headers: the guard's zero counters overwrote
  the 47 MB arena before it. A live replica after the fix finds 29.7 MB RSS at
  49.7% referenced.
- Records the actual `Swap` delta from `smaps_rollup`, the requested bytes,
  the candidate count and `madvise` failures. A range is remembered only after
  a successful call, so a failed one is retried next pass.
- Skips unnamed 8 MiB mappings, which are thread stacks, and mappings below
  4 MiB resident. A mapping must be mostly anonymous and at most 70%
  referenced to qualify.

`MADV_PAGEOUT` preserves the values: a later access faults the page back from
swap. The pass is one mapping per interval and remembers the range, so it
does not swap a hot heap repeatedly. A kernel without `MADV_PAGEOUT` fails the
call and continues. This host uses zswap (zstd): the live arena would show a
29.8 MB immediate RSS drop, but roughly 10–15 MB is the realistic sustained
saving after the active pages refault.

## What not to do

- Do not raise `SLEEPY_PAGEOUT_HEAP` while a call is active without watching
  audio. The main heap contains active UI and voice buffers.
- Do not lower the text interval to make a single RSS reading look smaller;
  the pages refault when Discord draws.
- Do not drop clean executable or library pages while they are in use. The
  existing passes already do this and the resident set returns.
- Do not replace a mapped `libphoenix.so` in place. `install-user.sh` replaces
  it by rename so the running process keeps the old inode.

## Verification

```sh
rg 'pageout:|clean text:|heap: arena' ~/.local/share/discord-phoenix/quiet.log
tail -f ~/.local/share/discord-phoenix/quiet.log
sigscan /opt/discord-phoenix/usr/bin/discord-phoenix check
```

After a restart, expect `pageout: enabled every 300s, up to 65536 kB per pass`
and, after five minutes, `pageout: swapped ... kB from 1 cold mapping(s)`.
