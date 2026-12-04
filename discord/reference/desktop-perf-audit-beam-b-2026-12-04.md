Model: `reflection/beam-contributor:free`; read-only; 2026-12-04.

# Loader optimization review (read-only)

## Summary
- Current tree already contains the launcher stamp gate and symlink-safe file checks; most audit items are low-risk perf cleanups.
- Highest-value safe work: gateway byte path plus a static prefilter table, URL host/key gating, and cached channel sort keys.
- Highest-risk items: launcher stamp skipping migrations/perf, marker symlink races, SQLite migration error handling, and locator-cache trust.

## Safe to ship now (low risk)
1. Launcher fork trims that preserve checks (`discord-phoenix.sh:59,79,92-95,122`) — already mostly applied; keep per-path stats.
2. `logfile::is_log_path` single prefix gate (`logfile.rs:35-41`) — safe because the prefix is a necessary condition.
3. `divhide` first-byte guards and one `Flags` load (`divhide.rs:141-143,494-534`) — safe if `flags` is passed through.
4. URL `find_links` h/H first-byte guard (`urls.rs:15-24`) — no behavior change.
5. Channel sort cached keys (`gateway.rs:126-164`) — identical ordering.

## Ship after small fixes (medium)
6. Gateway UTF-8 byte path (`gateway_hook.rs:98-104,143-157`; `gateway.rs:226-265`) — invalid UTF-8 stays `Keep`.
7. URL host lowercasing once per URL and `percent_decode` only on `%` (`urls.rs:94-95,147,167,246-259,300-305`).
8. Cosmetic patch batching (`cosmetic_assets.rs:56-94`) — verify every site before writing.

## Do not ship as-is (risk)
9. Launcher stamp skip (`discord-phoenix.sh:185-252`; `quietctl.py:604-645`) — can skip perf enforcement or migrations under symlink/marker races.
10. Store SQLite migrations (`quietctl.py:272-333,408-471`) — `marker.open("x")` follows symlinks; no `O_NOFOLLOW`.
11. Locator cache (`locs.rs:79-141,248-282`) — cached misses and rebased addresses; must keep validation gates.
12. Store coalescing (`store_persist.rs`) — durability risk; measurement-gated only.

## Top five deep review

### 1. Launcher prepare gating
Files: `discord-phoenix.sh:185-252`, `quietctl.py:533-571`, `quietctl.py:604-645`.
- Current gate is fail-closed for missing `cksum` and unsafe stamps (`file_safe`), which is good.
- Bug: launcher marker existence uses `[ -e ]`, which follows symlinks, while Python accepts symlink markers (`quietctl.py:556,560`). Migration marker creation uses `marker.open("x")` (`quietctl.py:331,469`), which follows a symlink planted after the `is_symlink()` check.
- Risk: symlink TOCTOU; a partial migration can be declared complete.
- Fix: create markers with `os.open(..., O_NOFOLLOW | O_CREAT | O_EXCL, 0o600)`; validate in the launcher that marker paths sit under `$data`; write the stamp only after `prepare_markers` confirms regular, non-symlink markers. Add helper/config version to the stamp.

### 2. Launcher forks
Files: `discord-phoenix.sh:59,79,92-108,121-134`.
- Conditional `mkdir`, freshness-before-`file_safe`, and `euid` are already in place; `stat` calls use lstat, so symlinks are rejected.
- Remaining forks are low value; do not merge security stats into one call unless lstat semantics are preserved.
- Fix: keep `${UID:-$(id -u)}` fallback and document that Arch `/bin/sh` is bash. No correctness issue.

### 3. Gateway UTF-8 prefilter
Files: `gateway_hook.rs:98-104,143-157`; `gateway.rs:171-224,226-265`.
- Current `text()` performs a full UTF-8 pass; invalid UTF-8 already becomes `Keep` via `None`. A byte-slice change preserves behavior.
- Bug risk: a static prefilter table with wrong marker grouping can miss declutter fields, which is fail-open for privacy.
- Fix: build per-first-byte marker groups once with `OnceLock`, keep the 64 MiB bound, parse with `serde_json::from_slice`, and add tests asserting every current marker still triggers.

### 4. URL allocations
Files: `urls.rs:11-49,94-95,147,150-184,167-168,246-259,300-305`.
- `scoped_tracker` lowercases the host for every key, including non-scoped keys (`urls.rs:94-95`). Fix: lowercase the host once per URL and only enter the scoped path for `s`, `t`, `feature`, `pp`, `si`.
- `percent_decode` allocates for every key (`urls.rs:167`). Call it only when the key contains `%`.
- `custom_rules` is reparsed on every `fix_embeds` call (`urls.rs:304`). Cache parsed rules on `FixEmbeds` with `OnceLock<Vec<(String, String)>>`, like `Extras`.
- `find_links` can first-byte guard on `h`/`H` (`urls.rs:15-24`).
- Edge: the `at + 2 < bytes.len()` boundary is correct for indices through `at + 2`; keep the `%é` tests.

### 5. Channel sort keys
Files: `gateway.rs:126-164`.
- `key()` parses the channel id and type on every comparison; the sortedness check calls it twice per adjacent pair, and `sort_by_key` calls it O(n log n) times.
- Bug risk: a cached-key refactor must preserve the stable sort and numeric-id tiebreak.
- Fix: compute `Vec<(i64, u64)>` once, use `sort_by_cached_key` or sort indices, keep the `type` presence requirement and `i64::MAX` position default, and add a test for equal positions and id ordering.

## Symlink / SQLite / cache / running-client notes
- Launcher uses `stat` without `-L` (`discord-phoenix.sh:41-58`), so symlinks are rejected; good.
- Quietctl migrations use `owned_path` (lstat) for store, folder, and cache (`quietctl.py:265,280,410,422`) with SQLite URI `mode=rw`; good.
- Marker creation and stamp parsing remain TOCTOU-prone; fix with `O_NOFOLLOW` and path validation.
- Running client path: prepare is skipped when `running=1` (`discord-phoenix.sh:185`), cleanup is skipped, and missing `pgrep` keeps the conservative `running=1`.
- Locator cache (`locs.rs`) validates addresses and reuses misses; any optimization must not bypass `gpui_ok`, `http_ok`, or `va_scaler_ok`.

## Ranked action list
1. Fix marker TOCTOU and stamp path validation.
2. Gateway byte path plus static prefilter table, with tests.
3. URL host/key/percent-decode gating plus `custom_rules` cache.
4. Cached channel sort keys.
5. Launcher fork trims only if security checks stay separate.
6. Leave locator cache and store coalescing unchanged pending measurements.
