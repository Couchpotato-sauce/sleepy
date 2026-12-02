# Session request verification — 2026-12-02

This checklist covers every request in the session. **Done** means the work
is in the trees and verified by a command or test. **Done with caveat** means
the source is finished but a device or upstream condition prevents the final
confirmation.

| # | Request | Status | Evidence |
| --- | --- | --- | --- |
| 1 | Update desktop to Phoenix 2383 and drop the emoji fix | Done with caveat | The GPUI child-push, string-element and settings-compare shapes are implemented and pass on 2334. The 2383 binary is not on the public mirror, so a 2383 start is still a cold scan. The emoji host-font exemption is limited to the 2334 build id. See the [2383 note](desktop-2383-2026-12-02.md). |
| 2 | Enable and tweak every Performance toggle | Done | `quietctl.py` fills missing keys in an existing `desktop.performance` object; the launcher re-enforces the six switches on idle launches when the object exists (deleting it opts out) and keeps `device_prefs.json` at `0600`. Ten settings and launcher tests pass. |
| 3 | Make the desktop loader smaller, faster and lighter | Done | Loader `c646fefe…` is 1,200,768 bytes, 128,232 bytes (9.7%) below the 2383 pass and 24.3% below the original 1,586,272. The seed is 22,761 bytes with 26 results. Warm prepare is 4.88 ms, including the store persist scan and security fixes. |
| 4 | Remove unneeded desktop fixes, especially the scrollbar patch | Done | The 2334 binary has no `::-webkit-scrollbar` or `scrollbar-color:transparent` rule, so the patch and its two scans were removed. The seed and locator version were regenerated. |
| 5 | Check whether the loader changes can improve VRAM or memory | Done with caveat | The loader makes no GPU allocation, so it cannot change VRAM; the wins are the smaller mapping, fewer startup allocations and one-pass filters. A live PSS/VRAM sample needs a client restart, which was not forced during a call. |
| 6 | Audits last, with AGY | Done | Opus and Hydrogen reviewed the earlier changes; the final Hydrogen audit reviewed the formatter, fix necessity, unsafe code, OWASP, CWE and size. Its findings are in the [2383 note](desktop-2383-2026-12-02.md#post-audit-hardening). |
| 7 | Hide server tags on Android | Done with caveat | The structural matcher hides tags in DM rows and the channel list. The profile pop-out still shows the tag word after its icon is hidden, and profile-card effects still play; these are the open follow-up in row 22. |
| 8 | Fix the Android PIP black screen during calls | Done with caveat | The black screen was caused by the leftover blank-video patch, which replaced the video view with a plain `View`. The stock `VideoStreamViewManager` is restored, so PIP uses the client's surface. A device check is pending the phone install. |
| 9 | Fix the Android channel-list freeze or crash during calls | Done with caveat | The sink keeps the reentrant UI lock, the panic guard, the 8192-id cap, bounded frame allocations and the `Op::Root` row reset. Stock Discord on Android 17 still has a GC and buffer-queue ANR; a crash trace is the remaining way to separate the causes. |
| 10 | Use the phone sudo and no ADB | Done | The package rebuild used the supplied sudo credential. No ADB was used until the phone was connected later; the signed APK is now installed over `com.discord`. |
| 11 | Crawl the Sunbird build domain with another DNS and check commits and PR #378 | Done | Cloudflare and Google DoH were used. The mirror still serves only 2334/2229/2233, and `update.sunbird.tools` reports desktop 2334. PR #378 is a plugin-only declutter UI change, not a build. See the [2383 note](desktop-2383-2026-12-02.md#availability-check). |
| 12 | Try Discord's own auto-update to obtain 2383 | Done with caveat | A copied AppImage ran with the live store and session and logged `updater on=true phoenix=true`, but made no check or download in 120 seconds. The tester manifest is behind Cloudflare Access; the remaining trigger is the in-app action or a longer schedule. |
| 13 | Audit the Android build and remove unneeded code and fixes | Done | The dropped device and call fixes, their options, manifest rows, `options.json` keys, unreferenced `.hasm` files, `core.py.bak`, `rightedge` and `verify-asks.py` are deleted. `core.py` drops from 6,195 to 4,207 lines. See the [cleanup note](https://github.com/Couchpotato-sauce/sleepy/blob/android/discord/reference/android-cleanup-2026-12-02.md). |
| 14 | Check whether the Android crash and black screen come from Sleepy or Phoenix | Done | PIP black screen: Sleepy's blank-video patch. Channel freeze: Sleepy's known UI-lock causes are fixed; the stock Android 17 renderer and GC causes remain and need a device trace. |
| 15 | Improve loader, hooks, caching and memory efficiency | Done | The custom formatter, `sigscan`-only builder searches, `matches_at`, `dladdr` seed lookup, batched writes, one-pass declutter check and early science drop are in the loader. Remaining items are recorded rather than hidden: iced `instr_info`, runtime instruction text and per-batch `/proc/self/maps`. |
| 16 | Follow OWASP, CWE, RustSec and the Google style guide | Done | `cargo audit` reports no vulnerabilities in the 23 desktop crates or the 31 sink crates. The audit fixed the encoded-path bypass, the response fail-open, the spawn interposer and the directory and temp-file paths. Changelog entries are one line each in sentence case. |
| 17 | Push to Couchpotato with the earlier PAT | Done | Desktop `desktop` and Android `android` are at `3d0f6b3` and `c1db899` on the mirror. The temporary credential helper was deleted; no token is stored in either tree. |
| 18 | Do the open size work | Done | The open iced-formatter item is closed: the loader no longer links the Intel formatter, and the 2383 builder search is `sigscan`-only. |
| 19 | Check the `sunhook-lru` branch for anything useful | Done | The branch is a one-line `Cargo.lock` bump to `sunhook` `cddec7b`, a macOS-only shadowhook mark-cache change. It evicts the least recently used image marks, skips images without an `LC_UUID`, and takes its lock through `sh_safe`. It does not touch Linux or the loader. The eviction and unique-key lessons match the fixes already made here (oldest in-flight response evicted, locator cache keyed by build id), so nothing was ported. |
| 20 | Verify this session's requests in a markdown file and audit the changes | Done | This file is the verification. The final audit and its result are recorded at the end. |
| 21 | Measure desktop and mobile, and remove the remaining Android tags/decorations | Done with caveat | Desktop live PSS/RSS/VRAM and headless peak are recorded in the 2383 note; Android PSS/RSS/swap/CPU are in the cleanup note. The second xhigh pass hides DM and channel-list tags and collapses the pill gap; the phone confirms both surfaces. The profile pop-out tag text and profile-card effects remain and are row 22. |
| 22 | Hide the profile pop-out tag text and the profile-card effects, then audit desktop and Android separately | Built, install pending ADB | The third pass scopes bare `Tag*` ids to server-tag surfaces, keeps bot/GIF/game/PayPal/stream-quality tags and short usernames, and hides card effects without hiding spinners, typing/voice or activity widgets. 43 tests pass; `352b9aee…` (277,594,264 bytes) is unsigned and `05b1cd08…` (278,781,363 bytes) is test-signed. The desktop disk, memory and unused audits completed with `claude-codex`; the final desktop security and Android audits ran with AGY (row 24). `claude-codex` is reserved by the user. |
| 23 | Reduce the constant desktop cache writes at the cause | Done with caveat | AGY traced the 2-second persist debounce and 2,000 KiB SQLite cache. The loader now coalesces to 120 seconds and 16,384 KiB; a 120-second replay cut disk writes 24.37 MB to 3.86 MB (-84.2%) and the final WAL 8.36 to 3.85 MB. The loader and seed are installed in `~/.local` and the `0.1.0.2334-4` package; the running client keeps the old mapping until a restart, and do not restart during a call. |
| 24 | Run the final desktop and Android audits and fix the findings | Done with caveat | AGY found two high Android issues: message events were never registry-listened, so message filters never ran, and `panic = "abort"` made the sink's `catch_unwind` a no-op. Both are fixed (listen calls, `panic = "unwind"`, gateway panic wrapper), along with `quiet.json` 0600, the prop-count overflow, the PayPal path rule and the APK reuse cache. The desktop security Medium/Low items and the Android JNI/docs items are fixed; the performance proposals that remain are documented rejections or unapplied optional work. The phone install still waits for ADB; `claude-codex` is reserved by the user. |

## Why `bugsnag.com` was removed

It was not removed from the blocker. `HOST_BLOCKLIST` contained
`"bugsnag.com"` twice, once in the crash-reporter host list and once again at
the end. The duplicate was deleted. The list still carries one
`bugsnag.com` entry, so Bugsnag traffic remains blocked:

```text
host entries 53 bugsnag count 1
```

The audit flagged duplicate rules as size and scan-time waste; deleting the
second copy does not change which hosts are blocked.

## Final artifacts

| Item | Value |
| --- | --- |
| Desktop loader | `c646fefe…`, 1,200,768 bytes |
| Desktop seed | `6052ece8…`, 22,761 bytes, 26 results, key `19:24094da8…` |
| Desktop package | `0fa67cdb…`, 367,942,195 bytes (`0.1.0.2334-4`) |
| Android unsigned APK | `352b9aee…`, 277,594,264 bytes |
| Android aligned-signed APK | `05b1cd08…`, 278,781,363 bytes |
| Android phone-signed APK | `c71fe653…`, 278,994,352 bytes (installed; security-fix pass pending ADB) |
| Android sink template | `4171f9b5…`, 552,296 bytes (the APK carries `7f1ff49c…`) |

## Final audit

The final changes in this pass are documentation plus the `sunhook-lru` review.
AGY Hydrogen audited this file, the cleanup inventory and the final tree.

**VERDICT: PASS.** No false claims were found. It independently matched all
three desktop artifact sizes and hashes, the seed's 26 results and key, both
APK sizes and hashes, the 53-host blocklist with one `bugsnag.com`, the
`if-ltz`/`hostOf` fix, and the sink's checked reader, UTF-8 validation,
`Op::Root` reset and 8,192-node cap. It marked these as unverifiable from the
copy, not false: the external `sunhook-lru` branch, the sink source template
hash (the APK's patched `libplg.so` is `c3301639…`), the Android `cargo audit`
lockfile, the git mirror commit ids, and the historical timing and network
results. It flagged one stale `patch_blocking_ota_recovery` docstring mention
and the `core.py` line count; both are corrected here (4,207 lines).

The second Android pass was not covered by that audit. The third pass now
builds the profile pop-out and profile-card fixes; the phone install waits for
ADB. The desktop disk, memory and unused audits completed with
`claude-codex`; the remaining desktop security and Android audits wait for the
AGY quota. `claude-codex` is reserved by the user and is not used without an
explicit request.
