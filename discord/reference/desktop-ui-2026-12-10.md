# Desktop UI cleanup, December 10, 2026

This note covers the Canary channel-list, boost, profile promo and divider
changes installed in loader `48ad3157…` (1,211,376 bytes), seed
`de389f9b…` and package `0.1.0.101368-8` (`7e100833…`).

## Channel-list jitter

This is the emitter and reveal jitter fix from the 101081 note, not a
row-pinning recipe: the producer's three hoisted-vector admissions do not
exist on 101368, and no pin code is added. Four routes are disabled instead,
each checked against the exact build, enclosing function and stock bytes:

| Role | RVA | Function | Stock | Patch |
| --- | ---: | --- | --- | --- |
| Channel-list `+0xcb` marker | `0xd55a3da` | `0xd559dbc..0xd55ac48` | `45 8a b4 24 cb 00 00 00` | `45 31 f6 90 90 90 90 90` |
| `channel-list-scroll` seek | `0xd612e30` | `0xd612bc4..0xd612e87` | `ff 15 5a b5 6d 0c` | six NOPs |
| Second reveal registration | `0xd6142dc` | `0xd614270..0xd6147f3` | `74 50` | `eb 50` |
| `channel-list-layout` animation call | `0xd607f98` | `0xd607a76..0xd608a58` | `ff 15 b2 21 6e 0c` | `31 c0 90 90 90 90` |

The last write makes the caller read "not animating" and use its stock plain-
element fallback; it does not patch the shared animation helper. The
retained-list prepaint clamp (`fn 0x1404d890`) remains stock because it is
shared with the message list and needs a numeric trace before any change.
`SLEEPY_NO_CHANNEL_SCROLL=1` keeps all four sites stock.

The store migration markers are now `.server-tags-v4` and
`.decorations-v3`; the next launch re-cleans cached user, message and guild
rows that still carry tags or cosmetics from before the HTTP filter.

## Server boosts

- `bp-` is a boost prefix now; the earlier `boost` substring rule missed
  `bp-levels`, `bp-modal-configure` and the other Guild Powerups ids.
- The `Div::id((&str, u64))` detour runs the full classifier, so
  `bp-boost-info` is hidden instead of only the tag rule applying.
- The sidebar header takes the renderer's own no-header branch at
  `0xd81f3cd` (`0f 84 d2 00 00 00` → `e9 d3 00 00 00 90`) when
  `declutter.serverBoost` is on. `SLEEPY_NO_BOOST_HEADER=1` opts out.

## Profile popout

- `profile-checkpoint-` ids (`profile-checkpoint-{…}`,
  `profile-checkpoint-card`) are hidden under `declutter.promoRows`, so the
  Checkpoint 2026 profile card leaves layout. Real Checkpoint share and recap
  ids are not matched.
- `profile-live-divider`, `profile-voice-divider` and
  `profile-stream-divider` are hidden under `declutter.profileDividers`
  (default on). Only the id-bearing wrapper is hidden; the child
  `divider-hold` and `{}-{}` nodes stay stock, because hiding them
  black-screened the client in an earlier build.

## Old builds

Desktop support is 101368 only: the 101081 recipes, feature gate, fixture
acceptance, and `desktop-101081`, `desktop-101081-dl`, `desktop-100825` and
`desktop-2498` trees are removed. Android accepts 359207 only; the 358207 and
359204 build trees, the archived APKs, older tracker downloads and the
`reference/legacy` tree are removed.

## Validation

The loader tests (90), strict Clippy, release hook/signature tests, 14
launcher tests and `cargo audit` pass. `check-fixture.sh` accepts 101368 with
five known misses. A seeded sandbox installs the four channel-scroll routes, the
boost-header skip, all nine tag surfaces, the access gate, the HTTP hooks and
the 8,192 KiB SQLite cache, then prepares in 3.28–3.52 ms.
