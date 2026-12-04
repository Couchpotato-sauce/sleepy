# Read-Only Final Release Audit — Sleepy Desktop 2383 / Android 358.3

Status: historical for the desktop 2383 artifacts; superseded by the 2498
bump (`desktop-2498-2026-12-03.md`). The Android findings and the audit
method still apply.

**Date:** 2026-12-03  
**Workspace:** `/home/sleepy/Documents/antigravity/quirky-noether` (read-only)  
**Android workspace:** `/home/sleepy/Documents/antigravity/sleepy-android` (read-only)  
**Method:** File/hash verification, `git diff --stat/name-only` and targeted diffs, source inspection, and review of provided reference reports. No files modified/created/deleted. No builds, installs, formatting, `cargo test/clippy/audit`, `sigscan check`, or device checks run. Read-only shell commands used: `sha256sum`, `wc -c`, `git diff`, `git log`, `rg`, `sed`, `ls`, `cat`.

## 1) Artifact Verification

| Artifact | Expected | Actual | Status |
|---|---|---:|---|
| Desktop loader `discord/desktop/native/libphoenix.so` | SHA-256 `998cb873…`, 1,183,768 B | SHA-256 `998cb873cb7558c41f23ebc84432c06a7ed0e1b6b24f75605dd9d2d6dae98080`, 1,183,768 B | **Verified** |
| Desktop package `discord/desktop/arch/discord-phoenix-0.1.0.2383-1-x86_64.pkg.tar.zst` | SHA-256 `c7cd9544…`, 363,209,811 B | SHA-256 `c7cd9544b738aad731f332f65c8c8947207d1c4cbc680eb74e4536daaad0d9fe`, 363,209,811 B | **Verified** |
| Android APK `sleepy-android/discord/dist/discord-alpha-358.3-patched-unsigned.apk` | SHA-256 `90c16cdc…`, 263,901,105 B | SHA-256 `90c16cdc7d485d22160f30a51f882871eb37db0f011d7a72d651ca68beba903e`, 263,901,105 B | **Verified** |

**Stale artifact/documentation signals:**

| Severity | Evidence | Issue |
|---:|---|---|
| Medium | `README.md:7,25-37,59,105,124` | Root README still advertises Phoenix 0.1.0.2334 and old desktop artifacts/metrics (`c646fefe…`, 1,200,768 B, `0.1.0.2334-4`, old warm/VRAM figures). This conflicts with the verified 2383 loader/package. |
| Medium | `TASKS.md:438-480` (Delivery/Validation historical block) | Delivery/validation still describe old 2334-era installed artifacts (`c646fefe…`, `6052ece8…`, `0fa67cdb…`, `0.1.0.2334-4`, running client mapping `89f9e1fc…`). Current request section is updated, but the bottom delivery block is stale and can mislead operators. |
| Medium | `discord/desktop/README.md:100` | States first seeded start “about 5.3 ms when the font is already cached”. Other current docs/reports cite 4.88 ms for the last 2334 full-hook measurement and 2383 first-start scans a new seed. Needs a canonical dated measurement. |
| Low | `discord/reference/desktop-gating-2026-12-03.md:142`, `discord/reference/desktop-size-speed-2026-12-03.md:14,120,173`, `discord/reference/desktop-style-owasp-2026-12-03.md:30` | Reference reports still describe pre-final 2334 baseline sizes/timings. Acceptable as dated evidence, but they should be clearly labeled historical/superseded where ambiguous. |
| Low | `sleepy-android/README.md:3-4,27` | Says “358.2 Alpha (358200)” and old device measurement build, while AGENTS/CLAUDE/TASKS target 358.3 (358203) and the final APK is 358.3. |

I did not find stale hash/size claims for the three final artifacts named in this audit; the stale claims are mostly older baselines/old targets.

## 2) Security Review (Final Changes)

### Desktop

| Severity | Area | Evidence | Assessment | Install blocker? |
|---:|---|---|---|---|
| Low | Hook page-protection cache | `discord/desktop/source/crates/hook/src/image.rs:14-84,321-373,466-517,563-598,1055-1171`; `discord/reference/hook-page-cache-2026-12-03.md`; `discord/reference/cache-review-2026-12-03.md` | Cache is guarded by `PROTECT: Mutex<PageProtCache>`, invalidates before write-enable and on restore failure, re-inserts resting prot only after successful restore, and fails closed on unmapped/missing pages. Focused tests cover same-page reuse, invalidation/re-read, and unknown mapping. Residual risk: external `mprotect` outside the lock contract is documented but not guarded; failed-restore rollback is not directly exercised by a test. | **No** |
| Low | 2383 store-persist recipe gating | `discord/desktop/source/crates/sigs/src/desktop/store_persist.rs:1-237`; `discord/desktop/source/crates/sleepy-quiet/src/store_persist.rs:42-104` | Gating is strong: exact build ID, `eh_frame_hdr`, pointer width 8, function bounds, prologue/timer/helper byte-shape checks, and only two immediate slots patched. 2383 recipe preserves checkpoint/mmap size; 2334 recipe preserved. Installer rechecks bytes before batch write. Residual: no live 2383 startup/disk-replay validation was performed in this pass. | **No** |
| Low | 2383 optimistic-delete locator | `discord/desktop/source/crates/sigs/src/desktop.rs:2322-2387`; `discord/reference/desktop-2383-gaps-2026-12-03.md` | Diagnostic-only locator. 2383 path is build-ID gated, requires SysV x86_64 unwind/frame prologue, lock `cmpxchg`, call-order constraints, and `one()` ambiguity rejection. No runtime hook enabled from this locator. | **No** |
| Low | Launcher/quietctl security checks | `discord/desktop/arch/discord-phoenix.sh:39-91,97-192`; `discord/desktop/native/quietctl.py:99-119,260-291`; `discord/reference/launcher-opt-2026-12-03.md` | Launcher optimization consolidates checks but preserves key invariants: absolute HOME/XDG/data paths, safe dir/file ownership/mode checks, symlink rejection via `stat %F` (no `-L`), loader ELF header check, atomic seed copy, helper validation before `LD_PRELOAD`, and pre-`LD_PRELOAD` `_prepare`. `quietctl` keeps strict `O_NOFOLLOW`/owner/mode/size JSON reads and atomic 0600 writes. I did not see a weakened check. | **No** |
| Medium | Process-abort invariant boundaries (pre-existing/residual) | `discord/desktop/source/crates/sleepy-quiet/src/settings.rs:423-430`; `discord/desktop/source/crates/sleepy-quiet/src/http.rs:187-197` | `alloc_action` and `owned_bytes_to_mut` still `std::process::abort()` on invariant violations. This is deliberate fail-hard behavior, but it remains a client DoS boundary on ABI/invariant breakage. Not introduced by the audited final 2383/store-persist/page-cache/launcher changes, but still relevant before install. | **No** (residual hardening) |

### Android

| Severity | Area | Evidence | Assessment | Install blocker? |
|---:|---|---|---|---|
| ~~High~~ Resolved | JNI panic/poison/null-slot hardening | `sleepy-android/discord/patches/native/hook-jni-panic-boundaries.patch`; `sleepy-android/discord/reference/android-jni-hardening-2026-12-03.md`; final APK hash `90c16cdc…` | The previously reported High CWE-248/FFI panic surface is addressed in source patch and reflected in the final unsigned APK per the hardening report: `catch_unwind` at JNI/registry/dispatch/callback boundaries, checked JNI slot lookup, poison-tolerant mutex recovery, and pass-through/drop-safe fallbacks. I did not independently rebuild/decompile the APK, but the dist APK hash matches the report. | **No** (resolved) |
| Medium | Android install script stale defaults | `sleepy-android/discord/tools/install-phone.sh:2,12,17` | Defaults still target `discord-alpha-358.2-patched-unsigned.apk` / `discord-alpha-358.2-patched-phone-signed.apk`, while final APK is 358.3 `90c16cdc…`. Script has good `NAME` validation and `CN=sleepy` check, but stale defaults create a wrong-artifact install/sign risk. | **Operational blocker for careless install; not APK code blocker** |

**RustSec/cargo audit:** Not run (read-only audit; no cargo commands executed). Prior reports indicated no known RustSec findings in audited lockfiles, but this pass cannot independently confirm current advisory state.

## 3) Style, Docs Currency, Dead/Duplicate Code, Feature Gating, Size/Speed

### Google developer style / docs currency

- **Positive:** The touched Rust code generally keeps project 3-space style and `// SAFETY:` comments; recent docs mostly follow sentence case and concrete evidence. The 2383 gaps/store-persist/page-cache/launcher reports are clear and dated.
- **Stale/currency issues:** Root `README.md`, `TASKS.md` Delivery/Validation tail, `discord/desktop/README.md` 5.3 ms baseline, and `sleepy-android/README.md`/install-script defaults drift from current final artifacts/targets. These are the main doc defects.
- **Style nits (low):** Existing shell/Python comments occasionally use neutral/imperative voice; no major new style regression in the inspected diffs. I did not review every changed line for prose style.

### Duplicate/unused/dead code

- No obvious dead code introduced by the audited final diffs. The 2383 feature split intentionally compiles out 2334-only fixed patch modules from the 2383-only build; `sigscan` remains multi-version.
- `desktop-2383-gaps-2026-12-03.md` and code comments correctly state optimistic delete is diagnostic only (no runtime hook).
- Residual maintainability debt (pre-existing): host allocator/raw-byte ownership patterns remain duplicated across `http.rs`/`settings.rs`; broad crate lint allows remain in sleepy-quiet/lib.rs. Not release blockers.

### Feature-gate correctness (2334/2383/multi-version)

- **Good:** `phoenix-sigs` and `sleepy-quiet` have explicit target selection guards; `sleepy-quiet` defaults to `phoenix-2383`, `sigscan` uses `multi-version` + `file`/`sigscan`. `build.sh` builds 2383 loader and multi-version sigscan separately, avoiding feature unification.
- **Good:** 2334-only exact modules/installers (`tag_badges`, `reaction_images`, `prefs`, fixed boost/goal DOM patches) are gated out of 2383-only builds; 2383 gets explicit skip logs. Store persist has separate verified 2334/2383 recipes.
- **Expected gap, not a gating bug:** 2383 sigscan still has 7 known misses (server tags, reaction images, Wayland frame, settings label, message body, message context menu, native text fields). These are documented and fail closed.

### Size/speed regressions

- Desktop loader size is **1,183,768 B**, down from the previously documented 1,200,768 B baseline; no size regression evident.
- Launcher warm path reported **49.5 ms -> 40.9 ms** median in `launcher-opt-2026-12-03.md` with 22 pytest tests passing; I did not remeasure.
- Page-protection cache is a startup/hook-path improvement; hook page-cache report notes full warm prepare could not be end-to-end measured there, but micro/logic is sound and low risk.
- Store-persist 2383 recipe is compile-gated and byte-checked; no evidence of runtime regression in the 2383-only build path, but no live 2383 measurement.

## 4) Android Install Script / Final APK Command

| Severity | Evidence | Finding |
|---:|---|---|
| Medium | `sleepy-android/discord/tools/install-phone.sh:2,12,17` | Defaults are stale for 358.2: `APK` defaults to `discord-alpha-358.2-patched-unsigned.apk`, `NAME` defaults to `discord-alpha-358.2-patched-phone-signed.apk`, header comment says 358.2. Final APK is `discord-alpha-358.3-patched-unsigned.apk` (`90c16cdc…`). |
| Low | `sleepy-android/README.md:3,27` | README still presents 358.2 Alpha/358200 as current and cites old phone-signed build measurements. |
| OK | `sleepy-android/AGENTS.md:44-51`, `CLAUDE.md:31-41`, `TASKS.md:12-21,180-205` | Primary AGENTS/CLAUDE/TASKS install commands already reference 358.3 paths/names and the final 358.3 unsigned APK hash. |

**Correct final install command (from AGENTS/TASKS, verified against file name/hash):**

```sh
PATH="$HOME/.local/opt/platform-tools:$PATH" \
  NAME=discord-alpha-358.3-patched-phone-signed.apk \
  discord/tools/install-phone.sh \
  discord/dist/discord-alpha-358.3-patched-unsigned.apk
```

Before running: confirm ADB device connected, confirm the unsigned APK hash is `90c16cdc…`, and do not uninstall `com.discord`.

## 5) Severity-Ranked Findings

| Rank | Severity | Project | Finding | Evidence | Recommendation |
|---:|---:|---|---|---|---|
| 1 | Medium | Android | `install-phone.sh` defaults to stale 358.2 APK/name; easy wrong-artifact install. | `sleepy-android/discord/tools/install-phone.sh:2,12,17` | Require explicit APK/NAME or derive from build/version; update defaults to 358.3. |
| 2 | Medium | Desktop | Root README is stale for current release artifacts/target. | `README.md:7,25-37,59,105,124` | Update to 2383 loader/package hashes/sizes, 2383 target, and dated measurements. |
| 3 | Medium | Desktop | TASKS Delivery/Validation tail is stale and conflicts with current top section. | `TASKS.md:438-480` | Mark historical or refresh to final 2383/358.3 delivery state. |
| 4 | Medium | Desktop | `desktop/README.md` warm-seed baseline is stale/inconsistent (5.3 ms). | `discord/desktop/README.md:100` | Replace with canonical dated measurement or remove specific stale number. |
| 5 | Medium | Desktop | Residual process-abort boundaries in host ABI/invariant paths. | `settings.rs:423-430`, `http.rs:187-197` | **Accepted for this release.** `alloc_or_oom` aborts internally on OOM, so a null return means the host allocator contract broke; installing an inert `on_change` action instead is not verifiable as safe (a zeroed action slot can turn a later click into UB). `owned_bytes_to_mut` is unreachable while `is_unique` answers false and is only a loud fail-closed guard. Keep the log-plus-abort behavior. |
| 6 | Low | Desktop | Page-cache has untested restore-failure rollback and documented external-mprotect contract. | `hook/src/image.rs:321-342`; cache-review report | Add focused rollback/concurrency tests. |
| 7 | Low | Desktop | 2383 store-persist/optimistic-delete have no live 2383 runtime validation in this pass. | store-persist report; 2383 gaps report | Validate on 2383 fixture/live session before claiming parity. |
| 8 | Low | Android | README still says 358.2 Alpha/358200 and old installed build. | `sleepy-android/README.md:3-4,27` | Update current target/build and mark historical measurements. |
| 9 | Low | Desktop | Dated reference reports contain old baselines; can be misread as current. | `desktop-gating-2026-12-03.md`, `desktop-size-speed-2026-12-03.md`, `desktop-style-owasp-2026-12-03.md` | Add “Status: historical/superseded by final 2383 audit” headers where useful. |

## 6) Ship / Do-Not-Ship Recommendation

| Project | Recommendation | Confidence | Conditions / Notes |
|---|---|---:|---|
| **Desktop 2383 loader/package** | **Ship with caveats** | Medium-High | Final loader/package hashes and sizes verify. Inspected final diffs show no obvious must-fix security regression; page-cache/store-persist/feature-gating look defensive. Caveats: 2383 reports only the five known locator misses (Wayland frame, settings label, message body, message context menu, native text fields); 2334-only exact patches are intentionally compiled out in 2383-only build; no cargo tests/clippy/audit/sigscan were rerun by me; stale docs should be cleaned before wide release notes. |
| **Android 358.3 JNI-hardened APK** | **Ship with caveats** | Medium | Final APK hash/size verify and the JNI hardening patch/report address the previously identified High FFI panic boundary issue. Caveats: unsigned APK not phone-signed/installed/visually verified here; no ADB/device validation; `install-phone.sh` defaults are stale and can cause wrong-artifact install; no independent rebuild/decompile verification performed in this audit. |

**Overall:** No must-fix code defect found in the inspected final desktop loader/package artifacts or the Android 358.3 hardened APK for the specific security changes audited. The main release risks are **operational/documentation drift** (stale install defaults and stale docs) and **unverified runtime validation** (2383 live parity checks, Android device sign/install/visual checks).
