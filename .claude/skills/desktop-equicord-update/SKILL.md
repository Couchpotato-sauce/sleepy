---
name: desktop-equicord-update
description: Builds and verifies Sleepy's native Phoenix desktop loader, including the GPUI promo/upsell hides, pending-count hooks, server boost/shop switches and system-font override. Use when changing the desktop loader, quiet.json settings, sigscan locators or the user install.
---

# Desktop Phoenix refresh

Use this when changing the desktop loader, its settings or the package. The
target is the current extracted Phoenix tree. It uses the native loader with
no JavaScript runtime and no `.js` plugins.

## Before you start

- Read `AGENTS.md` and `CLAUDE.md`.
- Build from `discord/desktop/source`; it is the canonical workspace and
  builds the loader and `sigscan` without `.research`.
- Never add a webview, daemon, local server or QuickJS. The package must contain
  no `.js` files, no QuickJS strings and no crash-handler binary.
- A running Discord keeps the old `LD_PRELOAD` mapping; restart to test.
  Never restart or replace the mapped loader while Sleepy is in a voice call.
  `install-user.sh` replaces files by rename, so the running process keeps its
  old inode and the next launch gets the new loader.

## Build checklist

```
Desktop progress:
- [ ] 1. Test and lint the loader
- [ ] 2. Verify every locator with sigscan
- [ ] 3. Build the release loader
- [ ] 4. Install the user copy
- [ ] 5. Verify settings and restart
```

**Step 1: tests and lint**

```sh
cd discord/desktop/source
cargo test -p sleepy-quiet
cargo clippy -p sleepy-quiet --all-targets --all-features -- -D warnings
cargo test --release -p phoenix-hook -p phoenix-sigs
cargo clippy --release -p phoenix-sigs -p sigscan -- -D warnings
```

**Step 2: locators**

```sh
target/release/sigscan ../../build/desktop-current/root/usr/bin/discord-phoenix check
```

The current build misses five locators: Wayland frame, settings label,
message body, message context menu and native text fields. Every other
locator must print `ok`, including `host allocator`, `pending counts`,
`relationship counts`, `gpui settings layout style`, `settings layer` and
`va scaler`. A miss means leave that feature off; never guess an offset.

**Step 3: release and package**

```sh
cargo build -p sleepy-quiet --release
strip --strip-all target/release/libsleepy_quiet.so
cp target/release/libsleepy_quiet.so ../native/libphoenix.so
cd ../../..
```

The normal install is the pacman package built from
`discord/desktop/arch/PKGBUILD`; `install-user.sh` is the rootless copy. The
release profile builds dependencies at `opt-level = "z"` and `sleepy-quiet`
at `s`, which keeps warm prepare around 3.4 ms; a full `z` build made it
17 ms.

Regenerate `native/quiet-locators.json` whenever `phoenix-sigs` sources or a
loader-local scan change: delete the user cache at
`~/.local/share/discord-phoenix/cache/discord-phoenix/quiet-locators.json`,
run the launcher once under `bwrap` (no network or display), copy the
regenerated cache into `native/`, and reinstall the loader. The loader
revalidates every seed hit before use, so a stale seed falls back to a scan.

**Step 4: install the package**

```sh
cd discord/desktop/arch
makepkg -f
sudo pacman -U discord-phoenix-0.1.0.2334-2-x86_64.pkg.tar.zst
discord/desktop/install-user.sh
```

The package installs the app tree at `/opt/discord-phoenix`, the launcher at
`/usr/bin/discord-phoenix`, and the loader and seed at
`/usr/lib/discord-phoenix`. `install-user.sh` updates the rootless copy under
`~/.local`. Both replace files by rename; a running client keeps its old inode
until the next start. The launcher waits for an exiting client only when a
profile still needs the tag migration, copies the root-owned seed into the
user cache, and runs the migration before the app starts. Never restart while
the user is in a voice call; let them restart when the call ends.

**Step 5: verify after restart**

Logs are discarded by default. For a verification run, name a log file:

```sh
SLEEPY_LOG_PATH=$HOME/.local/share/discord-phoenix/quiet.log discord-phoenix
tail -f $HOME/.local/share/discord-phoenix/quiet.log
```

Or set `QUIET_STDERR=1` to keep records on stderr. Expected: `locators: using
the packaged seed` on the first start, `div rows: GPUI row hide hooked`,
`boosting: section kind skipped`, `boosting: section header skipped`,
`boosting: section rows skipped`, `locators: N reused, M found`,
`quiet: prepare took`, `system font: <family>` and the pending count hooks in
the log. The first clean start after a package install writes
`store/<id>/.server-tags-v3` in the profile directory; if it is missing, quit
every client and launch again so the launcher can run the migration.
In the client, the Sleepy tab shows **Promo rows**, **Server boosts**,
**Server shop** and **System font**. The Nitro/Shop/Quests/Family Center rows
and boost/shop families leave layout.

## What the loader hooks

| Hook | Effect |
| --- | --- |
| `Div::id` | display none for promo rows and boost/shop families; writes `font_family` on every id'd Div |
| `TextBlock::new` | hides the "Not Staff" tag; writes `font_family` on every text block |
| pending-count builders | hides friend/message request badges |
| gateway | declutter (including server tags), ClearURLs, SilenceUsers, StickerBlocker |
| HTTP | NoTrack, promo/billing paths, embed/URL rewrite, silent typing, tag stripping |
| va scaler | skips the `vapostproc` lookup that freezes clips |
| startup cleanup | returns the locator index and free allocator pages once; Linux manages page reclaim and swap after that |
| log files | opens under `discord-phoenix/logs/` go to `/dev/null`; the journal keeps errors and voice-jitter warnings |

The system font is `fc-match -f %{family[0]} sans-serif`, overridable with
`SLEEPY_SYSTEM_FONT`. The loader writes a static `SharedString` (`tag 0x18`)
into `StyleRefinement.text.font_family`. It caches the family in
`$XDG_CACHE_HOME/discord-phoenix/font-family` with a fontconfig stamp, so a
warm start does not spawn `fc-match`.

## Settings

`$XDG_CONFIG_HOME/discord-phoenix/quiet.json` is reloaded live; the loader
reads only `fakenitro.streamQualityBypass` at startup. The launcher also reads
`declutter.serverTags` for the cache migration and `excludeH265`. **Server
tags** accepts legacy `declutter.clanTags` when `serverTags` is absent. The
canonical defaults are in `discord/desktop/native/quietctl.py`; add a key there
and in `config.rs`, never in a second file.

## References

- GPUI offsets, hooks and memory: [references/desktop-internals.md](references/desktop-internals.md)
- Desktop loader audit, November 30: `discord/reference/desktop-audit-2026-11-30.md`
- Desktop memory and safety audit: `discord/reference/desktop-safety-2026-11-29.md`
- Historical in-call measurements: `discord/reference/desktop-memory-2026-11-27.md`
- The packaged defaults: `discord/desktop/native/quietctl.py`
- Phoenix 2334 notes: `discord/reference/phoenix-2334-2026-11-29.md`
