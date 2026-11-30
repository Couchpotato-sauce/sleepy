# Desktop server and clan tag badges — 2026-11-30

The Friends and Direct Messages rows drew a server tag beside the name even
when the settings file left **Server tags** on. The tag objects in those rows
come from compressed streamed `/users` bodies, which the HTTP body filter
never sees, and the rows build a `ClanTag` badge from the object.

An earlier attempt renamed the shared `primary_guild` and `guild_tag` decoder
field names. It changed serialization but not deserialization, so it did not
remove the rows and added two field-table scans. It is removed.

## No-badge branches

Each row builder already has a branch for "the user has no tag badge". The
loader points the optional-field check at that branch, so the badge is never
created and the name, avatar and status stay stock.

| Surface | Function | Branch | Original | Replacement | No-badge target |
| --- | --- | --- | --- | --- | --- |
| Friends | `0x0bb9_3cae` | `0x0bb9_5c46` | `0f 84 8f 00 00 00` | `90 e9 8f 00 00 00` | `0x0bb9_5cdb` |
| Direct Messages | `0x0a81_b0fd` | `0x0a81_e1cd` | `0x74 4e` | `0xeb 4e` | `0x0a81_e21d` |
| Tag list | `0x0a54_bed8` | `0x0a54_befa` | `0f 84 a1 01 00 00` | `90 e9 a1 01 00 00` | `0x0a54_c0a1` |
| Tag list detail | `0x0a54_c136` | `0x0a54_c158` | `0f 84 4b 04 00 00` | `90 e9 4b 04 00 00` | `0x0a54_c5a9` |
| Clan tag list | `0x14ba_9c80` | `0x14ba_9ca2` | `0f 84 8e 00 00 00` | `90 e9 8e 00 00 00` | `0x14ba_9d36` |
| Clan tag detail | `0x14ba_9e20` | `0x14ba_9e57` | `0f 84 f0 00 00 00` | `90 e9 f0 00 00 00` | `0x14ba_9f4d` |
| Clan tag GPUI | `0x153b_6b50` | `0x153b_6b87` | `0f 84 f0 00 00 00` | `90 e9 f0 00 00 00` | `0x153b_6c7d` |
| Friends row tag | `0x0bcb_3f29` | `0x0bcb_3f3f` | `74 33` | `eb 33` | `0x0bcb_3f74` |
| DM row tag | `0x0a93_4f7f` | `0x0a93_4fcd` | `74 3e` | `eb 3e` | `0x0a93_500d` |
| DM row | `0x0a94_4bbb` | `0x0a94_7b60` | `0f 84 8a 01 00 00` | `90 e9 8a 01 00 00` | `0x0a94_7cf0` |
| DM header tag | `0x0a94_31a5` | `0x0a94_31ba` | `74 32` | `eb 32` | `0x0a94_31ee` |
| User tag record | `0x14da_def0` | `0x14da_e36c` | `74 18` | `eb 18` | `0x14da_e386` |

The Friends target copies the existing `0x68`-byte row label with `rep movsb`
and skips the badge builder. The Direct Messages target sets the optional
child to null and jumps to the standard row assembly at `0x0a81_e5c9`.

The two tag-list builders append one `ClanTag` per tag from the user or guild
object. They are the shared path used beside display names, including the
Friends and DM rows, so the earlier row patches alone did not remove those
badges. Force-taking their empty-input branch writes the existing output
length and returns, which leaves the name, avatar and status and adds no tag
element.

`mana_html::hosted::clan_tag::ClanTag` has two render variants and a GPUI
variant; their zero-tag paths return the stock empty component, so the clan
tag list, detail and GPUI entries force those paths.

The Friends and DM row components beside the name have their own empty
branch. The Friends empty branch returns `None`, so the caller adds no
element. The DM empty branch copies the base pill that `0xa922_8c1` already
built from the props, and that pill carries the tag text, not only the
optional icon. Forcing the tag component's branch alone therefore removed the
icon and left the text.

The DM row has a second, better branch: its builder composes the `dm-tag`
element only when the user's tag option is present, and its own absent path
marks the tag absent and continues the stock row assembly. The DM row entry
forces that path, which removes the whole pill, text included. The DM header
builds its own `dm-tip-tag` pill; its absent branch stores the empty element
state instead of constructing one, so the DM header entry forces that.

The shared user record accessor at `0x14da_def0` clones the source user's tag
field at `+0xc0` into the row record at `+0x130`. Its absent branch writes
`-1` instead of cloning. Forcing that branch leaves the source allocation
owned by the source and gives every accessor caller a tagless record, which
covers the profile, member-list and message row surfaces that read the same
record.

`phoenix_sigs::desktop::server_tag_badges` refuses any build other than the
Phoenix 2334 build ID `cbe4ba16fbcb47d4653b5a666f7dd6f65bcbb825`. It also
checks the owning function, the compare bytes before each branch, the exact
destination, the instruction bytes at that destination, and the executable
mapping bounds. A mismatch leaves the client unchanged.

## Layers

- The gateway and HTTP filters still remove tag fields and `GUILD_TAGS*`
  features from every body they can parse.
- The `Div::id` hook still hides tag element families on profiles and other
  surfaces.
- The row branch patches cover the Friends list and the Direct Messages
  sidebar.
- The launcher's `.server-tags-v3` migration still clears old fields from
  each profile's `cache.sqlite`.

## Validation

- `sigscan check` reports all twelve sites on the 2334 image, in table order,
  and `check-fixture.sh` accepts the run.
- An isolated start logs one `server tags: badge skipped in …` record per
  site.
- The unit tests force each branch form through the disassembler and reject a
  different condition, a short displacement or an overflow.

## Residual

The logged-in render is not verified. Loader `b9d7a695…` is installed in both
trees, but the running client keeps its previous mapping until a restart.
Restart when no call is active, then check a Friends row, the Direct Messages
sidebar and header, a profile and a member list. If a badge remains, record
where it appears without a screenshot or message content.

The profile and adopt surfaces still use their own badge builders and the
`Div::id` filter. The streamed `/users` bodies still put tag fields in the
profile cache; this change skips the visible badge, it does not purge that
data. A visible tag outside these sites needs a new checked site, not a
guessed offset.
