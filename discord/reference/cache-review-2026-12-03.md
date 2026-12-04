# Read-only second opinion: page-protection cache and 2383 optimistic-delete locator

Status: the page-cache findings still apply; the optimistic-delete locator was
removed with the 2498 bump, so its line references are historical.

**Scope reviewed (read-only, 2026-12-03, `/home/sleepy/Documents/antigravity/quirky-noether`)**
- `discord/reference/hook-page-cache-2026-12-03.md`
- `discord/reference/desktop-style-owasp-2026-12-03.md`
- `git diff -- crates/hook/src/image.rs`
- `git diff -- crates/sigs/src/desktop.rs`
- Current on-disk code in those two files

No files were modified. No builds/installs/formatting were run. `git diff`/`git status`/`rg`/`sed`/`wc`/`nl` were used; I did not run `sigscan` or cargo gates myself. I cite the page-cache report's stated gate/sigscan results as reported evidence, not independent verification.

---

## 1) Page-protection cache soundness (`crates/hook/src/image.rs`)

### What changed

The old global `PROTECT: Mutex<()>` became `PROTECT: Mutex<PageProtCache>` (`image.rs:17`). `PageProtCache` stores `BTreeMap<usize, c_int>` resting page protections and a test-only `maps_reads` counter (`image.rs:21-33,36-48`). `resting_protections` returns cached pages without reading `/proc/self/maps`; on any miss it reads maps once, fills requested pages found in that snapshot, and returns `Unmapped` for missing pages (`image.rs:61-83`). `swap_protected` invalidates a page's cached resting protection before making it writable and only repopulates on successful restore; `restore_pages` invalidates on restore failure (`image.rs:321-342,350-373`). `swap_words`/`write_code_batch` lock the cache and pass it through the patch path (`image.rs:466-470,563-598`).

### Assessment

| Check | Verdict | Evidence / notes |
|---|---|---|
| Cache lifetime under `PROTECT` | **Sound, with poisoning caveat** | Cache is inside `static PROTECT: Mutex<PageProtCache>` (`image.rs:17`). All mutation goes through `&mut PageProtCache` while holding the guard (`lock_protect`, `image.rs:87-89`; `swap_words`, `image.rs:466-470`; `write_code_batch`, `image.rs:565,597`; `swap_words_locked`, `image.rs:472-488,492-517`). `resting_protections`/`invalidate`/`insert_resting` require `&mut self` (`image.rs:50-83`). No cache access escapes the lock. **Caveat:** `lock_protect()` recovers poisoned mutexes (`image.rs:88`). This was pre-existing for `PROTECT`, but poisoning is more consequential now because cache state can be inconsistent after a panic mid-patch while page protections may also be inconsistent. |
| Invalidation on our own `mprotect` | **Mostly sound** | Before `PROT_WRITE` enable, `swap_protected` invalidates the page (`image.rs:365`) after a successful write-enable mprotect (`image.rs:358-366`), so no stale resting entry is visible during the writable window. On successful restore, `restore_pages` reinserts the known resting `prot` (`image.rs:338`). On write-enable failure, it does **not** invalidate that page (`image.rs:358-361`) — correct because mprotect failed and the page's protection was not changed by us; the old cached resting value remains valid. |
| Restoration failures | **Sound for cache state; process protection state still needs caller handling** | `restore_pages` invalidates on failed restore mprotect and records first error (`image.rs:329-336`), preventing stale cache reuse. It continues attempting remaining pages (`image.rs:328-341`), which is good for best-effort cleanup but means multiple pages can remain unrestored; callers receive `Restore` error. The cache will force maps re-read for failed pages; it cannot repair the actual kernel protection state. |
| Unknown mappings | **Fail-closed** | Missing page in maps snapshot becomes `Err(Unmapped { addr: page })` and is not inserted (`image.rs:76`). `swap_words_locked` still validates slots are aligned/live segment words before patching (`image.rs:477-484`). Maps read failure becomes `Protect { addr: 0, source }` (`image.rs:65-66`). |
| External `mprotect` assumptions | **Known limitation, explicitly documented** | Cache comment states external `mprotect` is not assumed and stale entries can only be produced by unobserved external changes (`image.rs:24-29`). This is true as documented, but there is no flush/invalidate-all API. If an external agent changes protections on a cached page while `PROTECT` is not held, a later patch may restore the stale cached resting prot, undoing the external change. In this loader's single-owner constructor/install model that is acceptable; as a general-purpose primitive it is a contract hazard. |
| Stale writable/resting protection reused | **No known path under lock contract; external-change caveat remains** | Writable window: entry removed before writes (`image.rs:365`), reinserted only after successful restore (`image.rs:338`). Failed restore: removed (`image.rs:333`). `resting_protections` fast path returns cached values only while lock is held (`image.rs:62-64`). Miss path resolves uncached pages from one maps snapshot and keeps already-cached pages as-is (`image.rs:73-78`) — correct under the same lock/no-external-change contract. I did not find a path where our own mprotect makes a stale entry reusable. |

### Specific risks / nits

- **Poison recovery + cache:** after panic while holding `PROTECT`, `PoisonError::into_inner()` continues with potentially inconsistent cache (`image.rs:88`). A poisoned patch state can also leave pages writable; cache invalidation cannot fix that. Low likelihood in normal operation, but worse than old `Mutex<()>`.
- **Snapshot granularity:** on miss, `resting_protections` reads `/proc/self/maps` once and resolves requested pages against that snapshot (`image.rs:65-82`). This is efficient and consistent for the batch. Cached pages are not refreshed from the new snapshot; that is intentional and correct under the lock contract.
- **No observability outside tests:** `maps_reads` is test-only (`image.rs:31-32,45-48,67-70`). Fine for now; means production cannot assert cache effectiveness/regressions.

## 2) Do the three tests prove the claims?

### Tests added

1. `page_protection_cache_hits_same_page` (`image.rs:1065-1086` in current file): two same-page writes, asserts `maps_reads` increased by 1 and backing bytes written.
2. `page_protection_cache_invalidated_after_own_mprotect` (`image.rs:1088-1130`): does one write, checks cached resting prot present, manually calls `cache.invalidate(page)`, does second write, asserts re-read and value.
3. `page_protection_cache_misses_unknown_mapping` (`image.rs:1132-1143`): `resting_protections` on unmapped page returns `Unmapped`, increments `maps_reads`, and does not cache.

### What they prove

- **Test 1 proves** cache reuse on same-page writes through `swap_words_locked` and that data writes still happen. It **does not** exercise public `swap_words`/`write_code_batch` entry points except indirectly by shared internals.
- **Test 2 proves** the cache can be invalidated and will be re-read after invalidation. It **does not** prove that `swap_protected`/`restore_pages` perform invalidation on real write-enable/restore-failure paths, because it calls `cache.invalidate(page)` manually (`image.rs:1121`). The assertion about "invalidated after own mprotect" is therefore only partially supported by this test.
- **Test 3 proves** fail-closed unknown-mapping behavior and no negative caching. Good, narrow test.

### Missing tests

| Missing test | Why it matters | Severity of gap |
|---|---|---|
| Failed restore invalidation/re-read | `restore_pages` has explicit error-path invalidation (`image.rs:329-336`), but no test forces `mprotect` restore failure. This is the highest-value untested safety branch. | Medium |
| Concurrent writers / lock discipline | `PROTECT` serializes writers; cache assumes it. A stress test with threads doing same-page/different-page writes would catch lock/cache regressions. Current tests take the lock and run single-threaded. | Low/Medium |
| Overlapping pages across patches/batches | `write_code_batch` merges overlapping words and dedups pages (`image.rs:573-595,507-512`); existing overlap-merge test covers word merge but not explicit multi-page/same-page batch edge cases around cache invalidation/restore accounting. | Low |
| External protection change while unlocked | Not easy to test portably/safely, but the documented contract has no runtime guard. A targeted test could document/characterize behavior (e.g., stale restore) rather than "prove" safety. | Low (contract gap) |
| Partial write-enable failure mid-batch | `swap_protected` restores already-write-enabled pages on enable failure (`image.rs:358-361`); no test covers this rollback path. | Medium |
| Poisoned lock recovery with cache | If poisoning recovery remains intentional, behavior should be characterized; otherwise it’s a latent footgun. | Low |

## 3) 2383 optimistic-delete locator safety (`crates/sigs/src/desktop.rs`)

### Code path

`optimistic_delete` dispatches to `optimistic_delete_2383` only when compiled with `phoenix-2383` and `is_2383(image)` is true (`desktop.rs:2322-2326`). Otherwise it runs the old locator (`desktop.rs:2327-2375`). `is_2383` is an exact Linux 2383 GNU build-ID comparison (`desktop.rs:82-92`); `is_2334` is similarly exact and gated for 2334/multi-version (`desktop.rs:66-79`).

`optimistic_delete_2383` requires Linux x86_64 SysV ELF with `eh_frame_hdr` and pointer width 8 (`desktop.rs:2383-2385`). It reads handler calls, finds shared callees, shortlists caller sites via `call_index` with a `MAX_SITES` cap, verifies decoded call containment, and builds caller-count candidate sets (`desktop.rs:2386-2423`). It selects sibling candidates with 2 callers, common shared callees >= 4, a frame prologue, and a first call that is a store write lock (`desktop.rs:2424-2439`). It then requires a 3-caller remove callee shared by sibling/other/handler, `other` has frame prologue, and `ordered_map_remove` enforces lock-first and predecessor-before-remove ordering (`desktop.rs:2440-2453,2470-2477`). `store_write_lock` requires function entry and `lock cmpxchg qword ptr` in the first 0x80 bytes (`desktop.rs:2457-2467`). Final result is `one("optimistic delete", &found)`, which is fail-closed on zero/multiple matches (`desktop.rs:2453`).

### Safety on 2334 / 2383

| Case | Verdict | Evidence |
|---|---|---|
| 2334 image, 2334 or multi-version build | **Safe by dispatch/build-ID gate** | `is_2383(image)` is false for 2334 build ID; old locator path runs unchanged (`desktop.rs:2322-2375,82-92,66-79`). |
| 2383 image, 2383 or multi-version build | **Reasonably safe, heuristic but strongly gated** | Exact build-ID gate (`desktop.rs:2324,88-92`) plus structural constraints (SysV/x86_64/eh_frame_hdr, function-entry checks, call-index caller counts, shared-callee count, frame prologue, lock cmpxchg, ordered predecessor/remove, `one()` uniqueness) (`desktop.rs:2383-2453,2457-2477`). |
| 2334 image, 2383-only build | **Low practical risk, not a supported target** | `is_2383` false means old path runs; 2383-only feature set is not intended for 2334. No new 2383-specific false-positive path is taken. |
| 2383 image, 2334-only build | **Would miss/old-path behavior; not 2383 support** | 2383 dispatch is cfg-gated out (`desktop.rs:2323`); old path runs. Acceptable given feature model, but not a correctness guarantee for 2383. |

### False-positive / shape concerns

- **Good:** final `one()` prevents ambiguous multi-hit acceptance (`desktop.rs:2453`).
- **Good:** 2383 heuristic is not just "shared callee with handler"; it requires lock shape, frame, caller-count patterns, and call ordering (`desktop.rs:2433-2453,2457-2477`).
- **Residual risk:** heuristic still infers semantic "optimistic delete" from call graph/order. A future 2383-like build with same build ID should be impossible, but any reuse of this heuristic without build-ID gate would be risky. Current dispatch is build-ID gated, which is the key safety property.
- **Evidence:** `sigscan` call site was updated to call `desktop::optimistic_delete` (`sigscan/src/main.rs:305` as read from file). The page-cache report stated sigscan on 2383 reported 8 expected misses and "required locators present otherwise"; optimistic delete was not listed among misses. I did **not** independently run sigscan, so treat that as reported, not verified here.

### Small test coverage

`optimistic_delete_accepts_inserted_calls_but_preserves_order` covers only `ordered_map_remove` ordering behavior (`desktop.rs:2479-2487`). It does not prove full locator correctness/no-false-positive on real 2383 images. That is acceptable for a helper, but the locator itself still relies mainly on build-ID gating + structural heuristics + sigscan/manual validation.

## 4) Severity-ranked findings and keep/revert

| Severity | Finding | Evidence | Recommendation |
|---|---|---|---|
| **Medium** | **Failed-restore path is untested despite being a safety-critical invalidation branch.** The code correctly invalidates cache on restore mprotect failure (`image.rs:329-336`), but no test exercises that path; the existing "invalidated after own mprotect" test manually invalidates instead (`image.rs:1119-1127`). | `image.rs:321-342,1119-1127` | **Keep** patch. Add a focused test/characterization for restore failure rollback if feasible; otherwise document as unproven safety branch. |
| **Medium** | **External `mprotect` stale-cache contract is real.** Cache assumes no unobserved external mprotects; stale cached resting prot can be restored by a later patch, undoing external protection changes. This is documented but not guarded. | `image.rs:24-29,61-83,338,365` | **Keep** for current single-owner loader/install path. Do not generalize this cache behavior to arbitrary external patchers without a flush/revalidation strategy. |
| **Low** | **Poisoned `PROTECT` recovery is more consequential with cached state.** Recovering via `PoisonError::into_inner()` keeps running with possibly inconsistent cache and possibly inconsistent page protections after a mid-patch panic. Pre-existing pattern, but higher impact now. | `image.rs:87-89` | **Keep**. Consider a follow-up hardening note/test; avoid broad behavior change in this patch. |
| **Low** | **2383 optimistic-delete locator has only helper-level unit coverage.** The full heuristic is gated by exact build ID and `one()` (good), but no fixture/integration test demonstrates correct 2383 resolution or 2334 non-regression beyond existing reported gates. | `desktop.rs:2322-2453,2479-2487`; report claim in `hook-page-cache-2026-12-03.md:28` | **Keep**. Retain build-ID gate and `one()` fail-closed behavior; add sigscan/fixture coverage when available. |
| **Low** | **Cache-hit test is white-box and narrow.** It proves same-page reuse through `swap_words_locked`, not the full public API paths or concurrent/partial-failure scenarios. | `image.rs:1065-1086` | **Keep**. Add API-level/concurrency/rollback tests as follow-up. |

## Keep / Revert decision

- **Page-protection cache (`hook/src/image.rs`): KEEP.** The core invalidation/restore-failure/fail-closed behavior looks sound under the stated `PROTECT` + single-owner contract (`image.rs:17,24-29,61-83,321-373,466-517,563-598`). I did not find a stale-writable/stale-resting reuse path caused by our own mprotect. Main gaps are missing tests for restore/enable rollback and the documented external-mprotect contract.
- **2383 optimistic-delete locator (`sigs/src/desktop.rs`): KEEP.** The 2383 path is exact-build-ID gated and fail-closed on ambiguity (`desktop.rs:2322-2326,2383-2385,2453`), so 2334 should not take the 2383 heuristic. The heuristic is nontrivial but constrained by shape/lock/order checks; I see no evidence justifying revert from code inspection alone.

**No revert recommended.** The remaining work is test hardening and contract documentation, not rollback.
