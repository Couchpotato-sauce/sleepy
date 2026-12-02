# Desktop reaction and emoji visibility — 2026-11-30

The Unicode font fix below is still in use. For blank custom emoji, see
[reaction menu thumbnails](desktop-emoji-2026-12-01.md). That fix replaces
an earlier workaround that changed Emoji Studio instead of the reaction
menu.

## Symptom

With **System font** on, the first quick reaction and some emoji in the
right-click reaction strip were invisible, while the same emoji rendered in
the expression picker. Stock Phoenix 0.1.0.2334 had fixed the blank first
right-click reaction, so the regression came from the loader's font write.

## Cause

The loader writes the desktop family into every hooked `Div` and
`TextBlock` style. `fc-match` resolves `sans-serif` to **Google Sans Flex**
on this machine, a Latin UI family with no color emoji glyphs. GPUI does not
fall back reliably when a family is set explicitly, so an emoji drawn as text
in a quick reaction slot, suggestion or recommendation has no painted glyph.

The picker draws its emoji from static sprite images, so the same emoji stays
visible there. An element id skip (`quick-emoji-`, `reaction`, `emoji`,
`expression`) already covered some `Div` wrappers, but the emoji text itself
is a `TextBlock`, and the `TextBlock` hook applied the system family
unconditionally. Mana-hosted popovers do not expose ids to `Div::id`, so an
id-only rule cannot cover them.

## Fix

`TextBlock::new`'s detour leaves the family alone when the title or subtitle
contains a color emoji codepoint. The scan covers the main emoji blocks:

- `U+1F000`–`U+1FAFF`
- `U+2600`–`U+27BF`
- `U+2B00`–`U+2BFF`

The first build of this skip did not take effect because
`shared_string::bytes` rejected every non-ASCII string: its payload check
allowed only tab, newline and printable ASCII. Emoji titles therefore read as
`None`, `contains_emoji` never ran, and the font write still applied. The
reader now accepts valid UTF-8 that contains no control characters other than
tab and newline, so the scan sees the emoji while invalid UTF-8 and binary
payloads are still rejected.

The scan walks UTF-8 without allocating, tolerates invalid or truncated input,
and never logs the text. The rest of the label keeps the desktop family; only
a block that contains an emoji keeps the host font. Mixed text loses the
desktop family for that one block, which is the intended trade-off.

## Validation

- `cargo test -p sleepy-quiet` covers the scanner and the reader: inline and
  static strings, emoji, mixed text, Latin-1 text, empty input, a truncated
  sequence, invalid UTF-8, a control byte and an invalid lead byte.
- Clippy is clean with `-D warnings`.
- The loader preserves the host font for Unicode emoji without changing the
  image sources for custom emoji. See the [thumbnail validation](desktop-emoji-2026-12-01.md)
  for the separate custom-emoji fix.
