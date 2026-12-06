# Profile and account badge hiding, December 4, 2026

## What changed

`profileDecorations` now covers the badge rows on profiles and the account
pop-out. `DECORATION_PREFIXES` adds:

- `profile-badge`, `profile_badge` (the profile badge row and its icons)
- `profile-card-badge`, `profile-card_badge` (profile-card badges)
- `profile-embed-badge`, `profile_embed_badge` (embed-profile badges)
- `username-badges` (the row beside a username)
- `acct-badge`, `account-badge` (account pop-out count and list item)
- `account-popout-edit-profile-new-badge`, `badge-staff`
- `acct-edit`, `account-edit` (the account menu's Edit Profile row)

The generic `unread-badge` and `notification-badge` ids are deliberately not
matched, so channel unread counts and notification dots stay.

## Validation

- The decoration matcher test covers all added positive ids and the
  `unread-badge`/`notification-badge` negatives.
- `cargo test -p sleepy-quiet`: 66 passed and 1 ignored; clippy is clean;
  `sigscan check` reports the same five known misses.
- Loader **1,196,768 bytes**, SHA-256
  `38b384be6644e160d7ab528e1cf91753904371d4d3b2fae9a676626412a099b0`.
  It is installed; the running client maps `980c1047…` until its next
  restart. The seed and code-size changes are recorded in the
  [AVX-512 note](desktop-avx512-2026-12-04.md).

## Remaining account-menu separators

The account menu draws a separator beside each menu item. The separators have
no `Div` id, so id matching cannot remove them. The account menu applies its
`Div` ids after its children are built, so a `Div::child` hook cannot see the
parent id in time.

Two attempts were made and both were reverted:

- A parent-context `Div::child` hook never matched and left the separators
  visible.
- A global 1 px-height child hook read the style through the
  `div_style_mut` displacement and set `display: none`. It left the client
  with a black screen, so the hook and the direct style read were removed.

A safe retry needs either a validated guarantee that the child is a `Div`
before reading its style, or a hook on the account-popout builder entry that
sets a build-time flag. Turning **Profile decorations** off still restores
the stock badges and Edit Profile row.

## Risk

The prefixes are scoped to profile, account and username surfaces. A badge
surface with a different id family still needs its own entry. The live visual
check is pending; turning **Profile decorations** off restores the stock
badges and Edit Profile row.
