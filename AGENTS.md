# AGENTS.md

Sleepy is the owner's native Discord Phoenix client for Linux x86_64. It is a
small `LD_PRELOAD` loader plus the extracted Phoenix tree. There is no
JavaScript runtime and no second host. Read this file before changing the
loader.

## Hard rules

- **No JavaScript runtime.** Do not add QuickJS, `.js` plugins, a webview, a
  daemon or a second host. Filters are Rust in
  `discord/desktop/source/crates/sleepy-quiet/`.
- **Privacy.** Never log, print or commit invoke frames, dispatch frames, HTTP
  headers, tokens, screenshots or private chat content. Test `phoenix.discord`
  writes against 404 paths only.
- **Settings stay flat.** `quiet.json` is reloaded while Discord runs. Add a
  key when a filter needs it; do not add a database, daemon or plugin catalog.
  The canonical defaults are in `discord/desktop/native/quietctl.py` and
  `config.rs`; never a third file.
- **Docs follow the project style.** Keep a Changelog headings, one line per
  change, sentence case, second person. See
  [`discord/reference/google-style.md`](discord/reference/google-style.md).
- **Linux x86_64 only.** Do not add Android, Windows or macOS targets.

## Layout

| Path | What |
| --- | --- |
| `discord/desktop/source/` | Buildable loader workspace and all four crates. |
| `discord/desktop/native/libphoenix.so` | The shipped stripped loader. |
| `discord/desktop/native/quiet-locators.json` | Locator seed for the current Phoenix build. |
| `discord/desktop/native/quietctl.py` | Settings defaults and CLI. |
| `discord/desktop/arch/` | Launcher, desktop entry, icon and `PKGBUILD`. |
| `discord/desktop/install-user.sh` | Rootless install under `~/.local`. |
| `.research/sunbird` | Upstream research checkout; never push it. |
| `CLAUDE.md` | Daily commands and the fast path. |
| `TASKS.md` | Current requests and delivered work. |

## Build and install

```sh
cd discord/desktop/source
cargo test -p sleepy-quiet
cargo clippy -p sleepy-quiet --all-targets -- -D warnings
cargo build -p sleepy-quiet --release
strip --strip-all target/release/libsleepy_quiet.so
cp target/release/libsleepy_quiet.so ../native/libphoenix.so

cd ../../..
discord/desktop/install-user.sh

# System package
cd discord/desktop/arch
makepkg -f
sudo pacman -U discord-phoenix-0.1.0.101605-1-x86_64.pkg.tar.zst
```

The package installs the app tree at `/opt/discord-phoenix`, the launcher at
`/usr/bin/discord-phoenix`, and the loader and seed at
`/usr/lib/discord-phoenix`.

The package is `0.1.0.101605-1`. Phoenix 2.0.101605 is the only supported
build; the app tree is `discord/build/desktop-current -> desktop-101605`
(version `0.1.0-dev.20261214063354.g5ce1ff3`, build ID `6a356f29…`), and the
loader is `fdb79bd8…` (1,201,072 bytes) with seed `7528bf3c…` (31,947 bytes,
19 entries, key `32:multi:b86ed2cd10953b1f:452569872:13299331460953377833`).
Older 101441, 101368, 101081, 2498 and 100825 recipes and trees are
removed, and the loader refuses any other build. The gate, HTTP/allocator,
persist, counts, settings, server-tag branches and builder recipe are derived
for 101605; the label helper is tied to its stock GOT edge at `0x1abc68e8`,
and `sigscan` reports five known stock misses. The repository loader
includes the [voice UI changes](discord/reference/desktop-voice-ui-101605-2026-12-14.md).
The offline build leaves installed copies and the running client untouched.

The release profile builds dependencies at `opt-level = "z"` and
`sleepy-quiet` at `s`. The stripped loader is 1,201,072 bytes. See CLAUDE.md
for the build commands and the earlier performance measurements.

`discord/desktop/source/` is the canonical workspace: it builds the shipped
loader and `sigscan` without the `.research` checkout. `.research/sunbird` is
an optional upstream checkout for research only.

## Loader behavior

| Hook | Effect |
| --- | --- |
| `Div::id` | `display: none` for promo rows and boost/shop families, including the `ElementId` variant and the Guild Powerups **Boost Goal** card |
| Two-string label helper (`0xaa8d547`) | Hides the "Not Staff" tag and exact boost labels; tied to its stock GOT edge at `0x1abc68e8` |
| `TextSystem::resolve_font` | Swaps `gg sans` and `ABC Ginto` families for the desktop family before GPUI caches or shapes text, so every run of an embed title shares one family; `gg sans mono` stays stock so code blocks stay monospaced |
| pending-count builders | Hides friend and message request badges |
| gateway | Declutter (including server tags), ClearURLs, SilenceUsers, StickerBlocker, opt-in channel-array position sort (default off) |
| voice order | Forces `channel_hoisting` off and removes the visual experiment assignment |
| voice rows | Settles participant and visibility heights locally (`SLEEPY_NO_CHANNEL_FIX=1` opts out) |
| menu checkboxes | Skips pointer reveals for check items such as **Mute** and keeps keyboard reveals (`SLEEPY_NO_MUTE_SCROLL_FIX=1` opts out) |
| HTTP | NoTrack, promo and billing paths, embed and URL rewrite, silent typing, and tag stripping, including streamed response bodies |
| server tag badges | Takes the client's own no-badge or empty path in the Friends, DM, tag-list, clan-tag, and row-tag builders, including the DM row's whole-pill absent path and the shared user record's absent tag field |
| build expiry | Copies the Alpha state function's own "not expiring" return over its entry; `SLEEPY_NO_EXPIRY=1` leaves it |
| va scaler | Skips the `vapostproc` lookup that freezes clips |
| startup cleanup | Returns the locator index and free allocator pages once |
| log files | Opens under `discord-phoenix/logs/` go to `/dev/null`; the journal keeps errors and voice-jitter warnings |

The gateway can sort each guild snapshot's `channels` array by `position`,
with the channel id as a stable tiebreak, but `sortGuildChannels` now defaults
off: the rewrite made the channel list jump to the bottom. The gateway also forces the per-guild
`channel_hoisting` user setting off in `READY`, `READY_SUPPLEMENTAL`,
`USER_GUILD_SETTINGS_UPDATE` and the `GET /users/@me/guilds/settings`
response, and removes the `2025-12_voice_channel_hoisting` assignment; that
experiment only styles the row. The store does not carry the
`channel_hoisting` key. The loader checks the voice adapter, visibility helper,
and menu renderer against the 101605 image on every start. The sidebar and
menu patches have independent guards. Shared scrollbar and layout callbacks
stay stock.

The server tag badge patch covers the rows whose streamed user objects the
HTTP filter never sees. It is gated by `serverTags`, checks the exact Phoenix
2.0.101605 build, the branch bytes, and the destination, and runs once at
startup. Turning the setting off takes effect on the next start, not in the
running client.

Phoenix Alpha builds stop connecting 14 days after their build stamp. The
loader finds the `build_expiry` state function by its channel check, its
14- and 7-day constants and its own zero return, then copies that return over
the entry. `SLEEPY_NO_EXPIRY=1` leaves the shipped check.

The system font comes from `fc-match -f %{family[0]} sans-serif`, overridable
with `SLEEPY_SYSTEM_FONT`. The family is cached in
`$XDG_CACHE_HOME/discord-phoenix/font-family` with a fontconfig stamp, so a
warm start does not spawn `fc-match`. The loader replaces the static
`SharedString` (`tag 0x18`) in `Font.family` on entry to
`TextSystem::resolve_font`, before GPUI's caches, so a later style copy cannot
separate an embed run's measurement from its paint.

## Install and restart

`discord/desktop/install-user.sh` installs the launcher, loader, and seed under
`~/.local`. It replaces files by rename, so a running client keeps its old
inode and the next launch gets the new loader.

**Never restart or replace the mapped loader while Sleepy is in a voice call.**
Build and install atomically, then let the user restart when the call ends.

The launcher sends app stdout/stderr to `/dev/null` and sets
`SLEEPY_LOG_PATH=/dev/null`; set `QUIET_STDERR=1` or a real `SLEEPY_LOG_PATH`
for a verification run. The loader redirects app log files, `voice-logs/`, the
crash queue and `perf-run.json` opens to `/dev/null`.

## References

- [Desktop guide](discord/desktop/README.md)
- [Desktop 2383 readiness, December 2](discord/reference/desktop-2383-2026-12-02.md)
- [Desktop loader audit, November 30](discord/reference/desktop-audit-2026-11-30.md)
- [Final desktop audit, November 30](discord/reference/desktop-audit-2026-11-30-final.md)
- [Desktop memory and safety audit](discord/reference/desktop-safety-2026-11-29.md)
- [Desktop performance notes](discord/reference/desktop-performance-2026-11-29.md)
- [Desktop unsafe audit](discord/reference/desktop-unsafe-2026-11-29.md)
- [Desktop OWASP audit](discord/reference/desktop-owasp-2026-11-29.md)
- [Phoenix 2334 notes](discord/reference/phoenix-2334-2026-11-29.md)
- [GPUI offsets and hooks](.claude/skills/desktop-equicord-update/references/desktop-internals.md)
- [101605 canary port](discord/reference/desktop-101605-2026-12-14.md)
- [Upstream review, December 14](discord/reference/desktop-upstream-2026-12-14.md)
