# Muse security and performance audit, December 9, 2026

## Models and method

Muse Code High Usage ran three read-only agents through `muse-acp`/`muse
exec` against isolated copies of the desktop loader and Android sink:
security (Wonder 1.0, max effort), performance and lightness (Wonder 1.0,
max effort), and Sunbird/Gerrit (Wonder 1.0, max effort). Ember 1.1 returned
`model does not exist or you lack access` on repeated attempts, so the paid
Wonder tier carried the work. Writes were disabled; no repository file was
edited by an agent.

## Security findings applied

- **Gateway detour panic boundary.** The host handler call now runs inside
  `catch_unwind`, and the `expect` on `GATEWAY` is a fail-closed `get()`. A
  host panic no longer unwinds across the `extern "C"` detour.
- **HTTP poll detour.** The original poll and the `INSTALLED` lookup are now
  inside the same fail-closed boundary.
- **Div hook candidate count.** More than two `Div::id` prologue hits now
  leaves every candidate stock instead of silently hooking the first two.
- **Android constructor.** `init_inner` runs behind `catch_unwind`; a panic
  under Bionic's dlopen lock is logged and does not abort the host.
- **Android row reset.** A cleared or pruned UI tree now resets `SLEEPY_ROW`
  and the dispatch listener together at every clear path.
- **Android UI batch cap.** A batch above 16 MiB is forwarded before
  `decode_ops` can allocate.
- **APK download names.** `apkmirror_dl.py` reduces a server-provided
  `Content-Disposition` name to a basename and refuses a path outside the
  output directory.
- **Mach-O segment cap.** The offline parser now routes segment sizing through
  the 1 GiB `mapped()` guard.
- **W^X patch window.** `swap_protected` clears `PROT_EXEC` while a code page
  is writable and restores the resting protection after the write.

## Security findings deferred

- `phoenix-unlock` is a pinned external checkout built with `node`; the loader
  cannot sign or sandbox it without changing the Android pipeline. The commit
  pin and the `--locked` build stay the mitigation.
- Predictable temporary names in the operator build scripts and the
  deliberately removed Keystore unwrap are local build or product decisions;
  they are recorded, not changed in this pass.
- The speculative cache-validator, URL-parser and TOCTOU items stay open as
  review notes; none had a reachable attacker in the audited code.

## Performance findings

- **Applied:** the `smali_dirs` listing cache in `core.py`; deleted the
  Python bytecode caches and moved the stale comparison loaders under
  `target/`. The Android token cache from the previous pass remains.
- **Measured and rejected:** gating the sigscan-only locators out of the
  loader changed the stripped image from 1,198,560 to 1,198,688 bytes; fat LTO
  had already removed them. The change was reverted.
- **Skipped:** `--gc-sections` (not measured as a win), a `memchr2`
  first-byte rewrite (the earlier `memmem` benchmark was slower on short ids),
  the Android one-pass cosmetic prefilter and the op-batch clone removal
  (both need device timing), and every rename in the report. The
  `SLEEPY_`/`QUIET_` prefixes and the `quiet`/`quiet-src`/`libplg.so` names
  stay because renaming breaks the launcher, build scripts and package paths.

## Sunbird

The Sunbird review is in
[sunbird-gerrit-2026-12-09.md](sunbird-gerrit-2026-12-09.md). The new Gerrit
changes 1869 (font local face), 1873 (ElementId tag), 1874 (style-box check)
and 1756 (thin LTO) were reviewed; none displaced the shipped approach.

## Checks

Desktop: 79 unit tests, 15 release hook/sigs tests, both strict Clippy runs,
`cargo audit`, the fixture gate (five known misses) and a no-network sandbox
run pass. The sandbox applies the voice-pin NOP, the system font and both Div
hooks and reuses all 16 seed entries in about 3 ms. Android: 53 sink tests and
6 hook tests pass with strict Clippy; the rebuilt sink is 563,872 bytes and
the unsigned APK is `cb291f12…`. The phone was disconnected before the signed
install, so the previous signed build remains installed until adb returns.
