Model: `stealth/glyph-cluster:free`; read-only; 2026-12-04.

## Scope (read-only)

Read: `CLAUDE.md`, `AGENTS.md`, `TODO.md`, prior notes (`desktop-size-speed-2026-12-03.md`, `launcher-opt-2026-12-03.md`, `hook-page-cache-2026-12-03.md`, `desktop-2498-2026-12-03.md`), launcher/quietctl, and `discord/desktop/source` (`sleepy-quiet`, `hook`, `sigscan`; `phoenix-sigs` sampled for cache/locator shape). No files edited, no builds/tests run, no Discord restart, no loader replacement. Runtime/size deltas are **unverified** unless cited from prior measurements.

## Baseline / constraints (already established)

- 2498 loader is `1,206,344` bytes stripped; release profile is `opt=z` deps / `sleepy-quiet opt=s`, LTO/fat, `panic=unwind`, `strip=true` (`source/Cargo.toml:38-46`). Prior measured warm prepare 2.93 ms sandbox / 4.014 ms seed+font-override; launcher warm ~40.9 ms after prior pass (`CLAUDE.md`, prior notes). **Already covered.**
- Hard constraints respected: no JS runtime/second host, no Win/mac targets, no `MADV_DONTNEED` over live file mappings, no process-wide ref-bit reset/trim thread (`lib.rs:423-426` only one-shot `malloc_trim(0)`).

## Ranked findings

| Pri | Finding | Mechanism / evidence | Expected effect | Risk | Prior audit |
|---|---|---|---|---|---|
| P1 | Locator cache is JSON full-load/rebase/save | `locs.rs:79-127` loads seed/cache JSON, walks every value to rebase addresses (`381-403`); `save()` serializes whole map and writes temp+rename (`286-332`). Cache also keeps process-lifetime `gpui`/`style` memos (`54-68`, `540-586`). | Small warm-start CPU/alloc saving if moved to typed base-relative schema; size neutral/small. **Unverified ms.** | Med (cache compat/validation bugs) | **Covered** by size/speed P1. |
| P1 | Launcher startup dominated by process spawn/Python | `discord-phoenix.sh:181-183` runs `/usr/bin/python3 -I "$helper" _prepare ...` every launch after many safety `stat` checks (`39-110`, `171-183`). `quietctl.py:518-545` does JSON reads/migration/perf maintenance. Prior measured launcher 49.49→40.86 ms; `_prepare` ~18.5 ms neutral. | 2–6 ms shell-side possible; bigger only with native helper (not present). **No new daemon/binary requested.** | Low/Med | **Covered** by launcher-opt + size/speed. |
| P2 | Hot render hooks run per element | `divhide.rs:536-560` (`handle`) classifies every `Div::id` call (`496-510`), logs optionally (`438-469`), then applies style/font (`512-534`); `divhide.rs:608-631` does same for `ElementId` and scans image segments for static name (`563-606`). `textblock.rs:75-129` runs on every `TextBlock::new`. | CPU per rendered element; likely small but on UI hot path. **Unverified.** | Med (missed hide/font regressions) | **Partially covered** (size/speed mentions hook overhead generally, not per-hook microcost). |
| P2 | HTTP/gateway detours pay catch_unwind + locking/alloc on traffic | `http.rs:354-432` and `443-511` wrap request/response handling in `catch_unwind`; request tracking uses global `Mutex<HashMap>` (`net.rs:20-108`) with retain/oldest eviction. `gateway_hook.rs:128-176` catch_unwinds filter then forwards/replaces. | Runtime CPU/RSS under heavy REST/gateway traffic; startup unaffected. **Unverified.** | Med/High (removing panic boundary violates safety posture) | **Partially covered** (size/speed noted filter alloc/JSON parse; not catch_unwind/mutex). |
| P2 | UI debug log retains permanent state when enabled | `divhide.rs:416-469` `SLEEPY_LOG_UI` builds `OnceLock<Mutex<HashSet<Vec<u8>>>>`, allocates cleaned ids, caps at 256 entries forever. Only active with debug env. | Tiny permanent RSS/alloc when debug enabled; none normally. | Low | **Not covered** by prior perf notes. |
| P2 | Config watcher wakes every second | `config.rs:442-455` spawns `sleepy-config` thread looping `get()` + `sleep(1s)`. `get()` uses mutex + stamp check/reload (`558-596`); hot hooks avoid it via atomics (`flags()`, `136-139`). | Small idle wakeups/RSS; negligible CPU. **Unverified.** | Low | **Not covered** explicitly. |
| P3 | Leaked process-lifetime objects are intentional but fixed-cost | `lib.rs:327-331` leaks gateway registry; `lib.rs:375` leaks `Image`; locator cache index is released (`421-422`) and heap trimmed once (`423-426`). | Fixed RSS/page retention for leaked structs/segments metadata; avoids UAF in hooks. No safe shrink without lifetime redesign. | High if freed | **Partially covered** (cleanup/page-cache notes). |
| P3 | Duplicated private-file/path helpers | Similar private-dir/file/read patterns in `lib.rs:176-260`, `config.rs:382-440/486-555`, `locs.rs:303-327`, `font.rs:166-210`. | Tiny binary/maintenance win only; no meaningful runtime win. | Low | **Covered** as low-value cleanup in size/speed. |
| P3 | `sigscan`/diagnostic code is workspace cost, not shipped-loader cost | `sigscan` built separately (`build.sh:18-21`); `sleepy-quiet` cdylib has no sigscan dep (`sleepy-quiet/Cargo.toml`). Large `desktop.rs`/decoder code remains in sigs crate used by loader though. | No shipped `.so` size win from deleting sigscan source; only build-time/workspace simplification. | Low | **Covered** (size/speed noted sigscan-only gating). |
| P4 | Protection-cache already addresses /proc/maps churn | `hook/src/image.rs:20-90` caches resting protections under `PROTECT`; tests cover hit/invalidate/failure (`1061-1193`). `write_code_batch` uses cache (`549-599`). | Prior P1 hotspot mitigated. | Low | **Covered** by hook-page-cache note. |

## Dead/duplicated code check

- No obvious dead shipped-loader module found in `sleepy-quiet/src`; modules are wired from `lib.rs:32-51`. `sigscan` is separate binary. **Unverified** for unreachable functions inside large sigs/desktop tables without symbol/coverage build.

## Measurement plan (preferred over speculation)

1. **Binary size:** `size -A target/release/libsleepy_quiet.so`; `nm --size-sort -C`/`bloaty`-style section breakdown (or `cargo bloat --release -p sleepy-quiet --crates`) on a clean build; compare default `s` vs experimental `z` only for measurement, not shipment.
2. **Cold/warm prepare:** run existing `SLEEPY_PROFILE=1` path on 2498 (`lib.rs:335-435`) 10x cold (cache removed) / 10x warm; record per-stage medians and RSS delta (`VmRSS`).
3. **Hook hot path:** microbench `divhide::classify`/`is_decoration` and `shared_string::bytes` with representative ids; count `Div::id`/`TextBlock::new` invocations via temporary counters behind debug flag.
4. **HTTP/gateway overhead:** count requests/events filtered vs passed (`net`/gateway counters), measure JSON-parse rate and replacement rate on a real session trace (sanitized counts only).
5. **Launcher:** `hyperfine` existing launcher stub harness from `launcher-opt` note (30 warm runs) after any change; separately time `python3 -I ... _prepare ...`.
6. **RSS/page cache:** compare `smaps_rollup`/`pss` before/after locator cache load and after startup; verify no new mapped-file reclaim behavior (and do not test `MADV_DONTNEED` on live mappings).

## Bottom line

The prior audits already captured the real big rocks: locator JSON cache/rebase, launcher Python/fork cost, and the hook page-protection cache (now fixed). My read-only check found no new high-confidence size/speed win that beats those without behavior/risk tradeoffs. The remaining plausible work is careful hot-path micro-optimization (Div/TextBlock/HTTP/gateway) and measurement-driven cache-format cleanup; both need profiling on real 2498 sessions before changing code.
