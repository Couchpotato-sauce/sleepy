# Server and clan tags — 2026-11-29

## Why they survived

The gateway and HTTP filters removed `primary_guild`, `guild_tag` and
`clan_tag`, but the tags still appeared after a restart. Three other paths
kept them:

- **Guild features.** Guild snapshots carried `GUILD_TAGS` and
  `GUILD_TAGS_BADGE_PACK_*`. The client reads the feature list to decide
  whether the tag UI exists.
- **Local cache.** `store/*/cache.sqlite` stored old tag fields. `meta`
  holds the profile and recent-thread cache (`domain.profiles`, `me`,
  `thread_recent:*`), and `users`, `guilds` and `messages` held the same
  fields. The sample cache had 4,562 tagged user rows, 14 guilds with
  `GUILD_TAGS` features, 287 tagged message rows and three tagged `meta`
  rows.
- **Element layout.** The tag is a `ClanTag` component. Its profile element
  ids are `profile-guild-tag` and `shell-profile-server-tag`, with the
  `guild-tag-*` and `guild_tag*` families around the settings, coachmark and
  adopt surfaces. Hiding the data alone left an empty slot if an element was
  built from a stale source.

`clan-tag` and `live-clan-tag` are story and test labels; neither is loaded
by code through a `lea`. `profile-guild-tag` has four code references,
`shell-profile-server-tag` seven and `guild-tag-badges` two.

## Layers

- **Payloads.** The gateway and HTTP response filters remove the tag keys,
  including `/users/@me`. Guild feature lists drop the `GUILD_TAGS*` family.
  Gateway names outside the branch table (`USER_UPDATE`,
  `PASSIVE_UPDATE_V2`, `LAST_MESSAGES`, saved messages and member-list
  variants) are parsed when their bytes name a removable field, so events
  that update the store cannot put the tags back.
- **Layout.** `Div::id` sets `display: none` on the tag ids: `guild-tag`,
  `guild_tag`, `clan-tag`, `clan_tag`, `server-tag`, `server_tag`,
  `profile-guild-tag`, `shell-profile-server-tag`, `live-clan-tag`,
  `no-server-tag`, `wysiwyg-server-tag`, `wys-server-tag` and
  `tag-picker-create`.
- **Cache.** The launcher removes tag keys and `GUILD_TAGS*` feature strings
  from `meta`, `users`, `members`, `messages`, `guilds`, `relationships` and
  `channels` before the app starts. It runs only with no client, writes a
  `0600` marker at `$XDG_DATA_HOME/discord-phoenix/.server-tags-v2`, never
  prints cache content, and is skipped when `serverTags` is false.

## Codex note

The earlier codex audit found the boost row at its producer: the sidebar's
kind-0x0a append (`74 0D` → `EB 0D`) and the descriptor registration call.
That is why hiding the builder alone left a slot. The tag equivalent was not
a layout section but the gateway/store ingest: the detour only called the
filter for names in the handler table, so `USER_UPDATE`, `PASSIVE_UPDATE_V2`,
`LAST_MESSAGES` and saved-message events updated the cache with raw tags. The
detour now runs the byte-marker prefilter for every gateway event, then strips
only the events that name a removable field.

## Validation

- 56 `sleepy-quiet` tests pass; Clippy is clean.
- The tag classifier keeps channel, DM, forum-tag and game-tag ids out.
- A sanitation run on a copy removed all tag fields from `meta`, `users`
  and `guilds` and all `GUILD_TAGS` features, with row counts unchanged. The
  26 remaining message matches were button `custom_id` strings; message text
  and component ids were not changed.
- A `serverTags: false` run left the copy unchanged and wrote no marker.
- Loader `2e2c7758881611d868dfcf2508d88576197c015226d3f256587b1d01e3369be6`,
  1,303,008 bytes. Seed
  `0ee96e898b00094db116dcf044ce6795d4c971d728927d3190ced1fd8056569c`,
  22,685 bytes.

## Residual

The one-time cache migration runs on the next launch, not in the running
client. A tag drawn from a source outside `meta`, `users`, `guilds` or
`messages` would need a logged-in element check. The loader now removes the
data and the known layout ids, so a remaining tag should be reported with its
visible location rather than by changing the filters again.
