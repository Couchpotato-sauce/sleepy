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
sudo pacman -U discord-phoenix-0.1.0.2498-7-x86_64.pkg.tar.zst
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

- **The installed app tree is now Phoenix 2.0.100825.** The tree is
  `discord/build/desktop-current -> desktop-100825` (version
  `0.1.0-dev.20261206022811.g66c2368`, build ID `d63169ef…`). The loader
  supports 2498 in full and 100825 through the ported recipes. The 2498 tree
  remains at `desktop-2498` as the porting reference. The installed rootless
  loader is `82df11af…` (1,197,328 bytes), the latest build with the audit
  fixes and the full 100825 port; see the
  [2498 release verification](discord/reference/codex-final-2026-12-04.md),
  the [loader optimization note](discord/reference/desktop-perf-audit-2026-12-04.md),
  the [embed font note](discord/reference/desktop-embed-font-2026-12-04.md),
  the [Orb note](discord/reference/desktop-orbs-2026-12-04.md) and the
  [badge note](discord/reference/desktop-profile-badges-2026-12-04.md) and the
  [hoisting note](discord/reference/desktop-voice-hoisting-2026-12-05.md) for
  hashes and gate results. The loader's only target feature is
  `phoenix-2498`; the 2334 and 2383 recipes were dropped. The 2498
  server-tag, store-persist, access-gate, GPUI-builder and
  pending/relationship-count recipes are included, and it misses only the
  five known locators listed under the validation gates. The 100825 port
  runs the gateway, HTTP, tags, persist, counts, settings, GPUI, text-block and
  div-row hooks; cosmetic asset sites and the ElementId Div variant stay
  stock. `sigscan check` reports 22 ok and the five known misses. Package
  `0.1.0.2498-7` still carries the older 2498 app and loader.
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
  pending-count builders, the gateway and the HTTP transport. The 2334-only
  boost-section, boost-goal and card patches are gone; boost, shop and promo
  rows are hidden by their Div ids and the gateway's premium-field
  normalization. The current `sigscan check` reports only the five known
  misses: Wayland frame, settings label, message body, message context menu,
  and native text fields. Server tags, store persist, the access gate, the
  GPUI builders and the counts resolve on 2498. The host allocator locator
  follows the ELF GOT shim, so HTTP response bodies can be replaced and
  fetched tags and cosmetics are stripped. **Server tags** (`serverTags`,
  with legacy `clanTags` accepted) is on by default and covers gateway
  updates, fetched bodies, tag Div ids and each profile's `cache.sqlite`.
  For the Friends and DM rows built from compressed streamed user bodies, the
  loader takes the client's own no-badge or empty paths in the row builders,
  tag lists, clan tag variants, the DM row's absent-tag path and the shared
  user record's absent tag field, which removes the whole pill and leaves the
  source allocation owned by the store; the patches check the exact 2498
  build and apply at startup. Text blocks that contain a color emoji use the
  system font; the 2334 host-font exemption is gone. The GPUI builders find
  `div_new` by scanning backward from the `set-devmode` anchor for a
  `Location` static, and accept the `memcpy`-first child push and sibling
  string-element shape.
- **Profile cosmetics.** `declutter.profileDecorations` (default on) nulls
  decoration, nameplate, effect, frame, style, and banner fields. Ten checked
  asset literals cover decorations, banners, and badges; the badge literals
  follow `serverTags`. Two exact-RVA branches take the stock decoration and
  effect absent paths. The banner tab-slot lookup stays stock. The HTTP and
  Div-id fallbacks can also hide guild banners and cosmetic controls. Turn
  **Profile decorations** off and restart to undo its startup patches. The
  one-time `.cosmetics-media-v1` purge clears old media keyed by asset identity
  rather than request URL. Delete the marker to force another purge.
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
  2334-only Server Boosts section, header and goal patches are gone; the
  section is left stock and boost rows are hidden by their Div ids where the
  client builds them.
- The gateway can sort each guild snapshot's `channels` array by `position`
  with the channel id as a stable tiebreak, but `sortGuildChannels` now
  defaults off: the rewrite made the 2498 channel list jump to the bottom, and
  turning it off stopped that jump in the 2498 test, but the 100825 list still
  jumps. Set the key to `true` only to test snapshot reorder handling. The
  gateway still forces the per-guild `channel_hoisting` user setting off in
  `READY`, `READY_SUPPLEMENTAL` and `USER_GUILD_SETTINGS_UPDATE`, and the HTTP
  filter does the same on `GET /users/@me/guilds/settings`; that setting is not
  persisted, so the gateway and `GET /guilds/{id}/channels` filters also set
  `ACTIVE_CHANNELS_REMOVED` (bit 2) on guild channels. `hideActiveNow`
  (default on) stops the Active Now section from being built, but it does not
  keep a joined voice channel in its ordinary position. The
  `2025-12_voice_channel_hoisting` experiment assignment is removed; that
  experiment only styles the row. The 100825 reorder and bottom jump remain
  unresolved. Server position changes control the ordinary order.
- The launcher re-enforces five Performance settings on idle launches when the `desktop.performance` object exists (deleting it opts out) and keeps animated media unfrozen so animated emojis keep working; it also keeps
  `device_prefs.json` and its backup at `0600`; the loader creates `quiet.json`
  at `0600`.
- The launcher skips `quietctl.py _prepare` while a client is running and
  reuses `$data/.prepare-stamp` on idle launches. A changed helper,
  `quiet.json`, `device_prefs.json`, profile set or missing migration marker
  re-runs it; delete the stamp to force maintenance.
- The loader is Linux x86_64 only. Windows and macOS host paths are gone;
  offline `sigscan` file parsers still handle other formats.
- The release profile builds dependencies at `opt-level = "z"` and
  `sleepy-quiet` at `s`. A full `z` build saved about 56 KB but raised the
  2383 warm prepare to 17 ms; `s` kept it around 4.9 ms. The stripped 2498
  loader is 1,196,768 bytes; a small custom instruction formatter replaced
  the iced Intel formatter and its `intel` feature. Earlier networkless runs
  measured a 2.93 ms warm prepare (249 ms cold) and a 4.86 ms seed-reuse
  prepare. The verified release prepares in 3.91 ms median (3.81–4.41 ms,
  six sandbox runs) with the seed and a font override. These are not desktop
  measurements.
- The source coalesces Phoenix's store persist actor on the exact 2498 build:
  the dirty debounce moves from 2 s to 120 s and the SQLite page cache from
  2,000 KiB to 16,384 KiB. Clean shutdown and a >20,000-item backlog still
  flush immediately; a hard crash can lose up to 120 s of cached updates,
  including drafts and local prefs. `SLEEPY_NO_STORE_COALESCE=1` opts out and
  `SLEEPY_STORE_PERSIST_SECS` overrides the interval (1–3600). See the
  [2498 note](discord/reference/desktop-2498-2026-12-03.md).
- The shipped seed is keyed to the 2498 build
  (`21:2498:3c4dd7b370cbdc43:467412408:7171117527284592882`, 22,147 bytes,
  `7045b45b…`, 17 entries including `scan:font-style-default`), so a normal
  start reuses it and revalidates every hit. The `div_push_any`/
  `str_into_any` searches are `sigscan`-only; the runtime hooks never read
  them.
- The launcher copies the packaged seed only when the cache is missing or
  older, and checks the settings helper with `-maxdepth 0`. The
  `settings_section` cache validator uses the 2498 in-place `cmp`. `gpui_style`
  refuses a `Div` whose constructor writes past the 0x100-byte runtime buffer.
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

The current diagnostic reports the five known misses on 2498: Wayland frame,
settings label, message body, message context menu, and native text fields.
Server tags, store persist, the access gate, the GPUI builders and the counts
resolve. The rest should pass.

## Skills

- `desktop-equicord-update`: build, install and verify the desktop loader;
  references the GPUI and sigscan notes.
