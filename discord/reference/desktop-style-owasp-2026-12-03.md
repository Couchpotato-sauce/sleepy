# Read-only second-opinion audit: Sleepy desktop loader + Android patch tree (2026-12-03)

Status: historical where it describes the desktop loader's 2383 files; the
2498 bump supersedes those line references. The Android findings and the
CWE/OWASP categories still apply.

## Scope, method, and limits

- **Scope (read-only):** `quirky-noether/discord/desktop/**` (launcher, install, arch, source crates, native helpers, reference/docs) and `sleepy-android/**` (patch scripts, native quiet sink, JNI hook, build/install tooling, settings activity, reference/docs). I also read `CLAUDE.md`, `AGENTS.md`, and `discord/reference/google-style.md` in both repos.
- **Method:** Source inspection, `rg`/`sed`/`wc`, `git status`/`git log`, and review of existing reference notes. I used different lenses from the 2026-12-03 desktop audit: style-guide conformance pass, OWASP/CWE/RustSec data-flow pass, duplicate/dead/stale-doc pass, and size/perf pass.
- **Not done (by request):** No file modifications, no builds, no installs, no formatting, no subagents. I did **not** run `cargo test`, `cargo clippy`, `cargo audit`, `sigscan check`, apktool/build scripts, or device checks. Existing test/clippy results are cited only where present in docs; absence is called out as unverified.
- **House style respected:** I did **not** propose a rustfmt sweep. Rust 3-space indentation in sampled files is the established project style.

## Executive summary

| Severity | Count | Main themes |
|---|---:|---|
| High | 1 | Android JNI/hook panic surfaces can abort the app process across FFI boundaries. |
| Medium | 5 | Desktop/Android DoS-on-invariant aborts, env/path trust assumptions, stale operational docs, Android build/install drift, unsafe FFI contract concentration. |
| Low | 7 | Style/doc nits, duplicate/subsumed rules, dead/diagnostic code weight, test/gate coverage gaps. |

The previous 2026-12-03 desktop audit already covered 2334/2383 feature-gating well; I avoid repeating it except where it intersects security or doc correctness. No rejected tradeoff is recommended (`panic=abort`, full `opt-level=z`, rustfmt sweep, live-mapping `madvise`/trim are not proposed).

---

## 1) Google developer style / project doc-style check

Project guide baseline: `quirky-noether/discord/reference/google-style.md`, `sleepy-android/discord/reference/google-style.md` (Google developer style + Keep a Changelog, second person, present tense, active voice, sentence case headings, one line per change, descriptive links, American English, currency).

### Findings

| Sev | Evidence | Deviation / stale claim | Why it matters | Safe fix |
|---|---|---|---|---|
| Medium | `quirky-noether/discord/desktop/source/README.md:18`, `quirky-noether/discord/desktop/README.md:119`, `quirky-noether/CLAUDE.md:163`, `quirky-noether/AGENTS.md:65,142` | Warm-prepare baseline is inconsistent: source/desktop README say ~5.3 ms; CLAUDE/AGENTS say 4.88 ms. Loader size is also stated differently across docs (1,200,768 bytes appears in CLAUDE/AGENTS; not consistently in desktop READMEs). | Operators can misdiagnose regressions and cache/seed changes against stale numbers. Violates “currency” rule. | Pick one canonical measurement note (date, host, command, seed state) and link other docs to it. Update 5.3 ms -> 4.88 ms where intended, or explicitly label historical values. |
| Medium | `sleepy-android/discord/tools/install-phone.sh:11,17`, `sleepy-android/AGENTS.md:53,59`, `sleepy-android/CLAUDE.md:31,39`, `sleepy-android/README.md:3` | Install script defaults to 357.6/358.2-era names (`discord-alpha-358.2-patched-*`), while AGENTS/CLAUDE examples use 358.3 names and README says 358.2 Alpha. | Easy to sign/install/archive the wrong artifact. This is operational drift, not just prose style. | Derive defaults from `apktool.yml`/`versionCode` like `03-build.sh` does, or require explicit `APK`/`NAME` and fail with a clear message. Update README/AGENTS/CLAUDE to one current target + “last verified on device” line. |
| Medium | `sleepy-android/discord/tools/smali-check.sh:40` | Hardcodes `smali`..`smali_classes4` search roots. `settings.py` already places new dexes after highest `smali_classesN` (`settings.py:90-99` writes `classesN+1.dex`), so newer trees can exceed `smali_classes4`. | A valid smali file in `smali_classes5+` can be reported “not found”, weakening the validation gate. | Discover `smali` and `smali_classes*` dynamically (`find "$1" -maxdepth 1 -type d -name 'smali*' | sort -V`), as the 3582 cleanup note already suggested. |
| Low | `quirky-noether/discord/desktop/arch/discord-phoenix.sh:165,214` | Uses “we” in comments (“so we never run it...”, “Match the allocator...”). | Minor Google-style voice deviation; project rule prefers second person/neutral active voice. | Rephrase to “so the launcher never runs it...” / “Use the same allocator...” |
| Low | `sleepy-android/discord/patches/native/quiet-src/src/lib.rs:587,593,599,605,611` and many test `unwrap()`/`panic!` | Production-path `Reader::{u16,i32,i64,f32,f64}` use `try_into().unwrap()` after `need()`. Test code has many `unwrap()`/`panic!` (expected). | Not a style-guide violation per se; but it creates avoidable panic surfaces in a `cdylib` loaded into Discord. | Replace with `self.data[self.at..].get(..)?.try_into().ok()?` or keep `debug_assert!` + infallible conversion; return decode error instead of panicking. |
| Low | `quirky-noether/discord/desktop/source/crates/sleepy-quiet/src/lib.rs:5-20` | Broad crate-level `#![allow(...)]` for clippy pedantic/nursery lints. | Hides maintainability/style issues and makes lint signal noisy. Acceptable as legacy ABI boundary, but should be scoped. | Narrow allows to specific modules/functions with a short reason; keep workspace lint policy meaningful. |

### Positive style observations

- Rust sampled files consistently use 3-space indentation and `// SAFETY:` comments near unsafe blocks; workspace lints include `unsafe_op_in_unsafe_fn = "deny"` and `undocumented_unsafe_blocks = "warn"` (`quirky-noether/discord/desktop/source/Cargo.toml:29-35`).
- Desktop launcher/scripts generally use clear, operational comments and defensive shell checks.
- Android docs have strong privacy/security rules in `AGENTS.md`/`CLAUDE.md`; the main issue is currency/drift, not missing guidance.

---

## 2) OWASP Top 10 / CWE / RustSec-style data-flow review

I did not run `cargo audit` / RustSec DB checks. Findings below are code/data-flow risks mapped to OWASP/CWE categories.

### Prioritized findings

| Sev | OWASP / CWE | Evidence | Data flow / failure scenario | Fix |
|---|---|---|---|---|
| High | CWE-248 Uncaught Exception, CWE-755 Improper Handling of Exceptional Conditions, OWASP A10:2025 Mishandling of Exceptional Conditions | `sleepy-android/discord/tools/phoenix-unlock/plugin/hook/src/jni.rs:46,59,77,78,84,118,122,123,146,196,201,219,224,229,233` | JNI hook installs process-wide function-table filters. Many paths use `unwrap()`/`expect()` on function pointers, locks, and JNI calls (`jcall!` macro unwraps function pointer; `MIDS.lock().unwrap()`, `orig()` unwraps `SAVED`, `PATCH_LOCK.lock().unwrap()`). A poisoned mutex, unexpected null JNI table slot, or hook-state invariant break can panic inside app/JNI paths. With `panic = "unwind"` this may unwind across FFI if not caught at boundary; with abort it kills process. Either way it is an app-availability/security-boundary failure. | Add panic boundaries at every `extern "system"`/hook entry point (`catch_unwind(AssertUnwindSafe(...))` returning safe fallback). Replace lock `unwrap()` with `PoisonError::into_inner()` or fail-open. Avoid `unwrap()` on JNI function pointers; check and log once, then pass through. Audit all hook FFI boundaries for unwind safety. |
| Medium | CWE-754 Improper Check for Exceptional Conditions, OWASP A10:2025, availability | `quirky-noether/discord/desktop/source/crates/sleepy-quiet/src/settings.rs:421-435`, `quirky-noether/discord/desktop/source/crates/sleepy-quiet/src/http.rs:163-190` | `alloc_action` aborts the whole Discord process if host `alloc_or_oom` returns null. `owned_bytes_drop` aborts on an Arc/raw-pointer invariant violation. These are deliberate fail-hard paths, but they turn allocator corruption/invariant bugs into deterministic client DoS. | Prefer fail-closed for the affected feature: skip installing Sleepy settings action / drop replacement body path and log once. Keep process abort only where continuing would cause memory unsafety that cannot be contained; document the rationale. |
| Medium | CWE-20/CWE-829 Trust Boundary / Untrusted Input, OWASP A05 Security Misconfiguration | `quirky-noether/discord/desktop/arch/discord-phoenix.sh:8-24,44-79,165-214`; env vars in `sleepy-quiet/src/lib.rs:120-156`, `config.rs:360-366`, `store_persist.rs:28-47`, `divhide.rs:273-276`, `emoji_url.rs:45-47` | Launcher correctly validates absolute paths, ownership, perms, ELF magic for loader, and runs helper before `LD_PRELOAD`. Remaining trust boundary: env vars can disable privacy/perf/patch behavior (`SLEEPY_NO_*`, `SLEEPY_STORE_PERSIST_SECS`, `QUIET_STDERR`, `SLEEPY_LOG_PATH`). `SLEEPY_LOG_PATH` is validated as absolute but can point to any user-writable file; logger behavior depends on loader log implementation. Local attacker with env control is same-user, but accidental insecure configs are possible. | Classify env vars as debug/override; log a prominent warning when security/privacy patches are disabled. For `SLEEPY_LOG_PATH`, restrict to regular file under user-owned data/cache/config dir or `/dev/null`, or document “debug only”. Keep current absolute-path check. |
| Medium | CWE-426/CWE-427 Untrusted Search Path / Path Validation, OWASP A05 | `sleepy-android/discord/tools/install-phone.sh:11-31,49-76`, `sleepy-android/discord/tools/build-quiet.sh:24-35,79-90,106-115` | Build/install scripts trust local tool paths and ADB device state. `install-phone.sh` validates `NAME` well and checks `CN=sleepy`, but defaults to stale artifact names and pulls from device path based on that name. `build-quiet.sh` copies source into upstream plugin workspace and applies patches; it assumes trusted local workspace and NDK/SDK paths. | Make artifact names explicit/derived from version; fail if default target does not match requested build. Add checksum/version print before install. For build scripts, keep `set -euo pipefail`, validate expected repo layout, and prefer `python3 -I`/absolute tool paths consistently. |
| Medium | CWE-119/CWE-787 Memory Safety Boundary, OWASP A06 Insecure Design / A10 Exceptional Conditions | `quirky-noether/discord/desktop/source/crates/sleepy-quiet/src/http.rs:117-210,307-352,389-455`, `settings.rs:235-337,411-470`, `shared_string.rs:12-61`, `gateway_hook.rs:20-173`, `hook/src/image.rs` | Desktop loader intentionally uses unsafe FFI/raw memory writes into Discord/GPUI/allocator internals. There are good bounds/tag checks in many paths (`read_str`, `read_bytes`, `SharedString` validation, hook install guards), but the attack surface is large and correctness depends on exact host ABI/layout/build. | Keep exact-build gates and shape validation before first write. Add debug assertions/layout probes where feasible. Isolate unsafe into smallest audited modules and document verified build IDs. For new patches, prefer signature+shape+bounds checks; fail closed per feature. |
| Low | CWE-732/CWE-276 Permissions, OWASP A01 Broken Access Control (local) | `quirky-noether/discord/desktop/source/crates/sleepy-quiet/src/config.rs:370-420,485-547`, `locs.rs:343-355,395-432`, `font.rs:170-227`, `lib.rs:238-274`; Android `SleepySettingsActivity.java:406-440` | File writes generally use 0600, O_NOFOLLOW, temp+fsync+rename. Good. Risk remains if parent directories become attacker-controlled symlinks before checks in non-launcher contexts; desktop helper `private_dir`/cache paths mitigate but rely on XDG/Home being sane. Android uses app-private storage (`openFileOutput`, chmod 0600) - appropriate. | Keep current atomic-write pattern. Add explicit “parent must be owned, non-symlink, 0700/0755-safe” checks before every sensitive write, not only selected paths. Consider reusing one shared fs helper. |
| Low | CWE-400 Uncontrolled Resource Consumption, OWASP A10 | `quirky-noether/discord/desktop/source/crates/sleepy-quiet/src/filters/gateway.rs:226-260`, `filters/http.rs:13-24,259-280,374-390`, `net.rs:21-107`; Android `gateway.rs:150-220,256-315` | Desktop has explicit caps (`MAX_GATEWAY_BODY=64MiB`, `MAX_FILTER_BODY=16MiB`, `MAX_RESPONSE_BODY=64MiB`, tracked response cap). Android has `MAX_GATEWAY_BODY` and scan/parse paths. Large but bounded payloads can still cause CPU/memory spikes during JSON parse. | Keep caps; consider cheap pre-scan before parse (Android already has some marker checks; desktop gateway has prefilter). Add metrics/tests for cap boundaries. Do not remove caps for compatibility without evidence. |

### RustSec / dependency supply chain

- **Unverified:** I did not run `cargo audit`. Desktop and Android lockfiles exist (`Cargo.lock` present in both workspaces; Android also has many in build/tool caches - only source/workspace lockfiles matter).
- **Observation:** Desktop release profile uses `panic = "unwind"` and `strip = true` (`quirky-noether/discord/desktop/source/Cargo.toml:37-45`). Android hook workspace also uses `panic = "unwind"` (`sleepy-android/discord/tools/phoenix-unlock/plugin/Cargo.toml:10-15`), while loader/runtime may differ - confirm during build. Unwind is required for catch_unwind but increases FFI unwind-boundary obligations.
- **Fix:** Run `cargo audit`/`cargo deny advisories` in CI for both source workspaces; pin and review dependency bumps, especially `serde_json`, JNI/image parsing crates, and build-tool crates.

---

## 3) Duplicate / unused / dead / stale / dependency weight

| Sev | Evidence | Finding | Impact | Safe fix |
|---|---|---|---|---|
| Medium | `sleepy-android/discord/tools/install-phone.sh:11,17`, `sleepy-android/AGENTS.md:59`, `sleepy-android/CLAUDE.md:39`, `sleepy-android/discord/README.md:190+` | Stale versioned defaults/commands. Script defaults to 357.6/358.2 artifact names; docs reference 358.3 build commands but also carry old version numbers in places. | Wrong APK can be signed/installed; reproducibility confusion. | Make script require explicit `APK` or infer from latest unsigned artifact in `build/*/out` with confirmation. Add a single “current target / last verified device build” block in docs. |
| Low | `quirky-noether/discord/desktop/source/crates/sleepy-quiet/src/http.rs:132-190,307-352` and `settings.rs:411-470` | Duplicate “host-allocated raw bytes/vec action” ownership patterns and null-abort behavior. | Repeated invariant handling; fix in one place may miss another. | Extract small shared `host_alloc`/owned-bytes helpers with consistent fail-closed behavior and tests. |
| Low | `sleepy-android/discord/patches/native/quiet-src/src/lib.rs` (size/complexity), `Reader` unwraps at 587-611, large test tail | Android sink is feature-dense and carries many test-only unwraps/panics. No dead-code lint was run; I did not identify provably unused production functions. | Harder audits, higher regression risk in hot UI/gateway paths. | Add module-level invariants and small unit/property tests for Reader/wire parsing. Consider `cargo clippy -- -W clippy::unwrap_used` in non-test code, scoped gradually. |
| Low | `quirky-noether/discord/desktop/source/crates/sleepy-quiet/src/lib.rs:5-20` | Broad clippy allows. | Can mask unused imports/dead code/style drift. | Replace crate-wide allows with targeted `#[allow(..., reason="...")]` on specific items. |
| Low | `sleepy-android/discord/patches/blocklist.py:27-120,121-170` and `sleepy-android/discord/patches/native/quiet-src/src/lib.rs:328-475` (from prior audits; not fully re-verified here) | Possible subsumed/duplicate host/path needles across Java blocklist and native invoke filter. I did not exhaustively prove runtime-equivalent removals in this pass. | Minor maintenance and rule-count drift; removing wrong rule can change behavior. | Generate a rule report: exact duplicates, substring-subsumed entries, host/path overlap. Only remove with equivalence tests/fixtures. Keep intentional redundancy if it documents intent, but mark it. |
| Low | `quirky-noether/discord/desktop/source/Cargo.toml` deps (`flub`, `misstep`, `object` feature gate) | Dependency weight appears intentional; `sigscan/file` gates object parsing. | No immediate issue; feature creep can grow binary/compile time. | Keep `sigscan`/`file-bench` optional. Periodically check `cargo tree -e features -i <dep>` for accidental feature unification in shipped loader builds. |
| Low | Docs/reference accumulation in both repos | Many dated reference files are useful, but some contain stale metrics/claims (e.g., desktop 5.3 ms; Android old version/install defaults). | Violates currency rule; increases operator error. | Add “Status: historical/current/superseded” header to reference notes; link current canonical note from README/CLAUDE/AGENTS. |

---

## 4) Performance / size opportunities (safe, measured-impact estimates)

No rejected tradeoffs included. Estimates are **order-of-magnitude** unless already measured by existing docs.

| Opportunity | Evidence | Expected impact | Confidence | Risk / notes |
|---|---|---:|---:|---|
| Keep desktop `phoenix-2383` as compile-gated/no-exact-patch build until verified recipes exist | `sleepy-quiet/src/lib.rs:28-45,397-435`, `divhide.rs:271-810`, `source/README.md:45-53`, `sigs/src/lib.rs:9-41` | Build/behavior clarity; possible ~0.1-0.4 ms warm-prepare and ~12-30 KB size win for 2383-only build by excluding 2334 fixed patch scans/tables, per 2026-12-03 audit estimate. | Medium | Already aligned with current direction; do not claim 2383 support. |
| Android wire pre-scan before UI decode/JSON parse in hot paths | `sleepy-android/discord/patches/native/quiet-src/src/lib.rs:4015-4081`, `gateway.rs:150-315` (from code/read + prior perf audit) | High for scroll/gateway-heavy workloads; 30-85% CPU reduction on selected batches/messages is plausible, but unmeasured in this pass. | Medium | Must preserve exact semantics; add fixtures for hidden/child-edit/delete cases. No JS runtime, no DB mutation at startup. |
| Share validated private-file/atomic-write helper across desktop config/locs/font/lib | `config.rs:370-547`, `locs.rs:395-432`, `font.rs:170-227`, `lib.rs:238-274` | Negligible runtime perf; small binary/maintenance win; security-hardening consistency. | High | Behavior-preserving refactor. Keep permissions 0600, O_NOFOLLOW, fsync, rename semantics. |
| Android build cache/install script hygiene (no artifact behavior change) | `03-build.sh:49-176`, `install-phone.sh:11-76`, `smali-check.sh:40` | Saves developer time and avoids wrong-artifact rebuild/install loops. Runtime size/perf: none. | High | Low-risk tooling/doc fixes. |
| Gate env-var debug overrides with loud warnings / narrower accepted paths | `discord-phoenix.sh:79-90,161-214`, `lib.rs:120-156` | No perf gain; reduces accidental insecure/debug configuration. | High | Keep debug capability; document supported vs unsupported env vars. |

**Explicitly not recommended (rejected tradeoffs):** `panic=abort`; full dependency/profile `opt-level="z"` for sleepy-quiet; rustfmt sweep over 3-space code; `madvise`/`MADV_DONTNEED`/trim over live mappings; adding JS runtime/daemon/webview.

---

## 5) Concrete next checks (read-only plan, no execution now)

1. **Desktop:** run `cargo test -p sleepy-quiet`, `cargo clippy -p sleepy-quiet --all-targets -- -D warnings`, `cargo test --release -p phoenix-hook -p phoenix-sigs`, `cargo clippy --release -p phoenix-sigs -p sigscan -- -D warnings`, and feature-matrix checks for `phoenix-2334/2383/multi-version`.
2. **Android:** run `cargo test -p quiet`, `cargo clippy -p quiet --no-deps -- -D warnings`, `discord/tools/check-no-js.sh <apk>`, and smali-check on touched smali files; verify `03-build.sh` cache behavior with unchanged/sink-only/full-change cases.
3. **Security:** run `cargo audit` in both source workspaces; add CI checks for panic boundaries on FFI/hook entry points and for stale version defaults in install/build scripts.
4. **Docs:** reconcile warm-prepare/size baselines and Android target/version/install defaults; mark historical reference notes as historical.

## Evidence index (key files inspected)

- Desktop: `CLAUDE.md`, `AGENTS.md`, `discord/reference/google-style.md`, `discord/reference/desktop-audit-2026-12-03.md`, `discord/desktop/README.md`, `discord/desktop/source/README.md`, `discord/desktop/arch/discord-phoenix.sh`, `discord/desktop/install-user.sh`, `discord/desktop/arch/PKGBUILD`, `discord/desktop/native/quietctl.py`, `discord/desktop/source/Cargo.toml`, `crates/sleepy-quiet/src/{lib.rs,config.rs,http.rs,settings.rs,divhide.rs,font.rs,logfile.rs,crash.rs,expiry.rs,stream.rs,composer.rs,store_persist.rs,tag_badges.rs,emoji_url.rs,locs.rs,net.rs,filters/{http.rs,gateway.rs}}`, `crates/sigs/src/{lib.rs,desktop.rs,desktop/{store_persist.rs,tag_badges.rs,reaction_images.rs}}`, `crates/sigscan/src/main.rs`.
- Android: `CLAUDE.md`, `AGENTS.md`, `README.md`, `discord/README.md`, `discord/reference/google-style.md`, `discord/reference/android-security-audit-2026-12-02.md`, `discord/reference/android-performance-audit-2026-12-02.md`, `discord/reference/android-cleanup-2026-12-02.md`, `discord/reference/android-unused-audit-2026-12-02.md`, `discord/reference/android-358203-2026-12-03.md`, `discord/tools/{build-quiet.sh,install-phone.sh,check-no-js.sh,smali-check.sh,tree_manifest.py}`, `discord/scripts/03-build.sh`, `discord/patches/{blocklist.py,core.py,phoenix.py,keychain.py,system-font.py,native-sink.py,settings.py,settings/SleepySettingsActivity.java,native/quiet-src/{Cargo.toml,src/{lib.rs,gateway.rs}}}`, `discord/tools/phoenix-unlock/plugin/{Cargo.toml,hook/{Cargo.toml,src/jni.rs}}`.
