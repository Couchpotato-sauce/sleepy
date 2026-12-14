# Upstream Phoenix mods review, December 12, 2026

Reviewed `astral-app/astral`, `sunbird-tools/sunbird`,
`ProtonDev-sys/protonncord-phoenix`, `phencord`, `vibecord`,
`phoenix-tracker`, `DiscordPhoenixPatcher` and `gpui-pre-windows` against the
Phoenix 101441 Linux loader and the 359209 Android sink. The free
glyph-cluster pass read the diffs directly. Only changes with a concrete
counterpart here are listed.

## Ported

**astral-app/astral #1073 (`2566c49`), inline Phoenix access gate.**
When a build inlines the gate instead of calling a boolean evaluator, the
evaluator prologue no longer matches. The Android gate patcher now follows
astral's fallback in `discord/patches/libapp-gate.mjs`: find the `ADRP+ADD`
that loads an experiment string, the `B.EQ` to that reference, the
`mov w8,#2` grant and a `strb w8,[xN]` store within five words, then NOP that
one branch. Zero or more than one match fails closed, and the fixed
`0xcdc364` evaluator patch still runs first. The `--self-test` flag checks
the decoders and the finder on astral's synthetic words.

A scan of the stock and patched 359209 `libapp.so` finds exactly one real
grant branch at `0x217b86c` (the older Option site at `0x217b834`), so the
fallback is reachable on this build but stays dormant while the evaluator
patch applies. The 359209 APK is unchanged; this is patch-tool hardening for
later builds.

## Already present

**vibecord `e83fb3f`, one-pass RIP-relative lea index.**
`crates/sigs/src/desktop.rs` already keeps a shared `RefIndex`: one memchr
pass over every executable segment builds `(target << 32 | site)` entries,
sorts them, answers with a `partition_point` binary search, and
`release_call_index` drops both indexes after the locators run. This is the
same shape and rationale as vibecord's `lea_references` (index once, sort,
binary search). A seeded start reuses 19 locators; the cold scan is about
774 ms, so no further change is warranted.

## Documented only

**Sunbird #644, locator fallback for builds that drop serialized field names.**
Sunbird finds the copy and save button string loads, walks back to the item
clone and the local it was filled into, reads the single flag byte tested
before the branch, and recovers `hide_media_options` as the one flag the
builder turns on. This behavior/string/call-graph pattern is the right
fallback when a serializer or field name disappears.

Sleepy has no avatar or media viewer feature and the desktop loader is Linux
x86_64 only, so there is nothing to locate here; keep the pattern as a
reference for hardening future unnamed-build locators. Sticker, boost, shop
and tag locators remain exact-site checks with prologue verification, and a
missing site stays off rather than guessing an offset.

## Not ported

- Sunbird #637 (synthetic gateway dispatch queue): Sleepy has no plugin
  queue or JavaScript runtime, and the gateway delivery path is stock.
- Sunbird #624 (Windows badge `cmov`): Windows-only, and Sleepy has no
  taskbar badge feature.
- `gpui-pre-windows` `82c9b63` and `3228c2b` (DXGI waitable-object frame
  pacing and `ValidateRect` ordering): Windows/DirectX only. Per the
  request, the Windows GPUI material is excluded; the lost-invalidation
  question for Linux GPUI stays a separate trace-first investigation.
- The remaining repositories had no change applicable to 101441 Linux.
  phoenix-tracker lists a newer Linux canary (`20261212115349`) than the
  supported 101441; ProtonNCord, phencord and DiscordPhoenixPatcher contain
  no portable hook, locator or filter change.
