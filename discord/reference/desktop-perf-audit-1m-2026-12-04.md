# 1M-context loader audit, December 4, 2026

Read-only second-opinion audit by the 1M-context session model after the first
optimization pass. The tree was audited at the 19:39 state, so its P0/P1 items
below are the ones the first pass had not yet covered. No files were edited by
the auditor.

## Top findings

1. **Per-page `/proc/self/maps` re-parsing (P0/P1).** The page-protection
   cache only caches requested pages; every new page in a later batch re-reads
   and re-parses the whole maps file. `cosmetic_assets` issued 12 separate
   `write_code` calls across 9 pages, and the isolated stages measured
   `cosmetic assets` 922 µs and `settings` 229 µs. Fix A: verify all cosmetic
   sites, then one `write_code_batch`. Fix B: infer protections for pages fully
   inside a non-writable image segment; keep maps for writable/RELRO pages.
   Fix B is medium risk and was deferred.
2. **`_prepare` is interpreter and import cost (P0).** Measured: bare Python
   5.87 ms, `json/os/stat/sys` 9.99 ms, `+pathlib` 11.92 ms, `+tempfile`
   14.37 ms, `+subprocess` 13.32 ms, full quietctl 18.09 ms. The logic is about
   1 ms. Replace the `subprocess`/`cksum` call with a pure-Python sum or pass
   the launcher's sums; avoid `tempfile` for the stamp; lazy-import it in
   `save`.
3. **Decide work before `pgrep` (P1).** Compute the stamp/cleanup need first;
   run `pgrep` and helper validation only if something is needed. Expected
   1-5 ms warm; deferred because the running/prepare ordering is delicate.
4. **Stamp identity holes (P1).** The helper mtime can miss a preserved-mtime
   upgrade; a profile that gains `cache.sqlite` later can keep the same profile
   count and marker list; `encoding="ascii"` breaks on non-ASCII paths; a
   persistently malformed `quiet.json` forces Python every idle launch. The
   audit recommends a helper checksum, per-profile cache state, UTF-8 and a
   performance-only stamp for invalid config.
5. **Warm validation decodes (P1).** Pending-count and relationship-count
   validators still disassemble functions; store `{func, digest}` like
   `CachedStyle`. Deferred.
6. **Seed size correction (P2).** `by_name` is 5,019 B, not 10+ KB; dedupe
   saves about 5 KB of seed and 4 KB of heap. Deferred (cache-format bump).
7. **HTTP response prefilter (P2).** Large clean responses still pay a full
   JSON parse and tree walk; a path-class-aware byte prefilter is the largest
   remaining runtime CPU win. Deferred (must preserve list-emptying paths).
8. **Gateway marker grouping (P2).** The first-byte table is now compile-time,
   but the inner scan still tests all 27 markers. Deferred; small.
9. **Prefs serialization compare (P2).** Compare parsed objects, not JSON
   strings, so a reordered but equal object does not trigger a rewrite.
10. **HTTP request/in-flight micro-costs (P2/P3), TextBlock/font micro-work
    (P3), binary-size experiments (P2/P3), and the SQLite 8 vs 16 MiB
    measurement (P2/P3).** Deferred or measurement-gated.

## Implemented from this audit

- Cosmetic patch sites are verified first and written in one
  `write_code_batch`, removing the per-site maps reads for that set.
- `file_sum` is a pure-Python POSIX cksum; `tempfile` is imported only when a
  config write needs it; the stamp is written with `os.open(O_NOFOLLOW)`
  instead of `tempfile`.
- The stamp records the launcher's helper checksum, per-profile `cache=`/
  `nocache=` state, and UTF-8 paths. A malformed `quiet.json` gets a
  `mode=performance` stamp, so it no longer forces Python every idle launch.
- `enable_performance` compares parsed objects, not JSON strings.

Deferred: maps-segment inference, `pgrep` reordering, warm validation digests,
seed dedupe, the HTTP response prefilter, gateway marker grouping, and the
measurement-only items.
