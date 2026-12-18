# Desktop declutter, server menu and divider rules, December 14, 2026

This note covers the 101605 loader changes for the server dropdown
**Server Boost** button, **Boost Goal**, DM reply server tags, the account
popup divider lines, broader promo/upsell/popup declutter and the remaining
profile/account divider ids. It follows the
[voice UI checks](desktop-voice-ui-101605-2026-12-14.md). The Android gift
button, server-tag and call-switch passes were done in tandem; their evidence
is on the Android branch.

## Server dropdown Server Boost button

The server menu builds each item id in `0x10c8b7dd`: it formats the literal
prefix `guild-header-popout-` (`0x1840710`) with the suffix returned by
`0x10c5a5e7`. The suffix jump table at `0x42035fc` has 17 variants; variant 0
returns `premium-subscribe` (17 bytes). Its label function `0x10c5a7ea`
variant 0 returns `Server Boost` (`0x10c5aace`) with localization key
`PREMIUM_GUILD_HEADER_DROPDOWN_NITRO_SERVER_SUBSCRIBE` (`0x420766b`), so the
full 101605 id is `guild-header-popout-premium-subscribe`.

`BOOST_PREFIXES` in `divhide.rs` includes that exact prefix. The `TextBlock`
label hook also treats `Server Boost` and `Boost Server` as boost labels,
alongside `Server Boosts`, `Boost Goal` and `Boost this Server`.

The first predicate-only attempt at `0x10466136` did not hide the live item.
The server dropdown renderer (`0x10c2f29c..0x10c2f566`) builds its
`Vec<Option<ServerMenuItem>>` in `0x10c8a078` (`0x10c2f347`), then calls the
optional filter closure `0xda5bb77 -> 0xda7410e` (`0x10c2f41d`). At
`0xda74123`, `0xda7410e` first asks `0x1046616a` (`has_hidden_menu_items`),
which returns `0` on stock desktop, so `0xda7412b` short-circuits and returns
the unfiltered list without calling `0xd9f3be9` or the hooked predicate
`0x10466136`. The only other caller of `0x10466136` is `0xc73bbe9`
(`role-style-unlock-with-boosting`).

`server_menu.rs` now hooks the single list builder
`0x10c8a078..0x10c8b659` (GOT slot `0x1ad33d40`, 17-byte non-RIP-relative
prologue) and removes variant `0` (`premium-subscribe`, discriminant
`0x8000_0000_0000_0000`, unit/no-drop; `None` separators are `u64::MAX`) plus
any orphaned leading, consecutive or trailing separators when
`declutter.serverBoost` is on. The builder is called only at `0x10c2f347`
for render and `0x10c89f1d` for id-based dispatch. The other server menu items
(`invite-people`, `guild-tag`, `create-category`, `privacy`, `leave` and the
rest) are unchanged. The `0x10466136` predicate detour stays as a backstop.

## Boost Goal

Phoenix 101605 renders Boost Goal through three paths: the native retained
UI tree card `0xd9f3f6a` (label builder `0x10c5b410`, `Boost Goal` at
`0x42077ae`), the hosted GPUI `WindowSlot` (`0xdaaf967` /
`channel-list-boost-goal`), and the Boost Goal popover (`0x104c181a`). None
passes through GPUI `Div::id` or the two-string `TextBlock` helper.

All three read `Option<BoostGoalState>` from the shared selector
`0x15ae6db0..0x15ae6f2d` (GOT slot `0x1ad1ad28`, called only at `0x104c1869`
and `0x15ae8e8a`). Its stock `None` path at `0x15ae6edc` writes a zero tag to
the sret buffer and returns it at `0x15ae6f1b`. `boost_goal.rs` hooks the
selector and returns `None` while `declutter.serverBoost` is on. The hook
checks the exact build, bounds, GOT slot, 17-byte prologue and both anchors;
it live-reloads with `quiet.json`. `SLEEPY_NO_BOOST_GOAL=1` keeps the stock
selector.

## Reply preview and native message server tags

The original 101605 `reply_tag` recipe at `0x112ef58a` checked
`[r14+0x258]`, which is `interaction_command_name` (`DESKTOP_REPLY_COMMAND_USED`),
not the server tag. The real reply preview tag check in
`0x112edf40..0x112f0e81` is `0x112ef1ee` (`cmp [r14+0x270], -1` ->
`0x112ef4fb`), which calls `0x113055f1` (`reply-tag` /
`server-tag-reply-{}-{}`) into the native retained tree (`0x10bea740` /
`0x102284a8`), bypassing GPUI `Div::id`. The reply preview model builder
(`0x113f38b1` at `0x113f48f9`) also resolves the tag through
`0x196aa4b0 -> 0x196811c0 -> 0x15bd7497`, bypassing `user_tag_record`. Two
native message author headers have unpatched `0x1235eb3d`
(`server-tag-{}-{}`) branches at `0x112f6ce9` and `0x11440e8a`.

`tag_badges.rs` now accepts `0x75` / `0x0f 0x85` (`jne` -> `jmp`) in
`force_branch`, and `linux_101605::RECIPE` has 12 byte-verified branches:

| Surface | Branch | Function |
| --- | --- | --- |
| Friends | `0x11c6763f` | `0x11c64c66..0x11c6a3f9` |
| Tag list detail | `0xeb52ecc` | `0xeb52df3..0xeb53253` |
| DM row | `0xba8574b` | `0xba820ef..0xba87dbb` |
| DM header tag | `0xba7e5ca` | `0xba7e5b4..0xba7e85a` |
| User tag record | `0x15bd8539` | `0x15bd8070..0x15bd8739` |
| ClanTag render | `0xc5cd624` | `0xc5cd606..0xc5cd807` |
| Message badge | `0xc6ff056` | `0xc6fcd5b..0xc70093d` |
| Message preview tag | `0xc6fe644` | `0xc6fcd5b..0xc70093d` |
| Reply preview tag | `0x112ef1ee` | `0x112edf40..0x112f0e81` |
| Reply tag resolve | `0x196811d0` | `0x196811c0..0x1968128a` |
| Native message tag | `0x112f6ce9` | `0x112f6cc3..0x112f6e33` |
| Native message tag slot | `0x11440e8a` | `0x11440ba8..0x114410df` |

The corrected reply branch also restores stock slash-command reply headers.
`check-fixture.sh` and the `file-bench` tag test verify all 12 branches and
reject single-bit drift.

## Account popup divider lines

The existing Mana profile divider patch still verifies the 101605 entry at
`0xb98f177`, the `add r13, 0x808` site at `0xb98f221` and the tag-2 exit at
`0xb98f34e`, and takes the empty exit under `declutter.profileDividers`.
The GPUI id matcher also treats `divider` or `separator` ids as profile
dividers when they name `profile`, `hosted`, `user-popout`,
`account-popout`, `user-context` or an `acct-` prefix.

The live id capture showed no divider ids inside the rounded account cards.
The lines come from the account popup chain `0xb9e12a4 -> 0xba18e53 ->
0xb63d640 -> 0xb8365c5 -> 0xb76662a -> 0xb75dacb`: its `FlatMap::next`
iterator at `0xb9bf3b1..0xb9bf7d7` emits an unlabelled
`div().h(px(1.0)).my(px(4.0)).mx(px(8.0)).bg(divider_color)` for every item
whose `Enumerate::count` at `[state + 0xd0]` is non-zero (`0xb9bf4bf`,
`status.rs:1823:13`). Because `divhide` hides rows with `display: none`
instead of removing them from the slice, the iterator still counted them and
emitted the rules.

`profile_dividers.rs` hooks `0xb9bf3b1` (callers `0xb75dce9` and `0xb75dd54`)
and resets `[state + 0xd0]` to zero on entry while `declutter.profileDividers`
is on, routing every item through the client's own no-divider path at
`0xb9bf554`. It verifies the exact build, bounds, 17-byte prologue, count
anchor `0xb9bf484`, branch `0xb9bf4b6`, `None` store `0xb9bf554`, caller
`0xb75dce9` and zero-init `0xb8366ff`, and live-reloads with `quiet.json`.
`SLEEPY_NO_PROFILE_DIVIDERS=1` opts out.

## Promo, upsell and popup declutter

`declutter.promoRows` (label **Promo rows and popups**) now extends beyond
the DM sidebar prefixes:

- `UPSELL_PREFIXES` adds `promo_`, `promos-`/`promos_`,
  `promotion-`/`promotions-`/`promotion_`/`promotions_`, `inbound-promo`,
  `outbound-promotion`, `sale-promo`, `gift-reminder`, `wys-trial`,
  `marketing-`/`marketing_`, `boost-marketing`, `billing-settings-banner`,
  `checkout-offer`, `checkout-trial`, `reactivation-offer`,
  `family-center-banner`, `profile_upsell`, `acct_upsell` and
  `account_upsell`.
- `is_promo_popup` covers mid-name upsell, promotion, promotional, marketing,
  coachmark, offer, trial and promo-token ids, and pairs promo families
  (`gift`, `nitro`, `premium`, `shop`, `boost`, `quest`, `orb`, `checkpoint`,
  `reward`, `family`, `store`, `discount`, `subscription`) with popover,
  popup, nagbar, modal, banner, toast, interstitial, reminder or promo words.
  This also catches hosted CamelCase components such as `GiftNitroBanner`,
  `GiftPromoBanner`, `PremiumOfferPopover` and `GiftButtonCoachmark`.
- Channel, DM, member and user rows keep their ids, and security notices such
  as `banner-lockdownraid-nagbar` and `raid-nagbar-guild-icon` are not matched
  because they lack a promo family. `message-reminder` and `industrial` stay
  visible.
- `filters/declutter.rs` adds matching gateway/payload keys (`offer`, `offers`,
  `popup`, `popups`, `nagbar`, `nagbars`, `coachmark`, `coachmarks`,
  `marketing`, `promo_popup`, `promo_popups`, `promo_banner`,
  `promo_banners`, `billing_banner`, `billing_banners`, `trial_offers`,
  `premium_offers`, `trials`, `upsell_banner`, `upsell_banners`,
  `checkpoint`, `checkpoints`, `gift_promotion`, `gift_promotions`) and
  empties their arrays on promotion responses. The gateway declutter marker
  set adds `promo_`, `offer`, `popup`, `nagbar`, `coachmark`, `marketing` and
  `checkpoint`; the first-byte table still has 19 of its 24 slots.

The flat settings keys are unchanged. Settings descriptions now say **Promo
rows and popups** hides promo rows, upsells, coachmarks and popups, and
**Profile dividers** hides profile and account popout dividers and
separators.

## Live follow-up: menu scroll and shared id builder

The generic `ElementId::Name` builder at `0x127b8fd7` writes its Div core at
`out+0x1d0` and is used by the account popup and menu rows as well as message
badges; the old detour checked only `is_server_tag`, so every other declutter
rule missed those rows. The detour now runs the full `classify` result.

Clicking **Mute** still moved the menu because mouse-up activation sets
`menu+0x154` at `0x1467f95e` in `0x1467f4c0..0x146801dd`, the same reveal
flag arrow keys set at `0x1467ff1a`. The site clears that activation write to
zero, and the reveal gate at `0x14757b48` now accepts only the `+0x154` flag;
hover, press and the view flag take the stock no-target arm. Arrow
navigation still reveals.

The sanitized Div-id capture at `$XDG_CACHE_HOME/discord-phoenix/div-ids.log`
is gated by the empty `discord-phoenix/div-debug` marker; it masks digits,
caps at 512 unique entries and 64 KiB, and was removed after diagnosis. IDs,
not chat text, are written.

## Validation and artifacts

`discord/desktop/source/build.sh` passed: 110 sleepy-quiet tests (1 ignored),
13 hook tests, 14 signature tests, strict Clippy, the no-default-features
check and the release loader build. `cargo audit` scanned 23 crates with no
vulnerabilities. `check-fixture.sh` accepted 101605 with the five known
misses (`Wayland frame`, `message body`, `message context menu`, native text
fields and `emoji check`); `sigscan check` resolved the rest, including all 12
server-tag branches. The focused `file-bench` run passed 16 tests covering
`ui_patch`, `channel_fix`, `mute_scroll`, `server_menu`, `boost_goal`,
`profile_dividers` and `tag_badges`.

An isolated `bwrap` start with a fresh cache cold-scanned 19 locators in
0.96 s and logged the new hooks installed:
`Server Boost stripped at list builder`, `boost item predicate hooked`,
`selector suppressed`, `account card dividers suppressed` and all 12
`badge skipped` branches. The regenerated seed (`beeb655affec7da7`) then
reused 19 locators in about 4.5 ms in a seeded sandbox start. The running
client was left untouched.

| Artifact | Bytes | SHA-256 |
| --- | ---: | --- |
| `desktop/native/libphoenix.so` | 1,221,496 | `e39cf6b0f1a882cdb1cfba6be36dac7ed4c21e0e32232adceadd58094af84076` |
| `desktop/source/target/release/libsleepy_quiet.so` | 1,550,104 | `085252721633c77e50366778d8bdd4d516fe2379b995460168621d6c2b22c721` |
| `desktop/source/target/release/sigscan` | 828,528 | `5d0b832fbd040b7ef92fb88330fe852bcbfb9198bc1a2eaede489dd06f9f6872` |
| `desktop/native/quiet-locators.json` | 31,947 | `ecf223395de198388d6784ff1dcc31a8391e0d2736cbd0f41bb6dc83ea6c3867` |
| `desktop/arch/discord-phoenix-0.1.0.101605-1-x86_64.pkg.tar.zst` | 377,219,112 | `62f4a094bb8769377edbc79856d1d83eb85499cbd6f52e34887a40fc44e5b1e4` |

The seed key is `32:multi:beeb655affec7da7:452569872:13299331460953377833`
(19 entries; `phoenix_sigs::SOURCE` is `beeb655affec7da7`, `locs::VERSION` 32).
The rootless install under `~/.local` and the system package
`0.1.0.101605-1` under `/usr` both carry loader `e39cf6b0…` and seed
`ecf22339…`. No live restart happened; restart outside a voice call to load
the new rules, then check the server dropdown, **Boost Goal**, DM reply
previews, the account popup cards and **Mute**/**Unmute** scrolling.
