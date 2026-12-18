# Android audit, December 18, 2026

Gemini 4 Neon XHigh audited the generic Android target read-only against
OWASP ASVS 5.0, CWE, the Google developer documentation style guide and
size, speed and memory opportunities. The findings were checked against the
live tree and patched APK; the applied fixes and remaining boundaries follow.

## Final artifacts and validation

| Artifact | Bytes | SHA-256 |
| --- | ---: | --- |
| `patches/native/libplg-arm64.so` template | 566,336 | `d18042482c478453e348ce24fde43686402e3ee484d75254dbbf15936ce58634` |
| packaged `lib/arm64-v8a/libplg.so` | 566,336 | `3a95da3a74d6787e1981b9300e39444be768ea0d62e032c635422b878bedbf0c` |
| `dist/discord-patched-unsigned.apk` | 238,004,407 | `4abb31171089078ff8163cafe03417844378db5f3dec68b434bb3a00d77eba8c` |
| `dist/discord-patched-phone-signed.apk` | 239,195,449 | `314a500a2a33c593cd3baca75622d18480cd13e42625dfb1930096a058e26fe2` |

The APK was decoded with apktool `--no-debug-info`, saving 4.3 MB of DEX
debug info and removing 61 MB of smali `.line`/`.local` directives. Native
libraries stay stored, 16 KiB aligned and `extractNativeLibs="false"`, which
keeps the 145.5 MB extracted copy out of `/data/app`; the signed copy was
installed over `com.discord` on the phone at `versionCode=360205`. DEX files
stay stored as the honest storage trade-off (compressed DEX shrank the file
by 14.8 MB but adds ART extraction on the phone). The template is 566,336
bytes after the hook hardening, path remapping, build ID parser fix and
call-marker tightening; its strings contain no build-home paths.

`build-quiet.sh` passes 146 quiet + 6 hook tests and strict Clippy.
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
mirror-only; after Sleepy Signer signed and installed it at `versionCode=360205`,
startup logged `collapsed 37 UI node(s)` with no `call UI source=marker`,
`UI filtering off` or host build ID mismatch lines, and batches later collapsed
4 and 7 more nodes.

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
