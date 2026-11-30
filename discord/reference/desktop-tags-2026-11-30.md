# Desktop server and clan tags — 2026-11-30

The gateway and HTTP body filters remove `primary_guild`, `guild_tag` and
`clan_tag`, but a logged-in run still left 800+ user rows with
`primary_guild`. Those rows come from `/users` responses that use the
streamed body variant; their chunks are compressed, so the full-body response
filter never sees them.

## Decoder field rename

The client's field tables and JSON helpers name each field with a shared
static string. The tag field is one of those names, and the typed decoder
looks the field up by that name. Renaming the literal to a key Discord never
sends makes the decoder treat the tag as absent, without decoding or
re-compressing the streamed body.

| Original | Replacement | 2334 literal |
| --- | --- | --- |
| `primary_guild` | `primary_Guild` | `0x291f56a` |
| `guild_tag` | `guild_Tag` | `0x2a5e9fe` |
| `clan_tag` | `clan_Tag` | not present in a field table |
| `clan_tag_update` | `clan_Tag_update` | not present in a field table |

`primary_guild_id` is a different field and is left alone. The replacements
keep the length, so the field tables, offsets and serializers stay valid.

`phoenix_sigs::desktop::tag_fields` finds each occurrence and scans writable
data for the matching `(pointer, length)` field-table entry. That exact-length
check is what separates the tag field from `primary_guild_id` and from longer
packed strings. `locs::tag_fields` caches the result in the locator seed and
revalidates it against the known original and replacement pairs; `sigscan
check` runs the locator offline.

## Layers

- The gateway and HTTP filters still remove the tag fields and `GUILD_TAGS*`
  features from every body they can parse.
- The `Div::id` hook still hides the tag element families.
- The decoder rename covers the compressed streamed bodies that never reach
  the body filter.
- The launcher's `.server-tags-v3` migration still clears old fields from
  each profile's `cache.sqlite`.

## Validation

- The locator found exactly two field tables on 2334: `primary_guild` and
  `guild_tag`. `sigscan check` reports `server tags 2 field tables`.
- An isolated start logged `server tags: renamed 2 decoder field names`. The
  warm stage costs about 160 µs.
- Turning `declutter.serverTags` off skips the rename on the next start; it
  does not undo a rename in a running client.

## Residual

The logged-in render is not verified. Restart the client to apply the new
loader, then check a profile, a member list, a message author and a DM header.
If a tag remains, record where it appears without a screenshot or message
content. Do not claim the tags are gone until that check passes.
