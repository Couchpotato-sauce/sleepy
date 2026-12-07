# Desktop performance and startup audit, December 6, 2026

## Scope and method

Read-only review of the 2498 loader, launcher, seed and build path. A free
Tinsel Alpha run stopped after a progress trace. The free Flint 1.1 retry
returned a report; its five concrete recommendations are included below after
checking the cited code. `claude-codex` verified the low-risk items. The rest
of the findings are the current-tree review. The implemented changes were
built, gated and installed; the running Discord mapping was not replaced.

## Current state

- The loader is near its practical floor: warm prepare is 3.91 ms median
  (3.81-4.41 ms, six release sandbox runs with the seed and a font override),
  the seed reuses in O(1), and the loader owns about 1.4 MB PSS.
- The December 4 audit's safe wins are present: the launcher skips
  `quietctl.py _prepare` while a client runs and reuses an idle stamp
  (`arch/discord-phoenix.sh:185-262`), the gateway detour parses data as bytes
  with the AVX-512 prefilter (`gateway_hook.rs:103-174`,
  `filters/gateway.rs:358-441`), URL cleaning decodes only keys with `%` and
  lowercases a host once (`filters/urls.rs:174-182`), channel keys are parsed
  once per snapshot (`filters/gateway.rs:230-250`), the file-open interposer
  gates on one `/discord-phoenix/` search and uses `memmem`
  (`logfile.rs:27-38`), and `Div::id` checks the first byte of every prefix
  before `starts_with` and loads the flags once per call (`divhide.rs:151-159`,
  `555-588`).
- Current gates: 72 `sleepy-quiet` tests, 13 image tests, 14 desktop `sigs`
  tests and the release hook/sigs suites pass. `sigscan check` reports only
  the five known 2498 misses (Wayland frame, settings label, message body,
  message context menu, native text fields).

## Flint 1.1 free-agent report

1. **Precompute the HTTP blocked-host and blocked-path tables.**
   `filters/http.rs:225-243,284-289`. `on_request_url` allocates a lowercase
   `String` for every request and scans `BLOCKED_HOSTS`; `on_request` scans
   `BLOCKED_PATHS`. The `split('\n')` is lazy, not a `Vec`, but the lowercase
   allocation and the linear scan are per request. Compare with
   `eq_ignore_ascii_case` against static tables. Expected: one allocation and
   one list scan removed per request. Risk: low. Confidence: high on the
   allocation, medium on the scan saving.
2. **Collapse the `Div::id` substring scans.** `divhide.rs:162-172,183-190,
   203,208`. `is_decoration` runs 10 case-insensitive window scans over the
   whole id, plus the boost/shop needles, for every element. A single
   lowercased copy plus needle checks would remove the repeated scans. Risk:
   medium; the case behavior must stay identical.
3. **Merge the three launcher `cksum` forks.** `arch/discord-phoenix.sh:207-216`
   runs `cksum` three times on an idle launch (config, prefs, helper). One
   `cksum file1 file2 file3` with three parsed lines keeps the stamp values and
   removes two forks. Expected: ~1-2 ms per idle launch. Risk: low.
4. **Cache the relationship tally like `CachedStyle`.** `sigs/src/desktop.rs:
   1242-1277` and `locs.rs:650-655` re-run a disassembly and an
   `InstructionInfoFactory` pass over the ~1.4 KB tally on every warm start.
   Store `{func, digest}` and validate with `is_function` + `function_bounds`
   + an FNV over the same bytes. Expected: 0.05-0.2 ms per start. Risk:
   medium-low; byte-digest validation fails closed.
5. **Skip the global in-flight lock when nothing is tracked.**
   `net.rs:76-108`. `track_response` and `take_response` take the `IN_FLIGHT`
   mutex even when no record exists. An `AtomicUsize` tracked-count lets the
   common response path skip the mutex. Expected: a micro per-response saving;
   risk low.

## Additional deferred work

- **Deduplicate the seed's gateway names.** `locs.rs` and `registry.rs`
  serialize both `entries` and `by_name`; the map is about 12 KB of the 22 KB
  seed and every name is deserialized twice. Store the name once, rebuild the
  map after deserialization, and bump `locs::VERSION`. Expected: a smaller seed
  and fewer warm allocations. Risk: medium; cache format change.
- **Drop the dead 2498 Home-count locators from the loader.** The branch is
  constant-false under `phoenix-2498`; keep the wrappers for `sigscan` and let
  LTO drop the loader-side calls. Risk: low.
- Cosmetic patch batching and the SQLite cache-size change stay deferred until
  a profile run shows the patch loop or the store flush in the prepare
  timeline.

## Already optimal / do not change

Gateway memchr/AVX-512 prefilter, channel key precompute, logfile single gate
plus `memmem`, `Div::id` first-byte guard and one flag load, URL link scan and
lazy host lowercase, launcher `_prepare` gating/stamp, store-persist
coalescing, the font-family cache and the locator cache rebasing. Keep the
rejected tradeoffs rejected: no `panic=abort`, `MADV_DONTNEED`/forced reclaim,
trim thread or locator-cache rewrite.

## Implemented after verification

`claude-codex` verified the HTTP allocation-free host comparison, the
launcher `cksum` merge and the dead Home-count cleanup. They are implemented:

- the HTTP gate compares the original host case-insensitively and keeps the
  packed blocked lists, with no per-request lowercase `String`;
- the launcher uses one `cksum` call for the three idle stamps, with a
  per-file fallback for missing, symlinked or ambiguous inputs;
- the loader no longer installs the pre-2498 Home-count hooks; the 2498 shared
  count already covers Home, and the offline locators remain for `sigscan`.

Gates: 72 `sleepy-quiet` tests, 13 image tests, 14 desktop `sigs` tests and
clippy pass; `sigscan check` is unchanged with the five known 2498 misses.
Loader `6d3712faa1082d7f0fe70eecd26ccfda438c8f22a81e78c609c14d5df1c5921a`
(1,183,776 bytes) was installed for this pass. The later rebuild
`4bf406790083cffd99e88473babbe9cc453b27218b1a3e8a92741f25efbaa596`
(1,197,472 bytes) carries the same fixes plus the numeric experiment matcher
and the `sortGuildChannels` gate. The current
`b9deb55e2a99ed6add10362c21ee3ac41a20ffd6c59f7b5469fedf0f9fbc5e65`
(1,197,472 bytes) adds the default-off sort after the live scroll test; see
the [sidebar note](desktop-sidebar-hoist-2026-12-06.md). The remaining items
are measure-first.

## Measurement gaps

- Sandbox baseline: private `XDG_*`/`LIBDISCORD_DATA_DIR`, a font override and
  the documented no-network harness; 20 warm starts with `SLEEPY_PROFILE=1`,
  3 cold starts with `SLEEPY_NO_LOCATOR_CACHE=1`, and record every `profile:`
  stage plus `VmHWM`.
- Launcher: `strace -f -c -e trace=process,execve` on a stubbed launch; target
  roughly 13 to 8-9 forks.
- HTTP: a dev-only counting allocator/timer around `on_request_url`,
  `on_request` and `clean_path` for a normal URL, a blocked host and a blocked
  path.
- `Div::id`: a counting-allocator test over a corpus of synthetic ids.
- Tally and seed: compare warm-start stage times before and after the digest
  cache, and seed bytes for the `by_name` dedupe.

## Recommendation

The verified items are implemented. The remaining order is the in-flight
counter and the tally digest (measure first), then the divhide single pass.
The seed dedupe needs a `locs::VERSION` bump and a regenerated seed; do it only
with the full gate set. Do not trade the 3.9 ms prepare for binary-size tricks.
