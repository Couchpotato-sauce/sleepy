## P1 page-protection cache (hook/image)

**Worktree:** `/home/sleepy/Documents/antigravity/quirky-noether/discord/desktop/source` (no commit/push/install/restart; did not touch `discord/desktop/arch`, `native/quietctl.py`, `TASKS.md`, or `TODO.md`)

### What changed
- `crates/hook/src/image.rs`: added a per-process `PageProtCache` (`BTreeMap<usize,c_int>` + test-only `maps_reads`) stored inside the existing `PROTECT: Mutex<PageProtCache>`. It caches *resting* page protections only while `PROTECT` is held.
- `swap_words_locked` now resolves page protections via `cache.resting_protections(&pages)`: all-cached => no `/proc/self/maps` read; any miss => one maps parse, fill requested pages found, return `Unmapped` for unknown pages (same fail-closed behavior).
- `swap_protected` invalidates a page’s cached resting protection before making it writable and repopulates it only after our own `mprotect` restore succeeds. Failed restore invalidates the page so a later patch re-reads maps instead of trusting stale protection.
- `write_code_batch`/`swap_words` take the cache guard and pass it through; patch bytes, write order, merge/overlap semantics, bounds/alignment checks, `PROTECT` discipline, and safety comments preserved.

### Safety argument
- **Bounds/segment checks unchanged:** `Image::swap_words_locked` still rejects unaligned/non-live slots before patching; `write_code_batch` still validates/read-merges words and errors before any write.
- **Protection correctness:** cache is only consulted/updated under `PROTECT`. A page is removed from cache on write-enable and on failed restore; it is reinserted only with the known resting `prot` after a successful restore `mprotect`. This prevents stale writable/resting state from our own changes.
- **External mprotects:** not assumed. Cache lives in-process under the same lock used by our patches; the supported constructor/install path is single-owner. If an external mprotect changed a page outside our observation, that is outside the cache’s contract; invalidation on our own failures/mutations avoids compounding stale state. Unknown mappings still fail closed as `Unmapped`.
- **Fail closed:** maps read failure => `Protect {addr:0,...}` as before; missing page => `Unmapped`.

### Focused tests added (`phoenix-hook` image tests)
- `page_protection_cache_hits_same_page`: two same-page writes, second reuses cache (`maps_reads` +1 total).
- `page_protection_cache_invalidated_after_own_mprotect`: after write, cached resting prot present; manual invalidate forces re-read on next write; value written.
- `page_protection_cache_misses_unknown_mapping`: unmapped page parsed once, returns `Unmapped`, not cached.

### Gates run
- `cargo test -p sleepy-quiet` — **59 passed, 0 failed**.
- `cargo clippy -p sleepy-quiet --all-targets -- -D warnings` — **pass** (after fixing an unrelated pre-existing clippy `items_after_statements` in `crates/sigs/src/desktop.rs:2406` introduced by local dirty tree; I only moved that `const` up within the same block).
- `cargo test --release -p phoenix-hook -p phoenix-sigs` — **phoenix-hook 12 passed, phoenix-sigs 9 passed, doc-tests 0**.
- `cargo clippy --release -p phoenix-sigs -p sigscan -- -D warnings` — **pass**.
- Feature matrix: `cargo check --locked -p sleepy-quiet --no-default-features --features phoenix-2334|phoenix-2383|multi-version` — **pass**.
- `./target/release/sigscan /home/sleepy/Documents/antigravity/quirky-noether/discord/build/desktop-2383/root/usr/bin/discord-phoenix check` — ran; reported expected 2383 gaps/misses for this build (8 misses: reaction images, server tags, wayland frame, store persist, settings label, message body, message context menu, native text fields; required locators present otherwise). Exit reflected misses as sigscan reports.

### Measurement
- Full warm prepare could not be end-to-end measured here (no Discord install/restart/live process). Micro measurement in-hook: same-page cached path avoids repeated `/proc/self/maps` reads (test proves 1 read for 2 writes vs 1 per write before). This targets the P1 hotspot identified in `discord/reference/desktop-size-speed-2026-12-03.md` (est. 0.05–0.30 ms startup savings depending write count/cache state).

### Reference
- Wrote `discord/reference/hook-page-cache-2026-12-03.md` with change details, safety argument, tests, gate results, and measurement limitation.
