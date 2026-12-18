# Android UI-op and gateway notes

## Wire format and sink safety

`GuestHost.applyOps` receives a version-1 batch (`u8 version = 1` followed by `op, op, ...`). `decode_ops` in `quiet-src/src/lib.rs` accepts:

| Code | Shape |
| --- | --- |
| 1 | create: node id, u16 kind length + kind string, props |
| 2 | update: node id, props |
| 3 | children: parent id, i32 count + child ids |
| 4 | delete: i32 count + node ids |
| 5 | root: node id (clears `hidden`, resets `SLEEPY_ROW` and unlistens `DISPATCH`) |
| 6 | focus: `u8 present` + optional node id |
| 7 | scroll-to: node id, tagged value |
| 8 | request frame |
| 9 | motion: i32 count + words |
| 10 | child edits: parent id, count + `(keep, delete, insert)` triples |
| 11 | Leyline node op: one little-endian `i32` node id, forwarded unchanged |
| 12 | `ChildSubset` (`handedOn`): same shape as code 3, marks a subset of rows without replacing parents or the edit base; preserved untouched |

Safety guards in `lib.rs`:
- `Reader::need` uses `checked_add`; length-prefixed `Vec` preallocations are capped by `self.remaining()`.
- Strings require valid UTF-8 (`std::str::from_utf8`); invalid UTF-8 fails decoding instead of lossy conversion.
- Recursion depth is capped at 32; `hidden` set is capped at 8192 ids and cleared on `Op::Root`.
- All JNI sink callbacks run under `catch_unwind` and return `Action::Pass` on failure; UI lock is reentrant.
- `quiet.json` reads are capped at 1 MiB; `SleepySettingsActivity` merges existing keys on atomic rename save and caches typefaces in `AtomicReferenceArray`.

Values are tagged (null, bool, i32, i64, f64, string, array, object, rect, map, words, word-patch) and round-tripped by `encode_ops` (`roundtrips_every_value_tag` test).

Hardcoded prop keys from Phoenix's table:

| Key | Id | Use |
| --- | --- | --- |
| `accessibilityHidden` | 7 | hide from accessibility |
| `accessibilityId` | 9 | exact promo/tag matching |
| `accessibilityLabel` | 11 | row matching |
| `activeHidden` | 39 | hide |
| `hidden` | 236 | hide |
| `on` | 320 | press events |
| `role` | 414 | button/link detection |
| `text` | 499 | visible label |
| `uri` | 542 | asset URI |
| `visible` | 550 | hide |

`hide_props()` zeroes size, flex, gaps, border and margin/padding, sets `hidden`, `visible=false`, `gone`, `accessibilityHidden` and `activeHidden`, and clears `on` without removing the node (children stay tracked).

## Press dispatch and Sleepy row

Single view event: `00 00 00 00 01 01 | i32 node | u16 event | u8 tag | value`. Press key is **614** (`PRESS_EVENT`). `filter_dispatch` strips presses targeting `SLEEPY_ROW` from kind-4 batches (`u8 4 | ... 11 bytes | u32 header_len | header | (u32 frame_len + frame)*`).

`matches_sleepy_row` requires pressable nodes outside message/channel/user/profile/member/avatar/guild ids matching `Phoenix, Early Access` (`label == "phoenix" || label.starts_with("phoenix,") || text == "phoenix"`), excluding `Phoenix Build Active`. `rewrite_sleepy_row` sets `accessibilityLabel = "Sleepy settings"` and `accessibilityId = "sleepy.settings"`; `rename_sleepy_text` excludes `guild` accessibility ids. `Op::Root` resets `SLEEPY_ROW` to `-1` and unlistens from `DISPATCH` so reused node ids cannot trigger settings.

## Promo and server-tag matching

`matches_promo` skips message nodes (`in_message`), then matches:
- Exact accessibility ids (`dm-nitro-row`, `dm-shop-row`, `dm-quests`, `dm-orbs`, `dm-family-center`, `tab-boost`, `tab-shop`, `guild-shop`, `server-shop`, `profile-upsell`, `guild-profile-cta`, Settings rows `shop`, `quests`, `nitro`, `premium`, `orbs`, `wishlist`, `boost`, `boosts`, etc.).
- Family prefixes (`guild-shop`, `server-shop`, `game-server-shop`, `game-shop-`, `guild-powerups`, `guild-boosting`, `premium-`, `promo-`, `upsell-`, `trial-`, `bundle-`, `gift-promo`, `server-tag-upsell`, `collectibles-shop`, `storefront-`, `plan-select`, `orbs-`, `quest-home`, etc.).
- Explicit multi-word labels (`orbs balance`, `server boost(s)`, `server shop`, `server store`, `try nitro`, `get nitro`, `get boosts`, `gift nitro`, `nitro gift`). Never add single-word labels.

`matches_server_tag_id` covers dedicated IDs such as `profile-server-tag`, `reply-guild-tag`, and `tag-after-text`. Generic `TagText`, `TagIcon`, `TagGraphic`, and `TagContainer` need local server-tag evidence, such as a `/clan-badges/` asset or a server-specific label. Matched decoration media drops its source and stops playback; preserve avatars, banners, spinners, and unrelated widgets.

## Host calls and gateway filters

- `filter_invoke` scans only the 16-byte header + args length. Drops `/typing` when `silentTyping` is on (if `discord.com` or `/api/`). With `blockAnalytics` on, drops analytics/promo/storefront paths and tracking hosts; Firebase Installations and Remote Config hosts are deliberately allowed for push.
- `blocklist.py` (`BlockedResponse`): uses `if-ltz` in `withoutQuery`, `pathOf`, and `hostOf`; matches 51 host rules on the authority, 1 exact path, and 72 API path rules; Firebase Installations and Remote Config are absent so FCM registration works.
- `gateway.rs`: checks the host build ID and the optional `MESSAGE_CREATE` anchor (`PHXPLUG-CONFIG2`); the target manifest records the anchor and event (for example `READY_SUPPLEMENTAL`), the filter caps payloads at 16 MiB, and still filters supported cosmetic events. Nullable cosmetic fields in matched user, member, or message updates are cleared rather than omitted. In-app message toasts are removed.
