# Desktop locator cache — 2026-11-28

Sunbird `ab7e102` stopped reading the 500 MB Discord image on every start; its
locators reuse saved results, which was 3.2 s of Sunbird's 3.35 s start on
Windows. The native loader adopts the same design without the JavaScript
runtime.

## What is cached

The locators the loader uses are wrapped in
`crates/sleepy-quiet/src/locs.rs`. Results, including misses, are saved in
`$XDG_CACHE_HOME/discord-phoenix/quiet-locators.json` with mode `0600` and
reused on the next start.

- The key is the locator source hash (`phoenix_sigs::SOURCE`, hashed by
  `crates/sigs/build.rs`), the Discord path, size, modification time and ELF
  build id. A new target build or a locator change reads the image again once.
- Addresses are saved with the image's base range and moved to the new base on
  load, since ASLR picks a fresh one each start.
- `SLEEPY_NO_LOCATOR_CACHE=1` forces a fresh scan.

Cached locators: `gpui`, `gpui_style`, `settings_layout`, `pending_counts`,
`home_count`, `home_badge`, `relationship_counts`, `staff`, `access_gate`,
`stream_quality`, `composer_gift`, `settings_label_parts`,
`settings_visibility`, `settings_section`, `http_transport`, the gateway
registry, the VA scaler and the byte-pattern scans.

## Measurements

`locs::bench` on the real 443 MB 2233 binary, release build:

| Run | Time |
| --- | --- |
| Cold (all cached locators) | 318–369 ms |
| Warm (cache) | 51–59 µs |

The cold run includes `home_count`'s call index (about 182 ms), `gpui` (about
74 ms first, 15 ms after) and the rest of the locator set. The warm run
deserializes byte-identical results.

The byte-pattern scans, the gateway registry and the VA scaler are cached in
package 68, so a warm start no longer re-runs them.

## Scan cache and profile (package 64)

Package 64 also saves the `find_bytes` scans used by the div-row prologue, the
scrollbar CSS rewrite and the `boosts-row` lookup in the same file. Cached
hits are verified against the needle on load, so a stale entry falls back to a
fresh scan. This removes about 70 ms from a warm start.

The loader now always logs `quiet: prepare took …`. With `SLEEPY_PROFILE=1`
it also logs each prepare stage and the RSS delta.

## Staged build

- Loader `e85ef66de13756f72cf0ec30c4cb7f5a1f8058fb2cc80f2689fc7a93fdd7c826`
- Package `b43c034e9f59ec8bdc7206729a9781f95dad2d7290a3e4d2281f89faac464e3f`
- Expected log: `locators: 0 reused, N found in …` on the first launch after
  a build change, then `locators: N reused, 0 found in …`. Package 63
  (`ed429e3d…`, loader `38b14c25…`) introduced the locator cache; packages
  64 and 65 added the scan cache and the prepare profile; package 66 caches
  the goal-row branch scan too; package 67 logs any prepare stage over
  5 ms automatically.

The first package-65 start logged `locators: 22 reused, 5 found in 779 ms` and
`prepare took 793 ms`: the locators were warm, but the five scan entries were
still cold and the binary pages were faulted. Later starts reuse the scans
too.

The first package-66 start logged `locators: 27 reused, 1 found in 766 ms`
and `prepare took 781 ms`. The one miss was the new goal-branch scan, which
was a full-image pass; the next start verifies it from the cache instead and
should be shorter.

## Package 68

Package 68 caches the VA scaler and validates every saved target again:

- The gateway registry is checked for function handlers, aligned slots that
  still hold their handler, event-name shape and index bounds.
- The VA scaler accepts only the two decoded branch patches and only over the
  original `jne`.
- HTTP offsets must keep the alignment and extent the detour reads; an
  unknown poll layout skips the poll hook instead of guessing the legacy one.
- Staff offsets must be aligned and separated; the access gate must be a
  function entry.
- Cached values deserialize from the saved JSON without a deep clone, and
  `find_bytes`/`scan` verify every hit against their needle or pattern.

The clean-page pass also stops reverting the loader's rodata patches: the
whole-image `MADV_PAGEOUT` runs only when text trim is off, and
`release_clean_rodata` skips the pages in `PATCHED_PAGES`.

Package 68: `discord-phoenix-0.1.0.2233-68-x86_64.pkg.tar.zst`
(`3f1b01ced553058e9223ec3942366490dfa358e90a1c73e3c09dce1f940ff03e`), loader
`23e31fb1c6c4e1df8677eff5c1f318384d3f7b1fe546903013af55355cb008f4`. The user
copy is installed; the running client keeps package 66 until it next starts.

## Package 70 and the base-0 cache

The `file-bench` run parses the binary as a file image at its preferred base
0 and wrote locator results through the same cache path. Those results mix
addresses with small offsets, and the loader's rebase step moved every
number inside the saved range. A live start then treated `0x38`, `0x280` and
the other offsets as addresses, adding its ASLR base to them; every style,
staff and HTTP validator failed and the promo/font hooks stayed off.

Package 70 fixes this in three places:

- The benchmark writes `/tmp/quiet-locators-bench.json` when the `file-bench`
  feature is compiled in, never the live cache.
- The live loader rejects a saved cache whose base is below `0x10000`.
- `get_validated` re-locates a saved value that fails its own check instead
  of returning the error, so a stale entry self-heals in the same start.

The poisoned cache was cleared. Package 70:
`discord-phoenix-0.1.0.2233-70-x86_64.pkg.tar.zst`
(`c6e4506cc901d02139657d26b92ddfe6669a62032396f2f7bb855a24329db06f`), loader
`62366c1f04982e9818f929771321ce9a567571c76c8188ed30aa85bfb3162dbc`.
