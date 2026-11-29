# Desktop element hiding and GPUI inspection — 2026-11-29

## Scope

This note records the upstream review for hiding the Server Boosts section,
profile decorations and server tags, and for finding GPUI elements without a
JavaScript runtime. It covers Sunbird, public Phoenix forks, GPUI inspectors
and the bytes in the installed Phoenix 0.1.0.2334 image.

## Sunbird

Sunbird has no Server Boosts or boost-goal hiding. A search of `origin/main`
for `server boost`, `boost_goal`, `premium_guild`, `premium_subscription` and
`GUILD_BOOSTS` returns no implementation, and no open or closed pull request
targets the section. Its only boost strings are mobile icon names.

The native methods worth borrowing are:

- Branch patches located from a literal or branch target, as in the composer
  gift button (`crates/runtime-desktop/src/composer.rs`, commit `49e43c5`).
  Sunbird anchors on `gift-button.wrap`, finds the containing function and the
  branch before the `None` store, then rewrites two opcode bytes. Sleepy now
  uses the same idea for the Server Boosts exits.
- Call-site hooks for `Div::child` or header builders
  (`crates/runtime-desktop/src/members.rs`, `headers.rs`). They identify the
  caller by return address and rewrite the returned element. This is the next
  step if an element ever has no stable id, and is more build-fragile than an
  id match.
- The typed index (`crates/sigs/src/index/`) that decodes functions, calls,
  loads and literals. Sleepy still uses byte-prefix scans; porting the index
  would reduce locator maintenance but is a larger change.

Sunbird's profile-decoration plugin, `no-profile-themes` (commit `7ebf205`),
strips `avatar_decoration_data`, `collectibles`, `display_name_styles`,
`theme_colors` and `profile_effect` from gateway payloads and `GET
/users/*/profile` and `GET /channels/*/messages` responses. It does not handle
`primary_guild`, `guild_tag` or `clan_tag`. Sleepy's filter list and HTTP path
coverage are wider.

## GPUI inspection

There is no desktop GPUI view tree in Sunbird. Its `-Ops` and `-Tree` support
is Android-only because the desktop build has no UI-op stream. Desktop
`phoenix.ui.onNode`, `patchProps`, `mount`, `dispatch`, `update`, `find`,
`findDown`, `node` and `root` are stubs. DevTools is a localhost browser
console and network tab, not an element inspector. The debug shell exposes
`phoenix.native` (`scan`, `strings`, `refs`, `fn`, `dis`, `read`, `hook`,
`unhook`), but it is a JavaScript endpoint and cannot attach to Sleepy.

Zed's inspector (`crates/inspector_ui`) is debug-build only and is built into
the application. GPUI exposes `Window::debug_a11y_tree_json()` and AccessKit
ids, but the useful source-location provenance is compiled out of release
builds and accessibility is only active when a client turns it on.
`gpui-mcp`, `gpui-devtools` and `gpui-agentation` all require a patched or
rebuilt application; none can inspect an unmodified Discord binary.

The practical selector remains the `Div::id` detour, with `TextBlock::new`
and builder branch patches as fallbacks. For a future no-id element, the
call-site hook is the native approach.

## Phoenix image

The installed 2334 image has 54 copies of the 13-byte `Server Boosts` text.
Only one is a standalone UI literal that code references directly, at RVA
`0x2d0adce`; the other two pointer-referenced copies are inside help text.
Five code sites reference the standalone literal: the section builder at
`0xd111837` and four analytics paths that concatenate it with experiment ids.
The section builder also has a static `SharedString` table entry for the same
literal.

The new locator finds the label `lea` by checking its target, finds the
no-header exit (`and qword [rsp+0xe0], 0`) and the empty-row exit (`xor
r13d, r13d; jmp`) from their own bytes, then rewrites the `je` and row branch.
No fixed `func + 0x25a`, `0x260`, `0x374`, `0x37d` or `0x800` offset remains.
The label is replaced with 13 spaces. Startup logs `boosting: section header
skipped`, `boosting: section row skipped` and `boosting: label blanked`.

## Other projects

Dissonance, Pulsar and OpenCord-Revived-Phoenix are Sunbird forks or plugin
collections and add no new hiding method. PhoeCord is a proxy/loader concept
with no documented GPUI hook. Phoxcord and Russedc have no working code.
Astral targets mobile with Lua plugins. Vencord, Equicord and BetterDiscord
are web-client mods and do not apply to Phoenix.

## Android

The Valenced and Revenge plugin repositories patch JavaScript modules
(`useAvatarDecoration`, `useProfileFrame`, `useNameplate`, `GuildTag`) or
filter `createMessageContent` props. Sleepy cannot load those modules without
a JavaScript runtime. Its native sink already strips the raw decoration and
tag fields, hides the profile accessibility ids, and neutralizes boost data.
The missing event family was DM recipient changes; both targets now handle
`CHANNEL_RECIPIENT_ADD` and `CHANNEL_RECIPIENT_REMOVE`.

## Verification

- `cargo test -p sleepy-quiet`: 50 passed, including the label `lea` locator.
- Stable and nightly Clippy pass for the desktop workspace.
- Ten isolated warm starts: 3.71 ms median prepare (3.42–3.94 ms).
- An isolated start with the regenerated seed reuses 30 locators and prepares
  in 7.5 ms.
- The isolated boost run logs all three patches and exits cleanly.
