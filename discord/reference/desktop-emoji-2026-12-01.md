# Reaction menu thumbnails — 2026-12-01

## Affected previews

Custom emoji can leave blank slots in the right-click quick reaction strip
and **Add Reaction** list. The [Unicode font fix](desktop-emoji-2026-11-30.md)
still applies to text, but these slots use images. The first workaround
changed Emoji Studio instead of the menus. The next one switched the preview
URL to PNG but kept the animated renderer active, so the icons still did not
appear. Pairing PNG with still mode fixed both menus in the live client. The
first paired patch also changed the shared helpers for other callers, and you
reported that reactions on messages no longer animated. With the menu-only
patch installed, you confirmed that the menu icons still appear but reactions
on messages are still static.

## Menu-only fix

Both menus use the native preview helper at `0xee16889` and the icon builder
at `0xee14b8a` on Linux Phoenix 0.1.0.2334. Addresses are relative to the image
base:

| Surface | Source call | Icon builder call |
| --- | --- | --- |
| Quick reaction strip | `0xcb53c69` | `0xcb53e48` |
| **Add Reaction** list | `0xcb600e2` | `0xcb54ae2`, `0xcb54d58` |

The custom branch selects the PNG thumbnail builder at `0x18c50953` only for
menu return addresses `0xcb53c6f` and `0xcb600e8`. Every other caller gets the
original WebP builder at `0x18c4d5fb`, with the original animation argument.
The selector compares deltas from the native call's return address to account
for ASLR. It keeps the original return PC (`0xee168e9`), stack layout, size,
CDN configuration, numeric ID, and owned string conversion. It doesn't match
emoji names or IDs.

The three menu icon calls set their animation-enable argument to zero. The
shared icon builder and its native setter are unchanged, so message reactions
keep Phoenix's normal animation policy. The loader checks the exact build ID,
function bounds, instructions, and call targets, and makes all affected pages
writable before it changes the source and mode together at startup.

**System font**, Unicode emoji, Emoji Studio, and the separate emoji picker
path are unchanged. Set `SLEEPY_NO_EMOJI_STATIC=1` before launch to restore
stock behavior in the reaction menus.

## Animation

The quick strip and **Add Reaction** keep the still PNG thumbnails that make
animated custom emoji visible; that is the fix that ships. Reactions on
messages follow Discord's **Freeze animated images** Performance setting,
which the launcher seeds with the other five Performance switches. Animating
message reactions is out of scope, and the loader does not change the
performance seed. You can still turn **Freeze animated images** off in
**DevTools > Performance** if you want other media to animate.

## Validation

- `build.sh` passed the workspace tests, debug and release Clippy, release
  hook and signature tests, and the stripped release build. Unit tests check
  the replacement call's registers and return address, the three animation
  arguments, and rejection of a batch with a bad range before writing.
- `check-fixture.sh` resolves the menu-only PNG route and all three argument
  writes (`0xcb53e3f`, `0xcb54ac8`, `0xcb54d3e`). The five known misses are
  unchanged. The generic context-menu locator is separate from these helpers.
- Run the differential check from the repository root with `bwrap` and GDB:

  ```sh
  discord/desktop/source/check-reaction-images.sh discord/build/desktop-current/root
  ```

  It runs the native caller instructions, URL builders, string conversion,
  and image setter with synthetic inputs and no profile, network, or display.
  For the same animated custom emoji with animation enabled:

  | Route | Asset source | Image animation bit |
  | --- | --- | --- |
  | Quick strip | PNG | `0` |
  | **Add Reaction** (both icon builders) | PNG | `0` |
  | Non-menu call sites with animation enabled | WebP with `animated=true` | `1` |
  | Stock opt-out (all routes) | WebP with `animated=true` | `1` |

  The synthetic origin, ID, and 48-pixel size are preserved. The check also
  covers static emoji, animation-disabled calls, and Unicode without a sprite.
  It doesn't fetch, decode, or display images.
- The current loader (`9baa75fc…`) and seed (`15617773…`) match the rootless
  install and the package. An isolated start with the installed files applies
  the menu-only patch. Installation uses rename; it doesn't restart Discord.

After a safe restart, check that both menus still show the previously blank
icons. Message reactions follow **Freeze animated images**; animating them is
not part of this fix.
