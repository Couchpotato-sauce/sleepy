# Desktop Equicord port — 2026-11-26

> Historical: this records the 2208 JavaScript port. The current package is
> `discord-phoenix 0.1.0.2233-18` with the native loader; see
> [`../desktop/README.md`](../desktop/README.md) and
> [`EQUICORD_PORT_2026-11-26.md`](EQUICORD_PORT_2026-11-26.md).

The desktop package was `discord-phoenix 0.1.0.2208-2`. It ships 11 local
plugins under `/usr/share/discord-phoenix/plugins/`; the launcher seeds them
into `~/.local/share/discord-phoenix/runtime/plugins/` and prunes files that an
earlier package seeded and this one no longer ships.

The source set is sleepy's Equicord backup dated 2026-11-26: 430 plugins
registered, 62 enabled. Plugins disabled in the backup are not ported. The ten
plugins that were disabled in Phoenix Desktop settings are not packaged:

`global-badges`, `message-latency`, `message-logger`, `reviewdb`,
`spoiler-mode`, `taptap`, `text-replace`, `toolkit-desktop`, `translate`,
`view-raw`.

## Packaged plugins

| Plugin | Source | What it does |
| --- | --- | --- |
| `clear-urls` | Phoenix official | Removes tracking parameters from links in messages. |
| `dearrow` | Phoenix official | Replaces YouTube embed titles and thumbnails from DeArrow. |
| `declutter` | Equicord Declutter | Removes profile cosmetics, clan tags, boost fields, quests, Orbs and promotion payloads. |
| `equicord-extras` | Equicord SilenceUsers, StickerBlocker, ToastNotifications, VoiceJoinMessages | Gateway filters, message toasts and voice-join messages. |
| `fakenitro` | Phoenix official | Sends custom emoji as links and renders fake emoji and stickers. |
| `fix-embeds` | Phoenix official | Rewrites X, Instagram and TikTok links to embed-friendly mirrors. |
| `hide-composer-buttons` | Phoenix official | Hides the Gift and voice-message composer buttons. Desktop Phoenix 2208 ignores UI hiding, so this is a no-op there. |
| `no-profile-themes` | Phoenix official | Strips profile themes, decorations and name styles. |
| `no-reply-mention` | Phoenix official | Stops replies from pinging the replied-to user. |
| `notrack` | Equicord NoTrack | Filters Discord's science, analytics, metrics, track and telemetry requests, and keeps only badge and broadcaster-stream events. |
| `silent-typing` | Phoenix official | Drops the outgoing typing request. |

## Declutter

Desktop Phoenix 2208 gives plugins no UI-op stream: `phoenix.ui.hide`,
`patchProps`, `onNode` and `find` are no-op shims in this runtime. Declutter
therefore removes the data the surfaces draw from, at the gateway and API
boundaries. Each switch below is on by default, matching the enabled values in
the backup.

| Switch | What it removes | Limit |
| --- | --- | --- |
| Remove avatar decorations | `avatar_decoration_data` from user and member objects. | Profile and member-list data only. |
| Remove nameplates | `collectibles` and `nameplate` fields. | Profile data only. |
| Remove profile effects | `profile_effect` and `theme_colors`. | Profile data only. |
| Remove profile frames | `collectibles` frame data. | Profile data only. |
| Remove clan tags | `primary_guild` from user objects. | The primary-guild badge goes with the tag. |
| Remove display-name styles | `display_name_styles`. | Does not change the account settings. |
| Always show usernames | Drops `global_name`. | Nicknames on servers are unchanged. |
| Remove server boost info | `premium_subscription_count`, `premium_tier`, `premium_progress_bar_enabled`, `premium_guild_since` and the boost-goal fields from guild objects. | The sidebar row can remain, but the count and goal data are gone. |
| Remove quests | Empties `quests` and related list fields in `GET /quests` responses and strips quest fields from gateway payloads. | Quest entry points that are drawn without server data remain. |
| Remove Orbs | Removes Orb balance and reward fields from quest and user responses. | The Orbs button can remain if it is drawn without server data. |
| Remove promotions | Empties storefront and billing promotion responses and strips upsell fields. | Nitro, Shop and billing rows that are drawn without server data remain. |
| Hide promotion buttons | Asks the runtime to hide `composer.gift`. | No effect on 2208. It is kept for a runtime that implements UI hiding. |

The Gift button, Library and Family Center rows, billing settings and audio
menus cannot be hidden on this runtime. They need a UI-op stream or a native
patch; the package does not pretend otherwise.

## NoTrack

`notrack` 1.1.0 filters Discord's tracking requests before they leave the
client. With **Block analytics uploads** on:

- `POST /science` keeps only `launch_game` and `running_game_heartbeat`, plus
  `media_session_joined`, `video_stream_started` and `video_stream_ended` when
  the event is the broadcaster side of a stream (`properties.context` is
  `stream` and `properties.participant_type` is not `receiver`), matching the
  Equicord plugin's split.
- `/analytics`, `/metrics`, `/track` and `/telemetry` requests are dropped.
- A route that renames its path is still caught by the `science`, `analytics`
  and `metrics` name filters.

Crash reporting cannot be reached from a plugin. The package build:

- replaces the Sentry DSN host `o64374.ingest.us.sentry.io` with the
  same-length `unresolved.invalid.invalid`;
- removes `discord-desktop-crash-handler`, so queued crash envelopes are never
  written;
- clears queued Sentry envelopes and the local `analytics` rows, plus the
  `libdiscord.apex_tracked_exposures` and
  `libdiscord.system_analytics.hardware_detected_hash` prefs, once per package
  version from the launcher.

The patch checks the exact DSN bytes and fails the build if the string changes.

## Native navigation rows: status

The Nitro, Shop and Quests rows in the DM sidebar are native GPUI elements.
Desktop Phoenix 2208 does not expose a UI-op stream to plugins:
`phoenix.ui.hide`, `patchProps`, `onNode`, `find` and `mount` are no-op shims
in `crates/runtime-desktop/src/js/ui.rs`. The rows therefore remain visible.

On 2026-11-26 we tested the available data paths:

- `libdiscord.experiment_overrides` is a JSON **string** in
  `device_prefs.json` and works (setting `2026-08-audio-fidelity` to `0`
  logged `variant=0 source=local_override`). None of the topical-navigation,
  friends-sidebar, Nitro-tab, Orbs-holdout or quest-discovery experiments
  removed the rows at variant 0 or 1.
- Patching the binary's `NITRO_HOME`, `SHOP_ORBS_TAB`, `QUEST_ORBS`,
  `QUEST_HOME` and `APPS_HOME` key strings did not remove the rows.
- GDB breakpoints on the runtime-resolved GPUI `button` and `row` builders
  never hit while the sidebar rendered. The rows are `Mana`/`SidebarRow` views
  (`DmRowView · sidebar`, `LeafView · Mana`; strings `SidebarRow`,
  `sidebar-row`, `dm_row_view.rs`).

The next step is a runtime change, not a plugin change: hook the GPUI
`SidebarRow`/`DmRowView` render in `crates/runtime-desktop`, skip a row when its
title is `Nitro`, `Shop` or `Quests`, rebuild `libphoenix.so`, and replace the
preloaded runtime in the package. The runtime source is `.research/sunbird` at
`10f30b3`. Do not claim the rows are hidden until a real screenshot shows them
gone.

## Verification

The package build ran `patch-sentry.py` and reported `[OK]`; the built package
has no crash-handler binary. A launcher simulation with a copied store cleared
the `analytics` rows and the two exposure prefs while preserving unrelated
prefs, removed the queued Sentry envelopes, and wrote the version marker.

A separate-profile run of the installed 2208 client loaded all 11 plugins,
registered the gateway hooks and ran for the full test window with no fatal
signal. A Node mock exercised Declutter's field removal and response emptying,
NoTrack's science filter and the extras' message, toast and voice-join paths.
The desktop UI cannot be exercised because the runtime does not expose it.

## Equicord extras

`equicord-extras` carries the enabled Equicord plugins whose work fits the
gateway API:

- **Silenced users** — drops `MESSAGE_CREATE` and `MESSAGE_UPDATE` from the
  listed IDs.
- **Sticker blocker** — removes listed stickers; a create with no content,
  attachments, embeds or remaining stickers is dropped.
- **Message toasts** — shows a native banner for DMs, group DMs and friends'
  server messages. Ignore lists are supported; streamer mode and Do Not
  Disturb are not checked.
- **Voice-join messages** — posts a local message in a friend's one-to-one DM
  when they join a voice channel. Blocked-friend, ignored-friend and
  allowed-friend lists are supported. Member counts are not.

## Verification

The package build ran `patch-sentry.py` and reported `[OK]`. A separate-profile
run of the installed 2208 client loaded all 11 plugins, registered the gateway
hooks and ran for the full test window with no fatal signal. A Node mock
exercised Declutter's field removal and response emptying, NoTrack's science
filter and the extras' message, toast and voice-join paths. The desktop UI
cannot be exercised because the runtime does not expose it.

The package has not been installed system-wide in this session; install it with
`sudo pacman -U desktop/arch/discord-phoenix-0.1.0.2208-2-x86_64.pkg.tar.zst`.
The next launch prunes the removed plugins from the per-user directory.
