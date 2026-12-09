# Android 359204 security and performance audit, December 9, 2026

## Scope

Review of the 359204 rebase, the profile-tag sink change and the id-token
cache against OWASP ASVS 5.0, the CWE Top 25, the OWASP Top 10 and the Google
developer style guide. The review covered the patch scripts, the native sink,
signing, the network blocklist, the settings helper and the built APK. No
payloads, headers or account data were inspected.

## Security

- **No JavaScript runtime.** The APK still has no QuickJS host, no
  `libplg.js.so` and no Sleepy `.js` plugin files. `check-no-js.sh` passes on
  the staged and signed APKs. Discord's own Hermes/React Native fallback is
  unchanged.
- **Signing.** Sleepy Signer signed the APK on the phone with `CN=sleepy`
  (certificate SHA-256 `409d4c20…`), and it installed over `com.discord` at
  `versionCode=359204`. The app starts and the Sleepy settings activity
  resolves. The non-exportable AndroidKeyStore key remains the only signer;
  no key material is in the tree.
- **Input and patch validation.** `core.py`, `blocklist.py` and `phoenix.py`
  reject any build other than 359204. `blocklist.py` verifies every obfuscated
  OkHttp type, field, constructor, interceptor and registration before
  writing; the rebuilt interceptor carries 49 host, 1 exact path and 81 API
  rules. The sink receives the host build ID and the `READY_SUPPLEMENTAL`
  anchor in `PHXPLUG-CONFIG2` and disables gateway filters on a mismatch.
- **File and settings trust.** `quiet.json` stays private to the app, the
  settings activity writes it atomically, and the sink reads it at process
  start. The patch suite is idempotent and fails closed.
- **Privacy.** Logs are limited to fixed `PhoenixJS` diagnostics; the sink
  does not print invoke frames, dispatch frames, headers or chat content. The
  new profile-tag rule only classifies accessibility ids and keeps role,
  bot, picker and settings ids visible. The token cache holds at most eight
  accessibility ids and their tokens per thread; it never stores text,
  message content or account identifiers beyond those ids.
- **ASVS/CWE/OWASP mapping.** No high or critical finding. The main residual
  risk is the same local-app trust model as before: a rooted or ADB-enabled
  device can replace the private config. No remote-input memory-safety or
  injection path was found in the changed code.

## Performance

| Metric | Result |
| --- | --- |
| Patch suite | 64 applied, 26 skipped, 0 failed |
| Sink template | 563,872 bytes |
| Unchanged-tree APK path | sink-only replacement and realign |
| Unsigned APK | 267,153,504 bytes |
| Signed APK | 268,330,626 bytes (previous sink installed) |
| `classes5.dex` | 12,708 bytes |
| Sink tests | 53 passed |
| Hook tests | 6 passed |

The rebase keeps the existing apktool staging cache and the sink-only fast
path; the rebuild replaced `libplg.so` and realigned without a full apktool
rebuild. `zipalign -c -P 16 4` and `check-no-js.sh` pass. The previous signed
APK remains installed; the hardened unsigned APK is staged for Sleepy Signer
when adb returns.

The Muse hardening adds 624 bytes: the constructor and row resets run behind
`catch_unwind`, a pruned/cleared tree clears `SLEEPY_ROW` and its dispatch
listener together, and an oversized UI batch is rejected before decoding.
The token cache trades 4,920 sink bytes for about 25 times faster repeated id
tokenization: a 200,000-lookup host benchmark measured 34 ns cached against
879 ns uncached. The cache stores accessibility ids and their tokens only,
per thread, and never message text.

## Google developer style

The rebase changed the version gates, the OkHttp profile and the docs in
sentence case and second person, with one line per changelog change. The new
profile-tag comment explains the chip shape rather than restating the code. No
stale 358207 claim remains in the current Android guidance; historical notes
stay in `reference/`.

## Gates

`tools/build-quiet.sh` (53 sink tests, 6 hook tests, strict Clippy),
`02-patch.sh` (0 failures), `03-build.sh`, `zipalign -c`, `check-no-js.sh` and
the phone certificate check pass. The visual, tap, call and ANR checks remain
with the user.
