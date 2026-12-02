# CLAUDE.md

Sleepy is the owner's patched Discord Phoenix client for Linux x86_64. The
loader is a small `LD_PRELOAD` library with no JavaScript runtime and no
second host. Read `AGENTS.md` for the hard rules; this file is the fast path
for daily work.

## Non-negotiables

- **No JavaScript runtime.** Do not add QuickJS, `.js` plugins, a webview, a
  daemon or a second host. The filters are Rust in `libphoenix.so`.
- **Privacy.** Never log, print, commit or quote invoke frames, dispatch
  frames, HTTP headers, tokens, screenshots or private chat content. Test
  `phoenix.discord` writes against 404 paths only.
- **Flat settings.** `quiet.json` reloads while Discord runs. Add a key when a
  filter needs it; keep the settings page small.
- **Docs.** Keep a Changelog headings, one line per change, sentence case,
  second person. See `discord/reference/google-style.md`.
- **Track requests.** Update `TASKS.md` when a request starts and when it
  ships. Put durable evidence in `discord/reference/`, not in chat.
- **Linux only.** Do not add Android, Windows or macOS targets.

## First commands

```sh
# Loader tests, lint, release build and the user install
discord/desktop/source/build.sh
discord/desktop/install-user.sh

# System package from the extracted tree
cd discord/desktop/arch
makepkg -f
sudo pacman -U discord-phoenix-0.1.0.2334-4-x86_64.pkg.tar.zst
```

## Layout

| Path | What |
| --- | --- |
| `discord/desktop/source/` | Buildable loader workspace and all four crates. |
| `discord/desktop/native/libphoenix.so` | The shipped stripped loader. |
| `discord/desktop/native/quiet-locators.json` | Locator seed for the current tree. |
| `discord/desktop/native/quietctl.py` | Settings defaults and CLI. |
| `discord/desktop/arch/` | Launcher, desktop entry, icon and `PKGBUILD`. |
| `discord/desktop/install-user.sh` | Rootless install under `~/.local`. |
| `.research/sunbird` | Upstream research checkout. Never push it. |
| `discord/reference/` | Evidence, measurements and the Google style rules. |
| `TASKS.md` | Current requests and delivered work. |

## Desktop specifics

- `~/.local/bin/discord-phoenix` runs the extracted Phoenix tree with a
  disk-backed data directory. `install-user.sh` installs the launcher, loader
  and seed. The system package installs the same files under `/usr` and the
  app tree at `/opt/discord-phoenix`; the dock entry uses
  `/usr/bin/discord-phoenix`.
- The launcher waits for an exiting client only when a profile still needs the
  cache migration, then copies the root-owned package seed into the user cache
  so the loader can read it and run the tag cleanup on the first clean start.
- The loader hooks `Div::id`, including the `ElementId` monomorphization the
  Guild Powerups card uses, `TextBlock::new`, the GPUI style offsets, the
  pending-count builders, the gateway and the HTTP transport. The boost
  section skip hides the Server Boosts kind; the `GuildBoostGoal` selector
  takes its `None` path, so the dedicated row and the Guild Powerups card are
  never built. The card id hook, the row skip and the default `Boost Goal`
  literal blank stay as fallbacks (`SLEEPY_NO_BOOST_GOAL=1` opts out).
  `sigscan check`
  reports the five known misses and `ok` for every other locator: Wayland
  frame, settings label, message body, message context menu and native text
  fields. The host allocator locator follows the ELF GOT shim, so HTTP
  response bodies can be replaced and fetched tags and cosmetics are
  stripped. **Server tags** (`serverTags`, with legacy `clanTags` accepted)
  is on by default and covers gateway updates, fetched bodies, tag Div ids
  and each profile's `cache.sqlite`. For the Friends and DM rows built from
  compressed streamed user bodies, the loader takes the client's own no-badge
  or empty paths in the row builders, tag lists, clan tag variants, the DM
  row's absent-tag path and the shared user record's absent tag field, which
  removes the whole pill and leaves the source allocation owned by the store;
  the patches check the exact 2334 build and apply at startup. On 2334, text
  blocks that contain a color emoji keep the host emoji font instead of the
  system family; newer builds apply the system font so the emoji behavior can
  be checked. The GPUI builder locators also accept 2383's `memcpy`-first
  child push and its sibling string-element shape.
- The loader copies the Alpha `build_expiry` state function's own
  "not expiring" return over its entry. `SLEEPY_NO_EXPIRY=1` leaves the
  shipped check in place.
- The loader caches the locators it uses in
  `$XDG_CACHE_HOME/discord-phoenix/quiet-locators.json`, keyed to the Discord
  file's size and build id, `locs::VERSION` and `phoenix_sigs::SOURCE`, and
  rebases the addresses to the new ASLR base. The user install ships
  `quiet-locators.json` next to `libphoenix.so`; the first start copies it into
  the user cache. `SLEEPY_NO_LOCATOR_CACHE=1` forces a fresh scan. Bump
  `locs::VERSION` when a loader-local scan changes.
  `SLEEPY_PROFILE=1` logs each prepare stage and the RSS delta.
- The loader returns its temporary locator index and free allocator pages
  once at startup. It does not force page reclaim or swap; Linux owns that.
  There is no trim thread. Do not add `MADV_DONTNEED` over live file mappings
  or reset process-wide reference bits to force swap.
- The launcher exports `SLEEPY_LOG_PATH=/dev/null` by default and sends the
  app's stdout/stderr to `/dev/null`. Set `SLEEPY_LOG_PATH` to a file, or
  `QUIET_STDERR=1`, when debugging. The loader also redirects app log files,
  `voice-logs/`, the crash queue and `perf-run.json` opens to `/dev/null`.
- The system font comes from `fc-match -f %{family[0]} sans-serif`, overridable
  with `SLEEPY_SYSTEM_FONT`; the loader writes `font_family` into every hooked
  style. The family is cached in
  `$XDG_CACHE_HOME/discord-phoenix/font-family` with a fontconfig stamp, so
  later starts skip the lookup.
- Notifications are Discord's own `os_notifications` and
  `notification_sounds` paths. The loader has no toast, `libnotify` bridge or
  relationship/channel cache.
- Boost, shop and promo hiding is gated by `declutter.promoRows`,
  `declutter.serverBoost`, `declutter.serverShop` and the upsell prefixes in
  `divhide.rs`. The gateway filter normalizes live guild premium fields. The
  Server Boosts section is skipped before layout: the loader makes the
  sidebar's kind-0x0a branch unconditional, so the section, icon and slot
  never enter the kind vector. The builder's no-header and empty-row
  branches, the label `lea` and the shared label blank stay for any other
  surface that builds it. Set `SLEEPY_NO_BOOST_HEADER=1` to leave the header
  branch stock.
- The gateway sorts each guild snapshot's `channels` array by `position`
  with the channel id as a stable tiebreak. A joined voice channel keeps its
  place when the server sends the same positions in a different array order.
  The experiment `2025-12_voice_channel_hoisting` only styles the row, so the
  loader does not patch it.
- The launcher re-enforces the six Performance settings on idle launches when the `desktop.performance` object exists (deleting it opts out) and keeps
  `device_prefs.json` and its backup at `0600`; the loader creates `quiet.json`
  at `0600`.
- The loader is Linux x86_64 only. Windows and macOS host paths are gone;
  offline `sigscan` file parsers still handle other formats.
- The release profile builds dependencies at `opt-level = "z"` and
  `sleepy-quiet` at `s`. A full `z` build saves about 56 KB but raises warm
  prepare to 17 ms; `s` keeps it around 5.3 ms. The stripped loader is
  1,200,768 bytes; a small custom instruction formatter replaced the iced
  Intel formatter and its `intel` feature.
- The loader forces the settings store's dedicated heartbeat saver onto its
  stock early return, so `device_prefs.json` is not rewritten every few seconds
  during a call and no dirty entries queue up. The value stays current in
  memory and the user-setting callers still save it.
  `SLEEPY_KEEP_HEARTBEAT_PREFS=1` opts out.
- The loader coalesces Phoenix's store persist actor on 2334: the dirty
  debounce moves from 2 s to 120 s and the SQLite page cache from 2,000 KiB
  to 16,384 KiB. Clean shutdown and a >20,000-item backlog still flush
  immediately; a hard crash can lose up to 120 s of cached updates, including
  drafts and local prefs. `SLEEPY_NO_STORE_COALESCE=1` opts out and
  `SLEEPY_STORE_PERSIST_SECS` overrides the interval (1–3600). The store patch and security cleanups leave the loader at 1,200,768 bytes and
  warm prepare at 4.88 ms.
- The `GuildBoostGoal` selector is forced to its own `None` path, which
  removes the Boost Goal row and card at the source; the card builder's
  `.flex()` otherwise resets the display after the ElementId hook.
- Warm prepare with the packaged seed is 4.88 ms on this host; the seed
  carries 26 results and a `19:24094da8…` cache key. The previous loader
  measured 4.11–4.19 ms; the store persist scan and security fixes add about
  0.7 ms. The 2383
  `div_push_any`/`str_into_any` searches are `sigscan`-only; the runtime hooks
  never read them.
- The launcher copies the packaged seed only when the cache is missing or
  older, and checks the settings helper with `-maxdepth 0`. The
  `settings_section` cache validator accepts both the 2334 `mov bl` load and
  the 2383 in-place `cmp`. `gpui_style` refuses a `Div` whose constructor
  writes past the 0x100-byte runtime buffer.
- A running Discord keeps the old loader mapping; restart to apply. Never
  restart or replace the mapped loader while Sleepy is in a voice call.

## Validation gates

```sh
cd discord/desktop/source
cargo test -p sleepy-quiet
cargo clippy -p sleepy-quiet --all-targets -- -D warnings
cargo test --release -p phoenix-hook -p phoenix-sigs
cargo clippy --release -p phoenix-sigs -p sigscan -- -D warnings
target/release/sigscan \
  ../../build/desktop-current/root/usr/bin/discord-phoenix check
```

The current build misses five locators: Wayland frame, settings label, message
body, message context menu and native text fields. The rest should pass.

## Skills

- `desktop-equicord-update`: build, install and verify the desktop loader;
  references the GPUI and sigscan notes.
