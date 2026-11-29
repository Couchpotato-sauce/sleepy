# Desktop loader internals

## GPUI on 2233 and 2334

`sigscan check` prints the live fields; the values below are the verified
2233/2334 layout and must be treated as build-specific:

```text
StyleRefinement bytes: 280
text.font_size        0x38
text.line_height      0x58
text.font_family      0x3c  (60)
text.color            0x88
display               0x277
```

`Div::id` has two monomorphizations sharing this 20-byte entry:

```text
41 57 41 56 53 48 83 EC 30 48 89 F3 49 89 FE C6 44 24 08 02
```

`divhide.rs` hooks both and forwards to the original trampoline. It reads the
id before the original moves it, classifies it, calls the original, then writes
the returned `Div`'s `StyleRefinement`.

`Div::style_mut` returns a pointer to the boxed refinement. The hook writes
`display = 3` (`Display::None`) for promo rows and `font_family` for the system
font. Do not promote a match to an ancestor.

### SharedString

GPUI's `SharedString` is 24 bytes:

```text
tag: u8, pad: [u8; 7], ptr: *const u8, len: usize
```

`tag 0x18` is `Static(&'static str)` and never allocates or drops. The loader
leaks one family string once at startup and writes that struct into
`text.font_family`. `tag 0x19` is an `Arc<str>` and must be dropped by Discord;
do not create one from the loader.

## TextBlock

`TextBlock::new` returns a `Div`. The hook matches the "Not Staff" title or
subtitle and sets `display = 3`; independently, it writes `font_family` on
every returned block when `systemFont` is on. The TextBlock prologue is 22
bytes and is checked before hooking.

## Promo and boost/shop matchers

`divhide.rs` classifies ids by prefixes:

- sidebar rows: `dm-nitro-row`, `dm-shop-row`, `dm-quests`,
  `dm-family-center`;
- upsell families: `dm-nitro`, `dm-orbs`, `dm-wishlist`, `dm-premium`,
  `dm-store`, `nitro-upsell`, `premium-`, `promo-`, `upsell-`, `trial-`,
  `bundle-`, `gift-promo`, `server-tag-upsell`, `profile-upsell`,
  `guild-profile-cta`, `collectibles-shop`, `storefront-`, `plan-select`,
  `orbs-`, `quest-home`;
- boost: `guild-powerups`, `guild-boosting`, `boost-goal-menu`,
  `applied-boosts`, `gb-applied-`, `tab-boost`,
  `premium_guild_subscriptions_sidebar_item`, `guild.action:server_boosts`,
  `bm-`;
- shop: `guild-shop`, `server-shop`, `game-server-shop`, `tab-shop`,
  `guild.action:server_shop`, `guild.action:guild_shop`;
- composer: `gift-button`, `gift-box`, `gift-icon`, `voice-message-send`,
  `composer-voice-message`, plus any id containing `gift`.

These are id prefixes, not display labels. A new family needs an observed id
from `SLEEPY_LOG_DIV_IDS=1`, not a guess.

## Startup and memory

- Gateway: known event names are dispatched without JSON parsing when the
  payload cannot contain a declutter field; message create/update are filtered
  in place without cloning three times.
- The loader returns the locator index and free allocator pages once after the
  startup scans. There is no trim thread, no `MADV_PAGEOUT`, and no
  `MADV_DONTNEED` over the client's live mappings; Linux owns page reclaim and
  swap. The earlier passes could discard a private page whose accounting did
  not prove it clean, and their refaults made the UI stutter. See
  `discord/reference/desktop-safety-2026-11-29.md`.
- `SegmentBytes` keeps only an address and length for a live module, so a scan
  creates a short view instead of a slice that outlives a patch. Trampolines
  are mapped read-write, sealed read-execute, and freed when the entry patch
  fails.
- The launcher sets `RUST_LOG` to error for the video, frame, Go Live, DAVE,
  H.265 decoder (`cros_codecs`) and `libdiscord_voice` targets, and keeps
  jitter at warn so camera keyframe freezes stay visible. That filter governs
  the journal; the media engine's per-app file sink ignores it, so the loader
  redirects every open under `discord-phoenix/logs/` to `/dev/null`.
- `Image::loaded` stores live segment views as addresses; the exported
  interposers act only in the claimed client process, so children that inherit
  `LD_PRELOAD` pass through.
- Historical in-call memory numbers are in
  `discord/reference/desktop-memory-2026-11-27.md`.

## Startup cost

The loader scans the 443 MiB client binary once in `prepare`, then installs the
locator-backed hooks before Discord's threads start; `sigscan check` covers
25 of them. On this host the check takes about 2.6 s. `release_call_index`
drops the signature index after install; the native loader has no plugin
lookups that need it. Do not add a second scanner, a plugin catalog or a
JavaScript runtime to the startup path. `sigscan check` is the ground truth
for every locator; a miss leaves that feature off.

## Config

`config::get()` caches by mtime, so live edits are picked up without a restart.
`set_bool` preserves every other key and rejects a non-boolean field. The
settings page calls it; the CLI (`quietctl.py`) writes the same file.

Top-level keys: `clearUrls`, `silentTyping`, `experiments`, `systemFont`.
Sections: `declutter`, `notrack`, `fixEmbeds`, `extras`, `fakenitro`,
`hideCounts`.

## Failure modes

| Symptom | Check |
| --- | --- |
| `div rows: ... not found` | the `Div::id` prologue changed; re-derive, do not guess |
| `gpui settings layout style` miss | the Settings page locators are wrong; leave the tab out |
| system font not applied | `font::install` logged the family; `sigscan` shows `font_family: 3c`; `systemFont` is true |
| pending count visible | `pending counts` locator wrong; check the switches |
| memory stays high | Linux reclaims file cache and swap under pressure; check a fresh process's PSS rather than expecting a forced trim |
| a child process misses log suppression | interposers act only in the process named `discord-phoenix`; children pass through by design |
| Discord crashes on start | remove the loader and bisect the last hook; never ship a guessed offset |
