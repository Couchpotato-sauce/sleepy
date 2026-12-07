# Desktop scrolling audit, December 6, 2026

## Scope and method

Read-only review of the loader style, hide, gateway, HTTP and store paths plus
the historical scroll notes. The free Flint 1.1 retry returned a report; its
ranked hypotheses are folded in below. `claude-codex` agreed no code fix is
justified without a same-build A/B frame trace. No file or running client was
changed.

## What the loader can affect

- `Div::id` and `TextBlock::new` write only `display: none` and the
  `font_family` on the style returned by the client's own constructor. The
  writes happen before the row is laid out; there is no wheel, scroll, height
  or overflow write after layout.
- The gateway sorts each guild's channel array by `(position, id)` on
  snapshots and forces `channel_hoisting` off. That changes the order when a
  snapshot arrives, not while the list is being scrolled.
- The store-persist coalescing moves the dirty debounce to 120 s and enlarges
  the SQLite cache. A very large backlog still flushes immediately; a flush
  can run on the store thread while the UI scrolls.
- The HTTP filter blocks media, promo and analytics requests. A blocked image
  or embed can leave a placeholder whose height changes when it resolves,
  which is a Discord-side layout effect.
- The old scrollbar CSS patch is gone; the 2498 binary has no
  `::-webkit-scrollbar` or `scrollbar-color: transparent` rule for it.

## Ranked hypotheses

1. **Default loader hide and font mutations (Flint H1; content-height change,
   not a measured regression).** `systemFont` defaults on and the declutter
   switches hide rows, tags and cosmetic layers; a false positive or a font
   metric change can change row heights. Toggle one key at a time:
   `systemFont`, `declutter.profileDecorations`, `declutter.promoRows`,
   `declutter.serverBoost`, `declutter.serverShop`, `declutter.staff_tag`,
   `hide_counts.friend_requests`, `hide_counts.message_requests`. These are
   intended defaults, not a bug by themselves.
2. **Gateway channel-array sort (Flint H2; medium-high).** A snapshot with a
   reordered `channels` array is rewritten to `(position, id)` order, so the
   list can jump on a snapshot. It matches server position semantics; the
   flat `sortGuildChannels` quiet.json key (now default off) turns the rewrite
   back on for a test.
3. **Store-persist flush (Flint H3; medium).** A coalesced flush can run on
   the store thread while scrolling. Start with
   `SLEEPY_NO_STORE_COALESCE=1`; `SLEEPY_STORE_PERSIST_SECS=1` is the other
   safe test.
4. **HTTP/CDN drops and placeholders (Flint H4; medium).** Blocked media,
   promo and cosmetic paths can change a placeholder's height when the layout
   would have resolved it. Toggle the owning `declutter` keys above.
5. **Broad prefix/substring hides (Flint H5; medium).** A false positive in
   `is_decoration`/`is_row`/`is_orb`/staff prefixes removes a visible row. If
   one is found, narrow that list; do not add a catch-all setting.
6. **Discord GPUI list, GC or hosted-menu scrollbar (Flint H6; client-side).**
   The loader has no scrollbar CSS patch and no locator for the hosted menu
   scrollbar. This is the remaining client-side bucket.
7. **Gateway parse/AVX-512 cost (Flint H7/H8; low).** Per-event parsing is a
   CPU cost, not a layout or scroll write.

## Diagnostics

Confirmed on the live client: with `"sortGuildChannels": false` the channel
list no longer jumps to the bottom. The gateway channel-array sort was the
cause. The key now defaults off in loader `b9deb55e…` (1,197,472 bytes); the
running client still maps `4bf40679…` with the live key false. The
`channel_hoisting` override and the experiment strip stay active either way.

Run the client with `SLEEPY_PROFILE=1` and `SLEEPY_LOG_PATH` to a writable
file, reproduce the scroll, and compare the prepare/store timestamps. Try
`SLEEPY_NO_STORE_COALESCE=1`, then toggle one quiet.json key at a time. An A/B
run with the loader disabled and the same quiet.json is the cleanest way to
separate loader effects from the client's renderer. Do not add `MADV_DONTNEED`,
a trim thread or a scroll hook until a trace shows a loader-side stall.

## Verdict

The channel-array sort was the bottom-jump cause; it is off by default now.
The remaining loader-side levers are the store flush and the default hide/font
mutations, and the hosted-menu scrollbar remains Discord-side. With the sort
disabled, a joined voice channel still moves to the top, so that pin is a
separate native path; see the
[sidebar note](desktop-sidebar-hoist-2026-12-06.md).

`claude-codex` confirmed 100825 uses the native `ChannelListRetained` virtual
list. The offset setter is `0x12c4bcd0`, the direct reveal `0xd610841`, the
scheduled reveal `0xd638f0f`, and the live scrollbar handle site `0xd63022d`;
the prepaint tail/clamp/anchor writers are also mapped. No static path proves
which writer produced the jump, and no safe patch was established. The exact
viewport probes and pass/fail rules are in the
[100825 hoist and scroll note](desktop-100825-hoist-2026-12-06.md). The
checked-in [trace](../desktop/trace/pin_trace.gdb) passes offline on 100825
for both groups and rejects 2498.

**Unresolved, December 7:** the jump is not explained by the Active Now
section. The loader sets `ACTIVE_CHANNELS_REMOVED` (`hideActiveNow`), so the
section is not built, yet the bottom jump remains. The 100825 partition at
`0x1591229c` only filters descriptors and cannot reorder rows. No verified
scroll writer or safe patch was found before the AGY and codex quotas ran out.
The trace remains available for a viewport-only regression.
