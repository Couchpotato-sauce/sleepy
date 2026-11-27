---
name: desktop-equicord-update
description: Builds, packages and verifies Sleepy's native Phoenix 2233 desktop loader, including the GPUI promo/upsell hides, pending-count hooks, server boost/shop switches, system-font override and memory trims. Use when changing the desktop loader, quiet.json settings, sigscan locators or the pacman package.
---

# Desktop Phoenix refresh

Use this when changing the desktop loader, its settings or the package. The
desktop target is Phoenix 2233 (`0.1.0-dev.20261123215338.gcc530fb`) with no
JavaScript runtime and no `.js` plugins.

## Before you start

- Read `AGENTS.md` and `CLAUDE.md`.
- Build from `.research/sunbird`, then mirror `crates/sleepy-quiet/src` into
  `discord/desktop/native/sleepy-quiet-src/`.
- Never add a webview, daemon, local server or QuickJS. The package must contain
  no `.js` files, no QuickJS strings and no crash-handler binary.
- A running Discord keeps the old `LD_PRELOAD` mapping; restart to test.

## Build checklist

```
Desktop progress:
- [ ] 1. Test and lint the loader
- [ ] 2. Verify every locator with sigscan
- [ ] 3. Build the release loader and package
- [ ] 4. Install the user copy
- [ ] 5. Verify settings and restart
```

**Step 1: tests and lint**

```sh
cd .research/sunbird
cargo test -p sleepy-quiet
cargo clippy -p sleepy-quiet --all-targets -- -D warnings
cargo test --release -p phoenix-hook -p phoenix-sigs
cargo clippy --release -p phoenix-sigs -p sigscan -- -D warnings
```

**Step 2: locators**

```sh
target/release/sigscan /opt/discord-phoenix/usr/bin/discord-phoenix check
```

Every locator must print `ok`, including `pending counts`, `gpui settings
layout style`, `settings layer` and `va scaler`. A miss means leave that
feature off; never guess an offset.

**Step 3: release and package**

```sh
cargo build -p sleepy-quiet --release
strip --strip-all target/release/libsleepy_quiet.so
cp target/release/libsleepy_quiet.so ../../discord/desktop/native/libphoenix.so
cp -a crates/sleepy-quiet/src/. ../../discord/desktop/native/sleepy-quiet-src/src/
cd ../.. && discord/tools/desktop-refresh.sh
```

`desktop-refresh.sh` builds `discord-phoenix 0.1.0.2233-29` with `makepkg`,
then verifies the package has no JS plugins or QuickJS strings, contains the
native layer, has the patched Sentry DSN and ships the GPUI row hook.

**Step 4: install the user copy**

```sh
discord/desktop/install-user.sh
```

The system-wide package still needs one root command:

```sh
sudo pacman -U discord/desktop/arch/discord-phoenix-0.1.0.2233-29-x86_64.pkg.tar.zst
```

Do not run it while the user is in a voice call unless they asked; the running
process keeps the old loader anyway.

**Step 5: verify after restart**

```sh
discord-phoenix-quiet list
discord-phoenix-quiet set systemFont off   # optional live check
tail -f ~/.local/state/discord-phoenix/quiet.log
```

Expected: `div rows: GPUI row hide hooked`, `system font: <family>`, pending
count hooks and `settings page: ...` in the log. In the client, the Sleepy tab
shows **Promo rows**, **Server boosts**, **Server shop** and **System font**.
The Nitro/Shop/Quests/Family Center rows and boost/shop families leave layout.

## What the loader hooks

| Hook | Effect |
| --- | --- |
| `Div::id` | display none for promo rows and boost/shop families; writes `font_family` on every id'd Div |
| `TextBlock::new` | hides the "Not Staff" tag; writes `font_family` on every text block |
| pending-count builders | hides friend/message request badges |
| gateway | declutter, ClearURLs, SilenceUsers, StickerBlocker, toasts |
| HTTP | NoTrack, promo/billing paths, embed/URL rewrite, silent typing |
| va scaler | skips the `vapostproc` lookup that freezes clips |

The system font is `fc-match -f %{family[0]} sans-serif`, overridable with
`SLEEPY_SYSTEM_FONT`. The loader writes a static `SharedString` (`tag 0x18`)
into `StyleRefinement.text.font_family`.

## Settings

`$XDG_CONFIG_HOME/discord-phoenix/quiet.json` is reloaded live; only
`visualHide` and `fakenitro.streamQualityBypass` are read at launch. The
canonical defaults are in `discord/desktop/native/quietctl.py`; add a key there
and in `config.rs`, never in a second file.

## References

- GPUI offsets, hooks and memory: [references/desktop-internals.md](references/desktop-internals.md)
- The packaged defaults: `discord/desktop/native/quietctl.py`
- Historical migration: `discord/reference/NATIVE_REWRITE_2026-11-26.html`
