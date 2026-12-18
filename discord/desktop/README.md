# Desktop Phoenix

The desktop entry and the `discord-phoenix` command start the current Phoenix
tree (current desktop target from `target.conf`). `arch/` holds the launcher, desktop entry, and icon.

| Path | Purpose |
| --- | --- |
| `arch/` | Launcher, desktop entry, icon, and system package |
| `native/libphoenix.so` | release native loader (access gate, build expiry, gateway, HTTP, GPUI row hide, pending counts) |
| `native/quiet-locators.json` | locator seed for the current tree |
| `source/` | buildable loader workspace: hooks, signatures, loader and `sigscan` |
| `install-user.sh` | rootless install under `~/.local` |

The shipping path is the loader's GPUI `Div::id` hooks: they set
`display: none` on `dm-nitro-row`, `dm-shop-row`, `dm-quests` and
`dm-family-center`, the server boost surfaces (`guild-powerups-*`,
`guild-boosting-*`, `gb-*`, `tab-boost`, …), the Guild Shop surfaces
(`guild-shop*`, `server-shop*`, `tab-shop`, …) and the channel-list
`game-shop-*` action rows, so the rows leave layout completely. The
`serverShop` switch also removes the shop guild features (`GUILD_PRODUCTS`,
`CREATOR_STORE_PAGE`, subscription features) from guild and READY payloads,
which removes the Server Shop row next to Browse Channels at its source. The
old Server Boosts section patch is gone; boost rows, the `bp-` powerups
family and the sidebar header take the client's own hidden paths, so the
section leaves no blank row. The server dropdown list builder drops the
**Server Boost** item, the Boost Goal selector returns no goal, and the
gateway filter normalizes live guild premium fields.

The gateway also handles voice channel order. It can sort each guild
snapshot's `channels` array by `position`, with the channel id as a stable
tiebreak, but `sortGuildChannels` now defaults off: the rewrite made the
channel list jump to the bottom, and the live test with it off stopped the
jump. The per-guild `channel_hoisting` user setting is forced off in `READY`,
`READY_SUPPLEMENTAL`, `USER_GUILD_SETTINGS_UPDATE` and the
`GET /users/@me/guilds/settings` response, and the
`2025-12_voice_channel_hoisting` experiment assignment is removed; that
experiment only styles the row.

On the desktop target, your voice sidebar skips intermediate row heights while people
join or leave. Shared scrollbars, layout callbacks, and channel reveals
keep their normal behavior. Set `SLEEPY_NO_CHANNEL_FIX=1` before launch to
restore the stock height transitions.

When you point to or click a checkbox such as **Mute**, the menu skips the
automatic scroll to that row. This applies to checkboxes in the shared
menu renderer. Keyboard navigation still scrolls to the selected row.
Set `SLEEPY_NO_MUTE_SCROLL_FIX=1` before launch to restore stock behavior.
See the [desktop target note](../reference/desktop-target-2026-12-18.md).

The loader also injects a native **Sleepy** tab into User Settings page 25.
Its Mana switches write `quiet.json` directly; the filters reload it. The page
uses only Discord's own `Div`, `TextBlock` and `Switch` builders, so it adds no
webview, server or JavaScript runtime. The tab includes the pending
**Hide friend request counts** switch, plus the rendering and privacy rows:
**Promo rows and popups**, **Profile decorations**, **Profile dividers**,
**Server tags**, **Not Staff tag**, **Composer buttons**, **System font**,
**Quests**, **Orbs**, **Promotions**, **Shop surfaces**, **Boost info**,
**Server boosts**, **Server shop**, **Block analytics**, **Clean tracking
parameters**, **Hide typing indicator** and **Unlock stream quality**. Notifications stay with
Discord's own notification settings and sounds. The locator set misses the
five stock sites (Wayland frame, message body, message context menu, native
text fields and emoji check); the page-25 settings section and its switches
load. **Server tags** (`serverTags`, with legacy
`clanTags` accepted) and **Profile decorations** strip guild and clan tags,
avatar decorations, banners, nameplates, effects and frames from the gateway
and HTTP payloads, including the `_id`/`_sku_id` variants and your own
`/users/@me` profile. Both are on by default. The HTTP half now works because
the host allocator locator follows the ELF GOT shim; without that allocator,
only gateway payloads are filtered. `GUILD_TAGS` features are stripped, the
tag element ids are set to `display: none`, decoration and banner layers are
hidden by id as a fallback, and the first start removes old tag and decoration
fields from each profile's `cache.sqlite` (`.server-tags-v4` and
`.decorations-v3` markers) in that profile's store directory. Streamed
response bodies are collected and filtered at stream end. The loader takes the
client's own no-badge branches in the Friends and DM row builders, both shared
tag-list builders, the clan tag list, detail and GPUI variants, the row tag
components, the DM row's absent-tag path, the DM header tag and the shared
user record's tag field. Those patches check the exact desktop target build, branch
bytes and destination. The HTTP response, gateway and Div-id rules, including
`reply-badge`, cover fetched data. The HTTP and Div-id fallbacks read your
settings at startup. Banner asset matching is
shared with guild banners, and the Div-id fallback can hide cosmetic controls.
To opt out of those startup changes, turn **Profile decorations** off and
restart when you are not in a call. See the
[desktop target note](../reference/desktop-target-2026-12-18.md) for what the sandbox
run does and does not verify.

The loader also removes the Alpha build-expiry killswitch. It finds the state
function by its channel check, its 14- and 7-day constants and its own zero
return, then copies that return over the entry. Set `SLEEPY_NO_EXPIRY=1` to
leave the shipped check in place.

The system-font switch swaps `gg sans` and `ABC Ginto` families in
`Font.family` on entry to GPUI's `TextSystem::resolve_font`, before its caches
and text shaping. Every run of an embed title therefore measures and paints
with the desktop family from `fc-match -f %{family[0]} sans-serif`, and the
`Div` and `TextBlock` styles stay stock. `gg sans mono` stays stock so code
blocks stay monospaced. Color-emoji labels use the system family with emoji
fallback.
Set `SLEEPY_SYSTEM_FONT` to override the family. The family is cached in
`$XDG_CACHE_HOME/discord-phoenix/font-family` with a fontconfig stamp, so
later starts skip the lookup until a font changes. Restart after changing
`SLEEPY_SYSTEM_FONT` or the system font.

The loader releases its temporary locator index and returns free allocator
pages after READY and periodically. The install ships a locator seed next to the loader, so
the first start after an install is shorter than a full scan instead of
scanning the 463 MB binary. The shipped seed is keyed to the
desktop target; a sandbox run installed every hook and measured a 1.08 s cold
prepare. A seeded start reused 19 entries and prepared in 3.4–3.7 ms; later
starts reuse the seed and revalidate every hit. A cold
fontconfig cache adds about 170 ms. The loader still revalidates every hit
before using it. See the [loader size note](../reference/desktop-loader-size-2026-12-15.md).

The loader and `sigscan` are Linux x86_64 only. The offline PE, Mach-O, iOS
and Android parsers are not part of this tree.
Linux manages page reclaim and swap after that. The
loader no longer forces periodic pageout or drops live file mappings: the
working set faulted back in, and the mapping checks could not prove that a
private copy was safe to discard. For measurements and trade-offs, see the
[desktop memory and safety audit](../reference/desktop-safety-2026-11-29.md).

The launcher keeps login, store and cache on disk under
`~/.local/share/discord-phoenix`, so the store does not use tmpfs. It also runs
a one-time cache migration for each profile that removes old server-tag fields
and `GUILD_TAGS` features before the app starts and then writes a
`.server-tags-v4` marker; it never prints cache content and is skipped when
Server tags is off. The loader discards the app's `perf-run.json` writes. The
launcher re-enforces five Performance settings on idle launches when the
`desktop.performance` object exists (deleting it opts out), keeps animated
media unfrozen so animated emojis keep working, and keeps
`device_prefs.json` and its backup at `0600`; the loader creates `quiet.json`
at `0600`.

The loader log is discarded by default: the launcher exports
`SLEEPY_LOG_PATH=/dev/null` and `DISCORD_DESKTOP_CRASH_REPORTS=0`, `open_log` returns `None` for that path, and the
logger is set to `Off`, so no record is formatted. The launcher also sends the
app's stdout and stderr to `/dev/null`; the loader redirects app log files through its `open64`/`openat64`
interposers,
`voice-logs/`, the crash queue and `perf-run.json` opens to `/dev/null`. Set
`SLEEPY_LOG_PATH` to a file, or set `QUIET_STDERR=1`, when debugging. The
SQLite store, the login files and the app locks still write; they are required
for chat cache, login and single-instance locking. `device_prefs.json`
writes when a real preference changes; the heartbeat value can still rewrite
it about once a minute during a call.

`quiet.json` is created with mode `0600`; the loader refuses symlinks, files
owned by another user, and files other users can write or read. The launcher sets
`SLEEPY_LOG_PATH=/dev/null`, so it creates no `quiet.log`; a direct start
defaults to the data directory. The
loader blocks the Sentry, errmon and external-reports hosts at the transport.
The launcher clears queued crash files when no client is running.

Both install paths read `discord/build/desktop/root`. Extract the
current Phoenix desktop target from `target.conf` there first; the app tree is not checked in.
The current package is
`DOWNLOAD_URL` in `target.conf`.
The public manifest is
`https://updates.discord.com/distributions/phoenix/manifests/latest?channel=canary&platform=linux&arch=x64`.

Build the loader from the published source workspace:

```sh
discord/desktop/source/build.sh
```

The default build targets the current desktop target only. Older desktop
recipes are removed.

```sh
# Shipped loader
cargo build --locked --release --target-dir target -p sleepy-quiet

# Offline locator checker
cargo build --locked --release --target-dir target -p sigscan
```

The build includes the access-gate, HTTP-transport, host-allocator,
store-persist, pending/relationship-count, settings-page, GPUI-builder,
gateway-registry, both ElementId, message-row and server-tag recipes. The
`TextBlock` staff label hooks at `0x1173_618b` and the composer gift button stays stock.
`declutter.voiceSummary` hides the channel row summary and the voice-category
anchors that resize when people join or leave a VC. The voice and menu fixes check
their own sites on each launch, independently of the locator cache.
`sigscan` reports only
the five known misses: Wayland frame, message body, message context menu,
native text fields and emoji check. See the
[desktop target note](../reference/desktop-target-2026-12-18.md).

Regenerate `native/quiet-locators.json` when the signature sources or a
loader-local scan change. Bump `locs::VERSION` for a loader-local scan change.
The locator cache key includes the target (`desktop`) and the image's build ID,
so old seeds are not reused across builds. Run the new loader once under `bwrap`
with an empty cache and no network or display. Copy the regenerated seed into
`native/quiet-locators.json` and reinstall. Empty scan results are stored and
reused as recorded misses; the seed key covers the image and source. Leave your live cache in place: the
launcher replaces a seed copy that is missing or older, and the loader
revalidates every hit before use.

Build and install the system package from the extracted tree:

```sh
cd discord/desktop/arch
makepkg -f
sudo pacman -U discord-phoenix-*.pkg.tar.zst
```

The package installs the app tree at `/opt/discord-phoenix`, the launcher at
`/usr/bin/discord-phoenix`, the loader and seed at `/usr/lib/discord-phoenix`,
and the settings CLI at `/usr/bin/discord-phoenix-quiet`. The desktop entry
uses the system launcher. The launcher waits for an exiting client only when
a profile still needs the tag migration, copies the root-owned seed into the
user cache, and runs the migration before the app starts. A rootless copy is available with
`discord/desktop/install-user.sh`; it installs the launcher, loader and seed
under `~/.local`.

Startup, size and memory measurements are in the
[project README](../../README.md#performance).
