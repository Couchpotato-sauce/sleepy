---
name: desktop-equicord-update
description: Builds, verifies, packages, and installs Sleepy's native Phoenix desktop loader (libphoenix.so) for Linux x86_64. Use when changing the desktop loader, GPUI promo/boost/shop hides, server-tag or boost hooks, the system-font override, sigscan locators in phoenix-sigs, quiet.json defaults in quietctl.py or config.rs, PKGBUILD, or the user install.
---

# Desktop Phoenix refresh

Build and verify Sleepy's native `LD_PRELOAD` loader for the extracted
Linux x86_64 Phoenix tree. Run commands from the repository root unless a
step says otherwise. Read [desktop-internals.md](references/desktop-internals.md)
for addresses, layouts, baselines, and the hook table; read `AGENTS.md`
and `CLAUDE.md` before editing code.

## Hard rules

- Add no JavaScript runtime, QuickJS, `.js` plugins, webview, daemon, or
  second host. Keep filters as Rust in
  `discord/desktop/source/crates/sleepy-quiet/`.
- Never log, print, or commit invoke frames, dispatch frames, HTTP
  headers, tokens, screenshots, or private chat content. Test
  `phoenix.discord` writes against 404 paths only.
- Add no Android, Windows, or macOS targets. Linux x86_64 only.
- Support only the generic desktop target in
  `discord/desktop/target.conf` with app tree `discord/build/desktop`.
  Derive version, build ID, and size from that file; never hardcode a
  second target or claim another build is live-verified.
- Keep `quiet.json` flat and reloaded live. Add keys only in
  `discord/desktop/native/quietctl.py` and `config.rs`; never add a
  third defaults file, database, daemon, or plugin catalog.
- Build only from `discord/desktop/source/`, the canonical workspace
  that builds the loader and `sigscan` without `.research`.
- Never restart or replace the mapped loader while Sleepy is in a voice
  call. Install by rename, then let the user restart after the call ends.

## Build checklist

```text
Desktop progress:
- [ ] 1. Run the full upgrade gate (check-upgrade.sh)
- [ ] 2. Confirm locators (check-fixture.sh: all required, five misses only)
- [ ] 3. Build the release loader; regenerate the seed if scans changed
- [ ] 4. Install the system package or rootless copy (never during a call)
- [ ] 5. Verify logs and settings after the user restarts
- [ ] 6. Finish: TASKS.md, CHANGELOG.md, re-run gates, publish if asked
```

### 1. Run the upgrade gate

```sh
cd discord/desktop/source
./check-upgrade.sh ../../build/desktop/root/usr/bin/discord-phoenix
```

Treat any `[FAIL]` as blocking. `check-upgrade.sh` runs, in order:

1. Build release `sigscan`.
2. `./check-fixture.sh` against the desktop binary.
3. `cargo test --locked -p sleepy-quiet` (unit tests).
4. File-bench real-binary tests with `SLEEPY_LOCATOR_BENCH` set to the
   extracted ELF: `cargo test --locked --release -p sleepy-quiet
   --features file-bench`. These verify locator recipes (including
   `boost_header` and the `locs::bench` cache round-trip) against the
   real binary and must reject drifted bytes.
5. Clippy for `sleepy-quiet`, `phoenix-hook`, and release
   `phoenix-sigs`/`sigscan`, all with `-D warnings`, plus the
   `sleepy-quiet` desktop feature check
   (`--no-default-features --features desktop`).
6. `cargo test --locked --release -p phoenix-hook -p phoenix-sigs`.
7. `cargo audit --no-fetch` (must report 0 vulnerabilities).
8. Python suites with `python3 -I -B`: `../tests/test_launcher.py`,
   `../tests/test_quietctl.py`, and `../tests/test_harness.py`. The
   harness requires every `sleepy-quiet` module to have test or
   locator evidence; map any new module without inline tests in
   `EXTERNAL_EVIDENCE` or add its tests.

Do not build the loader artifact with a workspace-wide `--all-features`;
use the per-crate gates in `check-upgrade.sh` and `build.sh`.

### 2. Confirm locators

```sh
cd discord/desktop/source
./check-fixture.sh ../../build/desktop/root/usr/bin/discord-phoenix
```

Require the fixture build ID to match `target.conf`, every required
locator to report `ok`, the `server tags` line to cover all twelve
surfaces, and only the five known misses to remain: `Wayland frame`,
`message body`, `message context menu`, `native text fields`, and
`emoji check`. See [desktop-internals.md](references/desktop-internals.md)
for the required-locator list. Leave a missed feature off; never guess
an offset.

### 3. Build the release loader and seed

```sh
discord/desktop/source/build.sh
```

Confirm `discord/desktop/native/libphoenix.so` and
`discord/desktop/native/quiet-locators.json` refreshed. Compare sizes,
hashes, the seed key, and prepare timings against the current baseline
in [desktop-internals.md](references/desktop-internals.md) and
`CLAUDE.md`; update those notes in the same change when a bump moves
them. Do not copy baseline numbers into new docs without re-measuring.

Regenerate the seed whenever `phoenix-sigs` or a loader-local scan
changes:

1. Bump `locs::VERSION` in `crates/sleepy-quiet/src/locs.rs`.
2. Delete the user cache (`$XDG_CACHE_HOME/discord-phoenix/quiet-locators.json`,
   default `~/.cache/discord-phoenix/quiet-locators.json`) and
   `discord/desktop/native/quiet-locators.json`.
3. Run the new loader once under `bwrap` with no network or display.
4. Copy the regenerated cache to
   `discord/desktop/native/quiet-locators.json` and reinstall. The
   launcher copies the packaged seed only when the user cache is
   missing or older, so preserve a newer cache across launches.

### 4. Install

```sh
# System package: app tree /opt/discord-phoenix, launcher
# /usr/bin/discord-phoenix, loader and seed /usr/lib/discord-phoenix
cd discord/desktop/arch
makepkg -f
sudo pacman -U discord-phoenix-*.pkg.tar.zst

# Or rootless copy under ~/.local from the repository root:
discord/desktop/install-user.sh
```

Wait for any active voice call to end, then let the user restart.

### 5. Verify after restart

Logs default to `/dev/null`. Enable them only for a verification run:

```sh
SLEEPY_LOG_PATH=$HOME/.local/share/discord-phoenix/quiet.log discord-phoenix
QUIET_STDERR=1 discord-phoenix   # alternative: stderr
```

Confirm the seeded locator reuse, store-persist, Div/pending-count/
HTTP/settings hooks, system-font line, and prepare time match the
baseline in [desktop-internals.md](references/desktop-internals.md).
Confirm the `.server-tags-v4` migration marker on first clean start
and the Sleepy tab entries (**Promo rows**, **Profile decorations**,
**Profile dividers**, **Server boosts**, **Server shop**,
**System font**, **Server tags**); note any next-launch-only keys.

## Finish

1. Update `TASKS.md` and `discord/CHANGELOG.md`: Keep a Changelog
   headings, one line per change, sentence case, second person. Follow
   `discord/reference/google-style.md`.
2. Re-run `./check-upgrade.sh` after final edits; require every stage
   green, including file-bench and `test_harness.py`.
3. Run a final AGY audit only when requested (OWASP, CWE, RustSec,
   unsafe code, size/allocations, doc-claim accuracy).
4. Publish only when asked. Never echo a PAT; remove any temporary
   credential helper and keep no token in the tree.

## References

- [references/desktop-internals.md](references/desktop-internals.md) —
  GPUI offsets/builders, hook and settings table, baselines, failure modes
- [Desktop target note](../../../discord/reference/desktop-target-2026-12-18.md)
- [Upstream review, December 18](../../../discord/reference/desktop-upstream-2026-12-18.md)
- `discord/desktop/native/quietctl.py` — settings defaults and CLI
