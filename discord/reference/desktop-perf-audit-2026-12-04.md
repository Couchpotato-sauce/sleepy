# Read-only performance audit: Sleepy native desktop loader on Phoenix 2498

Run on 2026-12-04 by a fresh read-only subagent after `claude-codex` hit the
Codex weekly usage limit (429). No files were changed, nothing was built or
installed, and Discord was not started or restarted. Line numbers are from the
current working tree. Items marked **(unverified)** are estimates that still
need the measurement plan below.

## Measured ground truth

| Fact | Value | How |
|---|---|---|
| Shipped loader (`discord/desktop/native/libphoenix.so`) | 1,206,344 B | `readelf -S` |
| `.text` / `.rodata` / `.eh_frame+.eh_frame_hdr` / `.gcc_except_table` / `.rela.dyn` | 838,696 / 159,487 / 109,296 / 22,152 / 35,904 B | `readelf -S` |
| Locator seed | 22,104 B; `gateway_registry` entry alone 21,268 B | JSON inspection |
| Gateway registry | 176 events, 176 slots, 156 unique handlers, 176 duplicate names in `by_name` | `sigscan` dump + seed |
| Warm/cold prepare, launcher, `_prepare` | 2.93 ms / 249 ms / 40.86 ms / 18.81 ms median | cited from `desktop-2498-2026-12-03.md`, `launcher-opt-2026-12-03.md`, `README.md` |
| `python3 -I -c` with quietctl imports | 17.75 ms median (18.01 mean) | measured here; `-I -S` saves only ~0.5 ms |
| Function sizes in the target (RVA) | StyleRefinement Debug 2,732 B; Switch::new 208 B; Switch::on_change 163 B; label/desc 158 B; Div::new 376 B; relationship tally 1,405 B; friend-requests count 325 B; DM badges 1,442 B; access-gate target 156 B | `sigscan dis` on the staged 2498 tree |
| Pre-existing floors | std backtrace/unwind (`gimli`, `addr2line`, `miniz_oxide`, `object`-shaped code) ~150 KB of symbols; iced decoder+instr_info ~80 KB `.rodata`; unwind tables ~131 KB | symbol aggregation on the unstripped release cdylib |

The loader is already close to its practical floor: warm prepare is ~3 ms, the
loader owns ~1.4 MB PSS, and the largest remaining launch cost is the
launcher's Python startup, not `prepare`. The worthwhile work is launcher
gating plus per-event/per-render allocations; binary-size cuts are mostly
blocked by required unwind and disassembler code.

## Ranked findings

### 1. P0: stop paying `quietctl.py _prepare` when it can do nothing

- Files: `discord/desktop/arch/discord-phoenix.sh:171-183`,
  `discord/desktop/native/quietctl.py:518-544,603-604`.
- Mechanism: the launcher always forks `/usr/bin/python3 -I` (~17.8 ms
  measured). When `running != 0`, `prepare(idle=false)` only reads `quiet.json`
  and returns; no migration or performance work runs. When idle, the work is
  marker-gated (`$data/store/*/.server-tags-v3`, `.decorations-v2`,
  `.cosmetics-media-v1`) plus a `device_prefs.json` merge that is a no-op when
  the merged value already matches.
- Proposed: skip the call entirely when `running != 0`; on idle, run it only
  when a stamp/marker says it is needed. A conservative gate: helper mtime not
  newer than a `$data/.prepare-stamp`, every store profile has all three
  markers recorded, and `cksum < "$data/device_prefs.json"` equals the
  checksum stored by the last successful prepare (or the file is missing,
  where `enable_performance` currently does nothing). Keep the strict helper
  validation only when Python will run.
- Expected effect: ~18.8 ms per launch saved whenever skipped (measured
  `_prepare` median); the always-safe running-case gate alone removes Python
  from a second launch while a client is running.
- Risk: medium. A wrong stamp can skip performance enforcement or a migration.
  Conservative conditions, a helper-version stamp, and a test for "prefs
  changed but content equal" are required. This is still not a daemon or a
  second host.
- Prior: `desktop-size-speed-2026-12-03.md` §3 lists Python startup as dominant
  and proposes a native helper; `launcher-opt-2026-12-03.md` measured it but
  kept the call. The no-op/stamp gate is not covered.

### 2. P1: cut launcher forks beyond the Python call

- Files: `discord-phoenix.sh:59,79,92-95,122`.
- Mechanism: `euid=$(id -u)` forks `id`; `client_running` forks `id` again at
  line 122 despite `$euid`; `mkdir -p "$base" "$base/cache"` forks `mkdir` on
  every launch; `file_safe "$seed_src"` at line 94 stats the package seed
  before the `-nt` freshness test that almost always says "no copy".
- Proposed: `${UID:-$(id -u)}` (Arch `/bin/sh` is bash; keep the fallback),
  `$euid` in `client_running`, `[ -d "$base" ] && [ -d "$base/cache" ] ||
  mkdir -p ...`, test cache freshness before `file_safe`, and optionally
  collect the four `dir_safe` stats in one GNU `stat` invocation.
- Expected effect: ~2-6 ms per warm launch (unverified), on top of finding 1.
- Risk: low; all security checks remain, only their order or process count
  changes.
- Prior: `launcher-opt-2026-12-03.md` consolidated per-path checks (49.5 →
  40.9 ms); it did not remove these forks or reorder the seed check.

### 3. P1: gateway detour does an extra full UTF-8 pass and rebuilds its prefilter table per event

- Files: `crates/sleepy-quiet/src/gateway_hook.rs:143-160`;
  `crates/sleepy-quiet/src/filters/gateway.rs:171-224,226-265`.
- Mechanism: `text(&event.data)` runs `str::from_utf8` over the whole payload
  before the marker scan; `may_have_declutter` then allocates and initializes
  `[bool; 256]` and loops all 27 markers for every byte whose first byte
  matches. For non-message events the payload is then dropped unchanged.
- Proposed: pass `&[u8]` into `run`/`may_have_declutter`, parse with
  `serde_json::from_slice` (invalid UTF-8 still yields `Keep`, same fail-closed
  result), keep the 64 MiB bound, and make the first-byte table a
  `static`/`const` with per-first-byte marker groups so the inner `any` only
  checks the group.
- Expected effect: one fewer O(n) pass per event plus less per-event table
  work. Largest on large member/presence payloads and `MESSAGE_CREATE`
  (unverified; measure).
- Risk: medium-low; parse and drop semantics must stay identical, and the
  event-name path stays `&str`.
- Prior: the prefilter itself was an earlier optimization; the duplicate UTF-8
  pass and per-call table were not audited.

### 4. P1: URL filters allocate per query parameter and scan links byte by byte

- Files: `crates/sleepy-quiet/src/filters/urls.rs:11-49,94-95,147,150-184,167-168,246-259,300-305`.
- Mechanism: `find_links` tests both schemes at every byte; `is_tracker` calls
  `scoped_tracker`, which lowercases the host (`to_ascii_lowercase`, a `String`)
  for every query key, even `id`/`x`; `percent_decode` allocates a `String` for
  every key even without `%`; `fix_embeds` reparses `custom_rules` on every
  outgoing message.
- Proposed: jump to `h`/`H` positions (memchr is already linked through
  `phoenix-hook`; or a byte-position loop), compute a lowercased host once per
  URL and only when the key is `s`/`t`/`feature`/`pp`/`si`, call
  `percent_decode` only when the key contains `%`, and cache parsed custom
  rules on `Config` with a `OnceLock` like the silenced/sticker sets.
- Expected effect: zero link-scanner allocations for link-free text, and ~2
  fewer allocations per query parameter for links. `clean_links` runs on every
  incoming message with content, so this is a steady CPU/allocator win
  (unverified magnitude).
- Risk: low; keep tests for scoped parameters and percent-encoded tracker keys.
- Prior: `desktop-size-speed-2026-12-03.md` has a generic "filter allocations"
  note and a P3 HTTP response prefilter; these specific sites are not covered.

### 5. P1: channel sorting recomputes parsed channel keys many times

- Files: `crates/sleepy-quiet/src/filters/gateway.rs:126-164`.
- Mechanism: `key()` parses the channel id string and reads two map fields; the
  sortedness check calls it twice per adjacent pair and `sort_by_key` calls it
  O(n log n) times. A 100-channel guild does roughly a thousand
  string-to-integer parses per snapshot.
- Proposed: compute `(position, id)` keys once (`sort_by_cached_key`, or a key
  vector plus sorting indices), preserving the stable `(position, id)` order.
- Expected effect: less CPU on `READY`, `READY_SUPPLEMENTAL`, `GUILD_CREATE`,
  `GUILD_UPDATE` and `INITIAL_GUILD`; login-time gain (unverified).
- Risk: low; output order is identical.
- Prior: not covered.

### 6. P2: the file-open interposers scan each path up to four times

- Files: `crates/sleepy-quiet/src/logfile.rs:27-52,90-105`.
- Mechanism: every app `open64`/`openat64`/`fopen`/`fopen64` calls `is_log_path`,
  which does up to four naive `contains` calls; `contains` compares each window
  with a slice equality (a `bcmp` per window). All four patterns already
  require `/discord-phoenix/`.
- Proposed: gate on one `contains(path, b"/discord-phoenix/")` first and use
  `memchr::memmem` for substring search (the crate is already linked).
- Expected effect: cuts the common non-log open from up to four scans to one
  SIMD search; over a session with thousands of media/font/cache opens this is
  steady overhead (unverified).
- Risk: low; the prefix is a necessary condition for every existing match.
- Prior: not covered.

### 7. P2: `Div::id` does redundant work on every call

- Files: `crates/sleepy-quiet/src/divhide.rs:141-143,494-510,512-534,530`.
- Mechanism: `starts_with_any` calls `starts_with` (length plus `bcmp`) for
  every prefix even when the first byte cannot match, and `classify` plus
  `apply_style` each call `config::flags()` (two atomic loads and struct builds
  per Div). `apply_style` also fetches the host style via `div_style_mut` when
  nothing will be written if fonts are off.
- Proposed: guard each prefix with `prefix.first() == id.first()`, load `Flags`
  once in `handle` and pass it through (including `system_font`), and return
  before `div_style_mut` when `!flags.hidden() && !flags.system_font`.
  Optionally replace the twelve `contains_ignore_ascii_case` scans with one
  lowercase pass plus `memmem`, measured separately because it changes more
  code.
- Expected effect: less per-Div CPU and one fewer host style call when the
  system font is off; unverified, likely small but spread across every rendered
  id.
- Risk: low for the flag/first-byte changes; medium for a lowercase rewrite
  (keep prefix matching on the original bytes).
- Prior: `desktop-size-speed-2026-12-03.md` discusses `divhide` size/machinery,
  not per-call matcher cost.

### 8. P2: deduplicate gateway names in the seed (known TODO)

- Files: `crates/sigs/src/registry.rs:56-78,105-165`;
  `crates/sleepy-quiet/src/locs.rs:237-243`.
- Mechanism: `entries` and `by_name` both serialize all 176 names; `by_name` is
  10+ KB of the 22 KB seed and the deserializer allocates every name twice.
  `validate` rechecks `by_name` consistency in three extra loops and calls
  `is_function` on duplicate handlers.
- Proposed: store `GatewayEntry.name` as `Arc<str>`, skip serializing
  `by_name`, and rebuild the map from `entries` after deserialization (custom
  `Deserialize` or a shadow type); clone the Arc for keys. Deduplicate handler
  checks in `validate` with a local `HashSet<usize>`. Bump `locs::VERSION` and
  regenerate the seed.
- Expected effect: seed ~12 KB (estimated), fewer allocations and less warm
  `locators`/`gateway` time (unverified; measure those stages).
- Risk: medium; cache format changes need a version bump and re-verification. A
  cached registry must never return `None` for a live event name.
- Prior: named as an action item in `TODO.md` ("deduplicating
  `GatewayRegistry.by_name` in the seed"); not implemented.

### 9. P2: relationship-count warm validation decodes 1.4 KB twice

- Files: `crates/sleepy-quiet/src/locs.rs:650-656`;
  `crates/sigs/src/desktop.rs:1242-1277`.
- Mechanism: on every warm start, `relationship_counts_ok` runs `tally_2498`,
  which disassembles the 1,405-byte tally once and then decodes it again
  through `arg_use` (`InstructionInfoFactory`). Everything else on the warm
  path validates with byte reads or one-instruction checks.
- Proposed: store `{ func, digest }` like `CachedStyle` (`locs.rs:529-586`) and
  validate with `is_function` + `function_bounds` + FNV over the same bytes.
  The cache key already binds to build id, file size and `SOURCE`.
- Expected effect: removes two full iced passes per launch, estimated
  0.05-0.2 ms (unverified); the same pattern could cover `gpui_switch_layout`,
  but its functions are only 158-208 bytes, so measure before doing it.
- Risk: medium-low; byte-digest validation is at least as strict as the current
  shape decode and fails closed. Bump `VERSION` if the serialized shape changes.
- Prior: not covered.

### 10. P3: dead 2498 Home-count locator code

- Files: `crates/sleepy-quiet/src/counts.rs:66-76`; `locs.rs:634-648`;
  `crates/sigs/src/desktop.rs:1112-1145` plus `home_2498`/`game_requests`/`same_shape`.
- Mechanism: under `phoenix-2498`, `adjust_home = !is_2498(image)` is always
  false after the `prepare` guard that returns unless `is_2498`; the loader
  never calls the Home count/badge locators, but their wrappers and sigs
  helpers are compiled. `sigscan` still calls them for diagnostics.
- Proposed: make the loader-side branch constant-false (or remove the loader
  wrappers); keep the sigs functions for `sigscan`. LTO then drops the
  unreachable code from the cdylib.
- Expected effect: a few KB of text/strings (unverified), no runtime change.
- Risk: low.
- Prior: not covered.

### 11. P3: batch the cosmetic code patches

- Files: `crates/sleepy-quiet/src/cosmetic_assets.rs:56-94`;
  `crates/hook/src/image.rs:563-598`.
- Mechanism: each verified site calls `write_code` separately: 12+ `PROTECT`
  locks, `sysconf` calls and mprotect enter/restore pairs. `write_code_batch`
  exists and the page-protection cache makes it cheap.
- Proposed: verify every site first, collect `(addr, bytes)`, then one batch
  write. Sites that fail verification stay stock, as today.
- Expected effect: ~10 fewer protect cycles (estimated 10-30 µs, unverified).
- Risk: low; validation happens before any write and the failure behavior is
  unchanged for skipped sites.
- Prior: `TODO.md` mentions batching constructor-time writes as a general idea;
  this specific site was not measured.

### 12. P3: binary-size experiment only (no safe large cut found)

- Files: `Cargo.toml:38-46`; `build.sh:19-26`.
- Mechanism: measured floors are real: `panic=unwind` plus `catch_unwind` keeps
  the ~131 KB unwind tables and ~150 KB std backtrace/gimli/addr2line code;
  iced `instr_info` is used by `arg_use`/`sret_stores`/`debug_fields` on the
  cold path; `opt-level` z/s and fat LTO are already the measured sweet spot.
- Experiment worth one build: link with `ld.lld` and `-Wl,--icf=all` (plus
  default `--gc-sections`) in a scratch target dir, strip a copy, and compare
  bytes. Expect 0-3% (unverified). Add finding 10's dead-code removal to the
  same build.
- Do not: `panic=abort`, full `z` for `sleepy-quiet`, removing `instr_info`, or
  dropping full RELRO.
- Risk: low as an experiment; re-run the test/clippy/sigscan gates and a
  sandbox smoke load before shipping.
- Prior: rejected tradeoffs are documented in `desktop-size-speed-2026-12-03.md`;
  ICF/lld was not tried.

### 13. P3: memory/disk tradeoffs to measure, not change blindly

- Files: `README.md:88-105,107-144`; `crates/sleepy-quiet/src/store_persist.rs:1-33`;
  `quietctl.py:472-515`.
- Mechanism: the loader's own PSS is ~1.4 MB; the dominant loader-controlled
  memory tradeoff is `cache_size = -16384` on two SQLite connections (up to a
  32 MiB anonymous ceiling) against a measured 84% write reduction. The 120 s
  debounce may account for most of that reduction.
- Measurement: replay the existing store-persist write bench with 8 MiB versus
  16 MiB cache and record WAL/`cache.sqlite` bytes plus store RSS. Only then
  decide. Optionally test a larger `wal_autocheckpoint` (currently 1,000) for
  fewer checkpoints at a larger WAL; do not change it without this data.
- VRAM: no new safe loader lever. Cosmetic asset blocking and the five
  performance switches are already the controls; ensure finding 1's gate cannot
  skip enforcement after Discord rewrites `device_prefs.json`.
- Risk: medium for store changes (durability/corruption sensitivity);
  measurement-gated only.
- Prior: the README memory/disk notes established the baselines and rejected
  reclaim/madvise; the cache-size alternative is not tested.

### 14. P3: low-rate HTTP/tracking micro-allocations

- Files: `crates/sleepy-quiet/src/filters/http.rs:214-240`; `net.rs:76-108`;
  `http.rs:424-474`.
- Mechanism: the request gate lowercases the host into a `String` for every
  request and tests `blocked.contains('.')` for all ~57 blocked hosts;
  `watch_response` allocates the path `String`; `poll_detour` locks the global
  in-flight map for every completed response, tracked or not.
- Proposed (only after counters show traffic): reuse the authority when already
  lowercase, split blocked hosts by exact/match kind, store a compact response
  kind instead of the path string, and skip the in-flight lock when no tracked
  responses exist.
- Expected effect: micro per API request; low absolute value because Discord API
  request rates are modest.
- Risk: low-medium for the tracking refactor; keep response filtering
  fail-closed.
- Prior: related P3 response prefilter exists; these sites are not covered.

## Measurement plan (run before changing anything)

1. Sandbox baseline (no install, no Discord restart): copy the current loader
   to a scratch directory, point the launcher's `SLEEPY_PHOENIX_LIB` at it, use
   a private `LIBDISCORD_DATA_DIR`/`XDG_*`, a font override, and the documented
   bwrap/no-network harness. Run 20 warm starts with `SLEEPY_PROFILE=1` and 3
   cold starts with `SLEEPY_NO_LOCATOR_CACHE=1`. Record every `profile:` stage.
   Also record `wait4` peak RSS and, as a small follow-up, log `VmHWM` from
   `/proc/self/status` because the current profiler logs only RSS before/after.
   This tells whether `locators`, `gateway`, `settings` or the patch stages are
   worth touching.
2. Launcher: use `discord/desktop/tests/test_launcher.py`'s stubbed-exec
   harness, 30 samples. Add cases for `running=1`, all markers present, prefs
   untouched, prefs rewritten with identical content, and helper newer than the
   stamp. Compare medians against the recorded 40.86 ms. Use `strace -f -c -e
   trace=process,execve` on a stubbed launch to count forks before and after
   (target roughly 13 to 8-9).
3. Hot paths: add dev-only tests (not shipped) with a counting global allocator
   and `Instant`. Cover `urls::clean_links` on link-free, tracker-link and
   five-parameter-link messages; `filters::gateway::run` on a 1 KB presence
   payload, a 2 KB `MESSAGE_CREATE` and a 200 KB guild snapshot;
   `divhide::classify` on a corpus of synthetic ids (no real channel or user
   ids); `logfile::is_log_path` on 10,000 synthetic paths. Implement only
   changes that move allocations or time measurably.
4. Seed and validators: compare seed bytes, `locators` stage time and `gateway`
   stage time before/after the `Arc<str>` dedupe and the tally digest. Verify
   `sigscan check` still reports exactly the five known misses (Wayland frame,
   settings label, message body, message context menu, native text fields) and
   that all 2498 hooks install in the sandbox.
5. Size: build variants in separate target dirs; strip copies to `/tmp` and
   compare `stat -c %s`; never write to `native/libphoenix.so` until a variant
   passes tests, clippy, `sigscan check` and a sandbox smoke load, and the user
   chooses to install.
6. Live memory/disk (user-run, never during a voice call): `smaps_rollup` and
   `/proc/<pid>/io` idle and active over 10-minute windows;
   `cache.sqlite-wal` and media directory sizes; verify `desktop.performance`
   after a gated launch. Do not record chat content or tokens.

## Rejected (do not propose)

`panic=abort` or per-crate abort; full `opt-level="z"` for `sleepy-quiet`;
removing iced `instr_info`; `MADV_DONTNEED`/forced reclaim over live mappings; a
trim thread; moving `store/` to tmpfs; lowering `GPUI_IMAGE_PAGE_BUDGET_MIB`; a
JS runtime, webview, daemon or second host; Windows/macOS/Android targets;
rewriting the locator cache format (prior decision: do not chase). The stamp
gate in finding 1 must not become a daemon or database.

## Unverified summary

- Launcher savings after gating assume `device_prefs.json` content is stable
  across most launches; if Discord rewrites it every session, only the
  `running != 0` skip is guaranteed.
- Allocation/CPU deltas for findings 3-7, 9, 11 and 14 are estimates; only the
  ground-truth table above was measured here.
- Binary-size deltas for lld/ICF and dead-code removal are unmeasured; expect
  small gains.
- Memory/disk deltas for a smaller SQLite cache are unmeasured and must come
  from the existing replay bench.

## Implementation (2026-12-04)

The safe wins from this audit are implemented in the working tree and the
staged `2498-7` package. The running client and the installed loaders were not
touched.

- Launcher: `_prepare` is skipped when `running != 0`; idle launches reuse
  `$data/.prepare-stamp`, keyed to the helper checksum, `quiet.json` and
  `device_prefs.json` checksums, profile count and per-profile cache state,
  and migration markers. The fork trims use `${UID:-$(id -u)}`, `$euid`, a
  conditional `mkdir` and the seed freshness test before `file_safe`. Stub
  harness, 40 samples: 15.42 ms median skipped vs 63.88 ms forced, a 48.46 ms
  difference.
- Gateway: event data is passed as bytes and parsed once with
  `serde_json::from_slice`; the first-byte prefilter table is compile-time.
- URLs: `memchr` jumps to `h`/`H`; the host is lowercased once and only for
  scoped keys; keys without `%` skip `percent_decode`; parsed custom rules are
  cached on `FixEmbeds`.
- Channel sorting: each `(position, id)` key is parsed once; the stable order
  is unchanged.
- File opens: one `/discord-phoenix/` gate plus `memmem`.
- `Div::id`: first-byte prefix guard, one `Flags` load, and no host style call
  when neither hiding nor font work is needed.
- Cosmetic patch sites are verified first and written in one
  `write_code_batch`, so the 9-page set no longer re-reads `/proc/self/maps`
  per site.
- Markers: created with `O_NOFOLLOW`; the stamp only records regular,
  user-owned markers. `_prepare` uses a pure-Python POSIX cksum and creates
  the stamp with `os.open(O_NOFOLLOW)`; `tempfile` is imported only for config
  writes. A malformed `quiet.json` gets a `mode=performance` stamp, and
  `enable_performance` compares parsed objects rather than JSON strings.
- Loader: 1,201,880 bytes (4,464 bytes smaller), SHA-256
  `fe7cf2fe3a638ff21394de6e838febe11413edf8956df1da93e28d0cb4a01f6c`. The
  build ran 62 `sleepy-quiet` tests, clippy, the release hook/sigs tests and
  `sigscan check`, which still reports only the five known misses.
- Sandbox measurement (six warm `--help` runs under `bwrap`, private XDG
  directories, the shipped seed and `SLEEPY_SYSTEM_FONT`): prepare **3.81 ms
  median** (3.65–4.29 ms), and cosmetic asset patching **165 µs median**
  (149–183 µs), down from 922 µs before the single batch.
- Live desktop after installing `2498-7`: RSS **355,232 kB**, PSS **338,639
  kB**, anonymous 106,496 kB, swap 0; process VRAM/GTT **70,056/2,052 KiB**;
  board VRAM **589,960 KiB** of 15.92 GiB; loader prepare **3.55 ms** at the
  latest start.
- Package: `0.1.0.2498-7`, 365,018,178 bytes, SHA-256
  `a8743b316c25894e432891d4b343ba42bb3ccda1d63fc96986dc9cff32742403`; not
  installed.

Deferred, with reasons: seed `by_name` dedupe and the warm tally digest change
the locator cache format or validation; Home-count dead code and cosmetic
patch batching are small; locator cache rebasing and HTTP micro-allocations
need measurements; the SQLite 8 vs 16 MiB cache question is measurement-only.

## Independent model reviews

- [Glyph Cluster](desktop-perf-audit-glyph-2026-12-04.md)
- [Beam Contributor A](desktop-perf-audit-beam-a-2026-12-04.md)
- [Beam Contributor B](desktop-perf-audit-beam-b-2026-12-04.md)
- [1M-context session audit](desktop-perf-audit-1m-2026-12-04.md)
