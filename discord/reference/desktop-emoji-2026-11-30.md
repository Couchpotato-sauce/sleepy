# Desktop reaction and emoji visibility — 2026-11-30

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
- The URL selector test pins the six-byte check and the two-byte patch.
- Clippy is clean with `-D warnings`.
- Loader `cb617648…` (1,308,992 bytes) is installed in the rootless tree and
  the system package. An isolated fixture start logs
  `emoji images: static png fallback`. The logged-in render is not verified;
  restart when no call is active, then open the right-click reaction strip
  and the Add Reaction submenu.

## Custom emoji in the reaction menu

The logged-in quick reaction strip showed a blank first slot for a custom
emoji while unicode reactions rendered, and the Add Reaction submenu showed
the same for some custom emoji. An instrumented start with `SLEEPY_LOG_UI=1`
logged the image element as `emoji-img quick=true hidden=false`, so no Div
hide rule matches it, and no emoji `TextBlock` event fired. The blank slot is
an image source problem, not a hide or font problem.

`getEmojiURL` at `0x18c4_ec77` picks the URL extension from the animated
flag: `test ecx, ecx; cmovne rdx, rax` selects `gif` at
`0x2960_fbb` over `png` at `0x29e2_17f`. For animated custom emoji the GIF
source stays blank in these surfaces while the picker renders the same emoji
from another source. The loader writes `31 c9` over the `test` at
`0x18c4_ec9c`, so the `png` string stays selected: every custom emoji URL
from this builder names the static PNG, which exists for animated emoji too.
The trade-off is that those slots no longer animate.
`SLEEPY_NO_EMOJI_STATIC=1` leaves the GIF extension.

## Next step if a slot stays blank

If a custom emoji still has no image after the static PNG fallback, read the
URL builder's arguments at runtime and check whether the caller passes an
empty emoji id. Do not remove the system font from all text blocks; that
would undo the switch for every surface.
