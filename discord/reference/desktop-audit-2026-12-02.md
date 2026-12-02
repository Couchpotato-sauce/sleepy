# Desktop audit — 2026-12-02

The final desktop audits ran with `claude-codex` after the AGY quota was
exhausted. Three sessions completed: disk activity, memory/VRAM and unused
code. The security/docs session and all three Android audits were blocked by
the Codex five-hour usage window. The user reserves `claude-codex`, so no retry
is queued there; the remaining audits wait for the AGY quota and run as
separate AGY sessions.

The sessions were read-only. No workspace file changed and the client was not
restarted. Findings are advisory; none of the patch sketches below is
applied.

## Disk activity

The client writes about 24.3 MB in 60 seconds (~0.40 MiB/s), mostly
`cache.sqlite` and its WAL plus the media cache. The 8,388,568-byte WAL is a
normal 1,021-frame generation, not a full database rewrite. `device_prefs.json`
is 12,606 bytes and rewrites every ~61–65 seconds; the changed key is
`libdiscord.voice.device_frecency`, not the heartbeat key, so the heartbeat
skip is working. Mesa and GTK shader caches also write, but other apps were
active.

Do not change SQLite checkpoint or durability policy from the loader: there is
no verified integration, `NORMAL` can lose recent commits on power loss, and
`OFF` can corrupt. Do not disable the Mesa cache; it turns warm renders into
recompiles, and the observed cache was only 2.09 MiB.

Safe candidates:

1. Skip duplicate voice-frecency saves only when the whole persisted value is
   unchanged. The audit measured no eligible no-op saves, so the demonstrated
   saving is 0 B/h; the ceiling is about 698–744 KB/h if duplicates exist.
2. Skip formatting-only launcher prefs rewrites and redundant `chmod 0600`
   calls. About 12.6 KB per avoided launch write, plus metadata writes.
3. Skip identical `quiet.json` sets before serializing.

### Write verification

A second two-minute sample at 19:33–19:35 confirms the writes are the client's
own cache, not the loader:

| Window | write_bytes | wchar | syscw |
| --- | ---: | ---: | ---: |
| 0–60 s | +8,892,416 | +8,863,279 | +6,435 |
| 60–120 s | +10,039,296 | +10,008,887 | +6,223 |
| Total | +18,931,712 | +18,872,166 | +12,658 |

The account `cache.sqlite` stayed at 40,091,648 bytes; `cache.sqlite-wal`
cycled from 8,240,680 to 8,388,568 bytes, and the main DB mtime advanced about
once a minute. The writes match the data at the block layer, so there is no
large filesystem amplification. `device_prefs.json` did not change in this
window, and the loader-owned `font-family` and `quiet-locators.json` kept
their startup mtimes.

The writes are transactional SQLite cache updates and media-cache entries.
They are bounded by the database and cache policy, do not grow the main DB
unboundedly, and cannot corrupt the store through normal checkpointing. At
this rate the client writes about 0.6 GB per active hour; that is normal
client behavior, not a loader fault. The loader's own avoidable writes (logs,
crash queue, heartbeat prefs) are already suppressed. Suppressing the SQLite
cache would require changing the client's connection policy, which the audit
rejects as unverified and corruption-prone.

### Root-cause fix

AGY then traced the churn to Phoenix's persist actor on 2334: a 2-second
dirty debounce, a 2,000 KiB SQLite page cache and `wal_autocheckpoint = 1000`
on a ~45 MB incremental-vacuum WAL database. The loader now patches the
debounce to 120 seconds and the cache to 16,384 KiB; clean shutdown and the
>20,000-item backlog guard still flush immediately. A 120-second synthetic
replay measured 60 commits down to 1, disk writes from 24.37 MB to 3.86 MB
(-84.2%) and the final WAL from 8.36 MB to 3.85 MB. The trade-offs are up to
120 seconds of cached-update loss on a hard crash, up to 16 MiB more SQLite
cache, 27,432 more loader bytes and about 1.1 ms of warm prepare; the security
cleanups later brought the shipped loader to 1,200,768 bytes and warm prepare
to 4.88 ms. It is gated
to Linux 2334; `SLEEPY_NO_STORE_COALESCE=1` opts out and
`SLEEPY_STORE_PERSIST_SECS` sets the interval. The new loader and seed are
installed under `~/.local`; the running client keeps the old mapping until the
next restart, and do not restart during a call. Full detail is in the
[2383 note](desktop-2383-2026-12-02.md#store-persist-coalescing).

## Memory and VRAM

The loader has no direct VRAM allocation or eviction path. Its file-named
mappings measured 412 kB PSS (372 kB private clean, 40 kB private dirty) plus
about 44 kB of unnamed RX trampoline pages. The 65,008 kB headless peak is the
whole seeded process, not the loader alone. A later same-loader snapshot
showed 241,988 KiB VRAM and 34,820 KiB GTT for the client, against 1.37 GiB of
total board use; differences between samples are not a controlled comparison.

Keep the two-arena allocator settings, the mmap/trim thresholds and the
validated seed. The safe opportunities are:

1. Receive fewer video streams or lower their source resolution. Historical
   pools were about 10.5 MiB per SD stream and 35 MB for one 1080p stream;
   these are gross pool sizes, not guaranteed net savings. This is a
   documentation/native-control choice.
2. Use a smaller window at fixed scale: four 1920x1024 surfaces at 1280x720
   are 15.9 MiB fewer base pixels if the renderer releases the old surfaces.
   Documentation only.
3. Skip no-op REST JSON parses in `filters/http.rs` before
   `serde_json::from_slice` when the route has no path-specific edits and a
   conservative byte check finds no editable keys. One temporary tree per
   eligible reply; the steady-state saving is unproven.

Rejected: `MADV_DONTNEED` over live file mappings, resetting reference bits,
forced pageout/swap, a trim thread and a second host. Keep the one-shot startup
cleanup.

## Unused code and gates

The live checks passed: 60 `sleepy-quiet` tests, clean Clippy, 9 hook and 12
signature tests, 10 `quietctl` tests, and `sigscan check` with 23 OK and the
five known misses. The fresh stripped loader is byte-for-byte `89f9e1fc…`
(1,195,848 bytes).

Keep the primary boost patches, the builder fallbacks and their opt-outs; the
fallbacks still find their 2334 targets. Keep the expiry and heartbeat patches
and switches; only the expiry "already off" branch is redundant. Keep the font
cache and the 2334 emoji exemption. Keep all 26 seed entries and the offline
scans.

Low-risk cleanup:

- Skip verified no-op settings writes in `quietctl.py` and `config.rs`
  (values and modes compared before writing).
- Remove four unread `Gpui` fields and the empty runtime `send_slots` field;
  keep the ActionRow search and the offline `send_slots` diagnostic.
- Share the duplicate style lookup and the repeated `Div::new` bounds lookup.
- Drop the duplicate `quest-home` promo pattern; `quest-` covers it.

Documentation corrections:

- The scrollbar patch and `SLEEPY_NO_SCROLLBAR_PATCH` are gone; remove the
  remaining references.
- Performance is re-enforced on idle launches, not enabled once; the backup is
  one-time.
- Seed copying is missing-or-older, not a content comparison.
- Server-tag and reaction-image patches have explicit 2334 build-ID guards;
  the 2383 outcome is unverified for the others.
- The current reduction is 128,232 bytes (9.7%); 133,152 and 107,280 were
  earlier comparisons.
- Describe `sigscan check` as an offline locator report, not a full runtime
  gate.

## Remaining audits

The desktop security findings were addressed in the `c646fefe…` loader: the
null allocator guard, UI-detour panic guards, checked offline arithmetic,
style interval checks, the low-pointer and PayPal path guards, the font temp
cleanup, the settings-lock symlink check, the launcher ownership checks and
the documentation corrections. The Android security, performance and unused
reports were handled in the Android tree. No `claude-codex` retry is queued;
the user reserves it.
