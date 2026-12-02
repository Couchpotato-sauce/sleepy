# Desktop Phoenix 0.1.0.2334 — newer build check

## Is there a newer build?

Yes. Sunbird's registry at `origin/main` (`40f98f5`) lists desktop Linux
**`0.1.0.2334`**; the installed package is still **2233**
(`0.1.0-dev.20261123215338.gcc530fb`). The public Sunbird page links:

- `https://dl.redeem.saarland/desktop/gbd95647/linux-x64.AppImage`
- 395,839,992 bytes; SHA-256
  `8c4cb5773e34e8d5c5116d8e821ccc51e6c1978636704f2143600636142b059c`
  (matches the value on the page).
- `X-AppImage-Version=0.1.0.2334`; the SquashFS was created 2026-11-26
  18:02:24.
- The image is kept at `discord/build/desktop-2334/` for a later porting pass.
  It is third-party mirror data; it was not executed.

The Windows registry entry is `0.1.0.2229`; this host only uses the Linux
build.

## Locator check

`sigscan check` against the extracted 2334 binary finds 21 locators and misses
six. The 2233 baseline has every locator `ok`.

| Locator | 2233 | 2334 |
| --- | --- | --- |
| host allocator | ok | **miss** |
| wayland frame | ok | **miss** |
| settings label | ok | **miss** |
| message body | ok | **miss** |
| message context menu | ok | **miss** |
| native text fields | ok | **miss** |
| gateway, HTTP, access gate | ok | ok |
| settings layer, visibility, section | ok | ok |
| GPUI builders and style | ok | ok |
| message row, optimistic delete | ok | ok |
| media fetch, emoji check, stream quality | ok | ok |
| va scaler, pending counts, relationship counts | ok | ok |
| message json | ok | ok |

The GPUI switch layout also changed: `SwitchLayout.size` is 258 on 2334
(248 on 2233), `on_change` is `0x240` (was `0x230`), and the settings section
offset is page `+0x628` (was `+0x61f`). Those values are found, but any write
the loader makes into the switch layout must be re-verified before a move.

## Decision

Keep the shipping loader on 2233 for now. 2334 needs six locators re-derived
and the switch-layout write re-tested; that is a separate desktop pass, not a
drop-in AppImage swap. The memory/VRAM work in
[`desktop-memory-2026-11-28.md`](desktop-memory-2026-11-28.md) is measured
against the running 2233 client.

The 2334 media engine embeds the same `H.265 keyframe refused` and `Generic
frame has no GoP` strings and has no H.265 parameter-set tracker, so it does
not fix the camera freezes described in
[`desktop-camera-2026-11-28.md`](desktop-camera-2026-11-28.md).

## Re-check at 17:00

Sunbird's `web/discord.json` on `main` (`06bfa87cc1fa`) still lists Linux
`0.1.0.2334`; the registry file last changed at 01:41 CET. There is no build
newer than 2334. The open Sunbird issue #167 reports that the **2334**
participant context menu in a call is taller than the viewport and cannot be
scrolled or flipped, so moving up would not fix the menu problems in this
pass.

## Re-check 2026-12-01

Upstream `main` was fetched fresh on 2026-12-01 and is `1bd40df`
(`release: 0.6.0`). Its `web/discord.json` still lists desktop Linux
**`0.1.0.2334`** and Windows `0.1.0.2229`; the last change to that file was
`673e59a` on 2026-11-30 and only moved Android to `358200`.

The public page at `sunbird.tools` still links
`https://dl.redeem.saarland/desktop/gbd95647/linux-x64.AppImage`. A `HEAD`
request reports 395,839,992 bytes and `Last-Modified` 2026-11-27 00:12:51 GMT,
the same size recorded for the 2334 image above. There is no newer Linux
build to port.
