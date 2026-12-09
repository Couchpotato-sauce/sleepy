# Desktop loader performance and size audit, December 9, 2026

## Scope

Measured the 2.0.101081 loader in `discord/desktop/native/libphoenix.so`
after the 101081 port and the December 9 changes. The audit covers binary
size, duplicate strings, prepare time, startup scans and safe code-size
reductions. Measurements use the release profile (dependencies `z`,
`sleepy-quiet` `s`, fat LTO, one codegen unit, stripped) and a networkless
bwrap run with a private data directory and `SLEEPY_SYSTEM_FONT=Noto Sans`.

## Result

| Metric | Before | After |
| --- | ---: | ---: |
| Stripped loader | 1,197,768 B | 1,198,896 B |
| Cold prepare | 251 ms | 251 ms |
| Warm prepare with seed | 23–26 ms | 2.98–3.35 ms |

The warm prepare lost about 20 ms because the older packaged seed recorded a
miss for `scan:font-style-default` on 101081, and the loader used to rescan
every empty result. Empty results are now reused as recorded misses; the
cache key already covers the image, locator version and signature source. The
font-constructor revert removed that scan, the locator version is 23, and the
regenerated seed has 16 entries, all reused.

The stripped loader is 1,128 bytes larger than the pre-port image: the
ElementId detours, the voice hides and the joined-channel NOP add code, while
removing the style-default font hook saves 2,448 bytes. The ElementId hooks
restore the Guild Powerups/Server Boosts card, which the 2498-only single-hook
assumption had left stock on 101081.

## Duplicate strings

`strings` over the stripped image finds 89 repeated printable entries, about
6.9 KB raw. Most are machine-code byte runs that `strings` prints as text
(`UAWAVAUATSH`, `AWAVAUATSH`) and standard-library panic fragments; the real
text waste is under 2 KB. The compiler already pools the large URL, host and
user-id literals. The remaining duplicates are log prefixes and std panic
messages; rewriting log prefixes to interpolated constants costs more code
than it saves. No further string dedup is justified without a measure-first
change.

Packed in this pass:

- `SHOP_FEATURES`, `BOOST_FEATURES`, `BADGE_EVENTS` and `STREAM_EVENTS` now
  use the newline-delimited `packed!` blob instead of `&[&str]` slice arrays.
- Removed the redundant `outbound_promotion` declutter marker; the scan still
  finds its `promotion` substring.

## Remaining size profile

`readelf` shows `.text` about 840 KB, `.rodata` about 161 KB and the unwind
tables about 110 KB. The largest retained blocks are the `iced-x86` decoder
and instruction-info tables, `serde_json` deserialization, and the standard
library's unwinding/backtrace machinery. A test build with `panic=abort`
stripped to 1,150,560 bytes, 47 KB smaller, but the loader relies on
`catch_unwind` for fail-open hooks and on unwind tables for function bounds,
so that trade is rejected. Gating sigscan-only locators would save little:
LTO already drops those functions and their strings (for example, none of the
`message body`, `message context menu`, `native text fields`, `emoji check`
or `wayland frame` strings remain in the loader).

## Muse pass

The Muse Wonder performance agent measured the sigscan-only locator gating as
a regression: 1,198,560 bytes before, 1,198,688 after, so it was reverted.
`--gc-sections`, a `memchr2` rewrite and the Android one-pass prefilter were
left untried or unmeasured because the earlier `memmem` benchmark was slower
on short ids and no device timing was available. Applied from the pass: the
`smali_dirs` cache, deleted Python bytecode caches, and the stale comparison
loaders moved under `target/`. The service kept the same names and prefixes;
renaming them would touch the launcher, package and build scripts without a
byte or time win. See the [Muse audit](desktop-muse-audit-2026-12-09.md).

## Recommendations

1. Keep the cached-miss reuse; it is the largest measured startup win.
2. Keep the ElementId twin hook, the `voiceSummary` hides and the
   joined-channel NOP; they address user-visible regressions on 101081.
3. Keep the style-default font constructor stock; the `Div` and `TextBlock`
   hooks still apply the system font.
3. Do not add `MADV_DONTNEED`, a trim thread, `panic=abort`, or a custom
   instruction decoder without a new same-build trace and a measured size or
   prepare win.
4. Re-measure on the desktop at the next restart; these are sandbox numbers.
