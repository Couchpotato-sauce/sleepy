# Desktop loader internals

> Current reference. The shipped target is the current desktop target in `discord/desktop/target.conf`
> only; older desktop builds are not supported. See the
> [desktop target note](../../../../discord/reference/desktop-target-2026-12-18.md)
> for current offsets, the `34:desktop:936610ddf13cbba9…` seed key and
> `locs::VERSION` 35. The 2498 and 2383 sections stay as porting history.

## GPUI layout and builders (2498)

`sigscan check` is the ground truth. Verified 2498 `StyleRefinement` offsets
(0x280 bytes; the same values 2383 used):

```text
text.font_size    0x38
text.font_family  0x60 (96)
text.line_height  0x58
text.color        0x88
display           0x277
```

- **`Div::id`**: two `&str` monomorphizations share the 20-byte prologue (`41 57 41 56 53 48 83 EC 30 48 89 F3 49 89 FE C6 44 24 08 02`) plus the `ElementId` monomorphization used by the Guild Powerups **Boost Goal** card. Reads id before moving and sets `display = 3` (`Display::None`) on `Div::style_mut()`; it never promotes to the ancestor.
- **`SharedString`**: 24 bytes (`tag: u8, pad: [u8; 7], ptr: *const u8, len: usize`). Only write `tag 0x18` (`Static`, leaked once at startup). Never construct `tag 0x19` (`Arc<str>`) from the loader.
- **Two-string label helper**: `0x1173_618b` on the desktop target (452 bytes, `TextBlock::new`), tied to its stock caller GOT slot at `0x1b59_4960`. The older `0xa4a073c` address is a title-plus-child-`Div` helper and must not be hooked or called as a text block. Hides "Not Staff" and exact boost labels.
- **`TextSystem::resolve_font`**: found from the `failed to resolve font` literal, whose one code reference is the cold panic shim; the shim's callers are `resolve_font`. The entry is found from the same literal and prologue on each build. The entry hook rewrites `Font.family` when it starts with `gg sans` (except `gg sans mono`) or `ABC Ginto`, before GPUI's caches, so every run of an embed title shares one family. The `Div` and `TextBlock` styles stay stock.
- **GPUI builders**: `gpui()` returns the verified desktop target addresses after checking each function bounds and entry bytes. `Div::new` is `0x1674_9d00` (364 bytes), `Div::flex` `0x1678_ea80`, `Div::flex_col` `0x1678_eda0`, `Div::style_mut` `0x1676_eae0`, `Div::child` `0x165e_f930`, `Div::into_any_element` `0x1678_ef30`, `TextBlock::new` `0x1173_618b` (452 bytes, GOT slot `0x1b59_4960`), `Switch::new` `0x1282_2f1a` (400 bytes), `Switch::into_div` `0x0afe_ed21` (210 bytes), `alloc_or_oom` `0x0fb9_1855` (95 bytes), caller Location `lea` `0x0aff_b868` / `0x1ab7_0430`, and `Div::new` call `0x0aff_b874`; the style and `Switch` layouts are read from `Div::new`, `Switch::new` and `Switch::into_div`. `div_push_any` and `str_into_any` are diagnostic-only and left empty.
  - `div_push_any`: matches the direct `call rel32` whose last write to `arg0` is `lea arg0, [parent + disp]` with positive signed `disp8` (2498 opens `div_child_div` with `memcpy`).
  - `str_into_any`: sibling search around `div_child_div` sorted by distance (seed-independent), skipping unreachable sites and clamped to the containing segment.
- **Validation bounds**: the `settings_section` cache validator uses the 2498 in-place `cmp byte ptr [r15 + disp32], imm8`. `gpui_style` rejects `Div::new` stores past the 0x100-byte runtime buffer. `style_ok` and `gpui_ok` validate only runtime-read fields; HTTP locator does not require `send_slots`.
- **Exact-build the desktop target patches**: the twelve server-tag no-badge branches, store-persist debounce/SQLite immediates (`0x17cb_8d90`/`0x17cb_9158`/`0x1880_3210`), `build_expiry` entry check and UI recipes check the desktop target build ID (`2f27bd7b…`) and opcode bytes; older desktop recipes are removed.

## Custom x86 formatter (`crates/hook/src/x86.rs`)

- Replaced iced-x86 `IntelFormatter` and its `intel` feature (saved 107,280 bytes; formatter is 7,392 bytes; `x86::register_name` replaced `{register:?}`).
- Safe Rust, bounded output (max 5 operands, fixed tables, numeric fallback).
- Formats negative displacements as `[rbp-10h]` (not `[rbp+-10h]`), treats `rep ret` and `ret imm16` as returns, and `same_shape` strips `lock`, `rep`, `repne` prefixes.

## Hardening, startup and memory

- **Voice UI patches**: `channel_fix.rs` settles participant row heights through the inactive snapshot and immediate visibility paths (`0x0eec_853c`, `0x0eec_92ab`, `0x0d9d_6094`) and restores shared scrollbars/layout callbacks; `mute_scroll.rs` guards pointer reveals (`gate 0x1501_f9ee`, activate `0x14f5_40d7`, hover `0x14f5_45c8`), skips the no-target setter (`0x1502_02e7`, `eb 20` -> `eb 36`) and redirects the host attach (`0x14e1_65a5`) for check items such as **Mute**; both check the exact desktop target FDE bounds, anchors, relocated pointers and stock bytes in `ui_patch.rs` on every start.
- **Seed & prepare**: the current seed is `35:desktop:66e88c38f9c81158:462960816:15064391166675235997` (`locs::VERSION` 35) and reuses all 19 entries in 3.4–3.7 ms after a 1.08 s cold scan. `seed_path` uses `dladdr` (checks return, non-null `dli_fname`, `CStr::to_str`). `Pattern::matches_at` checks prologues without allocating.
- **Memory & cleanup**: `release_call_index`, a post-READY trim and a rate-limited periodic trim; no trim thread, no `MADV_PAGEOUT`, no `MADV_DONTNEED` over live file mappings. `SegmentBytes` stores live addresses only; trampolines map RW, seal RX, and free on failure.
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
| System font not applied | `system font: <family>, resolve_font @ …` logged; `sigscan check` reports `ok resolve font`; `systemFont` true |
| Pending count visible | `pending counts` locator wrong; check switches |
| Child misses log suppression | Interposers only claim `discord-phoenix`; children pass through by design |
| Crash on start | Remove loader and bisect last hook; never ship a guessed offset |
