# Desktop loader internals

> Historical reference. The shipped target is Phoenix 2.0.101081; see the
> [101081 port note](../../../../discord/reference/desktop-101081-port-2026-12-09.md)
> for current offsets, the `24:101081:…` seed key and `locs::VERSION` 24.
> The 2498 and 2383 sections stay as porting history.

## GPUI layout and builders (2498)

`sigscan check` is the ground truth. Verified 2498 `StyleRefinement` offsets
(280 bytes; the same values 2383 used):

```text
text.font_size    0x38
text.font_family  0x3c (60)
text.line_height  0x58
text.color        0x88
display           0x277
```

- **`Div::id`**: two `&str` monomorphizations share the 20-byte prologue (`41 57 41 56 53 48 83 EC 30 48 89 F3 49 89 FE C6 44 24 08 02`) plus the `ElementId` monomorphization used by the Guild Powerups **Boost Goal** card. Reads id before moving and sets `display = 3` (`Display::None`) on `Div::style_mut()`; it never promotes to the ancestor.
- **`SharedString`**: 24 bytes (`tag: u8, pad: [u8; 7], ptr: *const u8, len: usize`). Only write `tag 0x18` (`Static`, leaked once at startup). Never construct `tag 0x19` (`Arc<str>`) from the loader.
- **`TextBlock::new`**: 22-byte prologue checked before hooking. Hides "Not Staff" and exact boost labels.
- **`TextSystem::resolve_font`**: found from the `failed to resolve font` literal, whose one code reference is the cold panic shim; the shim's callers are `resolve_font`. On 101081 it starts at `0x13de32f0` with the prologue `55 41 57 41 56 41 55 41 54 53 48 83 EC 58`. The entry hook rewrites `Font.family` when it starts with `gg sans` (except `gg sans mono`) or `ABC Ginto`, before GPUI's caches, so every run of an embed title shares one family. The `Div` and `TextBlock` styles stay stock.
- **GPUI builder searches**: `gpui()` finds `div_new` by scanning backward from the `set-devmodeDeveloper Mode` anchor for a preceding `lea` whose target is a GPUI `Location` static, then reads `div_new`, `div_flex` and `div_flex_col` from that call. `div_push_any` and `str_into_any` are computed only in `sigscan`, never at runtime.
  - `div_push_any`: matches the direct `call rel32` whose last write to `arg0` is `lea arg0, [parent + disp]` with positive signed `disp8` (2498 opens `div_child_div` with `memcpy`).
  - `str_into_any`: sibling search around `div_child_div` sorted by distance (seed-independent), skipping unreachable sites and clamped to the containing segment.
- **Validation bounds**: the `settings_section` cache validator uses the 2498 in-place `cmp byte ptr [r15 + disp32], imm8`. `gpui_style` rejects `Div::new` stores past the 0x100-byte runtime buffer. `style_ok` and `gpui_ok` validate only runtime-read fields; HTTP locator does not require `send_slots`.
- **Exact-build 2498 patches**: the five server-tag no-badge branches, the store-persist debounce/SQLite immediates and the `build_expiry` entry check the 2498 build ID (`d4213d3f…`) and opcode bytes. The 2334 boost/goal, heartbeat, prefs and reaction-image patches are gone; the diagnostic optimistic-delete locator is gone too.

## Custom x86 formatter (`crates/hook/src/x86.rs`)

- Replaced iced-x86 `IntelFormatter` and its `intel` feature (saved 107,280 bytes; formatter is 7,392 bytes; `x86::register_name` replaced `{register:?}`).
- Safe Rust, bounded output (max 5 operands, fixed tables, numeric fallback).
- Formats negative displacements as `[rbp-10h]` (not `[rbp+-10h]`), treats `rep ret` and `ret imm16` as returns, and `same_shape` strips `lock`, `rep`, `repne` prefixes.

## Hardening, startup and memory

- **No dead scrollbar patch**: the old Electron-era selectors are absent; removing the patch eliminated cold-start full-image scans.
- **Seed & prepare (2498 era)**: the 2498 seed used a `21:2498:…` key (`locs::VERSION` 21). The current 101081 seed is `24:101081:c747c90653c26e72:…` (`locs::VERSION` 24) and reuses all 17 entries in 4.16–4.79 ms. `seed_path` uses `dladdr` (checks return, non-null `dli_fname`, `CStr::to_str`). `Pattern::matches_at` checks prologues without allocating.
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
| System font not applied | `font: <family>, resolve_font @ …` logged; `sigscan check` reports `ok resolve font`; `systemFont` true |
| Pending count visible | `pending counts` locator wrong; check switches |
| Child misses log suppression | Interposers only claim `discord-phoenix`; children pass through by design |
| Crash on start | Remove loader and bisect last hook; never ship a guessed offset |
