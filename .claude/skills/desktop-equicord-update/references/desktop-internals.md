# Desktop loader internals

## GPUI layout and builders (2334 vs 2383)

`sigscan check` is the ground truth. Verified 2334 `StyleRefinement` offsets (280 bytes):

```text
text.font_size    0x38
text.font_family  0x3c (60)
text.line_height  0x58
text.color        0x88
display           0x277
```

- **`Div::id`**: two `&str` monomorphizations share the 20-byte prologue (`41 57 41 56 53 48 83 EC 30 48 89 F3 49 89 FE C6 44 24 08 02`) plus the `ElementId` monomorphization used by the Guild Powerups **Boost Goal** card. Reads id before moving, sets `display = 3` (`Display::None`) on `Div::style_mut()` (never promotes to ancestor), or writes `font_family`.
- **`SharedString`**: 24 bytes (`tag: u8, pad: [u8; 7], ptr: *const u8, len: usize`). Only write `tag 0x18` (`Static`, leaked once at startup). Never construct `tag 0x19` (`Arc<str>`) from the loader.
- **`TextBlock::new`**: 22-byte prologue checked before hooking. Hides "Not Staff" and exact boost labels; writes `font_family` when `systemFont` is on. Emoji host-font exemption is gated by `is_2334()` (ELF build ID): 2334 keeps host font on color-emoji labels; 2383+ applies system font so glyph behavior can be re-evaluated.
- **2383 GPUI builder searches (`sigscan`-only)**: `div_push_any` and `str_into_any` are computed only in `sigscan`, never at runtime.
  - `div_push_any`: matches the direct `call rel32` whose last write to `arg0` is `lea arg0, [parent + disp]` with positive signed `disp8` (2383 opens `div_child_div` with `memcpy`); old fixed call-position fallback applies only when `is_2334()`.
  - `str_into_any`: sibling search around `div_child_div` sorted by distance (seed-independent), skipping unreachable sites and clamped to the containing segment.
- **Validation bounds**: `settings_section` cache validator accepts both 2334 `mov bl, [r15 + disp32]` and 2383 in-place `cmp byte ptr [r15 + disp32], imm8`. `gpui_style` rejects `Div::new` stores past the 0x100-byte runtime buffer. `style_ok` and `gpui_ok` validate only runtime-read fields; HTTP locator does not require `send_slots`.
- **Exact-build 2334 patches**: server-tag row/DM no-badge branches, `GuildBoostGoal` selector, heartbeat saver, reaction menu selector and `build_expiry` entry check `is_2334()` and skip safely on 2383 until re-derived from a 2383 binary.

## Custom x86 formatter (`crates/hook/src/x86.rs`)

- Replaced iced-x86 `IntelFormatter` and its `intel` feature (saved 107,280 bytes; formatter is 7,392 bytes; `x86::register_name` replaced `{register:?}`).
- Safe Rust, bounded output (max 5 operands, fixed tables, numeric fallback).
- Formats negative displacements as `[rbp-10h]` (not `[rbp+-10h]`), treats `rep ret` and `ret imm16` as returns, and `same_shape` strips `lock`, `rep`, `repne` prefixes.

## Hardening, startup and memory

- **No dead scrollbar patch**: 2334 lacks `::-webkit-scrollbar` / `scrollbar-color:transparent`; removing it eliminated cold-start full-image scans.
- **Seed & prepare**: 26 seed results (key `18:77bd0482…`, 22,884 bytes), 31 cached locators reused on warm path (~4.2 ms). `seed_path` uses `dladdr` (checks return, non-null `dli_fname`, `CStr::to_str`). `Pattern::matches_at` checks prologues without allocating.
- **Memory & cleanup**: `release_call_index` and one-shot allocator page return only; no trim thread, no `MADV_PAGEOUT`, no `MADV_DONTNEED` over live file mappings. `SegmentBytes` stores live addresses only; trampolines map RW, seal RX, and free on failure.
- **HTTP & filter safety**:
  - `clean_path` lowercases percent-decoded paths (`/Track`, `/%54rack` -> `/track`), folds empty segments and trailing host dots; `track`/`science` are anchored (routes like `/invites/soundtrack` pass); `/powerups` blocked even under `/channels/`.
  - Oversized tracking requests are dropped/replaced from path; `notrack.rs` drops science requests before body parsing when badge tracking is off.
  - 256-entry in-flight response table evicts the oldest record when full (never fails open).
  - `clean_links` and `fix_embeds` return `None` when unchanged; `may_have_declutter` uses a single-pass first-byte table.
- **Process & file safety**:
  - `crash::install` resolves `posix_spawnp` and `execvp` into atomics in every constructor before `claim` (children never call `dlsym` inside an interposer).
  - Interposers act only in the claimed `discord-phoenix` process; font helper runs with `LD_PRELOAD` stripped.
  - `private_dir` uses `fchmod` on `O_DIRECTORY | O_NOFOLLOW`; settings checks use `symlink_metadata`; launcher checks helper file/dir with `-maxdepth 0`; `logfile` leaves `O_TMPFILE` alone.

## Promo and boost/shop prefixes (`divhide.rs`)

Add new prefixes only from observed `SLEEPY_LOG_DIV_IDS=1` output, never by guessing display text:
- Sidebar rows: `dm-nitro-row`, `dm-shop-row`, `dm-quests`, `dm-family-center`
- Upsells: `dm-nitro`, `dm-orbs`, `dm-wishlist`, `dm-premium`, `dm-store`, `nitro-upsell`, `premium-`, `promo-`, `upsell-`, `trial-`, `bundle-`, `gift-promo`, `server-tag-upsell`, `profile-upsell`, `guild-profile-cta`, `collectibles-shop`, `storefront-`, `plan-select`, `orbs-`, `quest-home`
- Boost: `guild-powerups`, `guild-boosting`, `boost-goal-menu`, `applied-boosts`, `gb-applied-`, `tab-boost`, `premium_guild_subscriptions_sidebar_item`, `guild.action:server_boosts`, `bm-`
- Shop: `guild-shop`, `server-shop`, `game-server-shop`, `tab-shop`, `guild.action:server_shop`, `guild.action:guild_shop`
- Composer: `gift-button`, `gift-box`, `gift-icon`, `voice-message-send`, `composer-voice-message`, or id containing `gift`

## Failure modes

| Symptom | Check |
| --- | --- |
| `div rows: ... not found` | `Div::id` prologue changed; re-derive, do not guess |
| `gpui settings layout style` miss | Settings page locators wrong or `Div::new` exceeds `0x100` bytes; leave tab out |
| System font not applied | `font::install` logged family; `sigscan` shows `font_family: 3c`; `systemFont` true |
| Pending count visible | `pending counts` locator wrong; check switches |
| Child misses log suppression | Interposers only claim `discord-phoenix`; children pass through by design |
| Crash on start | Remove loader and bisect last hook; never ship a guessed offset |
