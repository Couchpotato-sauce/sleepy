# OWASP audit — 2026-11-28

Security review of the Android mod and the desktop loader against OWASP
MASVS/ASVS and the OWASP Top 10 categories that apply to a local mod. The
targets are not web services: the relevant risks are unsafe input parsing,
local storage, exported components, embedded secrets, update integrity and
telemetry.

## Scope and method

- Android: the patched 357.5 APK (`com.discord`, versionCode 357205), its
  manifest, network-security config, exported components, permissions, the
  Sleepy activity and helper, the native sink, and the patch scripts.
- Desktop: the loader (`sleepy-quiet`), launcher, package build scripts, the
  optional Vulkan layer, local storage files and process exposure.
- Manifest facts came from `aapt2 dump badging/xmltree`; signatures from
  `apksigner`; dependencies from `cargo tree` and the OSV batch API; code was
  read in the same pass as `AUDIT_2026-11-28.md`.

## Top-level state

| Check | Result |
| --- | --- |
| `android:debuggable` | absent |
| `android:allowBackup` | `false` |
| cleartext traffic | `use_cleartext_traffic=false` |
| network security config | system CAs; user CAs only in debug builds |
| targetSdk / minSdk | 36 / 24 |
| APK signing (phone build) | `CN=sleepy`, verified by `install-phone.sh` before install |
| audit APK | unsigned, not installed, cannot be installed over the phone key |
| desktop package setuid/capabilities | none; files are ordinary user-owned binaries |
| desktop loader listeners | none; the client's existing 127.0.0.1:6463 RPC and one ephemeral local port are app-native |
| third-party Rust crates | 22 checked against OSV, 0 known advisories on 2026-11-28 |
| embedded errmon client credential | scrubbed in the package build; the installed `/opt` copy still has it until the package is reinstalled |

## Findings

| # | OWASP area | Finding | Severity | Status |
| --- | --- | --- | --- | --- |
| S1 | M5/M8 platform interaction | The Sleepy settings activity is `exported="true"` with no permission so the app drawer can open it. Any app can start it; it accepts no intent extras and only changes settings after a manual Save. | Low | Accepted; the Discord Settings row is the primary path and the launcher entry is kept |
| S2 | M9/M10 storage & crypto | The keychain patch stores the secure-storage data key as plaintext in app-private SharedPreferences, so the login survives a Keystore reset. App-private storage is sandboxed, but root, backup or a full-device exploit exposes the key. | Medium (accepted tradeoff) | Deliberate; documented in `keychain.py` |
| S3 | A02 crypto / M10 | The errmon client credential was embedded in the binary next to the dead endpoint. | Low | Fixed at package build; reinstall `/opt` to apply to the running tree |
| S4 | A09 logging | Account and author ids were written to the info log. | Low | Fixed: lines are debug and carry no ids; `quiet.log` and `quiet.json` are now `0600` |
| S5 | A03 injection / DoS | The HTTP response filter parsed any body size and the gateway filter parsed any payload size. | Low | Fixed: 16 MiB response/gateway cap, 8 MiB message-body cap, otherwise pass through |
| S6 | A06 vulnerable components | No `cargo-audit` binary is installed; a live advisory database scan is not part of the build. | Process | OSV batch query found 0 advisories; add `cargo audit` to the release checklist |
| S7 | A05 misconfiguration / A10 SSRF | The loader carried an unused libcurl fetch module with `dlopen` and arbitrary-URL code. | Low | Fixed: module removed; nothing in the loader calls it |
| S8 | M6 privacy / logging | Local analytics rows and two tracking hashes were re-created while the client ran, after the start-time purge. | Medium (local only) | Fixed: launcher purges on every start and installs SQLite triggers that ignore new rows; applied to the live DB during this audit |
| S9 | M7 resilience / signed artifacts | `install-phone.sh` left the unsigned and signed copies in the signer's external files directory. | Low | Fixed: both are removed after the signed APK is pulled |
| S10 | A09 logging / privacy | Toasts pass the display name and message text in `notify-send` argv. | Low | Accepted; a direct D-Bus notification would need a new dependency |
| S11 | M7 integrity | The vendored JNI `bind_natives` sets `NATIVES_BOUND` before a failed bind, so a first failure is never retried. | Medium (upstream) | Reported; not patched to keep the upstream surface small |
| S12 | M8 code quality | The UI-op and message parsers are bounded, but a hostile app-origin frame can still make the sink allocate up to the documented caps. | Low | Accepted; frames come from the app itself, not the network |

### Not applicable or handled elsewhere

- **A01 broken access control:** the activity has no data endpoints; the
  desktop loader has no server or authorization surface.
- **A07 authentication:** there is no login surface of our own; the phone key
  is the only signing identity.
- **A08 integrity:** the Android host build ID and the gateway anchor are
  checked before gateway hooks install; desktop patches check the expected
  bytes before writing, and the package verifies the endpoints and the loader
  contents.
- **M1–M4:** no added credentials, no new network endpoints, no new
  permissions, no new inter-process data stores.

## Fixed in this pass

- **Local analytics is blocked at the SQLite layer.** The launcher deletes
  the analytics table and the two tracking prefs on every start and creates
  `BEFORE INSERT` (and `BEFORE UPDATE OF v`) triggers that silently ignore
  new rows for those keys. Tested on a DB copy: blocked keys stay absent, an
  ordinary pref still inserts. Applied to the live DB; both counts read 0.
- **The errmon credential is scrubbed.** `patch-sentry.py` replaces the
  91-character credential next to the errmon endpoint with same-length `x`
  filler, so offsets and JSON lengths do not move. Verified on a binary copy
  and inside the rebuilt package. The installed `/opt` binary keeps the old
  value until the package is reinstalled.
- **Settings and log files are owner-only.** The loader sets `0600` when it
  creates or rewrites `quiet.json` and when it opens `quiet.log`; `quietctl`
  and the launcher do the same. The live files are now `0600`.
- **Input caps.** Oversized HTTP responses, gateway payloads and message posts
  are passed through unparsed instead of copied and parsed.
- **Dead fetch code removed.** `curl.rs` had no callers; removing it drops the
  libcurl `dlopen` surface and a little loader size.
- **Phone staging cleanup.** The signer's unsigned and signed APKs are deleted
  after the verified copy is pulled.
- **H.265 receive experiment.** An opt-in `excludeH265` key exports
  `LIBDISCORD_VIDEO_DENY_CODECS=H265`; see the camera note. It is off by
  default because the value semantics are not verified.

## Verification

```sh
aapt2 dump xmltree app.apk --file AndroidManifest.xml | grep exported
apksigner verify --print-certs app.apk
sqlite3 -readonly cache.sqlite \
  "select count(*) from analytics;
   select count(*) from prefs where k in
     ('libdiscord.apex_tracked_exposures',
      'libdiscord.system_analytics.hardware_detected_hash');"
sqlite3 -readonly cache.sqlite \
  "select name from sqlite_master where type='trigger' and name like 'sleepy%';"
stat -c '%a %n' ~/.config/discord-phoenix/quiet.json \
  ~/.local/share/discord-phoenix/quiet.log
python3 -I discord/desktop/arch/patch-sentry.py /path/to/discord-phoenix
```

The audit APK is unsigned and not installed. The phone-signed build remains
the one whose `CN=sleepy` certificate is verified before install.

## Limits

- This is a source/artifact review, not a penetration test. A malicious local
  app could still launch the exported settings activity and present its UI.
- The keychain tradeoff is deliberate and cannot be removed without bringing
  back login loss after a Keystore reset.
- OSV coverage is only as current as the API on 2026-11-28; `cargo-audit` is
  not installed, so the release checklist must not assume it ran.
- The installed `/opt` tree is only updated by the package; the user-copy
  loader and launcher updates do not rewrite `/opt`.

## Package 42 follow-up

- The SQLite cache, loader log, crash queue and `perf-run.json` now live in a
  `0700` per-user tmpfs directory; the disk-backed copies are replaced by
  symlinks. This removes the constant message-cache WAL/checkpoint writes and
  keeps crash dumps off the disk. The tradeoff is that the cache and crash
  dumps do not survive a reboot; the login and device prefs stay on disk.
- The loader's scrollbar fix rewrites the mapped mana-html stylesheet with
  same-length strings (`visibility: unset`, padded `scrollbar-color:auto`), so
  no code or CSS offsets move. It writes only to the process's own read-only
  stylesheet page during the constructor and is opt-out with
  `SLEEPY_NO_SCROLLBAR_PATCH=1`.
- No new network endpoint, permission or persisted secret was added. The
  tmpfs directory is `0700`; only the owner can read it.

## Package 43 follow-up

- `device_prefs.json` held `libdiscord.http_cookies` with mode `0644`; the
  parent directory is `0700`, so another local user could not reach it, but a
  later directory-mode change would expose it. The launcher now sets
  `umask 077` and fixes the mode of `device_prefs.json`, its backup, the login
  files and `accounts.json` to `0600`.
- The client still updates `LAST_CLIENT_HEARTBEAT_SESSION` in
  `device_prefs.json` every few seconds during a call. It is a local
  analytics-session value; the HTTP gate drops the matching uploads. The write
  is a disk-wear item, not a privacy leak, and it is documented in
  `DESKTOP_DISK_2026-11-28.md`.
- The hoisting experiment override is a local setting, not a new data store.
  It contains one experiment name and a bucket number; see
  [`DESKTOP_HOISTING_2026-11-28.md`](DESKTOP_HOISTING_2026-11-28.md).

## Package 44 follow-up

- The launcher's `CRASH_REPORTS=off` value was ignored; package 45 removes
  the dead switch. The app-native crash-handler child remains. No network
  endpoint, permission or secret is added.
- The scrollbar patch still writes only same-length bytes into the client's
  own mapped stylesheet during the constructor. It changes the hidden
  declaration to an invalid value so the parser drops it; the page is the
  process's private copy and the file on disk is untouched.

## Package 46 — process spawn interposition

- The loader now interposes `posix_spawnp` and `execvp`. Both hooks inspect at
  most four NUL-terminated argv entries, compare the exact bytes of
  `Discord Phoenix Crash Handler`, and return `ENOENT` for that one child. All
  other calls go to the next glibc symbol through `dlsym`.
- The hook adds no endpoint, file, permission or secret. A real-loader
  harness blocked the handler argv and passed a `discord-openh264-helper`
  child, so the bypass is limited to the diagnostic process.
- The remainder of the crash queue stays disabled by the Sentry/errmon
  patches; the local queue directory remains on tmpfs.
