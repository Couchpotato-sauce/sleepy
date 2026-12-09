# Desktop size and string-filter audit, December 9, 2026

## Scope

Read-only review of the 101081 loader and its filter tables for duplicated
string storage and repeated matching work. The goal was a smaller and faster
loader without a behavior change.

## Measurements

- The stripped loader is 1,198,896 bytes after the voice-anchor hide, the
  joined-channel NOP and the font-constructor revert. Its
  `.text` is 840,856 bytes, `.rodata` 161,663 bytes, `.eh_frame` 94,324 bytes
  and `.gcc_except_table` 22,164 bytes. Strings are a minority of the image.
- Production string literals in `sleepy-quiet` have about 3.4 KB of exact
  duplicate source bytes, mostly short constants such as
  `discord-phoenix`; LLVM merges identical literals, so the compiled saving
  is not measurable.
- The prefix tables already use the `packed!` newline blob, so they store no
  delimiter arrays or per-entry pointers. The `-`/`_` variants are a few
  hundred bytes; normalizing every Div id once to remove them would add a
  copy and a branch to the draw path for no measurable image saving.
- The gateway declutter prefilter already uses a 256-byte first-byte table
  and 64-byte AVX-512 VBMI blocks, and the HTTP blocklists use packed host
  and path strings.
- A release benchmark of `classify` over eight representative ids measured
  about 930 ns per id. A prototype that ran `memchr::memmem::find` before the
  case-insensitive window scan measured about 1.00 µs per id, slower for the
  short ids; it was not applied. Normalizing every id to drop the `-`/`_`
  variants was also not justified on this corpus.
- A full `opt-level = "z"` build saved about 56 KB but raised warm prepare to
  17 ms; the shipped profile keeps dependencies at `z` and `sleepy-quiet` at
  `s`. `panic = "abort"` would break the `catch_unwind` boundaries, so it
  stays off.

## Changes

- `declutter.voiceSummary` now also hides ids that start with
  `voice-category-anchor`, the retained list's voice anchors. The loader also
  NOPs the joined-channel forced-include at `0x1588_85ff`; the patch adds code
  but the style-default font construction removal saves 2,448 bytes, so the
  net loader is 832 bytes smaller than the anchor-only build and 792 bytes
  larger than the pre-port image.
- No string table was rewritten: the measurements do not support a
  behavior-safe size win, and rewriting the matchers for a few hundred bytes
  would raise the risk on every Div id.

## Android

The Android sink had the measurable repeated work: `upsert_props` ran many id
matchers on the same props and each matcher rebuilt the lowercase token
vector. It now keeps the last eight ids and tokens per thread. A 200,000
lookup host benchmark measured 34 ns cached against 879 ns uncached, about 25
times faster; one classification drops from about 11.4 µs to 1.3 µs. The sink
grows by 4,920 bytes to 563,248. The cache holds accessibility ids and their
tokens only. The Android repository's
`discord/reference/android-359204-2026-12-09.md` records the benchmark and
the artifact hashes.

## Model passes

AGY Claude returned 429 before producing a report. Flint 1.1 timed out; Muse
Ember returned an incomplete turn; Beam 1.0 Contributor hit its 60-turn cap
without a report. Crux Alpha produced the `voice-category-anchor` lead. SubQ
Savant and Glyph Cluster were still running when this note was written; the
paid model quota was exhausted until the weekly reset.

## Checks

The desktop unit tests (80), release hook/sigs tests, both strict Clippy runs,
`cargo audit` and `check-fixture.sh` pass with the same five known misses.
The change adds no unsafe code, no network or file writes, and no new
dependency. The Android change keeps 53 sink tests and 6 hook tests passing;
strict Clippy is clean. No message content, screenshots or headers were read.
