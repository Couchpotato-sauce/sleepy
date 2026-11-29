# Server shop and boost rows — 2026-11-28

The desktop Guild Shop and the channel-list boost goal were still visible.
The native client renders both as GPUI `Div` nodes; the Android client exposes
the same rows through accessibility ids. The filters now cover both surfaces.

## Desktop

`quiet.json` now spells out `declutter.serverBoost` and
`declutter.serverShop`; the struct defaults already had them on, so this makes
the live state explicit. The `Div::id` matcher adds:

| Family | Ids and prefixes |
| --- | --- |
| Channel-list boost | `channel-list-boost-goal`, `boost-goal`, `boost-row`, `boost-banner`, `boost-progress`, `guild-boost`, `premium-guild-` |
| Boost settings | Exact `Boost`, `Boosts`, `Server Boost` |
| Guild shop | Explicit `Shop`, `Store`, `Server Shop`; `shop-`, `shop_`, `store-`, `store_`, `storefront-`, `collectibles-shop` |

The exact single-word ids are Settings rows; they are matched by equality, not
by a one-word label, so a channel named `Shop` or `Boost` still renders.

Package 47 contains the change:

- Loader `caa1eb551192bdbb18ad0be185240495282bd19e9269e6e0e89117e705407106`
- Package `6e11fae16c94efe964df07aab18bf752a70ebbb286988fc0985fb050c79e4290`

The client restarted on it at 18:02.

## Android

The native sink's exact ids now include `channel-list-boost-goal`,
`boost-goal`, `boost-row`, `boost-banner`, `boost-progress` and
`guild-boost`; the prefix list covers the same families. The existing exact
`Shop`, `Boost` and `Boosts` ids still match the Settings rows, and channel
rows use their own ids.

The sink builds and its 18 tests pass. The APK build is staged unsigned
because no phone is attached; sign and install it with Sleepy Signer when the
phone is connected.

## Verification

Desktop: open the Guild Shop tab and the channel list boost goal; both should
be absent, while a channel named `Shop` or `Boost` remains.

Android: open the guild Settings overview and a channel list with a boost
goal; the Shop and boost rows should be absent.

## Android build at 18:02

The sink was rebuilt after the id changes and its 18 tests pass. The patched
APK is staged:

- `discord/build/357205/out/discord-alpha-357.5-shopboost-unsigned.apk`
  (`92f23af8c8f0389408dfa414c17143aa4000ea2a6937f62b6f61dba7ed566493`)
- The aligned copy is signed with the local `CN=Discord Patched` test key
  (`0224a3cb…`). It cannot be installed over the phone's `CN=sleepy` app.
  Sign the unsigned copy with Sleepy Signer on the phone, then install it over
  `com.discord`.

The APK's `lib/arm64-v8a/libplg.so` contains
`channel-list-boost-goal`, `boost-progress` and the other new ids. The repo
template `discord/patches/native/libplg-arm64.so` is
`4f3d3d400799ce41e6a1d83a3b353e82bef29c91a09332838bd7c2ae887e069d`;
`02-patch` rewrites the build id and registry anchor, so the packaged copy
hash differs.

## Package 57 — hide the guild feature (19:02)

The row is driven by the guild's feature list, not by a `Div::id`. Chillzone
reported `GUILD_PRODUCTS`, `CREATOR_STORE_PAGE`,
`ROLE_SUBSCRIPTIONS_ENABLED` and
`ROLE_SUBSCRIPTIONS_AVAILABLE_FOR_PURCHASE`. The gateway now removes those
features from `features` and `premium_features.features` on `GUILD_CREATE`,
`GUILD_UPDATE` and `READY` payloads when `declutter.serverShop` is on. The
same pass removes `TIERLESS_BOOSTING`, `TIERLESS_BOOSTING_SYSTEM_MESSAGE`,
`GUILD_BOOSTING` and `GUILD_BOOSTS` when `declutter.serverBoost` is on. The
cached Chillzone guild has no shop features and the user confirmed the row
is gone.

- Loader `dbe5c1a23b77f82b7467e6f8912cb4db69cb89639709b634d8b1c103793d9ee6`
- Package `a9c4a502b1c48e713ce33e25ec353969bad7ef9f06ac15c117f50181ce300cdc`
- The 19:02 restart runs the clean loader; the server-shop row is absent.

The `nitro`, `premium`, `upsell` and `upgrade` prefixes also cover the default
pattern from Sunbird PR #229. Its configurable extra ids and status commands
are JavaScript-plugin features and stay out of this no-JS build.

The Android sink matches `game-shop-row` exactly and `game-shop-` as a
prefix. The final APK is
`discord/build/357205/out/discord-alpha-357.5-shopboost7-unsigned.apk`
(`7856562f7547bf860443eb24dc201c8509077b41ecf9653f4eda711c4ac9d5dc`); the
aligned copy is signed with the local test key and cannot install over
`CN=sleepy`. The packaged `libplg.so` is
`19dc89268d745b626bc7316d430be6491b36b40dd3c162ca6e4c9587a2897bb5`
because `02-patch` writes the build id and gateway anchor into the template
`2de53357d9539e3de7957785d3e0a56ce9b50d5e9f144f564431920ddc4b41b8`.

## Package 62 — collapse the Server Boosts row (20:18)

The Server Boosts row is built by the channel-list action-row container. Its
`boosts-row` id is applied inside a small helper that copies the row Div and,
when a flag is set, passes it through `Div::id` with a `SharedString`-backed
`ElementId`. The caller sets the flag when the row kind byte is `0xA` (Server
Boosts), so the same helper serves every action row and only the boost row
receives the id. The composer hooks cover two other `Div::id` shared-string
monomorphizations, not this one.

The loader finds the helper by the unique `boosts-row` literal (one reference
in 2233) and verifies that the `lea` displacement resolves to it before
hooking. The detour collapses the returned Div only when the caller's flag is
set and `declutter.serverBoost` is on, so Events and the other action rows
stay in layout. The row carries the boost goal progress, so collapsing it
also removes the goal.

- Loader `e69372e697592ae6c3ca3672c2dfbbc4d955871f392fdab789793627284b76da`
- Package `756d65bde2c65aeff85060d695237b1fd0ea1e93a1531063b9ba61d7346189a7`
- The loader logs `div rows: server boosts row collapsed` once per launch
  when the hook fires. Pending: restart and confirm the row and its boost
  goal are absent.

## Package 66 — report the guild as unboosted and skip the goal (20:55)

The row hook hides the UI. The gateway now also makes the guild look like it
has no boosts, which is how a server with boosts off reports itself. While
`declutter.serverBoost` is on, `premium_tier` and
`premium_subscription_count` are set to 0, `premium_progress_bar_enabled` to
false and `premium_guild_since` to null; the badge fields and `boost_goal`
stay removed, and the boost features stay stripped from `features` and
`premium_features.features`. This complements the `boosts-row` hook for the
goal and the other boost surfaces.

- Loader `e85ef66de13756f72cf0ec30c4cb7f5a1f8058fb2cc80f2689fc7a93fdd7c826`
- Package `b43c034e9f59ec8bdc7206729a9781f95dad2d7290a3e4d2281f89faac464e3f`
- Pending: restart and confirm the row and its goal are absent.

The first package-63 launch logged `server boosts row: inline could not hook
… the prologue does not match`: `hook_entry` needs at least the 14 bytes of
its absolute jump, and the hook passed 8. Package 65 displaces 14 bytes
(`push rbx; sub rsp, 0xB0; mov rbx, rdi; cmp byte ptr [rdx], 0`), ending on the
`je`, so the trampoline now installs and preserves the compare flags.

The boost goal row is added by the action-row list builder under a branch
whose false path is exactly what a guild without a goal takes. Package 66
finds the unique `test r13b, r13b; je +0x4B` site next to the `boost-goal`
key and rewrites the jump to unconditional (`74` to `EB`), so the goal row is
not appended and no other layout changes. The branch is logged as
`boosting: goal row skipped @ …`.

Verified after the package-66 restart: the client logs
`server boosts row collapsed` and `boosting: goal row skipped`, and both the
Server Boosts row and the boost goal are gone. The user confirmed the result.
