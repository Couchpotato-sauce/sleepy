# Desktop loader internals

> Current reference for the generic desktop target only. Derive the
> upstream version, build ID, and binary size from
> `discord/desktop/target.conf`; derive the seed format from
> `locs::VERSION` and `phoenix_sigs::SOURCE` in source. Treat every
> address and baseline below as tied to that target build: re-verify
> with `sigscan check` and `check-fixture.sh` on each bump, and update
> this file in the same change. See the
> [desktop target note](../../../../discord/reference/desktop-target-2026-12-18.md).

## Current baseline (re-measure on every bump)

Verify with `ls -l` and `sha256sum` on the shipped artifacts; update
this section whenever `target.conf`, the loader, or the seed changes.

- Stripped `discord/desktop/native/libphoenix.so`: 884,712 bytes,
  SHA-256 `7782f26785587b74b7bdd3a02124c60b348f51c77acd5bb8f90269628936e6ef`.
- Packaged seed `discord/desktop/native/quiet-locators.json`:
  31,604 bytes, SHA-256 prefix `1555eda0`, 19 entries, key
  `35:desktop:66e88c38f9c81158:462960816:15064391166675235997`
  (`locs::VERSION` 35). A seeded start reuses all 19 entries
  (about 3.4–3.7 ms warm prepare; about 1.08 s cold scan).
- Release profile: all crates at `opt-level = "z"`; nightly
  `build-std` (`std,panic_unwind`, `panic-unwind` feature) when
  `rust-src` is present, else stable std or `SLEEPY_STABLE_BUILD=1`;
  lld `--icf=all -O2 -z pack-relative-relocs` when `ld.lld` exists
  (RELR needs glibc 2.36+). Cargo.lock holds 23 crates; `cargo audit`
  must report 0 vulnerabilities.
- Launcher passes `--in-window-popups` so right-click menus draw
  inside the main toplevel. COSMIC drops the Wayland connection when
  an exported `xdg_popup` surface is offered as a portal parent
  (`zxdg_exporter_v2`, `exported surface had an invalid role`).

## Test harness and fixture gate

`discord/desktop/source/check-upgrade.sh` is the full regression gate.
Run it as `./check-upgrade.sh ../../build/desktop/root/usr/bin/discord-phoenix`
from `discord/desktop/source/`. It runs, in order: release `sigscan`
build; `./check-fixture.sh`; `sleepy-quiet` unit tests; file-bench
real-binary tests (`SLEEPY_LOCATOR_BENCH` set to the extracted ELF,
`--features file-bench`); Clippy for `sleepy-quiet`, `phoenix-hook`,
and release `phoenix-sigs`/`sigscan` with `-D warnings`; the
`sleepy-quiet` desktop feature check; `phoenix-hook`/`phoenix-sigs`
release tests; `cargo audit --no-fetch`; and Python suites
`test_launcher.py`, `test_quietctl.py`, and `test_harness.py` (all
via `python3 -I -B`).

File-bench recipes parse the real ELF offline and assert each patch
site, stock bytes, drift rejection, and load-bias rebasing. Current
coverage includes `locs::bench::cache_round_trips_on_the_real_binary`,
the server-tag, UI-patch, server-menu, boost-goal, boost-badge, and
profile-divider recipes, and
`boost_header::tests::real_elf_verifies_boost_header_site_and_rejects_drift`,
which verifies the `0x11da_c85e` site and rejects single-byte drift
and a missing build ID. Add the same real-ELF assertion for any new
recipe; a pure in-memory unit test does not cover a locator.

`discord/desktop/tests/test_harness.py` requires every
`sleepy-quiet` module to have inline `#[test]` coverage or an
`EXTERNAL_EVIDENCE` mapping to the file-bench/fixture check that
covers it. Update that mapping in the same change as a new module.

`check-fixture.sh` reads `BUILD_ID` from `../target.conf`, rejects
any fixture whose ELF build ID differs, requires `ok` for `access
gate`, `build expiry`, `gateway registry`, `http responses`,
`http transport`, `host allocator`, `media fetch`, `message row`,
`pending counts`, `relationship counts`, `resolve font`,
`settings label`, `settings layer`, `settings section`,
`settings visibility`, `staff flag`, `store persist`,
`stream quality`, `va scaler`, `gpui builders`, and
`gpui settings layout`, requires the `server tags` line to list
Friends, Tag list detail, DM row, DM header tag, User tag record,
ClanTag render, Message badge, Message preview tag, Reply preview
tag, Reply tag resolve, Native message tag, and Native message tag
slot, and allows only the five known misses: `emoji check`,
`message body`, `message context menu`, `native text fields`,
`wayland frame`.

## GPUI layout and builders (desktop target)

`sigscan check` is the ground truth. Verified `StyleRefinement`
offsets (0x280 bytes):

```text
text.font_size    0x38
text.font_family  0x60 (96)
text.line_height  0x58
text.color        0x88
display           0x277
```

- **`Div::id`**: two `&str` monomorphizations share the 20-byte
  prologue (`41 57 41 56 53 48 83 EC 30 48 89 F3 49 89 FE C6 44 24 08 02`)
  plus the `ElementId` monomorphization. Read the id before moving
  and set `display = 3` (`Display::None`) on `Div::style_mut()`; never
  promote to the ancestor.
- **`SharedString`**: 24 bytes (`tag: u8, pad: [u8; 7], ptr: *const u8,
  len: usize`). Write only `tag 0x18` (`Static`, leaked once at
  startup). Never construct `tag 0x19` (`Arc<str>`) from the loader.
- **Two-string label helper**: `0x1173_618b` (`TextBlock::new`,
  452 bytes), tied to its stock caller GOT slot at `0x1b59_4960`.
  Hides "Not Staff" and exact boost labels. Do not hook the older
  title-plus-child-`Div` helper at `0xa4a073c` as a text block.
- **`TextSystem::resolve_font`**: locate from the
  `failed to resolve font` literal; its one code reference is the
  cold panic shim whose callers are `resolve_font`. Rewrite
  `Font.family` on entry when it starts with `gg sans` (except
  `gg sans mono`, which stays stock for code blocks) or `ABC Ginto`,
  before GPUI caches, so every embed run measures and paints alike.
  Leave heap-backed (`0x19`) families untouched. `Div` and
  `TextBlock` styles stay stock.
- **GPUI builders**: `gpui()` returns the verified desktop-target
  addresses after checking each function bounds and entry bytes.
  `Div::new` `0x1674_9d00` (364 bytes), `Div::flex` `0x1678_ea80`,
  `Div::flex_col` `0x1678_eda0`, `Div::style_mut` `0x1676_eae0`,
  `Div::child` `0x165e_f930`, `Div::into_any_element` `0x1678_ef30`,
  `TextBlock::new` `0x1173_618b` (452 bytes, GOT slot `0x1b59_4960`),
  `Switch::new` `0x1282_2f1a` (400 bytes), `Switch::into_div`
  `0x0afe_ed21` (210 bytes), `alloc_or_oom` `0x0fb9_1855` (95 bytes),
  caller Location `lea` `0x0aff_b868` / `0x1ab7_0430`, and
  `Div::new` call `0x0aff_b874`; read the style (0x280 bytes,
  `display 0x277`, `gap 0x1b8/0x1c0`) and `Switch` (0x260 bytes,
  `on_change 0x248`) layouts from `Div::new`, `Switch::new`, and
  `Switch::into_div`. `div_push_any` and `str_into_any` are
  diagnostic-only and left empty on this target.
  - `div_push_any`: direct `call rel32` whose last write to `arg0`
    is `lea arg0, [parent + disp]` with positive signed `disp8`.
  - `str_into_any`: sibling search around `div_child_div` sorted
    by distance (seed-independent), skipping unreachable sites and
    clamped to the containing segment.
- **Validation bounds**: the `settings_section` cache validator uses
  the in-place `cmp byte ptr [r15 + disp32], imm8`. `gpui_style`
  rejects `Div::new` stores past the 0x100-byte runtime buffer.
  `style_ok` and `gpui_ok` validate only runtime-read fields; the
  HTTP locator does not require `send_slots`.
- **Exact-build patches**: the twelve server-tag no-badge branches,
  store-persist debounce/SQLite immediates
  (`0x17cb_8d90`/`0x17cb_9158`/`0x1880_3210`), the `build_expiry`
  entry check, and the UI recipes check the `target.conf` build ID
  and opcode bytes on every start. Older desktop recipes are removed;
  the loader refuses any other build.

## Hook and settings summary

| Surface | Mechanism |
| --- | --- |
| `Div::id` (`&str` + `ElementId`) | `display: none` for promo/boost/shop families, `bp-` powerups ids, and profile checkpoint/divider surfaces |
| Label helper `0x1173_618b` (GOT `0x1b59_4960`) | Hides "Not Staff" and exact boost labels |
| Server menu / Boost Goal / dividers | `server_menu.rs` drops `premium-subscribe`/`guild-tag` items in builder `0x1002_da13` (predicate `0x11d8_29ca` backstop); `boost_goal.rs` returns `None` at `0x1639_e7a0` (`SLEEPY_NO_BOOST_GOAL=1`); `profile_dividers.rs` resets count at `0x0bd0_fb05` (`SLEEPY_NO_PROFILE_DIVIDERS=1`) |
| Boost header / badges | Header takes renderer no-header path at `0x11da_c85e` (`SLEEPY_NO_BOOST_HEADER=1`); badges skipped at Favorites `0x1005_eabf`, sidebar `0x122b_3aec`, tooltip `0x0c8f_d222` (`SLEEPY_NO_BOOST_BADGE=1`) |
| Voice rows / menu checkboxes | `channel_fix.rs` settles heights via inactive/visibility paths (`SLEEPY_NO_CHANNEL_FIX=1`); `mute_scroll.rs` skips pointer reveals and no-target setter for **Mute**, keeps keyboard reveals (`SLEEPY_NO_MUTE_SCROLL_FIX=1`) |
| `TextSystem::resolve_font` | Swaps `gg sans`/`ABC Ginto` for the `fc-match` family before GPUI caches; `gg sans mono` stays stock |
| Store persist | Debounce 2 s → 120 s, SQLite cache → 8,192 KiB (`SLEEPY_NO_STORE_COALESCE=1`, `SLEEPY_STORE_PERSIST_SECS`, `SLEEPY_SQLITE_CACHE_KIB`) |
| Pending counts & tags | No-badge/empty paths in 12 branches; hides friend/message-request counts; gateway/HTTP/SQLite tag stripping (`declutter.serverTags`, legacy `clanTags`) |
| Gateway & HTTP | Declutter, ClearURLs, SilenceUsers, StickerBlocker, NoTrack, silent typing, `channel_hoisting` forced off, `build_expiry` bypass (`SLEEPY_NO_EXPIRY=1`); channel-array sort opt-in, default off |
| `va scaler`, logs, cleanup | Skips `vapostproc`; `discord-phoenix/logs/`, `voice-logs/`, crash queue, `perf-run.json` → `/dev/null`; locator index/pages freed at startup, post-READY trim, periodic trim (`SLEEPY_TRIM_SECS`, default 600) |

`quiet.json` reloads live by mtime. `fakenitro.streamQualityBypass`
and `serverTags` need a restart. The launcher reads `serverTags` and
`profileDecorations` for cache migrations and fills the five
Performance switches in `desktop.performance` with `freeze_media` off.

## Custom x86 formatter (`crates/hook/src/x86.rs`)

- Replaced the iced Intel formatter and its `intel` feature; safe
  Rust, bounded output (max 5 operands, fixed tables, numeric fallback).
- Formats negative displacements as `[rbp-10h]` (not `[rbp+-10h]`),
  treats `rep ret` and `ret imm16` as returns, and `same_shape` strips
  `lock`, `rep`, `repne` prefixes.

## Hardening, startup and memory

- **Voice UI patches**: `channel_fix.rs` settles participant row
  heights through the inactive snapshot and immediate visibility
  paths (`0x0eec_853c`, `0x0eec_92ab`, `0x0d9d_6094`) and restores
  shared scrollbars/layout callbacks; `mute_scroll.rs` guards pointer
  reveals (gate `0x1501_f9ee`, activate `0x14f5_40d7`, hover
  `0x14f5_45c8`), skips the no-target setter (`0x1502_02e7`,
  `eb 20` -> `eb 36`) and redirects the host attach (`0x14e1_65a5`)
  for check items such as **Mute**; both check exact desktop-target
  FDE bounds, anchors, relocated pointers, and stock bytes in
  `ui_patch.rs` on every start.
- **Seed & prepare**: `seed_path` uses `dladdr` (checks return,
  non-null `dli_fname`, `CStr::to_str`). `Pattern::matches_at`
  checks prologues without allocating. Bump `locs::VERSION` when a
  loader-local scan changes.
- **Memory & cleanup**: `release_call_index`, a post-READY trim and
  a rate-limited periodic trim; no trim thread, no `MADV_PAGEOUT`,
  no `MADV_DONTNEED` over live file mappings. `SegmentBytes` stores
  live addresses only; trampolines map RW, seal RX, and free on failure.
- **HTTP & filter safety**:
  - `clean_path` lowercases percent-decoded paths (`/Track`,
    `/%54rack` -> `/track`), folds empty segments and trailing host
    dots; `track`/`science` are anchored (routes like
    `/invites/soundtrack` pass); `/powerups` blocked even under
    `/channels/`.
  - Oversized tracking requests are dropped/replaced from path;
    `notrack.rs` drops science requests before body parsing when
    badge tracking is off.
  - 256-entry in-flight response table evicts the oldest record
    when full (never fails open).
  - `clean_links` and `fix_embeds` return `None` when unchanged;
    `may_have_declutter` uses a single-pass first-byte table.
- **Process & file safety**:
  - `crash::install` resolves `posix_spawnp` and `execvp` into
    atomics in every constructor before `claim` (children never
    call `dlsym` inside an interposer).
  - Interposers act only in the claimed `discord-phoenix` process;
    font helper runs with `LD_PRELOAD` stripped.
  - `private_dir` uses `fchmod` on `O_DIRECTORY | O_NOFOLLOW`;
    settings checks use `symlink_metadata`; launcher checks helper
    file/dir with `-maxdepth 0`; `logfile` leaves `O_TMPFILE` alone.

## Promo and boost/shop prefixes (`divhide.rs`)

Add new prefixes only from observed `SLEEPY_LOG_DIV_IDS=1` output,
never by guessing display text:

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
