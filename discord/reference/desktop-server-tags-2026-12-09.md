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

Loader `eea0693b…` (1,203,056 bytes), seed `35590fc9…` (17 entries, key
`24:101081:368b756c53f07e8e:…`) and package `0.1.0.101081-9`
(`49425c56…`, 362,456,995 bytes) are installed; live verification is pending
the next restart.

## Still open

The DM/Friends stack-built ids and the message `guild-badge` box need a
third detour (`0x13a94250` tuple variant) or the store-builder offsets proven
by a probe. The current ClanTag patch covers the component path first.
