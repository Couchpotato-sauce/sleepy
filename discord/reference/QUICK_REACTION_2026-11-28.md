# Quick-reaction context menu — 2026-11-28

A custom emoji in the first quick-reaction slot of the message context menu
renders broken; a Unicode emoji such as 👍 in the second slot renders. The
description says the name does not matter, so the first slot's branch is the
suspect.

## What Phoenix builds

The quick-reaction element id is built with `quick-emoji-{}-{}` (string at
`0x2c5c916`, referenced at `0xd7700b6`). The first element of the quick list
takes a separate branch at `0xd77005e`–`0xd770084` (checks `element[0] == 1`
and a byte at `element[0x48]`, then uses `element[8]`); the generic branch is
at `0xd7702ae`. That split is the likely source of a first-slot-only rendering
difference.

## Loader diagnostics in package 66

- The borrowed `Div::id` hook skips the system-font write for ids starting
  with `quick-emoji` and logs `div rows: quick emoji id seen (borrowed)` once.
- The shared-string hook logs `composer ids: quick emoji id seen (shared)`
  once.
- Neither hook hides the id: `quick-emoji` does not match the promo, boost,
  shop or staff matchers.

If neither line appears when the menu opens, the element never reaches our
hooks and the bug is in Phoenix's first-slot branch. If a line appears, the id
is ours but the image comes from Phoenix; the next step is to compare the
first-element branch with `0xd7702ae` and patch the first slot to use the
generic renderer.

Sunbird's emoji unlock only covers the message-box `CHAT` intention and
deliberately leaves reactions locked, so it is not a fix for this and was not
ported.

- Package 67 loader
  `e85ef66de13756f72cf0ec30c4cb7f5a1f8058fb2cc80f2689fc7a93fdd7c826`

## Correction (2026-11-29)

The offset `0xd77007e` is not the right-click message menu. Its caller reaches
it from the message hover toolbar: the `bar-quick-` id and the
`bar-quick-name-{}-{}` format surround the branch, and its element goes
through `hover-bar`. The right-click reaction row is built separately in
`discord_desktop::chat::context_menu::MessageMenu`, with the
`MESSAGE_ACTIONS_MENU_LABEL`, `MessageContextMenu`, `ADD_REACTION_NAMED` and
`quick-emoji-{}-{}` strings, and the previous rewrite never touched it. The
reported blank first slot therefore stayed blank.

The package and loader no longer redirect that hover branch. `patch-sentry.py`
restores the stock bytes when a package is rebuilt over an older patched tree,
and the loader writes no quick-reaction bytes. The right-click menu cause is
still open; do not infer it from the hover branch. Next steps are to capture
the menu's actual element id and icon source from a live session, then compare
Unicode and custom emoji in slots one and two before choosing any patch. The
earlier claim that the first slot rendered was wrong.

## 2334 (2026-11-29)

The newest public Linux build is `0.1.0.2334`, not 2233. The installed launcher
runs it; see [`PHOENIX_2334_2026-11-29.md`](PHOENIX_2334_2026-11-29.md). The
logged-in right-click test on 2026-11-29 showed that 2334 fixes the blank first
slot. The old 2233 package and launcher are removed.
