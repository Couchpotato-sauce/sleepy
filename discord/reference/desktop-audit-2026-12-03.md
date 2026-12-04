# Sleepy Desktop Phoenix loader — read-only audit (2026-12-03)

Read-only audit by Command Code's free `stealth/glyph-cluster:free` agent on
2026-12-03 ($0.00). It did not run builds or tests; validate before applying.

Scope: `discord/desktop/source/**`, `discord/desktop/native/quietctl.py`, `discord/desktop/arch/{discord-phoenix.sh,PKGBUILD}`, desktop reference docs, and tracked desktop docs named in the prompt. I did not modify files, did not run builds/installs/formatting, and did not inspect Android. Evidence comes from source reads, `rg`, `git log -5`, and existing reference docs; I did not run `cargo test/clippy`, `sigscan check`, or a live client.

## 1) Version-specific code map and feature-gating proposal

### 1.1 Build-ID / version-aware map

| Area | Current behavior | Evidence | Version sensitivity | Proposed gate |
|---|---|---:|---|---|
| Build-ID constant + helper | `LINUX_2334_BUILD_ID` and `is_2334()`; newer builds only affect emoji exemption decision. | `crates/sigs/src/desktop.rs:62-73` | Build-specific constant; helper is semantic gate. | `#[cfg(feature="phoenix-2334")]` defines 2334 ID/helper; `phoenix-2383` defines 2383 ID/helper; `multi-version` keeps both and exposes `BuildKind`/`is_2334`/`is_2383`. |
| Store persist fixed immediates | Exact 2334 build ID, `eh_frame`, function/byte-shape checks; patches debounce/cache immediates. | `sigs/src/desktop/store_persist.rs:1-177`; `sleepy-quiet/src/store_persist.rs:1-103` | Hard 2334-only. Safe miss on other builds. | `cfg(any(feature="phoenix-2334", feature="multi-version"))` for sig + install module; runtime keeps build-id/shape check. |
| Server tag row-badge fixed branches | Exact 2334 build ID, fixed function/branch/check/destination/no-badge table for 12 sites. | `sigs/src/desktop/tag_badges.rs:1-360`; `sleepy-quiet/src/tag_badges.rs:1-34` | Hard 2334-only. Safe miss. | `cfg(any(feature="phoenix-2334", feature="multi-version"))`; keep table data out of 2383-only builds. |
| Reaction still-thumbnail patch | Exact 2334 build ID, fixed preview/caller/animation sites and naked selector. | `sigs/src/desktop/reaction_images.rs:1-292`; `sleepy-quiet/src/emoji_url.rs:1-70` | Hard 2334-only. Safe miss. | `cfg(any(feature="phoenix-2334", feature="multi-version"))`; exclude naked asm + site table from 2383-only. |
| Build expiry patch | Signature/shape-located state function and own tail copy; no build-id constant, but behavior targets Alpha expiry. | `sigs/src/desktop.rs:685-747`; `sleepy-quiet/src/expiry.rs:1-49` | Shape-gated, version-risky but currently defensive. | `multi-version`: keep signature locator. `phoenix-2334`: enabled. `phoenix-2383`: compile in only after 2383 re-derivation; until then feature-off with explicit log/doc “not verified”. |
| Heartbeat prefs saver patch | Fixed byte/offset recipe anchored by key load; no build-id gate. | `sleepy-quiet/src/prefs.rs:1-78` | Hard build-sensitive bytes; currently fails by shape checks. | `cfg(any(feature="phoenix-2334", feature="multi-version"))`; add 2383 recipe behind `phoenix-2383` only after verification. |
| Boost/card/header/goal selector patches | Fixed byte scans, fixed offsets, label blanking, kind/header/row/selector edits; opt-outs exist. | `sleepy-quiet/src/divhide.rs:195-760,371-520` | Mostly 2334-specific fixed patterns; safe no-op on miss. | Split into `boost_dom_2334` internal module gated by `any(phoenix-2334,multi-version)`. Keep generic Div id hide/font hooks unversioned. |
| Composer gift / stream quality | Fixed locator + branch/jump shape checks; no build-id gate. | `sleepy-quiet/src/composer.rs:1-27`; `sleepy-quiet/src/stream.rs:1-70` | Shape-gated; safe miss. | `multi-version`: keep. Single-version builds include only when target version verified. |
| Settings section locator | Accepts 2334 `mov bl,[r15+disp32]` and 2383 `cmp byte ptr [r15+disp32],imm8`; cache validator accepts both. | `sigs/src/desktop.rs:887-960`; `sleepy-quiet/src/locs.rs:620-644` | Multi-version tolerant. | Keep in `multi-version`; in single-version builds compile only the relevant shape check. |
| GPUI child push / str_into_any | `parent_children_push` falls back to old call position only on `is_2334`; sibling search handles 2383 funclet layout. `div_push_any/str_into_any` are sigscan-only fields. | `sigs/src/desktop.rs:1440-1715,1361-1365,1541-1552` | Runtime-relevant discovery logic already multi-version aware; some fields sigscan-only. | Keep runtime push discovery in all desktop builds; keep `div_push_any/str_into_any` under `feature="sigscan"` as today. In 2334-only build, compile 2334 fast-path + validation; in 2383-only, compile 2383 path; in multi-version, keep both. |
| Emoji host-font exemption | Exempt only when `is_2334(image)`. | `sleepy-quiet/src/divhide.rs:34-36,273,883-887`; `sleepy-quiet/src/textblock.rs:28-35,110-113` | Intentional version behavior. | `multi-version`: keep `is_2334`. `phoenix-2383`: set exemption false at compile time. `phoenix-2334`: true when build ID matches. |
| sigscan check output | Runs 2334-only reaction/server-tags/store-persist checks only for SysV; prints GPUI push/str_into_any. | `crates/sigscan/src/main.rs:203-360` | Diagnostic coverage differs by ABI and feature. | Gate check rows by cargo feature/profile: `phoenix-2334` prints 2334 exact checks; `phoenix-2383` prints 2383 checks; `multi-version` prints both with “expected miss on other build”. |

### 1.2 Proposed Cargo feature layout

I would **not** make version selection implicit in the default dev build once 2383 is real; I would make it explicit and mutually-exclusive at the crate boundary.

```toml
# crates/sigs/Cargo.toml
[features]
default = ["phoenix-2334"]
phoenix-2334 = []
phoenix-2383 = []
multi-version = ["phoenix-2334", "phoenix-2383"]
file = ["dep:object"]
sigscan = []

# crates/sleepy-quiet/Cargo.toml
[features]
default = ["phoenix-2334"]
phoenix-2334 = ["phoenix-sigs/phoenix-2334"]
phoenix-2383 = ["phoenix-sigs/phoenix-2383"]
multi-version = ["phoenix-sigs/multi-version"]
file-bench = ["phoenix-sigs/file"]
```

Implementation rules:

- Add a compile guard in both crates: exactly one of `phoenix-2334`, `phoenix-2383`, `multi-version` must be enabled. This prevents accidental dual-patch binaries.
- Add `desktop::build_kind()`/`supported_build_ids()` behind cfg, used by logs and `sigscan`.
- Keep `sigscan` and `file` orthogonal. `sigscan` remains an offline diagnostic feature; it should not imply multi-version runtime behavior.

### 1.3 Exact cfg gates / file split

| File/function | Proposed cfg | Notes |
|---|---|---|
| `sigs/src/desktop.rs` `LINUX_2334_BUILD_ID`, `is_2334` | `phoenix-2334` or `multi-version` | Add `LINUX_2383_BUILD_ID`/`is_2383` under 2383 gates when known. |
| `sigs/src/desktop/store_persist.rs`, `tag_badges.rs`, `reaction_images.rs` | `any(phoenix-2334, multi-version)` | Fixed 2334 recipes; move to `desktop/patches_2334/` or keep files with module cfg. |
| `sleepy-quiet/src/store_persist.rs`, `tag_badges.rs`, `emoji_url.rs`, `prefs.rs` | `any(phoenix-2334, multi-version)` | Installers for 2334-only recipes. |
| `sleepy-quiet/src/expiry.rs` | `any(phoenix-2334, multi-version)` initially | Keep shape checks; add 2383 recipe only after verified. |
| `sleepy-quiet/src/divhide.rs` boost selector/goal/row/header/kind/label blanks | `any(phoenix-2334, multi-version)` submodule | Generic id hide, font apply, row/shop/staff/orb filters remain unversioned. |
| `sleepy-quiet/src/lib.rs` install order | cfg-call gated installs | E.g. `#[cfg(any(feature="phoenix-2334", feature="multi-version"))] timed!("store persist", store_persist::install(image));` |
| `sigs/src/desktop.rs` `settings_section` | `multi-version`: accept both; single-version: accept target shape only | Keep cache validator in `locs.rs` in sync. |
| `sigs/src/desktop.rs` `parent_children_push` / `sibling_str_into_any` | `multi-version` keeps both strategies; single-version compiles selected strategy first, optionally narrow fallback | Do not regress 2334. |
| `sleepy-quiet/src/locs.rs` cache key/version | include build kind/features in key or bump `VERSION` on gate changes | Already versioned by `VERSION` and `phoenix_sigs::SOURCE`; add explicit bump rule in docs/build script. |
| `sigscan/src/main.rs` exact-build checks | gate per feature/build kind | Avoid “MISS” noise being interpreted as regression on a build where patch is intentionally absent. |

### 1.4 Size / prepare win estimate

These are estimates, not measured builds.

| Build flavor | Expected code-path delta | Size estimate | Warm prepare estimate | Confidence |
|---|---|---:|---:|---|
| `phoenix-2334` (default) | Same as today; add small cfg plumbing. | ~0 to +2 KB | ~0 ms | High |
| `phoenix-2383` | Excludes 2334 fixed tables/naked asm/installers: store_persist, tag_badges, reaction_images, prefs, likely boost-goal/selector/row/header fixed patches until re-derived. | ~12-30 KB smaller than equivalent multi-version | ~0.1-0.4 ms faster warm prepare if excluded scans/sites are currently attempted/logged; more if 2334-only scans remain expensive | Medium |
| `multi-version` | Includes both shape paths and both verified exact-build patch sets. | ~8-20 KB larger than single-version | ~0-1 ms slower than single-version; should stay near current if scans are cached and guarded | Medium |

Rationale: the current 2334 exact patch code is mostly small fixed tables and a few scans; it is not the dominant size driver compared with hook/sigs/locator infrastructure. The 2383 note already measured store-persist scan at ~136 µs and total warm prepare at 4.88 ms on 2334. The biggest win is **not raw size**; it is deterministic behavior and lower risk when running against 2383/unknown builds.

### 1.5 Safe-degradation rules

1. **Never write a fixed patch without exact build+shape proof.** Every fixed-address patch must check build ID, function bounds/entry, opcode bytes, and destination/length as applicable. Current 2334 patch modules already follow this pattern (`store_persist.rs:76-107`, `tag_badges.rs:217-259`, `reaction_images.rs:128-173`).
2. **Fail closed, feature by feature.** A missing 2383 recipe must log a clear “unsupported for this build; leaving stock” message and skip only that feature. Do not abort loader init.
3. **Single-version builds must refuse unknown builds for version-specific patches.** For `phoenix-2383`, 2334-only patch modules should be compiled out; for unknown future builds, report unsupported and avoid probing 2334 fixed addresses.
4. **Multi-version builds may probe only known supported shapes.** No “closest match” writes. Unknown build => no exact patch, only proven signature/shape hooks.
5. **Cache keys must include version/feature identity.** Bump `locs::VERSION` whenever gate/shape validation changes; keep seed invalidation explicit (`locs.rs:29-35,345-355`).
6. **sigscan/check must distinguish “unsupported by selected feature” from “locator miss”.** This avoids false alarms and bad operator decisions.
7. **Do not repeat rejected tradeoffs:** no `panic=abort`, no full `opt-level=z`, no rustfmt sweep, no `madvise`/trim over live mappings.

## 2) Audit findings (prioritized)

Severity scale: **High** = likely crash/memory corruption/security boundary failure; **Medium** = correctness/safety hardening or meaningful maintainability risk; **Low** = hygiene/docs/test gap. “Safe to change” assumes the normal validation gates pass.

### A. High / Medium

| # | Sev | Area | Evidence | Risk | Safe to change | Fix |
|---:|---:|---|---|---|---|---|
| A1 | Medium | Unsafe ABI / null handling | `settings.rs:421-434` aborts process on `alloc_or_oom` null. It avoids UB, but it is a deliberate process-kill boundary in a UI detour path. | A bad/missing allocator locator or host ABI drift becomes a hard client abort. | Yes, with care | Return `Option<*mut RcInner>` / skip installing the affected switch action; log once and degrade the Sleepy settings action instead of `process::abort`. Keep fail-closed behavior, but not process-fatal. |
| A2 | Medium | Unsafe / host ABI assumptions | Many `extern "Rust"`/`extern "C"` host mirrors and raw layout writes: `http.rs:59-99,117-210,307-352`, `settings.rs:235-337,411-470`, `shared_string.rs:12-61`, `gateway_hook.rs:20-173`. | A future Phoenix/rustc/layout change can misread/write host memory before shape checks catch it. Current checks reduce but do not eliminate this class. | Yes, incrementally | Add/strengthen layout assertions at install time (size/alignment/field probes where possible), centralize host-layout validators, and document “verified build only” per hook. For new hooks, prefer signature+shape checks that prove field offsets before first write. |
| A3 | Medium | Version-specific patch safety | Fixed-address patch modules are correctly 2334-gated (`store_persist.rs:76`, `tag_badges.rs:217`, `reaction_images.rs:128`), but other byte-pattern patches have no build ID: `prefs.rs:36-78`, boost goal/selector/row/header/label in `divhide.rs:371-520,640-760`. | A false-positive byte match on 2383/unknown build could patch wrong code. Current byte checks reduce risk, but build ID is the strongest guard. | Yes | Add build-kind gating/feature gates as in §1; for remaining fixed-byte patches, add exact build ID or stronger function-shape anchors. Keep miss-as-safe behavior. |
| A4 | Medium | Panic boundary / DoS resistance | UI detours now catch panics: `divhide.rs:931-947,993-1018`, `textblock.rs:85-147`, `counts.rs:193-269`, `settings.rs:152-175,484-487`. Good. Residual: `alloc_action` aborts (A1), and `emoji_url.rs` naked selector assumes verified callsite shape. | Most UI panics degrade safely; allocator null still kills process. | Yes | Fix A1; add explicit comment/tests for `emoji_url` invariants and keep it 2334-build-gated. Consider lightweight debug counters for caught detours. |
| A5 | Low-Medium | Integer/overflow/path safety in offline parsers | `sigs/src/file.rs:536-620` already bounds APS2 shift `<64` and uses checked add/signed add; ELF/PE/Mach-O bounds checks are present. I did not spot an obvious remaining unchecked-shift bug in current code. | Low in current tree; parser bugs would affect sigscan/file-bench, not shipped loader. | Yes | Add fuzz/property tests for APS2/SLEB128 and relocation parsers under `file` feature; keep `checked_*` style. |
| A6 | Medium | Docs drift / operator risk | `source/README.md:15-16` says “warm prepare is about 5.3 ms”; current TASKS/2383 note report 4.88 ms after store persist/security. README also has general hash/process text that can stale quickly. | Operators may diagnose regressions against stale baseline. | Yes | Update `source/README.md` baseline to current measured 4.88 ms and 1,200,768-byte loader / 22,761-byte seed, or explicitly mark “last measured on 2026-12-02 host”. Keep one canonical metrics location. |
| A7 | Low | Config defaults drift (Rust vs quietctl) | `config.rs:36-314` defaults match `quietctl.py:26-74` for shared keys; `quietctl.py` includes launcher-only `excludeH265` (`73-74`, behavior at `317-319`), which Rust intentionally does not model. | Low drift risk today; future key additions can diverge. | Yes | Add a small parity test/script in `discord/desktop/tests` that compares Rust default JSON snapshot (exported by a tiny helper or fixture) against `quietctl.DEFAULTS`, allowing an explicit allowlist for launcher-only keys like `excludeH265`. |

### B. Unsafe audit summary

| File | Unsafe blocks (`rg -n "unsafe \{"`) | `SAFETY:` comments | Assessment |
|---|---:|---:|---|
| `sleepy-quiet/src/http.rs` | 36 | 36 | Dense host ABI boundary; panics caught in detours; request/response body replacement is guarded, but still high-risk surface. |
| `sleepy-quiet/src/divhide.rs` | 28 | 28 | Many raw style/id reads; detours catch panics; version-sensitive fixed patches need stronger gating. |
| `sleepy-quiet/src/settings.rs` | 19 | 19 | GPUI raw builders/layout writes; null alloc abort is the main sharp edge. |
| `hook/src/image.rs` | 20 | 20 | Memory protection/write primitives; central risk area, expected unsafe. |
| `sleepy-quiet/src/shared_string.rs` | 17 | 17 | Defensive tag/pointer/UTF-8 checks look good. |
| `sleepy-quiet/src/counts.rs` | 10 | 10 | Detours guarded by catch_unwind. |
| `sleepy-quiet/src/gateway_hook.rs` | 9 | 9 | Swap/call forwarding guarded; event text capped. |
| other sleepy-quiet files | 30 | 30 | Mostly small checked patches/hooks. |

Notes:
- `rg` counted **169** `unsafe {` blocks in `sleepy-quiet/src` and **202** `SAFETY:` comments across `discord/desktop/source/crates`. This is a quick metric, not a proof of correctness.
- Workspace lint has `unsafe_op_in_unsafe_fn = "deny"` and `undocumented_unsafe_blocks = "warn"` (`source/Cargo.toml:29-35`); CI/build scripts run clippy with `-D warnings`, making undocumented unsafe blocks effectively denied in gated runs.

### C. Duplicate / unused / maintainability

| # | Sev | Area | Evidence | Risk | Safe to change | Fix |
|---:|---:|---|---|---|---|---|
| C1 | Low | Duplicate style lookup | `settings.rs` reads style via located sym and mutates fields manually; `font.rs`/divhide/textblock have their own style write paths. Prior audits noted this. | Duplication increases ABI-drift bug risk. | Yes | Extract a small shared `style_field_write` helper/module for checked field writes (display/font/gap) with one bounds contract. |
| C2 | Low | Duplicate private-file/temp write patterns | `config.rs`, `locs.rs`, `font.rs`, `lib.rs` implement similar owner/symlink/mode/temp-rename behavior. | Security fixes can miss one path. | Yes | Add `fs_priv` helper for “open regular owned file”, “atomic write 0600 temp+fsync+rename”, “private dir check”. Keep semantics identical. |
| C3 | Low | Unused/dead code signals | I did not find `TODO/FIXME` or lint allowlists beyond crate-level ABI allows in `sleepy-quiet/src/lib.rs:5-20`. `div_push_any/str_into_any` are already `cfg(feature="sigscan")`. | Low; dead-code risk mostly future. | Yes | Run `cargo udeps`/feature-matrix CI when available; add `cargo check -p sleepy-quiet --no-default-features --features ...` matrix for proposed version features. |
| C4 | Low | Feature/config sprawl | Many env opt-outs (`SLEEPY_NO_*`, `SLEEPY_*`) are useful but undocumented centrally as stability contract. | Operators may rely on debug-only switches. | Yes | Document supported vs debug-only env vars in `desktop/README.md` or a dedicated reference; keep behavior unchanged. |

### D. OWASP / CWE / launcher / env / path

| # | Sev | Area | Evidence | Risk | Safe to change | Fix |
|---:|---:|---|---|---|---|---|
| D1 | Low | Path/permission hardening is generally good | Launcher checks absolute env paths, rejects unsafe dirs/symlinks, validates loader ELF header, copies seed atomically, uses python `-I` before LD_PRELOAD (`discord-phoenix.sh:6-215`). `quietctl.py` uses O_NOFOLLOW, owner/mode checks, flock, atomic save (`quietctl.py:96-170,380-430`). `config.rs` similar (`config.rs:376-547`). | Residual local-footgun risk remains if users point env vars at hostile locations, but checks are strong. | Yes | Keep. Add tests for symlinked parent/lock behavior already present; consider documenting that `SLEEPY_LOG_PATH=/dev/null` is default and arbitrary file paths are debug-only. |
| D2 | Low | Environment variable trust | Several env vars control patch behavior (`SLEEPY_NO_STORE_COALESCE`, `SLEEPY_STORE_PERSIST_SECS`, `SLEEPY_NO_*`). Values are parsed defensively in store_persist (`store_persist.rs:25-38`). | Malicious local env can disable protections/features, but same-user threat model already owns process env. | Yes | Keep strict parsing and range clamps; log when opt-outs disable security/privacy/perf patches. |
| D3 | Low | Integer bounds in HTTP/gateway filters | HTTP/gateway caps exist: `MAX_FILTER_BODY`, `MAX_RESPONSE_BODY`, gateway max in `filters/gateway.rs` (cap referenced in audits), `net.rs` cap 256 entries with oldest eviction (`net.rs:21-107`). | Bounded memory/CPU; acceptable. | Yes | Add regression tests for oversize tracking/response bodies and cap eviction behavior. |
| D4 | Info | Supply-chain | `Cargo.lock` is pinned; `cargo audit` was clean in 2026-12-02 audit record, but I did not run it. | Dependency CVEs can change over time. | Yes | Run `cargo audit` in CI/release checklist; keep lockfile updates reviewed. |

### E. Test gaps

| # | Sev | Gap | Evidence | Safe to change | Fix |
|---:|---:|---|---|---|---|
| E1 | Medium | No feature-matrix tests for proposed version gates | No `phoenix-2334/2383/multi-version` features exist in Cargo manifests (`source/Cargo.toml`, crate Cargo.toml files). | Feature gating can silently drop required patch or compile wrong combination. | Add CI matrix: `2334`, `2383`, `multi-version`, and `sigscan --features ... check` fixture expectations per build. |
| E2 | Medium | Exact-patch fixtures lack 2383 coverage | 2383 readiness is documented but no 2383 binary/seed in repo; sigscan/check has known 2334 fixture. | 2383 regressions will be discovered late. | Add a private fixture harness that can run against locally supplied 2383 AppImage; commit only hashes/offset metadata, not binary. |
| E3 | Low | Config parity test missing | `config.rs` and `quietctl.py` defaults are manually kept in sync. | Drift risk on next setting addition. | Add golden JSON/default parity test with explicit launcher-only allowlist. |
| E4 | Low | Parser fuzz/smoke for sigs file parsers | `file.rs` has defensive checks; no fuzz target visible. | Low for shipped loader, higher for offline tooling. | Add `cargo-fuzz` or proptest for APS2/Mach-O/PE relocation parsing. |

## 3) Validation checklist (when changes are made)

Run from `discord/desktop/source`:

```sh
cargo test -p sleepy-quiet
cargo clippy -p sleepy-quiet --all-targets -- -D warnings
cargo test --release -p phoenix-hook -p phoenix-sigs
cargo clippy --release -p phoenix-sigs -p sigscan -- -D warnings
target/release/sigscan ../../build/desktop-current/root/usr/bin/discord-phoenix check
```

For the feature-gating proposal, also add:

```sh
cargo check -p sleepy-quiet --no-default-features --features phoenix-2334
cargo check -p sleepy-quiet --no-default-features --features phoenix-2383
cargo check -p sleepy-quiet --no-default-features --features multi-version
cargo clippy -p sigscan --no-default-features --features "file sigscan phoenix-sigs/phoenix-2334" -- -D warnings
```

## 4) Bottom line

- The codebase already has the right safety posture for exact 2334 patches: build-ID + shape + bounds checks and fail-closed behavior. The main gap is **feature-level version selection**: 2383 support is currently “tolerant in some locators” rather than “compile-time selectable and explicit”.
- The highest-value next change is a small feature-gating refactor: make 2334-only patch modules/build IDs/installers explicit, keep multi-version as opt-in for diagnostic/transition builds, and require 2383 recipes before enabling 2383-only claims.
- No rejected tradeoff is needed: this is a build-organization and guard-hardening pass, not `panic=abort`, not full `z`, not rustfmt, not memory trimming.
