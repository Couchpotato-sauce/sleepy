# Desktop context-menu shake — 2026-11-28

## Symptom

Right-clicking sometimes makes a context menu shake or jitter badly. It does
not happen every time, and the scroll bar is visible when it does.

## What the menu is

The context menu is a native **mana-html** popover hosted by GPUI, not an
Electron/HTML page. The 2233 binary contains
`mana_html::hosted::menu`, `mana_html::hosted::context_menu` and the debug
string `the view tree's menu always draws its thin scrollbar`. Scrollbars in
the hosted menus come from `mana-html/src/hosted/scrollbars.rs` and the GPUI
`gpui_base::scrollbar::ScrollbarState`; the page's CSS also reserves
`scrollbar-gutter: stable` variants.

No locator currently targets that scrollbar, and the style offsets the loader
decodes (`overflow_x`, display, gap, size and so on) do not expose a menu
scrollbar field. A binary patch would need a new signature for the hosted menu
or scrollbar builder, so none was attempted.

## Live evidence at 16:36–16:45 (package 40 loader)

The client restarted at 16:36 and ran package 40, which returned the binary
text and message-cache pages during calls. A 10-second sampler of the two
mappings gave (kB):

| Time | `r-xp` text | `cache.sqlite` |
| --- | ---: | ---: |
| 16:43:33 | 147,948 | 20,808 |
| 16:43:43 | 148,012 | 22,408 |
| 16:43:53 | 148,396 | 22,920 |
| 16:44:03 | 148,588 | 25,672 |
| 16:44:13 | 138,764 | 17,116 |
| 16:44:23 | 148,720 | 21,128 |

A text pass dropped 65,977 pages (257 MB), but the mapping was back within
ten seconds; the sustained text saving was about 10 MB. The message-cache
mapping oscillated by about 8 MB around a 13 MB saving. `quiet.log` from the
pre-restart process also shows full file/text passes dropping 855 mappings and
1 GB, so the call-mode settings matter here.

The new call-mode trims were the only change in this session that could make
menu rendering stutter. Package 41 makes both opt-in again:

```sh
SLEEPY_TRIM_TEXT_DURING_CALLS=1    # binary text
SLEEPY_TRIM_STORE_DURING_CALLS=1   # message cache
SLEEPY_TRIM_DURING_CALLS=1         # all clean passes
```

The anonymous pageout remains on. This restores the package-38 call behavior,
where the menu code pages and cache pages are left resident.

## Upstream build

Sunbird's registry still lists Linux **`0.1.0.2334`**; there is no 2335. Its
open issue #167 reports that the 2334 participant context menu in a call is
taller than the viewport and cannot be scrolled or flipped, so a build move
would not be a menu fix. The 2233 menu does scroll but shows this jitter.

## Next test

1. Restart when no call is active so package 41 is loaded.
2. Right-click the menus that used to shake and watch for the scroll bar.
3. If it remains, toggle the live settings one at a time and retest:
   `discord-phoenix-quiet set systemFont off`,
   `discord-phoenix-quiet set declutter.promoRows off`,
   `discord-phoenix-quiet set declutter.composerButtons off`.
4. If a toggle stops it, the hook can be narrowed for that surface.

## Limits

- No screenshot or menu text was captured; the evidence is mapping sizes,
  warning counts and source strings.
- The shake may be entirely upstream. Package 41 removes the page-fault churn
  from the picture, which is the only safe change this pass.
- The VM/trims and menu behavior need one restart to verify; the live client
  kept its old loader.

## Package 42 — visible scrollbar default

The clarified symptom is not a layout shake: the menu scrollbar sometimes
fails to appear and only shows over hover, while other openings start with it
visible. The stylesheet hides the thumb and track
(`::-webkit-scrollbar-thumb,::-webkit-scrollbar-track{visibility:hidden}`) and
shows them under `:hover`; the fallback path does the same with
`scrollbar-color:transparent transparent`.

The loader now rewrites those defaults in the mapped stylesheet at start:
`visibility:hidden` becomes `visibility: unset` in the two WebKit rules, and
the three transparent fallback declarations become `scrollbar-color:auto`
padded to the same length. The patch is same-length, so no CSS offsets move.
A simulated pass on a copy found 2 WebKit and 3 color replacements and no
remaining hidden/transparent scrollbar rules. The loader logs
`ui: scrollbar visibility defaults patched (2 webkit, 3 color)`.
`SLEEPY_NO_SCROLLBAR_PATCH=1` keeps the stock stylesheet.

The running client keeps package 41 until the next launch; verify the menu on
the first start with package 42.

## Package 44 — scrollbar fixed

The package 42 patch changed `visibility:hidden` to `visibility: unset`.
`visibility` is inherited, so `unset` inherits the container's hidden state
and the scrollbar still waited for `:hover`. Package 44 writes `visibl`, which
is not a CSS visibility value; the parser drops the declaration and the
scrollbar keeps its default visible state. The fallback
`scrollbar-color` still becomes `auto`.

The user confirmed the menu scrollbar after the 17:33 restart. The loader
logs `ui: scrollbar visibility defaults patched (2 webkit, 3 color)`. There
is no diagnostic switch to set.
