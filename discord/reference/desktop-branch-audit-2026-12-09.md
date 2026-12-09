# Desktop branch audit, December 9, 2026

## Scope

Two read-only passes over the `desktop` branch: a Claude code audit of the
whole tree and a free Stealth Glyph Cluster pass over the source, launcher,
settings helper, package recipe and primary docs. The passes checked
cross-platform leftovers, dead and duplicate code, unsafe code, unused
dependencies, OWASP ASVS concerns and Google style.

## Removed

- `sigs/src/ios.rs` and `sigs/src/mobile.rs`, their module declarations, the
  HERMES and AArch64/ARM `check` branches, and their usage text. The loader
  and `sigscan` are Linux `x86_64` only.
- The PE64, arm64 Mach-O, ARM ELF and Android APS2 parsers from `file.rs`, the
  `Machine` dispatch, and the `object` crate's Mach-O and PE features.
  `sigscan` now parses only the Linux ELF.
- `discord/reference/android-verification-2026-12-04.md`,
  `discord/reference/stealth-2026-12-04/stealth-android-4.out` and the stale
  `TODO.md`.
- The ARM unwind leftovers: `Image::arm_exidx`, the `PT_ARM_EXIDX` handler,
  the Thumb-start mask and the `.ARM.exidx` lookup in `function_containing`.
  Linux `x86_64` has no ARM unwind table, and its parser was already gone.
- Android-only bullets and measurements from `README.md`, `TASKS.md` and the
  reference index. The branch-split pointer stays.

## Fixed

- **Embed fonts:** the `resolve_font` family swap replaces the post-build
  style writes; see the [embed font note](desktop-embed-font-2026-12-09.md).
- **Settings defaults:** `quietctl.py` now carries `sortGuildChannels` and
  `hideActiveNow`, matching `config.rs`.
- **Font helper trust:** `fc-match` is used only from `/usr/bin` or `/bin`;
  there is no `PATH` fallback.
- **Checksum stamps:** `quietctl.py` opens each file with `O_NOFOLLOW` and
  caps it at 1 MiB.
- **Hook lint:** `build.sh` runs strict Clippy on `phoenix-hook` as well.
- **Package checksums:** `PKGBUILD` pins the four local launcher, desktop and
  icon sources instead of `SKIP`. Package `0.1.0.101081-8` ships loader
  `ffc3e6ce…` (1,202,704 bytes) and seed `9b2d353b…` (22,816 bytes, 17
  entries, key `24:101081:c747c90653c26e72:…`).
- **Comment fixes:** the misplaced `absolute` doc comment and the unfinished
  tally comment are corrected.
- **Settings privacy:** the loader reads `quiet.json` only when it is
  owner-only; a group- or world-readable file is ignored and the defaults
  apply. The file is still created `0600`.
- **Pointer floors:** the gateway name/data readers, the pending-count badge
  ids, the `Div::id` slice, the HTTP method tag and response bodies reject
  null and low addresses before forming slices; `SharedString` also checks the
  full `data + len` range, and the locator rebase uses `checked_add`. A
  second free audit (Beam) prompted these; the host still owns the pointer
  provenance, so an unmapped high address remains a host bug, not a loader
  write.
- **Voice-pin evidence:** `sigscan dis 0x15888590 48` printed the three
  admissions, the shared `Vec::push` block and the skip target, confirming the
  site guards against the real 101081 image (see the
  [jitter review](desktop-vc-jitter-2026-12-09.md)).

## Checked and accepted

- **HTTP `RawVec` mirror:** the loader's `{cap, ptr, len}` order matches the
  compiler's live `String` layout on this toolchain. A unit test now checks
  `capacity`, `len` and the pointer from a live `String`, so a future layout
  change fails the test instead of the loader.
- **FFI invariant panics:** the detours read their `OnceLock` originals after
  install published them; a missing value is already a broken process. Host
  panics remain trusted programming errors, as the earlier unsafe audit
  records.
- **Locator cache:** the cache is owner-private and keyed to the image, the
  locator version and the source hash. The risky consumers re-check their
  target before writing (the label text, the visibility byte, the stream
  entry and the function bounds), so a stale hit fails closed.
- **Same-user paths:** the launcher's settings-helper lookup, `quietctl.py`'s
  check-then-open windows and the accepted `quiet.json` group-read mode are
  same-user paths; they do not cross a privilege boundary.
- **`fc-match` wait:** the helper is now an absolute, root-owned binary; its
  output is still read without a timeout, which is acceptable for that file.

## Gates

`cargo test --workspace --all-features` (15 hook/sigs, 82 quiet),
`cargo clippy --workspace --all-targets --all-features -- -D warnings`,
`cargo audit`, `check-fixture.sh` (five known misses), the launcher and
settings Python tests, and the final sandbox warm start passed. The live
embed and accessibility checks wait for the next restart outside a voice
call.

## Final build

- The final clean release build (`cargo clean`, then `build.sh`, after the
  Muse refactor) took 28 s wall and reproduced loader `ffc3e6ce…`.
- Loader `ffc3e6ce…` (1,202,704 bytes), seed `9b2d353b…` (22,816 bytes, key
  `24:101081:c747c90653c26e72:…`, 17 entries), package `0.1.0.101081-8`
  (`5875dcf4…`, 362,456,923 bytes), installed to `/usr` and `~/.local`.
- A cold sandbox scan prepared in 749 ms (17 found). A fresh cache with the
  packaged seed reused all 17 in 4.16–4.79 ms over three runs.
- Muse Ember 1.1's refactor removed the retired Win64/PE paths and duplicate
  helpers; see the [cleanup note](desktop-win64-cleanup-2026-12-09.md).
- The first checked-rebase hardening broke the seed when ASLR placed the
  client below the seed's base: `checked_add` refused the two's-complement
  negative delta, every entry failed validation, and the start rescanned.
  `rebase` keeps `wrapping_add` for that signed delta; 12 fresh-directory
  runs then reused every entry. The final loader was rebuilt and the package
  reinstalled.
