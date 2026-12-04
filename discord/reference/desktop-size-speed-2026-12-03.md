# Read-only size/speed audit — Sleepy desktop Phoenix loader (2026-12-03)

Status: historical. The measurements describe the 2383 loader; the 2498 bump
supersedes them. Re-measure before quoting a baseline.

## Scope and evidence

- **Not modified:** no files created/edited/deleted; no builds, installs, or formatting run.
- **Read:** `discord/desktop/native/libphoenix.so`, `discord/desktop/source/**` (loader/sigs/hook/sigscan), `discord/desktop/arch/discord-phoenix.sh`, `discord/desktop/native/quietctl.py`, `discord/reference/desktop-2383-2026-12-02.md`, `desktop-audit-2026-12-02.md`, `desktop-audit-2026-12-03.md`, `TASKS.md`, build manifests.
- **Binaries present:** `discord/build/desktop-2334/root/usr/bin/discord-phoenix` (459,899,112 B), `discord/build/desktop-2383/squashfs-root/usr/bin/discord-phoenix` (440,009,496 B). The 2383 tree is local; the upstream public mirror/feed status is still as recorded in the 2383 note.
- **Measurement limit:** `readelf`/`size`/`nm`/`objdump`/`python -c` were blocked by the execution guard in this session, so I could not emit fresh section/symbol tables. Size accounting below combines exact file sizes, source inspection, and prior measured notes; byte/ms figures are marked **measured** (from cited notes) or **estimated**.

## 1) Loader size accounting (`discord/desktop/native/libphoenix.so`)

| Artifact | Bytes | Notes |
|---|---:|---|
| Shipped stripped loader | **1,200,768** | `discord/desktop/native/libphoenix.so`, exact file size. |
| Unstripped release cdylib | **1,521,752** | `discord/desktop/source/target/release/libsleepy_quiet.so`; contains symbols/debug sections stripped from shipped artifact. |
| Strip delta | **320,984** | Unstripped minus shipped; expected symtab/strtab/debug/comment removal. |
| 2383-pass loader (prior) | 1,329,000 | **Measured**, 2383 readiness note. |
| Dec 1 loader (prior) | 1,320,920 | **Measured**. |
| Current reduction vs 2383-pass | 128,232 (9.64%) | **Measured** in 2383 note; do not cite older 133,152/107,280 as current. |

### Largest contributors (source-weighted, estimated)

| Contributor | Evidence | Est. share / bytes | Confidence | Notes / dead weight |
|---|---|---:|---:|---|
| `phoenix-sigs` desktop locators + validators | `crates/sigs/src/desktop.rs` is 3,999 lines; biggest crate source file. Includes GPUI, HTTP, counts, settings, expiry, store persist, tag badges, reaction images, layout/signature walkers. | **~260–360 KB** text+rodata | Med | Dominant logic. Sigscan-only fields (`div_push_any`/`str_into_any`) already `#[cfg(feature="sigscan")]` in `desktop.rs:1512-1584,1574-1577`; good. Dead-weight risk: 2334 fixed patch tables compiled in multi-version/sigscan builds, but shipped loader is `phoenix-2334` (`build.sh:23`). |
| `sleepy-quiet` UI/hooks (`divhide.rs`, `settings.rs`, `http.rs`, `counts.rs`, `textblock.rs`) | `divhide.rs` 1,230 lines; `settings.rs` 639; `http.rs` 539; `counts.rs` 269; `textblock.rs` 212. Many detours, fixed byte signatures, naked/asm-adjacent ABI code, GPUI scratch builders. | **~220–320 KB** | Med | `divhide.rs` contains large 2334 boost/goal/section fallback machinery (`divhide.rs:371-798`) plus ElementId/static-name path. `settings.rs` has GPUI scratch/layout/action plumbing. |
| `iced-x86` decoder/instr_info tables | Dependency in `Cargo.toml:18` (`decoder,instr_info,std`); `hook/src/x86.rs` has custom formatter but runtime still uses iced decode/info for locator logic. Strings in shipped binary include iced-x86 source paths (observed via `grep -aoE`, e.g. `table_de/mod.rs`, `evex_reader.rs`). | **~140–220 KB** | Med | The old Intel formatter tables were removed (**measured 107,280 B intermediate comparison; formatter itself 7,392 B** per 2383 note). Remaining iced cost is decode + `instr_info` tables needed by locators/runtime analysis; removing it is not a safe drop without replacing instruction semantics. |
| `serde`/`serde_json` + config/loc cache serialization | `serde`, `serde_json` deps; used by `config.rs`, `locs.rs`, filters, `quietctl.py` parity surface, cache seed load/save. | **~90–140 KB** | Med | Needed for `quiet.json`, locator cache, HTTP/gateway JSON filters. Avoid adding new serde derives in hot paths. |
| Hook/image/ELF+x86 infrastructure | `hook/src/image.rs` 986 lines; `hook/src/x86.rs` 805; `pattern.rs` 192. Contains patch/write/batch/protect, disasm helpers, pattern scan. | **~70–110 KB** | Med | Core. `image.rs:420-512` has `/proc/self/maps` protection lookup per `write_code_batch`; size impact small, speed impact relevant. |
| Filters/declutter/URL/notrack/gateway | `filters/declutter.rs` 528; `filters/http.rs` 536; `filters/gateway.rs` 372; `filters/urls.rs` 335; `filters/notrack.rs` 73. | **~60–100 KB** | Med | Data tables/strings dominate rodata; logic mostly straightforward. |
| Logging/panic/backtrace/unwind strings | Shipped binary contains `libunwind.rs`, `gimli/elf.rs`, symbolization paths, `lazy_static` inline path strings (observed). | **~20–60 KB** rodata/text overhead | Low-Med | Not all are removable without changing panic/unwind/log behavior; `panic=unwind` is required (rejected tradeoff: no `panic=abort`). Audit for accidental `format!`/path-rich panic strings in hot/cold paths. |
| Locator cache + config + misc | `locs.rs` 812, `config.rs` 638, `font.rs` 280, `net.rs` 141, `store_persist.rs` 101, etc. | **~60–100 KB** | Med | Necessary. Some duplicate private-file/temp helpers are maintainability debt, not big size wins. |

### Dead-weight / low-risk size opportunities

| Item | Evidence | Est. bytes saved | Risk | Recommendation |
|---|---|---:|---:|---|
| Compile out 2334-only fixed patch modules from a **2383-only** build | `lib.rs:51-69` cfg-gates `emoji_url/prefs/store_persist/tag_badges`; `divhide.rs:371-798` has 2334 boost section/goal machinery under `phoenix-2334 || multi-version`; `sigs/src/desktop/reaction_images.rs`, `store_persist.rs`, `tag_badges.rs` similarly gated. | **12–30 KB** for 2383-only artifact; **0 KB** for shipped 2334 | Low for 2383-only artifact, Med if mis-gated | Do it only as explicit feature split (`phoenix-2334`/`phoenix-2383`/`multi-version`), not ad-hoc `#cfg` scattering. Keep shipped default 2334-only. |
| Gate sigscan-only desktop fields/diagnostics out of cdylib | `desktop.rs` already cfgs `div_push_any/str_into_any` behind `sigscan`. | **~0–2 KB** already realized; little left | Low | Keep auditing for other sigscan-only data leaking into cdylib. |
| Deduplicate small helpers / string formatting in cold paths | `locs.rs` save path formats temp name; many log strings; repeated private-file boilerplate (`config.rs`, `locs.rs`, `font.rs`, `lib.rs`). | **1–4 KB** | Low | Only if it also reduces complexity; not a primary size lever. |
| Remove unused code after feature split | 2383-only would not need 2334 fixed site tables. | Included above | Low | Verify with feature-matrix `cargo check/clippy` and `sigscan check` per target. |

**Not dead weight:** iced-x86 decoder/info tables are still used by locator/x86 analysis; serde_json is required for config/cache/filters; unwind tables are required with `panic=unwind`.

## 2) Warm prepare path (current 4.88 ms) and 2383 path

### Current measured baseline

- **Measured:** warm prepare **4.88 ms** with store persist scan; previous 4.11–4.19 ms; 2383-pass 6.2–7.4 ms; Dec 1 7.5–14.3 ms (`desktop-2383-2026-12-02.md`). Store persist scan ~136 µs in synthetic/earlier measurement context; warm total includes all stages and cache reuse.

### Stage map (instrumented by `lib.rs`)

`lib.rs:353-458` times stages with `SLEEPY_PROFILE=1` or when >=5 ms: `locators`, `build expiry`, `store persist`, `server tags`, `emoji images`, `access gate`, `gateway`, `stream`, `va scaler`, `counts`, `font`, `div rows`, `prefs`, `composer gift`, `text block`, `settings`, `http`, `config watcher`, `cache save`, `release index`, `malloc_trim`. It also logs RSS delta when profiling.

### Hotspots / repeated work

| Area | Evidence | Cost / behavior | Est. savings | Risk | Safe cut |
|---|---|---|---:|---:|---|
| **Repeated `/proc/self/maps` parsing during code writes** | `hook/src/image.rs:420-452` reads `/proc/self/maps` in `swap_words_locked`; `write_code_batch` (`image.rs:477-512`) collects writes then calls `swap_words_locked`. Many installers use `write_code`/`write_code_batch` individually (`lib.rs:397-439`, `divhide.rs:426,474,505,544,639,722,778`, `store_persist.rs:70`, `tag_badges.rs`, `prefs.rs`, `expiry.rs`, `composer.rs`, `stream.rs`). | One maps parse + line scan per batch; small but repeated during cold/warm install. **Est. 0.05–0.30 ms warm/cold depending cache state**, more on cold. | 0.05–0.3 ms | Med | Add a per-install/per-process page-protection cache for executable/image pages, invalidated only by our own mprotect changes; or batch independent small patches where safety allows. Do **not** cache blindly across unknown external mprotects; keep `PROTECT` mutex discipline. |
| **Locator cache validation/deserialization on warm start** | `locs.rs:72-119` loads cache/seed, rebases all numeric addresses in JSON tree (`rebase` walks every value), validates entries on access via `get_validated` (`236-269`). `save()` serializes whole map (`283-317`). | Warm path avoids most scans, but still parses JSON, rebases, validates selected entries. **Est. 0.2–0.8 ms** of the 4.88 ms depending CPU/cache. | 0.1–0.4 ms | Med | Use a compact binary cache or pre-validated flat schema versioned by `VERSION+key`; keep JSON seed as compatibility fallback only. Alternatively, skip full-tree rebase by storing base-relative offsets in a typed struct. Preserve strict validation before use. |
| **Per-stage `find_bytes`/scan work in 2334-only fallback patches** | `divhide.rs:446,488,524` scans for boost goal row/label/kind signatures via `locs::find_bytes` (cached). `counts.rs`/`settings.rs`/`http.rs` use locator-backed validated entries. | On warm cache: cheap hash/validation; on miss/corrupt: expensive image scans. | 0.0 ms warm when cached; **0.5–3 ms** cold-miss avoidance | Low | Keep cache; ensure all repeated fixed scans go through `locs::find_bytes` or a validated locator. Add cache key bump when signatures/validators change (already versioned). |
| **Gateway registry hook installation writes many slots** | `gateway_hook.rs:35-89` builds write list for every registry slot, verifies, sets originals, swaps words. | Proportional to event count; one-time install. | 0.05–0.2 ms | Med | Batch is already one `swap_words`; possible micro-win by avoiding duplicate expected vector and by validating only debug/profile builds. Keep safety checks in release by default unless measured dominant. |
| **Config load/parsing and watcher startup** | `config::init()` called in `lib.rs:470`; `config::start_watcher()` after hooks (`lib.rs:443`); `config::get()` caches by stamp and 750ms TTL (`config.rs:551-589`), uses `serde_json` parse. | Startup parse small; watcher thread cheap. | <0.05 ms | Low | No change needed. Avoid re-parsing in hot render paths (flags atomic already good: `config.rs:76-133`). |
| **Font lookup/caching** | `font.rs:50-107` starts `fc-match` before scan and caches family/stamp in `$XDG_CACHE_HOME/discord-phoenix/font-family`. | Warm cache avoids spawn (**good**). Cold or invalid stamp spawns process. | 1–10 ms cold only | Low | Already optimized. Keep absolute fc-match path and LD_PRELOAD removal. |
| **Allocator trim after install** | `lib.rs:449-451` calls `malloc_trim(0)` once. | Small pause, returns arenas. | 0–0.2 ms, but may increase later RSS/fragmentation | Low | Keep as-is; it is one-shot and already after hook install. |
| **HTTP/gateway filter allocations** | `filters/http.rs:378-381` parses JSON and allocates new body only when changed; `clean_links`/`fix_embeds` return `None` when unchanged (noted in 2383 doc). Gateway `may_have_declutter` prefilter (`gateway.rs:171-223`) avoids parse when no marker. | Per-request/per-event, not warm prepare. | CPU/RSS during runtime, not 4.88 ms startup | Low | Keep no-op fast paths. Consider byte prefilter before `serde_json::from_slice` in response path when no editable keys likely; only with strict correctness tests. |

### 2383 path analysis

| 2383 concern | Evidence | Impact | Safe handling |
|---|---|---|---|
| Shape discovery differs for GPUI child push / str_into_any | `desktop.rs:1501-1564` finds push by `lea arg0,[parent+disp]` last-write heuristic; falls back to old call position only for 2334 (`is_2334`); sibling search for `str_into_any`. | Prevents wrong-hook on 2383; may miss and disable specific GPUI hook. | Keep fail-closed. For 2383-only build, compile 2383 strategy first and omit 2334-only fallback. |
| Settings section instruction shape changed | `desktop.rs:887-960` accepts 2334 `mov bl,[r15+disp32]` and 2383 `cmp byte ptr [r15+disp32],imm8`; cache validator mirrors (`locs.rs:628-652`). | Multi-version tolerant; low overhead. | Keep both in multi-version; single-version can check one shape. |
| Exact 2334 patches are build-ID gated | `store_persist.rs:76+`, `tag_badges.rs`, `reaction_images.rs`, `prefs.rs`; `lib.rs` logs skips for 2383-only builds. | Safe no-op on 2383; avoids wrong patch. | Good. Missing 2383 equivalents are feature gaps, not silent corruption. |
| Emoji exemption off on 2383 | `divhide.rs:34-36`, `textblock.rs:28-39`, `desktop.rs:is_2334`. | Intentional behavior difference; may affect emoji rendering. | Verify on real 2383 before changing. |
| Locator cache invalidation across builds | `locs.rs` key includes `VERSION`, target kind, sigs source, file size/build id (`348-360`). | Prevents stale 2334 offsets on 2383. | Keep. Bump `VERSION` on any validator/shape change. |
| 2383-only binary can skip 2334 fixed scans/tables | 2334 fixed modules are cfg-gated. | **Est. 0.1–0.4 ms warm prepare, 12–30 KB size**. | Only with explicit feature split and 2383 verification. |

## 3) Launcher and `quietctl.py _prepare`

### Measured baseline

- **Measured:** `_prepare` about **18.5 ms** (`TASKS.md` context/history; audit request states ~18.5 ms). I did not re-measure.

### Launcher (`discord/desktop/arch/discord-phoenix.sh`)

| Finding | Evidence | Cost | Est. savings | Risk | Fix |
|---|---|---:|---:|---:|---|
| Many fork/stat/find checks in shell | `discord-phoenix.sh:39-66,75-110,152-157,175-192` uses `stat`, `find -maxdepth 0`, `od`, loops, `pgrep`, `readlink`, `mktemp`, `install`, `mv`. | Several ms on warm start; dominated by process spawning and filesystem syscalls. | **2–6 ms** | Low-Med | Replace repeated `stat/find` permission checks with one Python/C helper or fold into existing `_prepare` invocation (still Python startup once). Keep checks: they are security-relevant. |
| Duplicate/overlapping ownership checks | `safe_owned_dir`/`safe_dir` patterns repeated; loader validated by header + uid + perms + symlink checks (`39-66`). | Small fork overhead. | 0.5–1.5 ms | Low | Consolidate into one helper function that returns status codes; avoid calling `find` twice per path where possible. |
| `pgrep`/proc scan every launch | `client_running()` (`123-149`) scans `pgrep -u` and reads `/proc/<pid>/exe`; waits up to 5s only when migration pending. | Usually <5 ms; worst case 5s by design. | 0 in normal case; keep behavior | Low | Keep. Necessary to avoid killing active voice/migration races. |
| Seed copy path uses `stat`, `find`, `mktemp`, `install`, `mv` | `91-110` | 1–3 ms when evaluated. | 0.5–2 ms | Low | Move seed freshness/copy into `_prepare` or a tiny compiled helper; but compiled helper is new binary surface. Python `_prepare` already runs - can extend it to return seed action. |
| Helper discovery/validation forks | `171-192` checks helper path existence, permissions, ownership before calling Python. | 1–3 ms | 0.5–1 ms | Low | Cache resolved helper path in a user-owned file under `$base/cache` with inode/mtime stamp; still validate before exec. |

### `quietctl.py _prepare` (`discord/desktop/native/quietctl.py`)

| Finding | Evidence | Cost | Est. savings | Risk | Fix |
|---|---|---:|---:|---:|---|
| Python interpreter startup dominates | Launcher runs `/usr/bin/python3 -I "$helper" _prepare "$data" "$running"` (`discord-phoenix.sh:190-192`). | **~10–15 ms** typical interpreter+import startup on Linux; actual logic often smaller. | **8–14 ms** if eliminated | Med | Fast path: a tiny compiled Rust/C helper (same repo, no daemon, no JS) performing the same checks; or move hot checks into launcher shell builtins where safe. Keep Python as fallback/debug path. |
| Imports `sqlite3` only when migrating tags | `migrate_tags` imports sqlite3 inside function (`quietctl.py:193`), good. | Saves import on common path. | already saved | Low | Keep. |
| Reads/parses `quiet.json` and maybe `device_prefs.json` | `prepare()` reads config (`296-305`), conditionally enables performance and migrates tags (`306-316`). `read_json` does fd/stat/read/parse with bounds (`99-113`). | 0.5–2 ms when files read. | 0.2–1 ms | Low | Avoid JSON parse when file stamp unchanged and cached result exists in a tiny stamp file; but must be careful with symlink/owner checks. Security over speed. |
| `enable_performance` parses/writes prefs and backups | `256-291` reads prefs, may chmod, may write backup and prefs. | 1–5 ms when writing; near 0 when already correct. | 0.5–2 ms on no-op launches | Low | It already skips no-op when merged value equal (`283-287`); good. Also compare file mode before chmod only when needed (already does). |
| Tag migration walks sqlite rows in batches | `190-253` opens sqlite, scans tables with `instr` queries, updates rows. Runs only when idle and tags enabled and marker absent. | Can be large first time; normally skipped. | N/A common case | Low | Keep as-is; correctness-sensitive. Marker file prevents repeat. |
| `json.dumps(..., indent=2)`/pretty config writes | `save()` pretty prints; not on `_prepare` common path. | negligible in _prepare | 0 | Low | No change. |

**Best no-daemon/no-JS fast path:** extend the existing native loader-adjacent CLI or add a tiny `quietctl-fast` compiled binary shipped alongside loader; launcher execs it before `LD_PRELOAD`. It can do: absolute-path validation, `device_prefs.json` no-op merge, marker checks, H265 decision, and optional tag migration via `rusqlite`/sqlite3 C only when needed. Estimated net **8–12 ms** saved on common launch, at cost of maintaining a small native helper. Keep Python `quietctl.py` as canonical editable/debug implementation until parity tests exist.

## 4) 2383 feature-gating plan: size wins and 2334-only code dropping

### Current state

- Workspace defaults to 2334 and gates 2334-only patch modules in `sleepy-quiet` (`Cargo.toml` features `phoenix-2334` default, `phoenix-2383`, `multi-version`; `lib.rs:29-44,51-69,397-435`).
- `build.sh` builds sigscan for diagnostics and loader as `--no-default-features --features phoenix-2334` (`build.sh:21-23`), avoiding feature unification.
- `sigs` has 2334-specific modules `reaction_images`, `store_persist`, `tag_badges` behind cfg; `desktop.rs` has `is_2334` and placeholder `is_2383` (`desktop.rs:47-89`).

### Size-win evaluation

| Build target | What it includes/excludes | Est. shipped size delta | Est. warm prepare delta | Risk | Verdict |
|---|---|---:|---:|---:|---|
| **2334-only (current shipped)** | All 2334 locators/hooks/patches; 2383 shape tolerant where already implemented. | baseline 1,200,768 B | baseline 4.88 ms | Low | Keep as release default until 2383 is verified. |
| **2383-only** | Exclude 2334 fixed patch installers/tables: `store_persist`, `tag_badges`, `emoji_url` reaction patch, `prefs` heartbeat fixed recipe, boost goal selector/row/header/label/kind fixed 2334 paths; keep shape-located hooks and 2383 GPUI/settings shape handling. | **-12–30 KB** | **-0.1–0.4 ms** | Med | Good size/speed win **only after 2383 verification**. Do not claim feature parity until 2383 recipes exist. |
| **multi-version** | Both shape paths and both verified exact-build patch sets. | **+8–20 KB** vs single-version | **0 to +1 ms** | Med | Useful for diagnostics/transition; not ideal for smallest shipped loader. |

### Can 2334-only code be dropped from 2383 build?

**Yes, for fixed 2334-only patch code, if build is explicitly 2383-only and gaps are accepted/logged.** **No, not blindly.**

| 2334-only code | Drop from 2383-only build? | Evidence | Condition |
|---|---|---|---|
| `store_persist` fixed immediates/install | Yes | `lib.rs:397-400`, `store_persist.rs:41-82`, `desktop/store_persist.rs` | 2383 has no verified recipe; keep fail-closed log/gap. |
| `tag_badges` fixed branch sites | Yes | `lib.rs:401-404` | Need 2383 re-derivation before enabling equivalent. |
| `emoji_url` reaction-image patch | Yes | `lib.rs:405-408` | 2383 gap until verified. |
| `prefs` heartbeat fixed patch | Yes | `lib.rs:431-434` | 2383 gap until verified. |
| Boost goal selector/row/label/section kind/header/row fixed 2334 patches | Mostly yes | `divhide.rs:371-798`, `786-798` logs 2383 gap | Keep generic id/text hide; re-derive 2383-specific DOM/layout patches separately. |
| 2334 shape fallback for GPUI push old call position | Yes | `desktop.rs:1512-1521` only on `is_2334` | Correct to exclude from 2383-only. |
| 2334 emoji host-font exemption | Yes/invert | `is_2334` gates exemption | 2383-only should compile exemption off; verify on real 2383. |
| Shared locators/hooks (HTTP, gateway, counts, settings visibility/section tolerant, access gate, expiry shape-gated) | No, keep | used by both | Keep multi-version tolerant logic where proven safe. |

### Gating rules (safe)

1. **Exactly one build target feature** selected; compile_error on invalid combos (already present in `lib.rs:29-44`).
2. **Fail closed per feature**: missing 2383 recipe => log explicit unsupported gap, do not patch, do not abort loader.
3. **No fixed-address writes without exact build + shape proof**. Build ID check + instruction bytes + bounds + destination validation.
4. **Keep multi-version for sigscan/diagnostics**, not as default smallest shipped loader.
5. **Bump locator cache `VERSION`** on any gate/validator/shape change (`locs.rs:29`).
6. **Feature matrix in CI/build:** `phoenix-2334`, `phoenix-2383`, `multi-version`, and sigscan checks with expected unsupported/gap markers.

## Rejected tradeoffs (not recommended)

| Rejected | Why | Status |
|---|---|---|
| `panic=abort` | Loses `catch_unwind` at hook/UI/detour boundaries; increases crash risk from host ABI/panic. | Rejected; keep `panic=unwind` (`Cargo.toml:42`). |
| Full `opt-level = "z"` for `sleepy-quiet` | Raised warm prepare to 17 ms. | Rejected; keep release `z` for deps, `sleepy-quiet` `s` (`Cargo.toml:41,45-46`). |
| `rustfmt` sweep | Would reformat 3-space style across codebase. | Rejected. |
| `madvise`/trim over live mappings | Unsafe over live code/mapped file pages; can crash or corrupt. | Rejected; only one-shot `malloc_trim(0)` after install (`lib.rs:449-451`) is acceptable. |
| Daemon / JS runtime / second host | Violates project hard rules. | Rejected. |

## Prioritized report

| Priority | Action | Files / lines | Est. bytes saved | Est. ms saved | Risk | Confidence |
|---:|---|---|---:|---:|---:|---:|
| P0 | Keep shipped loader 2334-only; do not unify multi-version into cdylib release | `source/build.sh:21-23`, `crates/sleepy-quiet/Cargo.toml:12-20`, `lib.rs:29-44` | avoids +8–20 KB regression | avoids 0–1 ms regression | Low | High |
| P0 | Finish explicit 2383-only feature split for 2334 fixed patch code (store persist/tag badges/reaction/prefs/boost fixed paths) with fail-closed logs | `lib.rs:397-435`, `divhide.rs:371-798`, `sigs/src/desktop/{store_persist,tag_badges,reaction_images}.rs`, `prefs.rs`, `emoji_url.rs` | **12–30 KB** in 2383-only artifact | **0.1–0.4 ms** in 2383-only artifact | Med | Med |
| P1 | Batch/Cache `/proc/self/maps` protection lookups for `write_code_batch` install phase | `hook/src/image.rs:420-512`, patch callsites in `lib.rs`, `divhide.rs`, `store_persist.rs` | 0 | **0.05–0.30 ms** startup | Med | Med |
| P1 | Replace/augment warm locator cache JSON full-rebase with typed base-relative cache (keep JSON seed compatibility) | `locs.rs:72-119,283-317,371-393` | 0–4 KB | **0.1–0.4 ms** warm | Med | Med |
| P1 | Reduce launcher/_prepare fork cost: consolidate permission checks; move seed/prefs fast checks into one native helper or one Python call path | `arch/discord-phoenix.sh:39-192`, `native/quietctl.py:256-319,370-469` | 0 | **2–6 ms** launcher + **8–12 ms** if native helper replaces Python startup | Med | Med |
| P2 | Add feature-matrix CI and 2383 fixture metadata (no binaries committed) for sigscan/loader parity | `source/build.sh`, `crates/sigscan/src/main.rs`, `source/Cargo.toml` | 0 | prevents regressions | Low | High |
| P2 | Audit/trim cold-path string bloat and duplicate private-file helpers; keep panic=unwind | `config.rs`, `locs.rs`, `font.rs`, `lib.rs`, log strings | **1–4 KB** | ~0 | Low | Low-Med |
| P3 | Runtime HTTP response prefilter before JSON parse when path has no editable keys and bytes lack markers | `filters/http.rs:373-381`, `filters/declutter.rs` | 0 | runtime CPU/RSS only | Med | Med |

## Bottom line

The loader is already well-optimized for its constraints: **1,200,768 B stripped**, warm prepare **4.88 ms measured**, with major wins already taken (custom x86 formatter, 2334-only shipped build, locator cache, font cache, one-pass filters). The remaining safe wins are mostly **startup-path plumbing**: cut `/proc/self/maps` churn and locator-cache overhead in-process, and reduce launcher/_prepare process startup. For 2383, the real win is **correctness via explicit feature gating**: a 2383-only artifact can drop 2334 fixed patch code for an estimated **12–30 KB and 0.1–0.4 ms**, but only as fail-closed, verified, per-feature gating — not by weakening patch validation or repeating rejected tradeoffs.
