# Android UI-op and gateway notes

## Wire format

`GuestHost.applyOps` receives a version-1 batch:

```
u8 version = 1
op, op, op, ...
```

`quiet-src/src/lib.rs` `decode_ops` accepts these op codes:

| Code | Shape |
| --- | --- |
| 1 | create: node id, u16 kind length + kind string, props |
| 2 | update: node id, props |
| 3 | children: parent id, i32 count + child ids |
| 4 | delete: i32 count + node ids |
| 5 | root: node id |
| 6 | focus: `u8 present` + optional node id |
| 7 | scroll-to: node id, tagged value |
| 8 | request frame |
| 9 | motion: i32 count + words |
| 10 | child edits: parent id, count + `(keep, delete, insert)` triples |

Values are tagged: null, bool, i32, i64, f64, string, array, object, rect,
map, words and word-patch. `encode_ops` must round-trip every tag; the
`roundtrips_every_value_tag` test is the guard.

Props are keyed by the **855-entry** table from Phoenix. The sink hardcodes the
keys it needs:

| Key | Id | Use |
| --- | --- | --- |
| `accessibilityHidden` | 7 | hide from accessibility |
| `accessibilityId` | 9 | exact promo matching |
| `accessibilityLabel` | 11 | row matching |
| `activeHidden` | 39 | hide |
| `hidden` | 236 | hide |
| `on` | 320 | press events |
| `role` | 414 | button/link detection |
| `text` | 499 | visible label |
| `uri` | 542 | `ic_mana_*` icon matching |
| `visible` | 550 | hide |

`hide_props()` writes zero size, zero opacity, zero margin/padding, `hidden`,
`visible=false`, `accessibilityHidden` and an empty `on` array. It does not
remove the node, so children are still tracked and cannot reappear.

## Press dispatch

A single view event is:

```
00 00 00 00 01 01 | i32 node | u16 event | u8 tag | value
```

The press key is **614**. `press_node` returns the node id. `filter_dispatch`
drops a single press on the repurposed Sleepy row and rebuilds a kind-4 batch
without that inner frame, so other events reach Phoenix unchanged.

A kind-4 batch is:

```
u8 4 | ... 11 bytes | u32 header_len at offset 12
header (header_len bytes)
u32 frame_len + frame, repeated
```

## Sleepy row

The native Settings row is labelled `Phoenix, Early Access` and shows
`Phoenix`; the developer row `Phoenix Build Active` must not match. The matcher
is:

```rust
label == "phoenix" || label.starts_with("phoenix,") || text == "phoenix"
```

`rewrite_sleepy_row` sets `accessibilityLabel = "Sleepy settings"` and
`accessibilityId = "sleepy.settings"`; `rename_sleepy_text` changes the visible
`phoenix` text and the `early access` child to `Native filters`. While the row
exists, the sink listens for dispatch frames; it unlistens on delete.

## Promo matching

`matches_promo` rejects message text, then matches:

- exact accessibility ids: `dm-nitro-row`, `dm-shop-row`, `dm-quests`,
  `dm-orbs`, `dm-family-center`, `tab-boost`, `tab-shop`, `guild-shop`,
  `server-shop`, `profile-upsell`, `guild-profile-cta`, the Settings rows
  `Shop`, `Quests`, `Nitro`, `Premium`, `Orbs`, `Wishlist`, `Boost`,
  `Boosts`, and the other explicit ids in `lib.rs`;
- family prefixes: `guild-shop`, `server-shop`, `game-server-shop`,
  `guild-powerups`, `guild-boosting`, `premium-`, `premium_`, `promo-`,
  `upsell-`, `trial-`, `bundle-`, `gift-promo`, `server-tag-upsell`,
  `profile-upsell`, `guild-profile-cta`, `collectibles-shop`, `storefront-`,
  `plan-select`, `orbs-`, `quest-home`;
- `ic_mana_*` marketing icons;
- multi-word labels only: `orbs balance`, `server boost(s)`, `server shop`,
  `server store`, `try nitro`, `get nitro`, `get boosts`, `gift nitro`,
  `nitro gift`.

A single-word label is a channel name waiting to be hidden. Do not add one.

## Host calls

`filter_invoke` drops `/typing` always. With `blockAnalytics` on, it drops
frames containing `/science`, `/analytics`, `/metrics`, `/telemetry`, `/quests`,
`/storefront`, `/collectibles`, `/orbs`, `/premium`, `/billing`,
`/promotions`, `/outbound-promotions`, `/entitlements`, `/content-inventory`,
`/subscriptions`, `/skus`, `/payment-sources`, `/user-offer`, `/trial`,
`/upsell`, `/virtual-currency`, `/iap`, Sentry and the tracking hosts. The
API-only fallback drops `/track`, `/shop` and `/gift` frames that also contain
`discord.com` or `/api/`.

## Gateway filters

`gateway.rs` hooks the registry after verifying the host build id and the
`MESSAGE_CREATE` anchor. It filters `MESSAGE_CREATE` and `MESSAGE_UPDATE` in
place: ClearURLs strips tracking parameters, SilenceUsers drops the author,
StickerBlocker removes listed stickers and drops an empty message. Toasts are
shown for direct and group messages, never for the sender's own nonce message.
