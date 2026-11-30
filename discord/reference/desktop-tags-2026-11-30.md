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
| Direct Messages | `0x0a81_b0fd` | `0x0a81_e1cd` | `74 4e` | `eb 4e` | `0x0a81_e21d` |

The Friends target copies the existing `0x68`-byte row label with `rep movsb`
and skips the badge builder. The Direct Messages target sets the optional
child to null and jumps to the standard row assembly at `0x0a81_e5c9`.

`phoenix_sigs::desktop::server_tag_badges` refuses any build other than the
Phoenix 2334 build ID `cbe4ba16fbcb47d4653b5a666f7dd6f65bfccbb825`. It also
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

- `sigscan check` reports `server tags Friends 0x0bb9_5c46, Direct Messages
  0x0a81_e1cd` on the 2334 image, and `check-fixture.sh` accepts the run.
- An isolated start logged `server tags: badge skipped in Friends` and
  `server tags: badge skipped in Direct Messages`; the tag stage takes about
  164 µs.
- The two new unit tests force each branch form through the disassembler and
  reject a different condition, a short displacement or an overflow.

## Residual

The logged-in render is not verified. The running client still maps the
previous system package loader `db9477b7…`; the new rootless copy is
`0a08ccf4…`. Install the rebuilt package and restart when no call is active,
then check a Friends row and a Direct Messages row. If a badge remains, record
where it appears without a screenshot or message content.

Only these two row builders are patched. Profile headers, member lists and
chat authors draw tags through other builders or through the tag element ids;
the `Div::id` filter covers them. A tag outside those surfaces needs a new
checked site, not a guessed offset.
