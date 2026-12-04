# Android JNI hook hardening

Date: 2026-12-03
Scope: `discord/tools/phoenix-unlock/plugin/hook/src/jni.rs`,
`discord/tools/phoenix-unlock/plugin/hook/src/registry.rs`,
`discord/patches/native/hook-jni-panic-boundaries.patch`,
`discord/tools/build-quiet.sh`

## Changes

- Added panic boundaries at JNI/FFI hook entry points. `w_call_void_method_a`,
  `w_call_object_method_a`, `w_native_dispatch`, `w_on_picked`, `w_on_confirm`,
  and registry `w_any` now wrap their logic in `catch_unwind(AssertUnwindSafe(...))`.
  On panic they log once and take a safe fallback: JNI bridge hooks pass through
  to the original function pointer, callbacks drop the event, and the registry
  hook attempts the original gateway handler before returning `OK`.
- Made JNI function-table access checked. `jcall!` now resolves table slots
  through `jni_fn`, logs once when a slot is missing, and returns
  `Default::default()` instead of unwrapping a null function pointer. Direct
  hook calls use checked `orig()`/`call_orig_*` helpers.
- Replaced hook-state mutex `unwrap()`/`expect()` paths with poison-tolerant
  recovery via `lock_or_recover` (`PoisonError::into_inner`) for `MIDS`,
  `PATCH_LOCK`, `UI_LOCK`, `GUEST_LOCK`, `BIND_LOCK`, and `HELPER_CLASSES`.
  Poison is logged once and the existing state is reused only where continuing
  is safe.
- Hardened attach/bind invariants: missing JavaVM/JNIEnv function slots log once
  and skip patching; `nativeDispatch` checks for a stored original before
  calling; helper/native bind keeps state consistent and does not mark natives
  bound on failure.
- Preserved behavior: no filter logic changed, `panic = "unwind"` remains, no
  JS runtime/daemon/webview added, and hook pass-through paths keep using the
  original JNI table.

## Safety argument

- **No unwind across FFI:** all `extern "system"` JNI callbacks and the
  registry `extern "C"` gateway wrapper catch Rust panics before returning to
  ART/Phoenix. Fallbacks avoid re-entering hook logic where possible and use the
  saved original function pointers.
- **No null JNI slot deref in hook path:** missing slots are treated as an
  unavailable hook/invariant, logged once, and converted to pass-through, skip,
  or default return. This prevents process aborts from unexpected null table
  entries.
- **Poison tolerance is bounded:** mutexes guard caches and hook-install state,
  not Discord memory. Recovering with `into_inner` preserves availability; the
  once-only log makes corruption visible in `PhoenixJS` diagnostics without
  printing bridge payloads.
- **Fail-open for hooks, not for safety checks:** when the hook cannot prove it
  can safely intercept, it passes the original call through or drops only the
  optional hook action. It does not mutate unrelated hook state or install a
  partial JNI table patch.

## Tests

Focused hook tests added in `hook/src/jni.rs` and `hook/src/registry.rs`:

- `jni::tests::log_once_flips_flag`
- `jni::tests::lock_or_recover_returns_inner_on_poison`
- `jni::tests::jni_fn_returns_some_and_logs_none_once`
- `jni::tests::catch_unwind_boundary_pattern_returns_fallback`
- `registry::tests::panic_boundary_pass_through_pattern`

Commands run:

```sh
cd discord/tools/phoenix-unlock/plugin
cargo test -p hook --lib
cargo test -p quiet
cargo clippy -p quiet --no-deps -- -D warnings
```

Results: hook tests passed (6 passed, includes existing scan test), quiet tests
passed (47 passed), Clippy passed with `-D warnings`.

## Build

Commands run:

```sh
ANDROID_NDK=/home/sleepy/.cache/android-ndk-r28c.Z62Aqf/extracted/android-ndk-r28c \
  discord/tools/build-quiet.sh
discord/scripts/02-patch.sh discord/build/358203
discord/scripts/03-build.sh discord/build/358203 discord-alpha-358.3-patched
```

Build outcome:

- `build-quiet.sh` rebuilt the arm64 template and copied it to
  `discord/patches/native/libplg-arm64.so`.
- `02-patch.sh` summary: 70 applied, 26 skipped, 0 failed.
- `03-build.sh` detected a sink-only change and replaced `libplg.so` in the
  built APK.

Artifacts:

- Template: `discord/patches/native/libplg-arm64.so`
  SHA-256 `db2e5fa2c9953272a2b5a90cd8ac179d4886159fd9f363da96a37d0a3a63d9bb`
- Unsigned APK:
  `discord/build/358203/out/discord-alpha-358.3-patched-unsigned.apk`
  (263,901,105 bytes, SHA-256
  `90c16cdc7d485d22160f30a51f882871eb37db0f011d7a72d651ca68beba903e`)
- Dist copy updated:
  `discord/dist/discord-alpha-358.3-patched-unsigned.apk` (same hash)

## Not done

- No APK signing, no phone install, no ADB/device validation.
- No commits or pushes.
