# Sunbird and Gerrit review, December 9, 2026

## Sources

- Sunbird GitHub `origin/main` fetched from `3cfd9b5` to `14bc5ea` and tags
  `v0.7.1`, `v0.7.2` and `v0.8.0`.
- Sunbird Gerrit at `https://review.sunbird.tools/`, resolved and queried
  through Quad9 DoH (`https://dns.quad9.net/dns-query`) because the local
  resolver did not return it. Open and merged changes were read with `n=200`.

## Sunbird commits worth learning

- `c39b013` and `abd503e`: notify mounted GPUI views and route updates through
  a bounded, deduplicated entity queue instead of refreshing whole windows.
  This is the same failure mode that makes a channel list appear to vibrate
  when unrelated rows update. Our loader cannot use Sunbird's runtime, but the
  design confirms that targeted redraw is the right direction.
- `3e0b864`: size member row icons like the name, not the header.
- `14bc5ea`: offer Discord builds in Discord's own dialogs.
- `fa366df`: show always-super only on Nitro accounts.

## Gerrit changes worth learning

| Change | Subject | Relevance |
| --- | --- | --- |
| 1235 | `sigs: patch the inlined sidebar handle gate on x86` | Shows the one-byte immediate patch that forces a covered path without rewriting a branch. This is the technique to reuse for any inlined boolean gate. |
| 1227 | `sigs: read the inlined emoji check through outlined stubs` | A candidate to resolve our known `emoji check` miss, but its `Index`/`Step` locator framework is Sunbird-specific. |
| 1232 | `sigs: follow the message menu, channel menu and pane runner onto 100825` | A candidate for our `message context menu` miss; the channel-id offset now follows the cloned message. |
| 1234 | `runtime-desktop: rewrite READY at the frame so guild hydration sees it` | Explains why rewriting only the registry payload can mismatch the session's later frame reads. Our 101081 READY rewrite still works in the sandbox, but this is the trace to revisit if guild hydration regresses. |
| 1832 | `desktop: add middle-click autoscroll` | A GPUI scroll improvement, not the channel-list order issue. |
| 1850/1851 | `voice double-click` tweak/plugin | A voice-row click safety tweak, not the jitter cause. |
| 994 | `runtime: deduplicate native library teardown and lookups` | Confirms the value of deduplicating repeated helpers, but the loader already drops unused locator code by LTO. |
| 921 | `runtime-desktop: save the locators cache through the shared helper` | Same lesson as our cache path: create the directory before the first save. Our `locs::save` already does. |
| 1807 | `desktop: keep H265 hardware decode off on build 100825` | Video-only; not ported to 101081. |
| 1875 | `desktop: run element rules on linux x86-64` | Sunbird's element-rule engine, not applicable to the native loader. |
| 1869 | `desktop: skip a local() font face whose family did not register` | Theme-font fallback on Linux; confirms that a missing family must stay missing rather than stand in for another. Our system-font family comes from `fc-match`, so the case does not apply, but it is the reference if embed fonts regress. |
| 1873 | `desktop: read the element id tag on x86-64` | The `ElementId` tag must be the entry's first byte; the folder-id constructor supplies it on x86-64. Our `element_name` already requires tag 2 or 5 first and rejects unknown variants, so no change. |
| 1874 | `desktop: check style boxes in glibc's heap` | Confirms the style pointer from an element can be checked as a glibc block of `StyleRefinement` size. Not ported: the check needs a `process_vm_readv` per write, which is too costly on every `Div` id; our exact-build and style-offset checks stay. |
| 1756 | `cargo: link release builds with thin lto` | Thin LTO cut Sunbird's build time (154 s to 81 s) but made the loader larger (28.49 MB to 28.93 MB). The loader keeps fat LTO because size is the priority. |

## What was ported or used

- The ElementId twin-hook analysis used the same lesson as 1873/1789: 101081
  has more than one `Div::id(ElementId)` monomorphization, and the loader must
  hook both instead of assuming one. This restored the Server Boosts card
  hiding.
- The channel-list jitter was mitigated with the `voice-summary` and
  `voice-category-anchor` hides. The joined-channel forced-include was
  located in the 101081 producer and disabled with a two-byte NOP; live
  confirmation is pending the next restart.
- The style-default font hook was removed to match Sunbird's `Div` and
  `TextBlock`-only writes; embed text keeps its own family. The removal also
  shrinks the loader.
- The emoji-check and message-context-menu locator ports remain candidates;
  they need a dedicated port of Sunbird's outlined-stub walker to our
  `Image`/`sigscan` APIs and are not in this pass.

## Muse review

The Muse Wonder pass checked the same checkout and change dumps. It confirmed
that Sunbird's landed answer to voice pinning is the gateway
`force_channel_hoisting` rewrite, which our loader already runs; it could not
corroborate the earlier `c39b013`/`abd503e` entity-queue claim from the
snapshot, so that claim stays unconfirmed. It also confirmed that the locator
cache validation, private-file opens and fail-closed patch checks in our
loader already match Sunbird's standards. The new change rows above are its
main additions; no wholesale element-rules or native-command port is
justified.

## Scrolling

The report that Discord fixed the channel-list scrolling itself matches the
101081 observation: the bottom jump is no longer reproduced. `sortGuildChannels`
stays default off. The remaining movement is the voice-row summary resize,
addressed by `declutter.voiceSummary`.
