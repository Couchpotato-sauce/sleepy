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
discord/desktop/source/build.sh
discord/desktop/install-user.sh

# System package
cd discord/desktop/arch
makepkg -f
sudo pacman -U discord-phoenix-*.pkg.tar.zst
```

`build.sh` uses nightly `rust-src` (`rustup component add rust-src
--toolchain nightly`) for a `build-std` loader without the std backtrace
symbolizer, and lld RELR packing when `ld.lld` is present. Missing nightly
`rust-src` or `SLEEPY_STABLE_BUILD=1` falls back to the stable std build.

The package installs the app tree at `/opt/discord-phoenix`, the launcher at
`/usr/bin/discord-phoenix`, and the loader and seed at
`/usr/lib/discord-phoenix`.

The package version and app build derive from `discord/desktop/target.conf`.
That file pins the current upstream version, build ID, binary size and hashes;
the app tree is `discord/build/desktop`, the loader is
`discord/desktop/native/libphoenix.so`, and the seed is
`discord/desktop/native/quiet-locators.json`. Older recipes are removed and
the loader refuses any other build; the previous extracted tree stays until
the running client restarts. The gate, HTTP/allocator, persist, counts,
settings, server-tag branches and builder recipe target the current build; the
label helper is `TextBlock::new`, tied to its stock caller GOT slot, and
`sigscan` reports five known stock misses. The repository loader includes the
[desktop target port](discord/reference/desktop-target-2026-12-18.md) and the
[upstream review](discord/reference/desktop-upstream-2026-12-18.md).
The offline build leaves installed copies and the running client untouched.

The release profile builds all crates at `opt-level = "z"` with nightly
`build-std` (`std,panic_unwind`, `panic-unwind` feature), lld ICF and
`-z pack-relative-relocs` (glibc 2.36 or newer). The stripped loader is
884,712 bytes. See the [loader size note](discord/reference/desktop-loader-size-2026-12-15.md)
and CLAUDE.md for the build commands and measurements.

`discord/desktop/source/` is the canonical workspace: it builds the shipped
loader and `sigscan` without the `.research` checkout. `.research/sunbird` is
an optional upstream checkout for research only.

## Loader behavior

| Hook | Effect |
| --- | --- |
| `Div::id` | `display: none` for promo rows and boost/shop families, including the `ElementId` variant |
| Server Boost, Boost Goal and account dividers | `server_menu.rs` removes the `premium-subscribe` and `guild-tag` items and orphaned separators in the server menu list builder `0x1002_da13` (predicate `0x11d8_29ca` remains a backstop); `boost_goal.rs` returns `None` from selector `0x1639_e7a0` (`SLEEPY_NO_BOOST_GOAL=1` opts out); `profile_dividers.rs` resets the account menu iterator count at `0x0bd0_fb05` (`SLEEPY_NO_PROFILE_DIVIDERS=1` opts out) |
| Two-string label helper (`0x1173_618b`) | Hides the "Not Staff" tag and exact boost labels; tied to its stock caller GOT slot at `0x1b59_4960` |
| `TextSystem::resolve_font` | Swaps `gg sans` and `ABC Ginto` families for the desktop family before GPUI caches or shapes text, so every run of an embed title shares one family; `gg sans mono` stays stock so code blocks stay monospaced |
| pending-count builders | Hides friend and message request badges |
| gateway | Declutter (including server tags), ClearURLs, SilenceUsers, StickerBlocker, opt-in channel-array position sort (default off) |
| voice order | Forces `channel_hoisting` off and removes the visual experiment assignment |
| voice rows | Settles participant and visibility heights locally (`SLEEPY_NO_CHANNEL_FIX=1` opts out) |
| menu checkboxes | Skips pointer reveals and the no-target scroll-target setter for check items such as **Mute**, and keeps keyboard reveals (`SLEEPY_NO_MUTE_SCROLL_FIX=1` opts out) |
| HTTP | NoTrack, promo and billing paths, embed and URL rewrite, silent typing, and tag stripping, including streamed response bodies |
| server tag badges | Takes the client's own no-badge or empty path in the 12 verified branches: Friends, DM, tag-list, clan-tag, row-tag, message badge/preview, reply preview (`0x110f_3559`), reply tag resolve (`0x19fd_c6e0`) and the two native message tag branches |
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
and menu renderer against the desktop target image on every start. The sidebar and
menu patches have independent guards. Shared scrollbar and layout callbacks
stay stock.

The server tag badge patch covers the rows whose streamed user objects the
HTTP filter never sees. It is gated by `serverTags`, checks the exact desktop target build, the branch bytes, and the destination,
and runs once at startup. Turning the setting off takes effect on the next start, not in the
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
- [Desktop target canary port](discord/reference/desktop-target-2026-12-18.md)
- [Upstream review, December 18](discord/reference/desktop-upstream-2026-12-18.md)
- [101729 canary port](discord/reference/desktop-101729-2026-12-15.md)
- [Upstream review, December 14](discord/reference/desktop-upstream-2026-12-14.md)
