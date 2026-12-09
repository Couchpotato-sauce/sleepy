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
sudo pacman -U discord-phoenix-0.1.0.101081-14-x86_64.pkg.tar.zst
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

- **The installed app tree is now Phoenix 2.0.101081.** The tree is
  `discord/build/desktop-current -> desktop-101081` (version
  `0.1.0-dev.20261208164519.gf132411`, build ID `1bbb78e7…`, 413,749,552
  bytes). The loader patches only this build; the 2498 and 100825 trees stay
  as porting references. The installed loader is `d9d1d005…`
  (1,209,760 bytes); package `0.1.0.101081-14` carries it. See the
  [101081 port note](discord/reference/desktop-101081-port-2026-12-09.md) for
  hashes and gate results. The loader's only target feature is
  `phoenix-101081`. The server-tag and store-persist recipes were re-derived,
  the gateway registry merges the duplicate domain slice while keeping the
  larger table's handler, and the relationship tally is the 101081 shape.
  Both `Div::id(ElementId)` variants are hooked, so the Guild Powerups/Server
  Boosts card hides again; `declutter.voiceSummary` hides the voice-row
  summary and the `voice-category-anchor` ids that cause the VC-list jitter.
  The loader also skips all three admissions to the channel-list hoisted
  candidate vector (`0x1588_85a1`, `0x1588_85b6`, `0x1588_85ff`), reads the
  emitter's `+0xcb` active-row marker as zero (`0xd50f864`) and disables the
  scheduled `channel-list-scroll` reveal (`0xd5ac1f5`, `0xd5ad293`), so a
  joined or active voice row stays in category order and a voice-state change
  cannot seek the list. `SLEEPY_NO_VOICE_PIN=1` keeps the stock code. Cosmetic asset sites stay stock.
  `sigscan check` reports only the five known misses. See the
  [security audit](discord/reference/desktop-security-audit-2026-12-09.md) and
  [performance audit](discord/reference/desktop-perf-audit-2026-12-09.md). Package `0.1.0.2498-7` is
  superseded; the installed package is `0.1.0.101081-14`.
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
  pending-count builders, the gateway and the HTTP transport. The old
  boost-section, boost-goal and card patches are gone; boost, shop and promo
  rows are hidden by their Div ids and the gateway's premium-field
  normalization. The current `sigscan check` reports only the five known
  misses: Wayland frame, message body, message context menu, native text
  fields, and emoji check. Server tags, store persist, the access gate, the
  GPUI builders, the counts and the relationship tally resolve on 101081. The
  host allocator locator follows the ELF GOT shim, so HTTP response bodies can
  be replaced and fetched tags and cosmetics are stripped. **Server tags** (`serverTags`,
  with legacy `clanTags` accepted) is on by default and covers gateway
  updates, fetched bodies, tag Div ids and each profile's `cache.sqlite`.
  For the Friends and DM rows built from compressed streamed user bodies, the
  loader takes the client's own no-badge or empty paths in the row builders,
  tag lists, clan tag variants, the DM row's absent-tag path and the shared
  user record's absent tag field, which removes the whole pill and leaves the
  source allocation owned by the store; the patches check the exact 101081
  build and apply at startup. Message badges take the untagged branch at
  `0xc48b37b`, the shared `ElementId::Name` builder at `0x10b0279c` hides its
  exact `gp-guild-badge` Div, and the `Div::id((&str, u64))` entry at
  `0x13a94250` handles the stack-built `NamedInteger` ids. The `ElementId`
  decoder reads inline (tag 0..=23), heap (0x19) and static (0x18) SmolStr
  names, so generated `server-tag-…` ids take the hide rules too. Text blocks that contain a color emoji use the
  system font; the old host-font exemption is gone. The GPUI builders find
  `div_new` by scanning backward from the `set-devmode` anchor for a
  `Location` static, and accept the `memcpy`-first child push and sibling
  string-element shape.
- **Profile cosmetics.** `declutter.profileDecorations` (default on) nulls
  decoration, nameplate, effect, frame, style, and banner fields through the
  HTTP, gateway and Div-id filters. The old exact asset-literal and branch
  patch list is removed; streamed asset URLs are not rewritten. The banner
  tab-slot lookup stays stock. The HTTP and
  Div-id fallbacks can also hide guild banners and cosmetic controls. Turn
  **Profile decorations** off and restart to undo the filter changes. The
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
- The system font comes from `fc-match -f %{family[0]} sans-serif`,
  overridable with `SLEEPY_SYSTEM_FONT`; the loader swaps `gg sans` and
  `ABC Ginto` families in `Font.family` on entry to
  `TextSystem::resolve_font`, before GPUI's caches, so embed title runs
  measure and paint with one family. `gg sans mono` stays stock so code
  blocks stay monospaced. The `Div` and `TextBlock` styles stay stock. The family is cached in
  `$XDG_CACHE_HOME/discord-phoenix/font-family` with a fontconfig stamp, so
  later starts skip the lookup.
- Notifications are Discord's own `os_notifications` and
  `notification_sounds` paths. The loader has no toast, `libnotify` bridge or
  relationship/channel cache.
- Boost, shop and promo hiding is gated by `declutter.promoRows`,
  `declutter.serverBoost`, `declutter.serverShop` and the upsell prefixes in
  `divhide.rs`. The gateway filter normalizes live guild premium fields. The
  old Server Boosts section, header and goal patches are gone; the section is
  left stock and boost rows are hidden by their Div ids where the
  client builds them.
- The gateway can sort each guild snapshot's `channels` array by `position`
  with the channel id as a stable tiebreak, but `sortGuildChannels` now
  defaults off: the rewrite made the channel list jump to the bottom, and
  turning it off stopped that jump in the 2498 test, but the 101081 list still
  jumps. Set the key to `true` only to test snapshot reorder handling. The
  gateway still forces the per-guild `channel_hoisting` user setting off in
  `READY`, `READY_SUPPLEMENTAL` and `USER_GUILD_SETTINGS_UPDATE`, and the HTTP
  filter does the same on `GET /users/@me/guilds/settings`; that setting is not
  persisted, so the gateway and `GET /guilds/{id}/channels` filters also set
  `ACTIVE_CHANNELS_REMOVED` (bit 2) on guild channels. `hideActiveNow`
  (default on) stops the Active Now section from being built, but it does not
  keep a joined voice channel in its ordinary position. The
  `2025-12_voice_channel_hoisting` experiment assignment is removed; that
  experiment only styles the row. The 101081 reorder and bottom jump remain
  unresolved. Server position changes control the ordinary order.
- The launcher re-enforces five Performance settings on idle launches when the `desktop.performance` object exists (deleting it opts out) and keeps animated media unfrozen so animated emojis keep working; it also keeps
  `device_prefs.json` and its backup at `0600`; the loader creates `quiet.json`
  at `0600` and ignores a copy with group or other permission bits.
- The launcher skips `quietctl.py _prepare` while a client is running and
  reuses `$data/.prepare-stamp` on idle launches. A changed helper,
  `quiet.json`, `device_prefs.json`, profile set or missing migration marker
  re-runs it; delete the stamp to force maintenance.
- The gateway host handler and HTTP poll run inside `catch_unwind`; more than two Div hook candidates leave the hooks stock; code patches clear execute permission while writable. See the [Muse audit](discord/reference/desktop-muse-audit-2026-12-09.md).
- The loader and `sigscan` are Linux x86_64 only. The offline PE, Mach-O, iOS
  and Android parsers are removed.
- The release profile builds dependencies at `opt-level = "z"` and
  `sleepy-quiet` at `s`. A full `z` build saved about 56 KB but raised the
  2383 warm prepare to 17 ms; `s` kept it around 4.9 ms. The stripped 101081
  loader is 1,209,760 bytes; a small custom instruction formatter replaced
  the iced Intel formatter and its `intel` feature. Earlier networkless runs
  measured a 2.93 ms warm prepare (249 ms cold) and a 4.86 ms seed-reuse
  prepare. The verified release prepares in 3.91 ms median (3.81–4.41 ms,
  six sandbox runs) with the seed and a font override. These are not desktop
  measurements.
- The source coalesces Phoenix's store persist actor on the exact 101081 build:
  the dirty debounce moves from 2 s to 120 s and the SQLite page cache from
  2,000 KiB to 16,384 KiB. Clean shutdown and a >20,000-item backlog still
  flush immediately; a hard crash can lose up to 120 s of cached updates,
  including drafts and local prefs. `SLEEPY_NO_STORE_COALESCE=1` opts out and
  `SLEEPY_STORE_PERSIST_SECS` overrides the interval (1–3600). See the
  [101081 port note](discord/reference/desktop-101081-port-2026-12-09.md).
- The shipped seed is keyed to the 101081 build
  (`26:101081:c92dcb7525520c01:413749552:4486719535070207796`, 22,892 bytes,
  `31b13f4f…`, 18 entries), so a normal start reuses every entry and
  revalidates every hit. The `div_push_any`/
  `str_into_any` searches are `sigscan`-only; the runtime hooks never read
  them.
- The launcher copies the packaged seed only when the cache is missing or
  older, and checks the settings helper with `-maxdepth 0`. The
  `settings_section` cache validator uses the in-place `cmp`. `gpui_style`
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

The current diagnostic reports the five known misses on 101081: Wayland frame,
message body, message context menu, native text fields, and emoji check.
Server tags, store persist, the access gate, the GPUI builders, the counts and
the relationship tally resolve. The rest should pass.

## Skills

- `desktop-equicord-update`: build, install and verify the desktop loader;
  references the GPUI and sigscan notes.
