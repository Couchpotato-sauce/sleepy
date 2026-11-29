# AGENTS.md

Sleepy is the owner's native Discord Phoenix client for Linux x86_64. It is a
small `LD_PRELOAD` loader plus the extracted Phoenix tree. There is no
JavaScript runtime and no second host. Read this file before changing the
loader.

## Hard rules

- **No JavaScript runtime.** Do not add QuickJS, `.js` plugins, a webview, a
  daemon or a second host. Filters are Rust in
  `discord/desktop/native/sleepy-quiet-src/`.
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
| `discord/desktop/native/sleepy-quiet-src/` | Loader source; a workspace crate from the Sunbird fork. |
| `discord/desktop/native/libphoenix.so` | The shipped stripped loader. |
| `discord/desktop/native/quiet-locators.json` | Locator seed for the current Phoenix build. |
| `discord/desktop/native/quietctl.py` | Settings defaults and CLI. |
| `discord/desktop/arch/` | Launcher, desktop entry, icon and Sentry patch helper. |
| `discord/desktop/install-user.sh` | Rootless install under `~/.local`. |
| `.research/sunbird` | Upstream research checkout; never push it. |
| `CLAUDE.md` | Daily commands and the fast path. |
| `TASKS.md` | Current requests and delivered work. |

## Build and install

```sh
cd .research/sunbird
cargo test -p sleepy-quiet
cargo clippy -p sleepy-quiet --all-targets -- -D warnings
cargo build -p sleepy-quiet --release
strip --strip-all target/release/libsleepy_quiet.so
cp target/release/libsleepy_quiet.so ../../discord/desktop/native/libphoenix.so
cp -a crates/sleepy-quiet/src/. \
  ../../discord/desktop/native/sleepy-quiet-src/src/
cd ../..
discord/desktop/install-user.sh
```

The release profile builds dependencies at `opt-level = "z"` and
`sleepy-quiet` at `s`. That keeps warm prepare at 3.2–3.5 ms; a full `z`
build made it 17 ms. The stripped loader is about 1.30 MB.

The loader source also lives as a workspace crate in `.research/sunbird`;
mirror `crates/sleepy-quiet/src` into
`discord/desktop/native/sleepy-quiet-src/src` after every change. The mirror is
what the repository ships.

## Loader behavior

| Hook | Effect |
| --- | --- |
| `Div::id` | `display: none` for promo rows and boost/shop families; writes `font_family` on every id'd Div |
| `TextBlock::new` | Hides the "Not Staff" tag and exact boost labels; writes `font_family` on every text block |
| pending-count builders | Hides friend and message request badges |
| gateway | Declutter, ClearURLs, SilenceUsers, StickerBlocker |
| HTTP | NoTrack, promo and billing paths, embed and URL rewrite, silent typing |
| va scaler | Skips the `vapostproc` lookup that freezes clips |
| startup cleanup | Returns the locator index and free allocator pages once |
| log files | Opens under `discord-phoenix/logs/` go to `/dev/null`; the journal keeps errors and voice-jitter warnings |

The Server Boosts section is removed by forcing the section builder's own
no-header and empty-row branches; it returns an sret buffer, so `Div::id`
never sees it. `SLEEPY_NO_BOOST_HEADER=1` leaves the header branch stock.

The system font comes from `fc-match -f %{family[0]} sans-serif`, overridable
with `SLEEPY_SYSTEM_FONT`. The family is cached in
`$XDG_CACHE_HOME/discord-phoenix/font-family` with a fontconfig stamp, so a
warm start does not spawn `fc-match`. The loader writes a static
`SharedString` (`tag 0x18`) into `StyleRefinement.text.font_family`.

## Install and restart

`discord/desktop/install-user.sh` installs the launcher, loader and seed under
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
- [Desktop memory and safety audit](discord/reference/desktop-safety-2026-11-29.md)
- [Desktop performance notes](discord/reference/desktop-performance-2026-11-29.md)
- [Desktop unsafe audit](discord/reference/desktop-unsafe-2026-11-29.md)
- [Desktop OWASP audit](discord/reference/desktop-owasp-2026-11-29.md)
- [Phoenix 2334 notes](discord/reference/phoenix-2334-2026-11-29.md)
- [GPUI offsets and hooks](.claude/skills/desktop-equicord-update/references/desktop-internals.md)
