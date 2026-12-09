# Embed fonts with the system font on, December 9, 2026

## Symptom

With **System font** on, a link embed can lay out its title runs at different
origins: the first line starts in one place and later words paint at a second
horizontal origin, sometimes overlapping the next line. Ordinary message text
and single-run embed descriptions looked normal. The prior fix wrote the
family into `StyleRefinement::default`, but the 101081 port removed that hook
to match Sunbird, so the failure returned.

## Cause

The loader wrote the desktop family after `Div::id` and `TextBlock::new`
returned. A multi-run embed title copies its text style before that write, so
one run was measured with the host family while the live style painted with
the desktop family. Changing a constructor's output can never fix a copy that
already happened.

## Fix

Sunbird's desktop runtime swaps the family in
`TextSystem::resolve_font(&self, font: &Font) -> FontId` instead of in the
element styles. Every text run passes through that function before GPUI's
caches and shaping, and the family it receives is the one used for both
measurement and paint. The loader now does the same:

- `desktop::resolve_font` finds the function from the
  `failed to resolve font` literal. The literal's one code reference is the
  cold panic shim; the shim's callers are `resolve_font`. On 101081 the
  function starts at `0x13de32f0` with the prologue
  `55 41 57 41 56 41 55 41 54 53 48 83 EC 58`.
- `font.rs` hooks that entry. On entry, a `Font.family` that starts with
  `gg sans` or `ABC Ginto` is replaced with a static `SharedString` holding
  the `fc-match` family. `gg sans mono` keeps its family, as Sunbird's mono
  role does, so code blocks stay monospaced.
- The `Div::id` and `TextBlock::new` hooks no longer write `font_family`; they
  keep only their hide rules. The style-default constructor stays stock.

The related Sunbird changes are `a4b2986` (`runtime-desktop: add
phoenix.fonts to swap discord's fonts`) and `cf8f0bf` (`runtime-desktop: keep
font roles inside the x86 hook`); Gerrit 1869 is the Linux theme-font fallback
note. Their locator is the same chain: the `failed to resolve font` literal,
its cold panic caller, then that caller's caller. Their role map rewrites
`gg sans mono` to the mono family and `gg sans`/`ABC Ginto` to the main family;
a mono family is empty by default, so mono stays stock. Their write is the same
static `SharedString` (`tag 0x18`) on the `Font.family` field at entry. Our
implementation keeps the same ordering and write; the only difference is
activation: Sunbird waits for its font plugin to set a family, while our flat
`systemFont` setting supplies the `fc-match` family directly.

## Validation

- `cargo test -p sleepy-quiet`: 80 passed, 0 failed.
- `cargo clippy -p sleepy-quiet --all-targets -- -D warnings`: clean.
- `cargo test --release -p phoenix-hook -p phoenix-sigs`: clean.
- `sigscan check` reports `ok resolve font 0x13de32f0` and the same five
  known misses (Wayland frame, message body, message context menu, native
  text fields and emoji check); `check-fixture.sh` passes.
- A bwrap `--help` start with a private data directory and
  `SLEEPY_SYSTEM_FONT=Noto Sans` logged
  `system font: Noto Sans, resolve_font @ …`, cold-scanned 17 locators in
  728 ms and installed every hook.
- A second start reused the packaged seed (17 results, 0 found), prepared in
  3.37 ms and logged the same `resolve_font` hook.
- Final artifacts: loader `eea0693b…` (1,203,056 bytes), seed `35590fc9…`
  (22,816 bytes, key `24:101081:368b756c53f07e8e:…`, 17 entries), package
  `0.1.0.101081-9` (`49425c56…`, 362,456,995 bytes).
- The live client is not restarted here; the embed and link-title visual
  checks remain for the next restart outside a voice call.

## Reviews

The free Stealth Crux Alpha pass compared the working tree with Sunbird
`a4b2986`/`cf8f0bf` attributes and found no remaining code difference: the
same literal-to-shim-to-caller locator, the same 14-byte prologue, the same
static `SharedString` write at entry, the same role split and the same
fail-closed miss. Its only open item is the live visual check after a restart.

## Risk

The hook mutates the caller's `Font` in place. Sunbird ships the same design
and the family field is a per-call value; a heap family would keep one bounded
reference count after the static replacement. The hook fails closed when the
locator misses and leaves every style stock.
