# Desktop loader size and speed, December 15, 2026

This pass targeted the shipped desktop loader for Phoenix 2.0.101729. The
starting loader was 1,223,840 bytes (SHA-256 `b14c08a4…`). Its unstripped
symbol breakdown put `sleepy-quiet` at 280 KB, `iced-x86` at 155 KB,
`backtrace`/`gimli`/`addr2line` at 148 KB, `serde` at 116 KB, `phoenix-sigs`
at 58 KB and `phoenix-hook` at 38 KB; `other` made up 261 KB. The stripped
sections were `.text` 855,560, `.rodata` 167,799, `.eh_frame` 92,216,
`.rela.dyn` 30,816, `.data.rel.ro` 24,168 and `.gcc_except_table` 22,900
bytes.

## Measured profile and linker experiments

All builds used the release workspace profile, lld with `-Wl,--icf=all -Wl,-O2`
and `strip --strip-all`. Sizes are stripped bytes.

| Variant | Size | Difference |
| --- | ---: | ---: |
| Baseline lld | 1,223,840 | — |
| `-Wl,-z,pack-relative-relocs` (RELR) | 1,196,360 | -27,480 |
| `sleepy-quiet` `opt-level = "z"` | 1,166,240 | -57,600 |
| Nightly `build-std` (std + panic_unwind, panic-unwind feature), `s` + RELR | 995,768 | -228,072 |
| Same with `sleepy-quiet` `opt-level = "z"` | 931,448 | -292,392 |
| Same plus `optimize_for_size` | 906,416 | -317,424 |

Rejected or no-op experiments: `--gc-sections` and `--as-needed` made no
size change; `-Wl,-z,noseparate-code` made no change; `target-cpu=x86-64-v3`
was 616 bytes larger; LLVM's machine outliner was 10,368 bytes larger.
`panic = "abort"` and `panic_immediate_abort` remain rejected because the
HTTP and gateway filters rely on `catch_unwind`. `optimize_for_size` saved
25,032 more bytes but its cold sandbox scan took about 1.04 s against
0.99–1.00 s for the build-std `z` build, so it was dropped to keep cold
starts faster. `build-std` keeps unwinding and panic payloads; it only drops
the std backtrace/symbolizer crates (`backtrace`, `gimli`, `addr2line`,
`miniz_oxide`), 148 KB of code that the loader's caught panics never need.
A stable `cargo build` without nightly `rust-src` remains the fallback.

Warm sandbox `--help` prepares with the packaged seed were within noise
across the baseline, stable `z`/RELR and build-std `z` builds (about 4.7–5.5
ms; 19 reused locators). The build-std `z` cold scan was about 0.99 s. RELR
requires glibc 2.36 or newer (the build host has 2.44); the package already
depends on `glibc`. The build script emits `DT_RELR` through lld when it is
available.

## Huffman and string-compression evaluation

The question was whether Huffman coding the repeated strings helps. It does
not have enough payoff against the risks:

- On the baseline `.rodata` (167,799 bytes), the zero-order Huffman entropy
  bound is 125,320 bytes: at most 42,479 bytes (25.3% of `.rodata`, 3.5% of
  the loader) even with an ideal code and no table or decoder overhead. On
  the build-std `z` loader, `.rodata` is 159,441 bytes and the bound is
  117,551 bytes: at most 41,890 bytes (26.3% of `.rodata`, 4.5% of the
  loader). Whole-buffer zlib was 60,853 bytes and LZMA 47,792 bytes on the
  baseline, but both need an inflater dependency or decoder and a startup
  decode or per-call decode.
- Printable runs of four bytes or more in `.rodata` total 49,417 bytes
  across 1,449 runs, with only 1,402 bytes duplicated exactly in the
  baseline (1,401 runs, 49,652 bytes, 1,381 bytes duplicated in build-std
  `z`). LLVM already merges identical string literals; most `.rodata` is
  lookup data and numeric tables, not repeated text.
- The hot id/prefix/host tables are already newline-packed `packed!` blobs
  scanned directly in the per-frame `Div::id` and HTTP filters. Compressing
  them would add a decompression or copy at startup (plus heap memory) or
  slow every classification, where the existing audit measured about 35–83
  ns per id. The 40 KB theoretical `.rodata` ceiling is far smaller than
  the 292 KB saved with build-std, RELR and `opt-level = "z"` without a
  per-frame cost.

No Huffman codec or runtime compressor is added. The static string tables
stay direct slices.

## Applied changes and validation

GPT-6.3-Astra's cleanup pass and the profile changes produced a 912,112-byte
loader (SHA-256
`55dd1ee6a923b38e9f11ca35d8f459ae9f723e561d21314aef2c7432a74cb8f0`),
311,728 bytes (-25.5%) below the starting loader. Its sections are `.text`
561,958, `.rodata` 160,081, `.eh_frame` 118,368, `.gcc_except_table` 18,560,
`.data.rel.ro` 21,320, `.rela.dyn` 2,616 and `.relr.dyn` 392 bytes (plus
`.rela.plt` 48). The later sidebar-badge and menu-host recipes add 132 bytes
of patch recipes and bring the shipped loader to 912,000 bytes (SHA-256
`9f00d8049ea7c53d9dae26266719f0b5790b201e72bd8487b748aeec22e41d79`),
312,232 bytes (-25.5%) below the starting loader. The cleanup beyond the
profile changes saved about 19 KB:

- `patterns.rs` compiles short id/domain/key lists into packed,
  first-two-byte bucketed tables; `divhide`, `declutter`, `http`, `urls` and
  the gateway marker scan use them without per-call allocation or pointer
  arrays, and subsumed prefix/marker entries were removed.
- `divhide::classify` returns the final boolean instead of building an
  `IdFlags` set, skips style writes on kept ids and drops the dead
  `SIZE_HEIGHT` state.
- `filters/urls.rs` uses a lazy link iterator, copies output only after the
  first rewrite and avoids lowercasing clean hosts/keys.
- `filters/gateway.rs` scans the raw declutter markers with the compact
  bucket table and an AVX-512 path, and simplifies the voice-hoisting check.
- `filters/http.rs` and `filters/declutter.rs` use bucketed domain/suffix,
  nested-path and exact-key match tables, keep the same blocked routes
  through the nested table, and add boundary/decoding regression tests.
- `hook/image.rs` replaces the page-protection `BTreeMap` with a small
  `Vec` and reads `/proc/self/maps` incrementally with a buffered line
  reader instead of loading and rescanning the whole file.
- `config.rs`, `font.rs` and `locs.rs` share one `write_private_file`
  helper (exclusive create or atomic temp rename, `0600`, `O_NOFOLLOW` and
  `O_CLOEXEC`), removing three duplicate temp-file writers. The font cache
  uses a `Pending` result instead of two caches, and the config cache reuses
  its `Arc` without rebuilding the guard tuple.
- `build.sh` strips `.comment` in addition to `--strip-all`.

The final loader passed `build.sh` (122 unit tests with 1 ignored, 14 hook
tests, 14 signature tests, Clippy and nightly release build),
`check-upgrade.sh` (focused file-bench tests, 122 unit tests with 1 ignored,
Clippy, 14 launcher tests, fixture check with the same five known misses)
and the full file-bench suite (129 passed, 1 ignored). In the isolated bwrap
sandbox with the packaged seed, the current warm `--help` run prepared in
2.84 ms (19 reused locators) and the cold prepare took 0.987 s, installing
every hook. With the installed system package
`/usr/lib/discord-phoenix/libphoenix.so` and
`/opt/discord-phoenix/usr/bin/discord-phoenix`, three warm runs prepared in
2.93–3.05 ms.
The packaged seed is unchanged (`6a5d70c4…`, 31,825 bytes, 19 entries, key
`33:multi:76cdbc58a700e2f1:452949344:11823775812359355963`), so the
revalidation path reuses it. Package `0.1.0.101729-5` is 378,359,470 bytes,
SHA-256
`ed9c36c2de9b9523bd3babca867dd5dce3cda4c12ab2f26739ee478aadd54d2e`;
the rootless install is refreshed atomically and the system package was
installed with `pacman -U` (`pacman -Q discord-phoenix` reports
`discord-phoenix 0.1.0.101729-5`; `/usr/lib/discord-phoenix/libphoenix.so`
is `9f00d804…`).
The installed system launcher carries the `DISCORD_DESKTOP_CRASH_REPORTS=0`
export. A client restart remains pending; the running client keeps its old
mapping until restarted outside a voice call.

The launcher also exports `DISCORD_DESKTOP_CRASH_REPORTS=0` by default
(Phencord #12); the launcher test asserts the value. Muse Wonder 1.0's
dependency sweep found every desktop crate dependency and optional feature
in use (`flub`/`object` stay behind the `file` feature for sigscan and
file-bench); the only removed Python import was `stat` in
`tests/test_launcher.py`. Upstream review for the same day is in
[the upstream note](desktop-upstream-2026-12-15.md).
