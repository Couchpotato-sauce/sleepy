# Desktop server tags on 101081, December 9, 2026

## Symptom

With **Server tags** on, tag pills reappeared in messages and the
DM/Friends list. The five shipped no-badge patches were applied in the live
process, yet the pills stayed.

## Cause

The visible pills do not pass through either hooked `Div::id` entry. The DM
and Friends builders construct a `NamedInteger` `ElementId` on the stack and
store it into the element at `+0x88/+0x98/+0xA8`; the message badge uses
`Div::id((&str, u64))` at `0x13a94250` or the generic `ElementId::Name`
builder `0x10b0279c`. The ClanTag render at `0xc345ede` builds the
`gp-guild-badge-*` parts and calls its own empty-element path at
`0xc345fb3` when the tag is absent.

## Shipped

- The ClanTag render takes that empty path: `0xc345ef7` stock
  `0f 84 b6 00 00 00` becomes `90 e9 b6 00 00 00`, guarded by the exact
  101081 build, function bounds `0xc345ede..0xc34608c`, the preceding
  `4c 8b 72 10 4d 85 f6` compare and the empty-path bytes. Gated by
  `serverTags`; a mismatch leaves the render stock.
- The Div filter covers the new literal families `guild-badge`,
  `gp-guild-badge`, `guild-header-badge`, `guild-tag-badge`, `clan-badge`,
  `tag-pill`, `pinned-first-message-tag` and `fw-voice-user-tag`.
- The `Div::id((&str, u64))` entry at `0x13a94250` is hooked, so the
  `NamedInteger` ids that the DM and Friends builders place on the stack take
  the hide rules. The detour reads the `{ptr, len, u64}` tuple and applies
  `display: none` at the returned Div's style pointer.
- The message badge branch at `0xc48b37b` (`74 5c` to `eb 5c`) takes the
  client's own untagged path, so the badge box and its tip are not built.
- The shared `ElementId::Name` builder at `0x10b0279c` is hooked with its
  15-byte prologue. The detour reads the exact `gp-guild-badge` name, calls the
  original, and hides the Div core at `out+0x188`; the tail guard checks the
  `49 8d be 88 01 00 00` copy sequence and the function bounds.
- The empty branch still reached the preview gate at `0xc48b577`, which built
  `gp-preview-tag` from the user record's tag field. The recipe forces that
  optional-field test to its absent path (`0f 84 5f 02 00 00` to
  `90 e9 5f 02 00 00`), and `gp-preview-tag` joins the Div id prefixes.
- The `ElementId` decoder now reads all three SmolStr forms. Inline names
  (tag 0..=23) keep their bytes in the id struct, static names (0x18) point
  into rodata, and heap `Arc<str>` names (0x19) point into caller-owned
  memory. Formatted ids such as `server-tag-command-…` are inline and were
  previously skipped, so their Divs never met the hide rules.

Loader `d9d1d005…` (1,209,760 bytes), seed `31b13f4f…` (22,892 bytes, 18
entries, key `26:101081:c92dcb7525520c01:…`) and package `0.1.0.101081-14`
(`e610a772…`, 362,459,544 bytes) are installed to the system and rootless
paths; live verification is pending the next restart outside a voice call.

## Remaining checks

With **Server tags** off and a restart the pills should return; the hooks are
install-time gated. The preview gate now takes the host's absent path for the
message chip; watch a tagged-author message and hover tip, then check the
Friends and DM lists for stray pills.
