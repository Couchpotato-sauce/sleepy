# Sunbird 0.6.7 — 2498 locators and leads for the 2383 gaps

Date: 2026-12-03. Status: research note from the final checkpoint; no code
change was made from it.

## What shipped

Sunbird v0.6.7 (`764e371`, published 12:21Z) merges:

- #412 `sigs: locate desktop build 2498` — 2498-era signatures are now in
  Sunbird main.
- #431 `runtime-mobile: find the static frame queue by shape on any name`
  (`7b0bd82`).
- #432 `sigs: decode the overlay thunk arguments and read the arm64 settings
  header state` (`28f838f`, `45cdd12`, `1a217db`).
- #426 `patcher: alias dropped plugin icons on ios too` (`051c374`).

The public manifest `https://update.sunbird.tools/discord.json` still lists
desktop `0.1.0.2383` for Linux, macOS and Windows and Android `358202`
(358.2 Alpha, verified with v0.6.3). Sunbird can locate 2498, but it does not
serve a 2498 build; Discord's own updater remains a staff tool.

## Leads for our five 2383 misses

Sunbird's `crates/sigs/src/locate/` modules mirror our `phoenix-sigs`
organization and now carry recipes for surfaces that are among our five known
misses:

| Sunbird commit | Module | Our gap it may cover |
| --- | --- | --- |
| `082b93a` take the Wayland frame from the Wayland window source | `locate.rs` (+1 module line) | Wayland frame |
| `c2a15b1` read the message menu builder through outlined stubs | `locate/chat.rs` | Message context menu |
| `9a4277b` count label keys against the text input placeholder builder | `locate/fields.rs` | Native text fields |
| `4e987fe` look further into the settings page-changed handler for the page read | `locate/settings.rs` | Settings label (possibly) |
| `2023ab8` size the svg leaf through an outlined push when no push boxes it | `locate/` | Message body (possibly) |
| `0ef2b7e` widen the optimistic delete sibling search when the unique callee is shared | `locate/settings.rs` | Robustness for our existing optimistic-delete locator |
| `ab582ed` look for the quick reaction builder below the chat state | `locate/reactions.rs` | Reaction-image fallback breadth |

Next step: read each Sunbird recipe against our `sigscan` 2383 matchers,
port the ones whose call-site shape matches, and rerun the 2383/2334 checks.
Any port must keep the existing exact-build guards and the multi-version
diagnostic behavior, and bump `locs::VERSION` if a loader-local scan changes.

## Evening update — 2498 becomes the target

At 21:14 CET the public manifest (`https://update.sunbird.tools/discord.json`)
and Sunbird `web/discord.json` pin all desktop platforms to **0.1.0.2498**.
The official development build is reachable without staff access:

`https://updates.discord.com/distributions/phoenix/manifests/latest?channel=development&platform=linux&arch=x64`

The manifest's `full.url` serves a brotli archive (`full.distro`); decompress
with `brotli -d full.distro -o discord-phoenix.tar` and extract the `files/`
tree. The staged 2498 build is `0.1.0-dev.20261202182935.gd033504`, build ID
`d4213d3f6d595e3b8798256a4025d5789dfa1351`, package SHA-256 `1c12ce8e…`,
binary SHA-256 `92f52aaf…`.

2498-specific lessons applied or queued:

- **Counts:** the relationship tally uses 5 words from 2498 (8 before) —
  Sunbird `crates/sigs/src/locate/counts.rs`.
- **Dismiss stack:** builds from 2498 no longer register the first entry —
  `locate/dismiss_stack.rs`.
- **Settings page:** read from the header's state argument — `1a217db`,
  `locate/settings.rs`.
- **Access gate:** 2498 reads the access flag through a disp32 offset and
  outlines the load; our locator now accepts
  `83 BF ?? ?? ?? ?? 03 75 ?? 50 E8 …` (call at match+10), resolving
  `client_access::enforced` at `0x1058f1c8`.
- **GPUI:** Sunbird finds `div_new` by scanning calls before the
  `set-devmodeDeveloper Mode` anchor and looking for a preceding `lea` whose
  target is a GPUI `Location` static (`gap_loads`/`location_at`), then reads
  `div_new`, `div_flex`, `div_flex_col` from that call. Our 2383 locator
  assumes the first call is `div_new`, which no longer holds on 2498.
- **Server tags:** Sunbird's `crates/runtime-desktop/src/badges.rs` strips
  badge URLs at the runtime layer; our loader still needs the five in-place
  no-badge branch writes for 2498.
- **Store persist:** the 2498 persist actor moved to `0x186b32f0`
  (timer `0x186b35d0`) and the SQLite options function to `0xac8b4d0`;
  the timer bytes and packed cache/autocheckpoint immediate are unchanged.
