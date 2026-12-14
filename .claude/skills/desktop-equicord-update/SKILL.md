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
- The shipped target is Phoenix `2.0.101605` (Canary) only. Do not claim another build is available or live-verified.

## Build checklist

```text
Desktop progress:
- [ ] 1. Test, clippy and cargo audit
- [ ] 2. Verify locators with check-fixture.sh (five known 101605 misses only)
- [ ] 3. Build release loader (1,201,072 B) and regenerate seed if scans changed
- [ ] 4. Install system package or rootless copy (never during a call)
- [ ] 5. Verify logs and settings after user restarts
- [ ] 6. Finish: TASKS.md, CHANGELOG.md, gates, AGY audit (if requested), publish
```

### 1. Test, lint and audit

```sh
cd discord/desktop/source
cargo test --locked -p sleepy-quiet
cargo clippy --locked -p sleepy-quiet --all-targets -- -D warnings
cargo clippy --locked -p phoenix-hook --all-targets -- -D warnings
cargo test --locked --release -p phoenix-hook -p phoenix-sigs
cargo clippy --locked --release -p phoenix-sigs -p sigscan -- -D warnings
cargo audit
```

`cargo audit` must report 0 vulnerabilities across the 23 locked crates. Do not build the loader with a workspace-wide `--all-features`; `build.sh` uses the per-crate gates above.

### 2. Verify locators

```sh
cd discord/desktop/source
cargo build --locked --release -p sigscan
./check-fixture.sh ../../build/desktop-current/root/usr/bin/discord-phoenix
```

Gate: `./check-fixture.sh` requires **exactly five known misses** on 101605 (`Wayland frame`, `message body`, `message context menu`, `native text fields`, `emoji check`), and `ok` for every other locator (the access gate, HTTP transport, host allocator, store persist, pending and relationship counts, settings page, GPUI layout, `resolve font`, `settings layer`, `va scaler`, etc.). A miss means leave that feature off; never guess an offset.

### 3. Build release loader and seed

```sh
discord/desktop/source/build.sh
```

Current 101605 baseline outputs:
- Stripped `discord/desktop/native/libphoenix.so`: **1,201,072 bytes** (SHA-256 `fdb79bd8…`).
- Packaged seed `discord/desktop/native/quiet-locators.json`: **31,947 bytes** (`7528bf3c…`), **19 results**, key `32:multi:b86ed2cd10953b1f…`.
- Warm seeded prepare: **8.6 ms** with 19 reused locators; a cold scan took about 1.40 s. Release profile builds deps at `opt-level = "z"` and `sleepy-quiet` at `s` (full `z` raised prepare to 17 ms).
- Size/speed baseline: custom x86 formatter (`crates/hook/src/x86.rs`) replaced iced's Intel formatter and `intel` feature; the `resolve_font` family swap replaced the `Div`/`TextBlock` style writes; `channel_fix.rs` settles voice row heights through the inactive participant and immediate visibility paths and restores shared scrollbars/layout callbacks, while `mute_scroll.rs` drops view-only and held-press menu reveals while keeping keyboard and plain hover reveals for **Mute**. See the [voice UI checks](../../../discord/reference/desktop-voice-ui-101605-2026-12-14.md).

Regenerate `native/quiet-locators.json` whenever `phoenix-sigs` or a loader-local scan changes:
1. Bump `locs::VERSION`.
2. Delete `$XDG_CACHE_HOME/discord-phoenix/quiet-locators.json` (default `~/.cache/discord-phoenix/quiet-locators.json`) and `discord/desktop/native/quiet-locators.json`.
3. Run the new loader once under `bwrap` (no network or display).
4. Copy the regenerated cache into `discord/desktop/native/quiet-locators.json` and reinstall.

Note: the launcher copies the packaged seed only when the user cache is missing or older, so a newer 101605 cold-scan cache is preserved across launches.

Launcher note: it passes `--in-window-popups` so right-click menus draw inside the main toplevel. COSMIC drops the Wayland connection when an exported `xdg_popup` surface is offered as a portal parent (`zxdg_exporter_v2`, `exported surface had an invalid role`).

### 4. Install

```sh
# System package (installs /opt/discord-phoenix, /usr/bin/discord-phoenix, /usr/lib/discord-phoenix)
cd discord/desktop/arch
makepkg -f
sudo pacman -U discord-phoenix-0.1.0.101605-1-x86_64.pkg.tar.zst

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
- `locators: 19 reused, 0 found` (seeded start), `store persist: debounce 120s (was 2s)` and `quiet: prepare took` (~8.6 ms warm).
- `div rows: GPUI row hide hooked`, `div rows: message badge hide hooked`, `settings: hooked section render`, `system font: <family>, resolve_font @ …`, and the pending-count and HTTP hooks. The `server tags: badge skipped` lines cover the nine 101605 surfaces.
- Profile tag migration marker `store/<id>/.server-tags-v4` on first clean start.
- Sleepy tab shows **Promo rows**, **Profile decorations**, **Profile dividers**, **Server boosts**, **Server shop**, **System font**, and **Server tags** (some note next-launch effect).

## Hook and settings summary

| Surface | Mechanism |
| --- | --- |
| `Div::id` (`&str` + `ElementId`) | `display: none` for promo/boost/shop families, the `bp-` powerups ids and profile checkpoint/divider surfaces; the boost sidebar header takes the renderer no-header path (`SLEEPY_NO_BOOST_HEADER=1` opt-out) |
| Two-string label helper (`0xaa8d547`, GOT edge `0x1abc68e8`) | Hides "Not Staff" and exact boost labels; coverage is unproven, but the detour is type-correct |
| Voice rows and menu checkboxes | `channel_fix.rs` settles participant row heights via the inactive snapshot and immediate visibility paths and restores shared scrollbar/layout callbacks (`SLEEPY_NO_CHANNEL_FIX=1` opts out); `mute_scroll.rs` skips automatic pointer reveals on check items such as **Mute** while keeping actions and keyboard reveals (`SLEEPY_NO_MUTE_SCROLL_FIX=1` opts out) |
| `TextSystem::resolve_font` | Swaps `gg sans` and `ABC Ginto` families in `Font.family` for the `fc-match` family before GPUI's caches, so every embed run measures and paints alike; `gg sans mono` stays stock |
| Store persist | Coalesces the flush timer from 2 s to 120 s and the SQLite page cache to 8,192 KiB on 101605; `SLEEPY_NO_STORE_COALESCE=1` opts out, `SLEEPY_STORE_PERSIST_SECS` sets the interval |
| Boost, shop and promo rows | Hidden by Div id and the gateway premium-field normalization; the sidebar header takes the renderer no-header path when `declutter.serverBoost` is on (`declutter.serverShop`, `declutter.promoRows`) |
| Pending counts & tags | Takes the client's no-badge/empty paths (101605), hides the friend count and tally + gateway/HTTP/SQLite tag stripping (`declutter.serverTags`, legacy `clanTags`) |
| Gateway & HTTP | Declutter, ClearURLs, SilenceUsers, StickerBlocker, NoTrack (early science drop), silent typing, `build_expiry` bypass (`SLEEPY_NO_EXPIRY=1`) |
| `va scaler` & logs | Skips `vapostproc` freeze; redirects `discord-phoenix/logs/`, `voice-logs/`, crash queue, `perf-run.json` to `/dev/null` |
| Cleanup & font | Releases locator index and free allocator pages after READY and periodically (`SLEEPY_TRIM_SECS`, default 600); no trim thread or `MADV_DONTNEED`; `fc-match` cached with fontconfig stamp (`LD_PRELOAD` stripped, `SLEEPY_SYSTEM_FONT` override), applied at `resolve_font` |

`quiet.json` reloads live by mtime (`fakenitro.streamQualityBypass` and `serverTags` need restart; launcher reads `serverTags` and `profileDecorations` for cache migrations, and fills the five Performance switches in `desktop.performance` with `freeze_media` off).

## Finish

1. Update `TASKS.md` and `discord/CHANGELOG.md` (Keep a Changelog headings, one line per change, sentence case, second person; see `discord/reference/google-style.md`).
2. Re-run all validation gates (`cargo test`, `cargo clippy ... -- -D warnings`, `cargo audit`, `./check-fixture.sh` with only the five 101605 known misses) after final edits.
3. When requested, run a final AGY audit (OWASP, CWE, RustSec, unsafe code, size/allocations, doc-claim accuracy).
4. Publish to Couchpotato using the provided PAT without echoing it; remove any temporary credential helper and keep no token in the tree.

## References

- [references/desktop-internals.md](references/desktop-internals.md)
- [101605 note](../../../discord/reference/desktop-101605-2026-12-14.md)
- [Voice UI checks](../../../discord/reference/desktop-voice-ui-101605-2026-12-14.md)
- [branch audit](../../../discord/reference/desktop-branch-audit-2026-12-09.md)
- [Win64 cleanup](../../../discord/reference/desktop-win64-cleanup-2026-12-09.md)
- `discord/desktop/native/quietctl.py`
