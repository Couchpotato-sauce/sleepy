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

The Friends target copies the existing `0x68`-byte row label with `rep movsb`
and skips the badge builder. The Direct Messages target sets the optional
child to null and jumps to the standard row assembly at `0x0a81_e5c9`.

The two tag-list builders append one `ClanTag` per tag from the user or guild
object. They are the shared path used beside display names, including the
Friends and DM rows, so the earlier row patches alone did not remove those
badges. Force-taking their empty-input branch writes the existing output
length and returns, which leaves the name, avatar and status and adds no tag
element.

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

- `sigscan check` reports the Friends, Direct Messages, Tag list and Tag list
  detail sites on the 2334 image, and `check-fixture.sh` accepts the run.
- An isolated start logs all four `server tags: badge skipped in …` records;
  the tag stage takes about 305 µs.
- The two new unit tests force each branch form through the disassembler and
  reject a different condition, a short displacement or an overflow.

## Residual

The logged-in render is not verified. The rebuilt package is installed and
the rootless copy is `b3c706a9…`, but the running client keeps its previous
mapping until a restart. Restart when no call is active, then check a
Friends row and a Direct Messages row. If a badge remains, record
where it appears without a screenshot or message content.

The profile and adopt surfaces still use their own badge builders and the
`Div::id` filter. The streamed `/users` bodies still put tag fields in the
profile cache; this change skips the visible badge, it does not purge that
data. A visible tag outside these four sites needs a new checked site, not a
guessed offset.
