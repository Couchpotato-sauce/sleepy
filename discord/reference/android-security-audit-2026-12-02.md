# Android security audit — 2026-12-02

Raw read-only AGY Hydrogen xhigh audit. Verdict: FAIL as delivered. All code
items are fixed in the current sink: message listeners and the panic guard,
JNI local frames/pending exceptions/retryable bind/UI lock order, `quiet.json`
0600 and `File::open` bounds, `w_props` and `resolve_hidden`, the PayPal path
rule, and the documentation/gate alignment. The report below is the audit as
delivered.

Read-only security, privacy, gate, and documentation audit of `/home/sleepy/Documents/antigravity/sleepy-android`. No files were modified, no APK was built, and no private frames, headers, tokens, IDs, screenshots, or chat content are printed.

---

### 1. OWASP / CWE & RustSec Findings

#### High
- **`catch_unwind` is a no-op in release `libplg.so` (CWE-248 / CWE-755)** — [Cargo.toml](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/tools/phoenix-unlock/plugin/Cargo.toml#L10-L15), [lib.rs](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L261-L278), [gateway.rs](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/gateway.rs#L130-L145)
  - `[profile.release]` sets `panic = "abort"`, which `quiet` inherits (`build-quiet.sh` builds with `--release`). In release builds, `std::panic::catch_unwind` in `sink()` cannot catch panics: any panic aborts the process instead of logging and returning `Action::Pass`. Additionally, `gateway::Filters::sync` has no `catch_unwind` wrapper at all.
  - **Fix:** Switch `[profile.release]` to `panic = "unwind"` (and wrap `gateway::Filters::sync` in `catch_unwind` so panics never cross `extern "C"` in `w_any`), or remove the misleading `catch_unwind` guard and enforce panic-free code paths.

- **`MESSAGE_CREATE` and `MESSAGE_UPDATE` gateway filters never run at runtime (CWE-284 / CWE-693)** — [gateway.rs](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/gateway.rs#L52-L78), [registry.rs](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/tools/phoenix-unlock/plugin/hook/src/registry.rs#L160-L168)
  - `gateway::install()` computes `create` (`MESSAGE_CREATE`) and `update` (`MESSAGE_UPDATE`) slot indices and logs `2 message slots`, but never calls `registry::listen("MESSAGE_CREATE", 0, 1)` or `registry::listen("MESSAGE_UPDATE", 0, 1)` (neither is in `COSMETIC_EVENTS`). Because `w_any` returns early when `s.sync == 0 && s.observe == 0`, `filter_message()` is unreachable in the live app (ClearURLs, `silenceUsers`, `blockedStickers`, and message-event cosmetic/tag stripping never execute).
  - **Fix:** Call `registry::listen("MESSAGE_CREATE", 0, 1)` and `registry::listen("MESSAGE_UPDATE", 0, 1)` in `gateway::install()`.

#### Medium
- **Dead PayPal logger host rule & duplicate host rules in `blocklist.py` (CWE-184)** — [blocklist.py](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/blocklist.py#L79), [blocklist.py](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/blocklist.py#L412-L428), [blocklist.py](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/blocklist.py#L552-L576)
  - Dalvik branches in `BlockedResponse` (`withoutQuery`, `pathOf`, `hostOf`) now use `if-ltz` (`< 0`) correctly and assemble cleanly. However, `HOST_BLOCKLIST` contains `"www.paypal.com/xoplatform/logger"`, which includes a `/`. Because `hostOf()` strips everything from the first `/` onward, `v3` never contains `/`, making that OkHttp host rule dead. `HOST_BLOCKLIST` also retains subsumed rules (`api.amplitude.com` + `amplitude.com`, `api.segment.io` + `segment.io`, `pagead2.googlesyndication.com` + `googlesyndication.com`).
  - **Fix:** Match `www.paypal.com/xoplatform/logger` against the path/full queryless URL instead of `hostOf`, and deduplicate subsumed rules.

- **JNI local-reference leaks, unchecked exception paths, one-shot bind lock, and UI lock ordering (CWE-401 / CWE-391 / CWE-362)** — [jni.rs](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/tools/phoenix-unlock/plugin/hook/src/jni.rs#L145-L223), [jni.rs](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/tools/phoenix-unlock/plugin/hook/src/jni.rs#L257-L290), [jni.rs](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/tools/phoenix-unlock/plugin/hook/src/jni.rs#L337-L374), [jni.rs](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/tools/phoenix-unlock/plugin/hook/src/jni.rs#L410-L445)
  - `method_kind` (`jni.rs:145-165`) caps `MIDS` at 64 entries (`jni.rs:163`). Beyond 64 distinct `jmethodID`s, every unseen Java call through `CallVoidMethodA`/`CallObjectMethodA` runs reflection JNI calls (`GetObjectClass`, `ToReflectedMethod`, `FindClass`, `CallObjectMethodA`) without deleting local references (`cls`, `m`, `cm`, `cc`, returned `jstring`s) and without checking/clearing exceptions between calls (risking local-ref table exhaustion on native threads and CheckJNI aborts).
  - `bind_natives` (`jni.rs:338`) sets `NATIVES_BOUND = true` before `dlsym`/`load_class`/`RegisterNatives` succeed, preventing retry on transient failure; `remember_guest_host` (`jni.rs:286-290`) uses non-atomic check-then-store with `Relaxed` ordering.
  - `lock_ui()` (`jni.rs:265-282`) is safely reentrant on the same thread via `UI_LOCK_HELD`, and `UI_TREE` is not held across JNI calls. However, `w_call_void_method_a` (`jni.rs:175-180`) and `w_call_object_method_a` (`jni.rs:209-210`) run `sink(OPS)` (updating `UI_TREE`) *before* acquiring `lock_ui()`, so concurrent threads can invert batch order between `UI_TREE` and Java `UIManager`.
  - **Fix:** Delete temporary local refs (`DeleteLocalRef` / `PushLocalFrame`), check exceptions between JNI calls, cache or bound `MIDS` cleanly, set `NATIVES_BOUND` only after `RegisterNatives` succeeds, and serialize `sink(OPS)` + `call` under one UI lock.

#### Low / Informational
- **`quiet.json` mode (`0660` vs `0600`) and metadata TOCTOU (CWE-276 / CWE-367)** — [SleepySettingsActivity.java](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/settings/SleepySettingsActivity.java#L293-L306), [SleepySettingsActivity.java](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/settings/SleepySettingsActivity.java#L422-L433), [lib.rs](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L190-L227)
  - Both Java (`SleepySettingsActivity.read`) and Rust (`load_config`) enforce the 1 MiB (`1 << 20`) read cap. However, `SleepySettingsActivity.save()` opens `quiet.json.tmp` with `MODE_PRIVATE`, which creates `0660` (owner+group rw within Android's app-private `files/` sandbox) rather than explicit `0600`. Also `load_config()` checks `std::fs::metadata` before `read_to_string` (minor TOCTOU in app-private storage).
  - **Fix:** Call `Os.chmod(tmp.getPath(), 0600)` before `renameTo` in `SleepySettingsActivity.save()`, and use `File::open` + `.take((1 << 20) + 1)` in `load_config()`.

- **UI-op reader bounds & encoder truncation edge cases (CWE-190 / CWE-400)** — [lib.rs](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L557-L715), [lib.rs](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L809-L913), [lib.rs](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L2734-L2767)
  - `Reader::need` uses `checked_add`, `Reader::str` enforces `std::str::from_utf8` (no lossy conversion), `Reader::value` enforces `depth < 32`, and every collection pre-allocation caps capacity by `remaining()` and explicit upper bounds (`1 << 16` or `1 << 20`). `UiTree` caps tracked nodes at `16_384`, detached parents at `2_048`, and triggers pruning above `8192` hidden IDs.
  - Remaining minor gaps: `filter_ops_with_flags` has no cap on `batch.len()`/`ops.len()` (app-originated frames), `w_props` (`lib.rs:810`) silently truncates `props.len() as u16` if `apply_hide` pushes props past `65535`, and `resolve_hidden` (`lib.rs:3613-3625`) pushes children onto the BFS stack even when already in `seen`.
  - **Fix:** Check `u16::try_from(props.len())` in `w_props` (falling back to `Action::Pass` on overflow) and guard `stack.push` on `seen.insert(c)`.

- **Gateway JSON depth and allocations (CWE-400)** — [gateway.rs](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/gateway.rs#L128-L137), [gateway.rs](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/gateway.rs#L321-L526)
  - Payloads `> 16 MiB` (`MAX_GATEWAY_BODY`) pass unparsed; `serde_json` defaults enforce recursion depth 128; custom walkers enforce depth caps (`8` for `neutralize_boost`, `strip_shop_features`, `clean_urls`; `16` for `strip_fields_in_value`). Note that `serde_json::Value` DOM parsing of up to 16 MiB payloads still allocates several times the raw JSON size in RAM.

- **Intent and activity exports** — [AndroidManifest.xml](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/build/358200/decompiled/base/AndroidManifest.xml#L139-L650), [settings.py](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/settings.py#L18-L26), [Sleepy.java](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/helper/Sleepy.java#L12-L25)
  - `dev.sleepy.discord.SleepySettingsActivity` is `android:exported="false"`, `android:process=":sleepy"`, has no `<intent-filter>`, and reads no intent extras. `Sleepy.openSettings` launches it via an explicit same-app `Intent.setClassName(a, "dev.sleepy.discord.SleepySettingsActivity")`. `com.discord.socialrpc.DiscordRpcService` is patched to `android:exported="false"`. `allowBackup="false"`, `use_cleartext_traffic=false`, `android:debuggable` is absent, and `network_security_config.xml` restricts user CAs to `<debug-overrides>`. (Stock Discord's `IncomingCallActivity` remains `exported="true"` without a permission, and `keychain.py`'s plaintext `data_key` in `SharedPreferences` remains a documented accepted tradeoff.)

---

### 2. Privacy Audit (Logs, Error Paths, Settings Activity & Sleepy Row)

- **Native logs (`lib.rs`, `gateway.rs`, `hook/src/*.rs`)**: Every `info!`/`warn!` call logs only static messages, config booleans, numeric counts, static rule literals (`ALWAYS`/`HOSTS`/`COSMETIC_EVENTS`), or static `decode_ops` `&'static str` error labels. `launch_sleepy_settings()` logs only `Err(err)` from `hook::jni::open_sleepy_settings()`, whose error strings are static/helper class names (`"phx.Sleepy"`, `"openSettings"`), never Java exception messages. **No UI IDs, user/guild IDs, message text, frames, headers, or tokens can be logged.**
- **`SleepySettingsActivity.java` & `Sleepy.java`**: Logs only `"quiet: system font active"`, `"quiet: Google Sans loaded"`, and `"quiet: Google Sans font not found"` under tag `PhoenixJS` (`SleepySettingsActivity.java:334,389,397`). Never logs `silenceUsers`, `blockStickers`, or `quiet.json` contents. `save()` preserves unshown keys (`serverBoost`) by merging with `read(this)`. (`Toast` on save failure shows `"Could not save: " + error` on-screen only.)
- **Sleepy row listener (`lib.rs:2540-2616, 3863-3868, 3979-4012, 4061-4063, 4099-4168`)**:
  - `DISPATCH` listening is toggled atomically around `SLEEPY_ROW` lifecycle (enabled on row creation, disabled on `Op::Delete` of that ID or on `Op::Root`).
  - Minor robustness notes: `rename_sleepy_text` (`lib.rs:2590-2596`) filters out `in_message` and `"channel"`, `"user"`, `"profile"`, `"member"`, `"avatar"`, `"guild"` IDs, but not `"dm"` IDs while `SLEEPY_ROW != -1`; and `sleepy_row()` (`lib.rs:4112`) checks `id >= 0`, so a hypothetical negative node ID other than `-1` would leave `SLEEPY_ROW` mismatched with `LISTEN[DISPATCH]`.

---

### 3. Dependency Advisories (`cargo audit`)

Ran `cargo audit` in [plugin](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/tools/phoenix-unlock/plugin):
- **Result:** **0 vulnerabilities** found (against 1596 RustSec advisories).
- **Locked crate count:** **31** crates in [Cargo.lock](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/tools/phoenix-unlock/plugin/Cargo.lock) (`31 crate dependencies` scanned).

---

### 4. Gate Results

| Gate | Command / Target | Result |
| --- | --- | --- |
| Unit tests | `cargo test -p quiet` | **43 passed, 0 failed** (14 in `gateway.rs`, 29 in `lib.rs`; note prompt expected 37 from pass 2) |
| Release Clippy | `cargo clippy -p quiet --no-deps -- -D warnings` | **PASS** (0 warnings) |
| Test-target Clippy | `cargo clippy -p quiet --tests --no-deps -- -D warnings` | **FAIL (8 pre-existing test-only `clippy::useless_vec` warnings)** at [lib.rs](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/quiet-src/src/lib.rs#L4869) (`L4869, 4876, 4880, 4894, 4898, 4902, 4945, 4949`) |
| No-JS check | `check-no-js.sh` on `build/358200/out/{unsigned,aligned-signed}.apk` and `dist/*-{unsigned,aligned-signed,phone-signed}.apk` | **PASS** on all 5 APKs |
| Smali check | `smali-check.sh` on `BlockedResponse.smali`, `ke/e.smali`, `com/discord/nativeapp/modules/aa.smali` | **PASS** (`OK: assembled` on all 3) |
| APK signature | `apksigner verify --print-certs` | **PASS** (`build/358200/out/*-aligned-signed.apk` & `dist/*-aligned-signed.apk`: `CN=Discord Patched`; `dist/*-phone-signed.apk`: `CN=sleepy`) |

---

### 5. Documentation Accuracy & Device-Disproved Claims

1. **Unverified pass-3 fixes claimed as fixed in [CHANGELOG.md](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/CHANGELOG.md#L53-L54) (Medium/High)**
   - `CHANGELOG.md:53-54` states `"Profile pop-out server tags no longer draw"` and `"Profile-card decorations, frames, effects and animations no longer play"`, contradicting `CHANGELOG.md:64` (`"The profile pop-out text remains open"`) and `TASKS.md:11-18` / `android-cleanup-2026-12-02.md:182-204, 239-242`: on device, the installed pass-2 build (`c71fe653…`) **disproved** removal on those two surfaces (both still rendered), and pass-3 (`e75a1a8d…`/`b3629061…`) has not yet been installed or visually verified.
   - Note also code-level matcher limits in pass 3: bare `Tag*` hiding (`lib.rs:3087-3124`) requires an ancestor in `is_server_tag_surface_id` within 12 hops and is vetoed by any non-server tag word (e.g., `"bot"`, `"game"`, `"gif"`, `"paypal"`, `"verified"`, `"hd"`) in any header/name label (`lib.rs:2961-2969`), and `is_tag_text_leaf` limits text to `<= 6` chars without whitespace; profile-card effect hiding (`lib.rs:3162-3294`) skips plain `image` nodes without cosmetic IDs/asset URIs and leaves opaque widgets without effect markers untouched.

2. **APK, `libplg.so`, test count, and patch-log mismatches**
   - **On disk (`discord/build/358200/out/`, pass 3):**
     - Unsigned: `277,515,668` bytes, `e75a1a8d…` (`libplg.so`: `525,400` bytes, `f1cc4d7b…`) — matches `TASKS.md:16, 151-152, 178` and `android-cleanup-2026-12-02.md:103, 107-109, 239`.
     - Aligned-signed: `278,699,443` bytes, `b3629061…` (`libplg.so`: `f1cc4d7b…`) — matches `TASKS.md:16, 153-154` and `android-cleanup-2026-12-02.md:104, 240`.
     - Template [libplg-arm64.so](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/native/libplg-arm64.so): `525,400` bytes, `c7f33998…` — matches `TASKS.md:178` and `android-cleanup-2026-12-02.md:107`.
   - **On disk (`discord/dist/`):**
     - `discord-alpha-358.2-patched-unsigned.apk`: `277,471,436` bytes, `650466f4…` (pass 1; `libplg.so`: `481,168` bytes, `e514c586…`).
     - `discord-alpha-358.2-patched-aligned-signed.apk`: `278,658,483` bytes, `b073a42d…` (pass 1; `libplg.so`: `481,168` bytes, `e514c586…`).
     - `discord-alpha-358.2-patched-phone-signed.apk`: `278,994,352` bytes, `c71fe653…` (pass 2; `libplg.so`: `509,720` bytes, `3ce4f1db…`).
   - **Mismatches in docs:**
     - [TASKS.md](file:///home/sleepy/Documents/antigravity/sleepy-android/TASKS.md#L28-L31) (`L28-31, 74-75, 81`) still cites `34518d58…` (`278,965,680` bytes) in `dist/` (superseded by `c71fe653…`).
     - [TASKS.md](file:///home/sleepy/Documents/antigravity/sleepy-android/TASKS.md#L62-L63) (`L62-63, 155`) and [CHANGELOG.md](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/CHANGELOG.md#L24) cite `1ca0cacd…`/`0bfe5bfc…` (neither exists on disk).
     - [TASKS.md](file:///home/sleepy/Documents/antigravity/sleepy-android/TASKS.md#L196-L199) incorrectly claims December 2 files replaced both unsigned copies in `dist/` and that `dist/`'s phone-signed copy is still December 1 (`469a9e7f…`).
     - Test counts: [TASKS.md](file:///home/sleepy/Documents/antigravity/sleepy-android/TASKS.md#L9) (`37`), `L73, 113` (`33`), [android-cleanup-2026-12-02.md](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/reference/android-cleanup-2026-12-02.md#L76) (`25`), and [README.md](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/README.md#L207) (`24`) lag the current **43** tests.
     - Patch counts & line counts: [TASKS.md](file:///home/sleepy/Documents/antigravity/sleepy-android/TASKS.md#L171-L172) and [android-cleanup-2026-12-02.md](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/reference/android-cleanup-2026-12-02.md#L96-L97) cite `core` `50 OK` (current [patch-core.log](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/build/358200/patch-core.log) reports `49 OK, 0 FAIL`; `65 applied, 26 skipped, 0 failed` across logs matches); `android-cleanup-2026-12-02.md:38` says `core.py` is `4,207` lines vs actual `4,213`; `TASKS.md:37` says `19 cosmetic slots` vs `L76, 83` `28 cosmetic slots`.

3. **DM/channel-list fix & other claims disproved on device / in code**
   - **DM/channel-list fix** (`lib.rs:1555-1581, 3427-3561, 3894-3922`, `gateway.rs:256-287`): Verified present in code and confirmed on device (`c71fe653…`) for UI rows and `COSMETIC_EVENTS` (`READY`, `CHANNEL_CREATE`, `GUILD_MEMBER_*`), though `MESSAGE_CREATE`/`MESSAGE_UPDATE` gateway stripping is inactive due to missing `registry::listen` calls.
   - **Launcher icon**: [README.md](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/README.md#L145-L146) claims `"the launcher entry still opens the same activity"`, disproved by [settings.py](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/patches/settings.py#L22-L26) (`exported="false"`), [AndroidManifest.xml](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/build/358200/decompiled/base/AndroidManifest.xml#L649), and device check (`TASKS.md:32-34`).
   - **`MainApplication` `:sleepy` guard**: [CHANGELOG.md](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/CHANGELOG.md#L356-L359) claims `MainApplication` skips RN/SoLoader in `:sleepy`; [MainApplication.smali](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/build/358200/decompiled/base/smali/com/discord/MainApplication.smali) has no `:sleepy` guard in the 358.2 tree.
   - **Stale 357.6 references & options drift**: [SOURCE.md](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/SOURCE.md), [install-phone.sh](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/tools/install-phone.sh#L2-L17), and sections of [README.md](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/README.md#L32-L272) still target `357.6`/`357206` or deleted `rightedge`/camera fixes. [build/358200/options.json](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/build/358200/options.json) disables `EXTERNAL_BROWSER`, `DISCORD_HIDE_LIST_DIVIDERS`, `DISCORD_BETTER_STREAM_QUALITY`, `DISCORD_BETTER_VIDEO_QUALITY`, and `DISCORD_SKIP_MASKED_LINK_WARNINGS`, whereas [OPTIONS.md](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/OPTIONS.md#L27-L75) and [options.json](file:///home/sleepy/Documents/antigravity/sleepy-android/discord/options.json) show them as **On**.

---

`AUDIT: FAIL`

Short fix list:
1. Change `[profile.release]` in `discord/tools/phoenix-unlock/plugin/Cargo.toml` to `panic = "unwind"` and wrap `gateway::Filters::sync` in `catch_unwind`.
2. Call `registry::listen("MESSAGE_CREATE", 0, 1)` and `registry::listen("MESSAGE_UPDATE", 0, 1)` in `discord/patches/native/quiet-src/src/gateway.rs` (and sync to `plugin/quiet/`).
3. Fix `"www.paypal.com/xoplatform/logger"` in `discord/patches/blocklist.py` to match the path/URL instead of `hostOf`, and remove subsumed host entries.
4. Fix `hook/src/jni.rs` local-ref leaks (`method_kind` past 64 IDs), unchecked pending exceptions, one-shot `NATIVES_BOUND`, and `UI_TREE`/`UI_LOCK` ordering; enforce `0600` (`Os.chmod`) on `quiet.json` in `SleepySettingsActivity.java` and `File::open` + `.take` in `load_config()`; fix `w_props` `u16` truncation and the 8 test-only `clippy::useless_vec` warnings.
5. Reconcile `discord/CHANGELOG.md`, `TASKS.md`, `discord/README.md`, `discord/SOURCE.md`, `discord/OPTIONS.md`, `discord/tools/install-phone.sh`, and `discord/dist/` with actual pass-3 artifacts, test count (43), `patch-core.log` (`49 OK`), and device-verified status.
