# Upstream Phoenix mods review, December 14, 2026

Reviewed `astral-app/astral`, `sunbird-tools/sunbird`,
`ProtonDev-sys/protonncord-phoenix`, `phencord`, `vibecord`,
`phoenix-tracker`, `DiscordPhoenixPatcher`, `gpui-pre-windows` and the
smaller research checkouts against the Phoenix 101605 Linux loader and the
360200 Android sink through December 14, 2026. Only changes with a
concrete counterpart here or a useful trap to record are listed.

## Checked and already covered

**Sunbird `c06d8cb1`, swap gateway slots in every copy of the domain table.**
Sleepy already records every duplicate slot in `GatewayEntry::slots` in
`crates/sigs/src/registry.rs` and `gateway_hook::swap` writes the detour to
every slot after checking each one. No change was needed.

**Sunbird `a986c8aa`, relationship counts via the friend-request count.**
101605's Friends page also no longer reaches the tally within two calls.
The 101605 recipe locates the entry function by its frame prologue and
validates its relationship-type compares and return slot; it resolves
`0x195b1a90` (entry/17) and the friend-request count `0x195b22c0`
(entry/14). This is the same route Sunbird documents, reached by shape
instead of the old pending-tab caller walk.

**Phencord #12 (`7a7dc2b`, `d2503f0`), NoTrack upload futures and crash
reports.** Sleepy already drops `/science` (with the badge policy),
`/beaker` and `/metrics/v2` and the error-reporting routes in
`filters/notrack.rs` and `filters/http.rs`, and `crash.rs` blocks the
crash-handler spawn. The future-poll hooks and boot environment variable
are not needed.

## Reference only

**Sunbird `62c1d86d`, inline access gate on 2.0.101557.** Sunbird rewrites
each inlined `client_access::enforced` flag branch when the evaluator is
gone. Phoenix 2.0.101605 still has the shared evaluator at `0xffdb67a` with
the `41 56 53 48 83 EC 38` prologue and four `[state+0x158] == 3` checks,
so the existing entry-copy recipe opens the gate. Keep Sunbird's branch
shape as the fallback reference if a later build inlines it.

**Sunbird `c6e9c597`, settings visibility tree.** 101557 arm64 compiles
`is_page_visible` as compares; 101605 Linux still uses the
`40 0F B6 FF 8D 57 F7 83 FA 10 77` range guard, so the single byte
`0x10` -> `0x0f` recipe still applies. Sunbird `c87756e9`'s packed span
closure is likewise an arm64 101557 shape; the 101605 section renderer
keeps `(sret, id, ctx)`.

**DiscordPhoenixPatcher #42 (`f188caf`), experiment slots preceded by slice
fields.** This fixes the experimental patcher's host-table lookup when a
slice field sits before the experiment name. Sleepy's Android 360200
patcher opens the inline grant branch in `libapp.so` and does not scan the
host experiment table, so there is nothing to port. Keep the preceding-slice
chain rule for a future host-table tool.

**[Sunbird Gerrit 2750](https://review.sunbird.tools/c/sunbird-tools/sunbird/+/2750), account-row buttons in the node tree (open, patchset 2).**
`desktop: draw account-row buttons in Discord's node tree` notes that from
2.0.101321 the account row is built in Discord's `Rc<Node>` tree rather
than `Div::id`, so `account-input-pair` never reaches `id_detour`. It adds
an account-actions locator for the pair builder, its append call and the
row-ring GPUI node bridge, and pushes the button row ahead of the input
pair. Sleepy does not inject account-row buttons, so nothing is needed;
keep the node-tree locator pattern in mind if that changes.

**[Sunbird Gerrit 2543](https://review.sunbird.tools/c/sunbird-tools/sunbird/+/2543), locate a rewritten access evaluator (merged).**
`sigs: find the access evaluator a patched apk already rewrote` reads the
dispatcher's own call steps instead of `Func::calls`, because a patched
evaluator that opens `mov w0,#1; ret` is dropped as an outlined stub.
Sleepy's Android patcher writes the inline 360200 grant directly and its
desktop locators run before patching, so there is no rescan path to fix.
Keep this pitfall in mind if a locator ever has to find a function an
earlier patch rewrote.

## No portable change

- **astral-app/astral:** the December 12-14 work is compatibility
  diagnostics (#1113 struct layout diff, #1116 gateway reducer table, #1107
  locator naming), iOS/macOS features, Lua/SDK work and dependency bumps.
  Its Android alpha compatibility scan records 359212, not 360200; no
  Linux loader recipe or 360200 patch is present. Open PRs #1176 (assets)
  and #1182 (libsqlite3-sys) have no counterpart.
- **sunbird-tools/sunbird:** the newer commits port 101557 arm64/Windows/
  macOS locators, plugin runtime features and themes; open PRs are plugin
  or UI features (#730/#731 mention colors, #570 panels, #724 secrets,
  #709 update banner). Sleepy has no plugin runtime or JavaScript host, so
  none apply.
- **ProtonDev-sys/protonncord-phoenix:** v0.4.10-v0.4.15 add Multivoice,
  secure messaging, Questify and update recovery in its own plugin host;
  no loader/registry recipe applies to Sleepy.
- **phencord:** #12 is covered above; #5-#11 and #13 are plugin-bus,
  Windows and macOS work. No Linux locator or Android 360200 patch.
- **phoenix-tracker:** the latest Linux canary entry is
  `20261214063354` / 101605, matching our extracted binary and the live
  manifest; the win/osx entries also align on 101605. No newer build.
- **vibecord:** recent commits add platform indicators, reactor avatars and
  No Call Disconnect for solo calls (`e84a7c33`); these are compiled plugin
  and injector features, not portable Linux loader locators. No open PRs.
- **gpui-pre-windows:** recent commits fix adapter choice, fonts, hit
  testing and window limits on Windows/DirectX; PRs #4-#9 are Windows
  specific. Excluded as before; the Windows GPUI material stays out of
  Sleepy.
- **DiscordPhoenixPatcher:** #42 is reference only; #39 adds browser release
  selectors and #5/#46 are macOS signing documentation; no loader change.
- **re-discord-phoenix-rust, discord-phoenix-lite:** no new commits in the
  window.
