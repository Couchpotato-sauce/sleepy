# Android audit, December 18, 2026

Gemini 4 Neon XHigh audited the generic Android target read-only against
OWASP ASVS 5.0, CWE, the Google developer documentation style guide and
size, speed and memory opportunities. The findings were checked against the
live tree and patched APK; the applied fixes and remaining boundaries follow.

## Final artifacts and validation

| Artifact | Bytes | SHA-256 |
| --- | ---: | --- |
| `patches/native/libplg-arm64.so` template | 566,448 | `509c4f7c2034bd59f26e5da7fbf02df8c041f9a98f886522d2b990aabc7897e8` |
| packaged `lib/arm64-v8a/libplg.so` | 566,448 | `b60c11ae1b3405443c7782db5edeb70e44080ecdf93c4bb1b4f6b7c258a7f5a8` |
| `dist/discord-patched-unsigned.apk` | 238,004,519 | `30bf54af5e2e61f349a3f678e8e46be5e22381e6a356cc8331c0a6da4fd8ce8e` |
| `dist/discord-patched-phone-signed.apk` | 239,195,449 | `fc1cff0a6fe07dc54be7bbc96da565d02a0e2bf083e7690109450ff652c2b2b4` |

The APK was decoded with apktool `--no-debug-info`, saving 4.3 MB of DEX
debug info and removing 61 MB of smali `.line`/`.local` directives. Native
libraries stay stored, 16 KiB aligned and `extractNativeLibs="false"`, which
keeps the 145.5 MB extracted copy out of `/data/app`; the signed copy was
installed over `com.discord` on the phone at `versionCode=360205`. DEX files
stay stored as the honest storage trade-off (compressed DEX shrank the file
by 14.8 MB but adds ART extraction on the phone). The template is 566,448
bytes after the hook hardening, path remapping, build ID parser fix,
call-marker tightening and wishlist/checkpoint ID token rules; its strings
contain no build-home paths.

`build-quiet.sh` passes 147 quiet + 6 hook tests and strict Clippy.
`check-upgrade.sh`, `check-no-js.sh`, `verify_dex.py`, `test_telemetry_strings.py`
and `zipalign -c -P 16 4` pass. A clean no-debug decode with the fixes applies
79 targets, skips 19 and fails none (idempotent rerun: 68 applied, 27 skipped).
On the phone, the earlier build launched Phoenix through
`com.discord/.nativeapp.MainActivity`, loaded `libplg.so` with the expected
host build ID, hooked 91 gateway events, re-bound the bridge, loaded Google
Sans and showed no `UI filtering off` lines. Notification permission and
channels are present and the client reported its push token; a real
background push and the call-switch black-screen matrix remain to be tested.
The final build fixes false call-surface markers that made the home batch
mirror-only and adds whole-ID token rules for the remaining `wishlist` and
`checkpoint` surfaces; after Sleepy Signer signed and installed it at
`versionCode=360205`, startup logged `collapsed 37 UI node(s)` with no
`call UI source=marker`, `UI filtering off` or host build ID mismatch lines.
The phone was locked during the final check, so the composite IDs were
confirmed from the 360205 binary and unit tests; profile/popout visual
confirmation remains.

## Applied security and correctness fixes

- The Hermes OTA host moves from `invalid.com` to the reserved `ota.invalid`
  with a jumbo/register-aware regex that fails unless exactly one site matches.
  The external-reports host uses `phoenix-external-report.invalid.invalid`, and
  the old truncated host is migrated in place.
- `verify-splits.sh` reads `downloads/<build>/SHA256SUMS`, requires the exact
  pinned regular files, rejects directories/symlinks/extras and malformed or
  binary-mode lines. `check-no-js.sh` is a fail-closed Python zip reader that
  scans every `.so` and duplicate or missing `libplg.so` entries without
  Info-ZIP wildcard or option injection.
- `install-phone.sh` copies the input before hashing, rejects `.`/`..`/leading
  `-` names, enforces the half-minute signer plateau, requires exactly one
  Sleepy certificate, compares every non-`META-INF` payload entry against the
  unsigned input, runs `check-no-js.sh` and the 16 KiB alignment check before
  `adb install -r`.
- `native-sink.py` parses `PT_DYNAMIC`/dynstr with bounds checks, validates the
  host build ID before writing, configures the plugin in memory and writes
  atomically with a full `fdopen`/fsync; `build-expiry.py` bounds ELF tables,
  maps the state RVA through `PT_LOAD`, requires `.text` containment and fails
  if no expiry literal exists; `libapp-gate.mjs` verifies the libapp build ID at
  the gate, rejects a shifted NOP, uses random temp names and cleans only files
  it created; `libapp-gate.py` requires the manifest target.
- `core.py` keeps `extractNativeLibs="false"`, fixes the missing `global fail`,
  strips every JS DSN occurrence, disables `DiscordRpcService` regardless of
  attribute order and asserts AD_ID is gone. `keychain.py` and `system-font.py`
  require the target version, check register counts/end-method bounds and allow
  the blank lines produced by no-debug decode.
- The OkHttp interceptor strips URL fragments, lowercases path/host, uses
  `startsWith` for `/external/` and scopes API blocklist paths to Discord hosts.
  The native sink decoder caps total values at 250,000, matches invoke paths and
  hosts case-insensitively, normalizes ClearURLs schemes/hosts and blocklists
  the same extra hosts/routes as the Java list.
- The hook JNI/ELF patch (`hook-audit-fixes.patch`) guards null FFI pointers and
  `jsize` overflow, fails closed on JNI allocation/replacement nulls, resolves
  `GuestHost` method IDs for the fast path, avoids double execution after a
  post-call panic, adds RAII handler/lock cleanup, bounds ELF PT_NOTE/dynsym
  parsing, and uses basename module matching. `SleepySettingsActivity` caps
  inputs at 64 KiB/1 MiB, calls `Os.fchmod(0600)` before writing, deletes stale
  temp files and shows a generic save error.

## Docs and style

Fixed the documented install command to use `dist/discord-patched-unsigned.apk`,
inlined the 41 fixed probe events in `android-blackscreen-watch.py`, updated
probe/phone build paths to `build/android`, updated the default-switch and READY
claims, replaced the obsolete launcher guidance, synced artifact sizes/hashes,
and removed local paths from the telemetry note. `OPTIONS.md` is regenerated
from the manifest. `patches.py` and `telemetry_audit.py` no longer leak reST
markup in `--help`; `patches.py` reads `target` instead of `app` and writes
`options.json` through `mkstemp`; `apkmirror_dl.py` validates https
APKMirror URLs, drops `--no-sandbox` unless explicitly opted in and requires a
pinned digest by default.

## Residual items

- Phone-side verification is partly complete: the final filter APK was signed
  and installed at `versionCode=360205`, Phoenix launched with the sink hooks,
  collapsed 37 home UI nodes and showed notification permission/channels
  active. A real background push delivery, the Sleepy settings row and the
  black-screen probe/call-switch matrix still need manual testing.
- `merge_splits.py`, `patches.py` docs/help and a few low-severity tool paths
  and historical reference notes remain as documented residuals; the plan
  keeps `keychain.py` as an accepted AndroidKeyStore-reset trade-off.
- `telemetry_audit.py` still needs a dynamic Sentry facade locator on future
  obfuscated targets; it now fails loudly when `asc` exits non-zero instead of
  silently reporting zero callers.
