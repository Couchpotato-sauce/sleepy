# Android tooling audit, December 6, 2026

## Scope and method

Read-only review of `discord/patches` (Python and smali profiles),
`discord/patches/native/quiet-src` (Rust), `discord/tools` and
`discord/scripts` (Python, shell and JavaScript). The free Tinsel Alpha retry
returned the concrete findings below; the Flint 1.1 fallback was started for a
second read. No file was changed by the audit itself.

## Findings and fixes

- **Duplicate `TARGETS` keys.** `core.py` listed 27 targets twice in the
  Hermes stub map; later identical values won silently. Removed every repeat,
  keeping the last documented occurrence; the map still has 77 unique keys.
- **Unused counter.** The module-level `skipped = 0` in `core.py` was never
  read; `patch_js` has its own local. Removed the global.
- **SHA-1 in the Hermes footer.** The three `hashlib.sha1` calls are the
  Hermes format checksum, not a security use. They now pass
  `usedforsecurity=False`, which also lets the tool run under FIPS policy.
- **Stale blocklist comment.** The host comment now says rules match the
  extracted authority (`hostOf()`), not the whole request string.
- **Per-needle window scans.** The sink's `has` and
  `has_ignore_ascii_case` scanned the invoke frame once per needle. They now
  use `memchr::memmem::find` and a `memchr2` first-byte search, with a
  bounds/case regression test.

## Verification

- `tools/build-quiet.sh`: 51 `quiet` tests and 6 `hook` tests pass; clippy
  with `-D warnings` is clean.
- `02-patch.sh discord/build/358207`: 64 applied, 26 skipped, 0 failed.
- `03-build.sh`: 16 KiB zipalign check and `check-no-js.sh` pass; the APK is
  unsigned (`Missing META-INF/MANIFEST.MF`).
- New artifacts: sink template `dd2d9ffd…` (556,840 bytes), packaged sink
  `6e0d8f98…` (556,840 bytes), APK `e5d426b7…` (271,932,236 bytes).

## Security notes

`cargo audit` on the desktop workspace reports no advisories for its 23
crates. The Android sink workspace references local `hook` and `sigs` path
crates that exist only in the prepared plugin workspace, so a standalone
`cargo audit` there needs that workspace; the patch scripts and sink tests ran
inside it.

The remaining audit items are measure-first: the desktop decoration matcher
still performs several scans over short Div ids, and the Android patch
scripts' subprocess calls are list-based. No high-severity issue was found.
