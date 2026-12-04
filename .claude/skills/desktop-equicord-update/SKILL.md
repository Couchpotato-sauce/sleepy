---
name: desktop-equicord-update
description: Builds, verifies, packages and installs Sleepy's native Phoenix desktop loader, including GPUI promo/upsell hides, server-tag/boost/shop hooks, system-font override, sigscan locators and quiet.json settings. Use when changing the desktop loader, quiet.json defaults, sigscan locators, PKGBUILD or user install.
---

# Desktop Phoenix refresh

Builds and verifies Sleepy's native `LD_PRELOAD` loader (`libphoenix.so`) for the extracted Linux x86_64 Phoenix tree. No JavaScript runtime, `.js` plugins, webview, daemon or crash-handler binary. Run commands from the repository root.

## Hard rules

- Read `AGENTS.md` and `CLAUDE.md` before editing.
- Build from `discord/desktop/source` (canonical workspace; builds loader and `sigscan` without `.research`).
- Never restart or replace the mapped loader while Sleepy is in a voice call; `install-user.sh` and pacman replace files by rename, so a running client keeps its old inode until next start.
- Keep settings flat in `$XDG_CONFIG_HOME/discord-phoenix/quiet.json` (`0600`). Add keys in `discord/desktop/native/quietctl.py` and `config.rs` only, never a third file.
- Never log, print or commit invoke frames, dispatch frames, HTTP headers, tokens, screenshots or private chat content. Test `phoenix.discord` writes against 404 paths only.
- Phoenix `0.1.0.2383` exists upstream in Sunbird, but the 2383 binary is **not** available on the public mirror (`dl.redeem.saarland`, `update.sunbird.tools`, AUR still serve `0.1.0.2334`; tester feed is behind Cloudflare Access). Never claim 2383 is available or live-verified.

## Build checklist

```text
Desktop progress:
- [ ] 1. Test, clippy and cargo audit
- [ ] 2. Verify locators with check-fixture.sh (five known misses only)
- [ ] 3. Build release loader (1,200,768 B) and regenerate seed if scans changed
- [ ] 4. Install system package or rootless copy (never during a call)
- [ ] 5. Verify logs and settings after user restarts
- [ ] 6. Finish: TASKS.md, CHANGELOG.md, gates, AGY audit (if requested), publish
```

### 1. Test, lint and audit

```sh
cd discord/desktop/source
cargo test --locked --workspace --all-features
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --release -p phoenix-hook -p phoenix-sigs
cargo clippy --locked --release -p phoenix-sigs -p sigscan -- -D warnings
cargo audit
```

`cargo audit` must report 0 vulnerabilities across the 23 locked crates.

### 2. Verify locators

```sh
cd discord/desktop/source
cargo build --locked --release -p sigscan
./check-fixture.sh ../../build/desktop-current/root/usr/bin/discord-phoenix
```

Gate: `./check-fixture.sh` requires **exactly the five known misses** on 2334 (`Wayland frame`, `settings label`, `message body`, `message context menu`, `native text fields`) and `ok` for every other locator (`host allocator`, `server tags`, `pending counts`, `relationship counts`, `gpui settings layout style`, `settings layer`, `va scaler`, etc.). A miss means leave that feature off; never guess an offset.

### 3. Build release loader and seed

```sh
discord/desktop/source/build.sh
```

Current 2334 baseline outputs:
- Stripped `discord/desktop/native/libphoenix.so`: **1,200,768 bytes** (SHA-256 `c646fefe…`).
- Packaged seed `discord/desktop/native/quiet-locators.json`: **22,761 bytes** (`6052ece8…`), **26 results**, key `19:24094da8…`.
- Warm prepare: **4.88 ms** including the 136 µs store persist scan. Release profile builds deps at `opt-level = "z"` and `sleepy-quiet` at `s` (full `z` raised prepare to 17 ms). The store persist and security changes leave the loader at 1,200,768 bytes and 4.88 ms warm; the store patch cut cache writes by 84% in the 120-second replay.
- Size/speed baseline: custom x86 formatter (`crates/hook/src/x86.rs`) replaced iced's Intel formatter and `intel` feature; dead scrollbar patch and its scans are gone; 2383 `div_push_any`/`str_into_any` builder searches are `sigscan`-only.

Regenerate `native/quiet-locators.json` whenever `phoenix-sigs` or a loader-local scan changes:
1. Bump `locs::VERSION`.
2. Delete `~/.local/share/discord-phoenix/cache/discord-phoenix/quiet-locators.json` and `discord/desktop/native/quiet-locators.json`.
3. Run the new loader once under `bwrap` (no network or display).
4. Copy the regenerated cache into `discord/desktop/native/quiet-locators.json` and reinstall.

Note: the launcher copies the packaged seed only when the user cache is missing or older, so a newer 2383 cold-scan cache is preserved across launches.

### 4. Install

```sh
# System package (installs /opt/discord-phoenix, /usr/bin/discord-phoenix, /usr/lib/discord-phoenix)
cd discord/desktop/arch
makepkg -f
sudo pacman -U discord-phoenix-0.1.0.2334-4-x86_64.pkg.tar.zst

# Or rootless copy under ~/.local from repo root:
discord/desktop/install-user.sh
```

Let the user restart after any active voice call ends.

### 5. Verify after restart

Logs default to `/dev/null`; enable logging for verification:

```sh
SLEEPY_LOG_PATH=$HOME/.local/share/discord-phoenix/quiet.log discord-phoenix
tail -f $HOME/.local/share/discord-phoenix/quiet.log
# Or stderr:
QUIET_STDERR=1 discord-phoenix
```

Expect:
- `locators: N reused, M found` (seeded 2334 start reuses cached locators), `store persist: debounce 120s (was 2s)` and `quiet: prepare took` (~5.3 ms warm).
- `div rows: GPUI row hide hooked`, `boosting: section kind skipped`, `boosting: section header skipped`, `boosting: section rows skipped`, `server tags: badge skipped in Friends`, `server tags: badge skipped in Direct Messages`, `system font: <family>`, and pending-count hooks.
- Profile tag migration marker `store/<id>/.server-tags-v3` on first clean start.
- Sleepy tab shows **Promo rows**, **Server boosts**, **Server shop**, **System font**, and **Server tags** (notes next-launch effect).

## Hook and settings summary

| Surface | Mechanism |
| --- | --- |
| `Div::id` (`&str` + `ElementId`) | `display: none` for promo/boost/shop families (`GuildBoostGoal` forced `None`, `SLEEPY_NO_BOOST_GOAL=1` opt-out); writes `font_family` |
| `TextBlock::new` | Hides "Not Staff" and exact boost labels; writes `font_family` (2334 keeps host emoji font on color-emoji labels) |
| Store persist | Coalesces the 2334 flush timer from 2 s to 120 s and the SQLite page cache to 16,384 KiB; `SLEEPY_NO_STORE_COALESCE=1` opts out, `SLEEPY_STORE_PERSIST_SECS` sets the interval |
| Server Boosts sidebar | Kind-`0x0a` branch unconditional (`SLEEPY_NO_BOOST_HEADER=1` opt-out) |
| Pending counts & tags | Takes client's no-badge/empty paths (`is_2334` checked) + gateway/HTTP/SQLite tag stripping (`declutter.serverTags`, legacy `clanTags`) |
| Gateway & HTTP | Declutter, voice channel `position`+id sort, ClearURLs, SilenceUsers, StickerBlocker, NoTrack (early science drop), silent typing, heartbeat saver (`SLEEPY_KEEP_HEARTBEAT_PREFS=1`), `build_expiry` bypass (`SLEEPY_NO_EXPIRY=1`) |
| `va scaler` & logs | Skips `vapostproc` freeze; redirects `discord-phoenix/logs/`, `voice-logs/`, crash queue, `perf-run.json` to `/dev/null` |
| Cleanup & font | Releases locator index and free allocator pages once (no trim thread or `MADV_DONTNEED`); `fc-match` cached with fontconfig stamp (`LD_PRELOAD` stripped, `SLEEPY_SYSTEM_FONT` override) |

`quiet.json` reloads live by mtime (`fakenitro.streamQualityBypass` and `serverTags` need restart; launcher reads `serverTags` and `profileDecorations` for cache migrations, and fills the five Performance switches in `desktop.performance` with `freeze_media` off).

## Finish

1. Update `TASKS.md` and `discord/CHANGELOG.md` (Keep a Changelog headings, one line per change, sentence case, second person; see `discord/reference/google-style.md`).
2. Re-run all validation gates (`cargo test`, `cargo clippy ... -- -D warnings`, `cargo audit`, `./check-fixture.sh` with only the five known misses) after final edits.
3. When requested, run a final AGY audit (OWASP, CWE, RustSec, unsafe code, size/allocations, doc-claim accuracy).
4. Publish to Couchpotato using the provided PAT without echoing it; remove any temporary credential helper and keep no token in the tree.

## References

- [references/desktop-internals.md](references/desktop-internals.md)
- `discord/reference/desktop-2383-2026-12-02.md`
- `discord/reference/session-requests-2026-12-02.md`
- `discord/reference/desktop-audit-2026-11-30.md`
- `discord/reference/desktop-safety-2026-11-29.md`
- `discord/desktop/native/quietctl.py`
