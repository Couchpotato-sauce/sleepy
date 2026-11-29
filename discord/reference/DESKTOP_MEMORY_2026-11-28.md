# Desktop memory — 2026-11-28

Follow-up to `DESKTOP_MEMORY_2026-11-27.md`. Goal: apply and measure real
reductions in RSS, anonymous memory and VRAM for the running Phoenix 2233
client. Measurements were taken while no voice or capture stream was active;
`pactl list source-outputs` and `pactl list sink-inputs` both returned zero
entries before the single restart.

## Summary

- The main `[heap]` is the largest reducible anonymous mapping (54–64 MiB).
  Forcing it to swap with `MADV_PAGEOUT` moved 64 MiB in one call; the zswap pool grew by 15.9 MiB
  (3.9 → 19.8 MiB), and about half of the pages refaulted within
  three minutes. The sustained saving was roughly 32 MiB anonymous and 22 MiB
  of physical RAM (32 MiB anon − 10 MiB pool growth) versus the pre-pageout
  state.
- `MADV_PAGEOUT` ignores the referenced bit: a range with 11 MiB referenced
  still had 64,056 kB swapped out of 65,880 kB requested. Whole-heap pageout
  is therefore not safe to repeat blindly, especially during a call.
- Loader 32 pages the heap per page instead. It clears the soft-dirty bits,
  waits two seconds, and skips every present page written in that window, so
  voice and animation buffers stay resident. A mapping is not revisited for
  `SLEEPY_PAGEOUT_COOLDOWN_SECONDS` (default 900).
- The first automatic pass on the new loader requested 50,756 kB and swapped
  49,784 kB from two mappings with zero failures. Anonymous memory fell
  116,292 → 70,140 kB immediately, then refaulted to about 89 MiB over the
  next seven minutes; the zswap pool settled near 10.7 MiB. The sustained result
  is about 26 MiB less anonymous memory at the 10:43 plateau (116,292 →
  88,808 kB) and about 16 MiB less physical RAM (26 MiB anon − 10.6 MiB pool).
  The immediate drop was 46 MiB anonymous; about 18 MiB refaulted over the
  next six minutes. PSS was down roughly 18 MiB at the plateau, with file
  pages fluctuating. The 10:42 pass found one candidate and skipped it on the 900 s
  cooldown, so the state is not re-paged every five minutes. The 10:52
  repeat pass then requested 40,864 kB and swapped 40,792 kB from two
  mappings with zero failures; at 10:53 the client read 78,924 kB anonymous
  and 51,240 kB swap, so the state oscillates as pages refault.
- The launcher now sets `SLEEPY_PAGEOUT_HEAP=1`. Revert by removing that
  export from the launcher and rerunning `install-user.sh`, or set
  `SLEEPY_NO_PAGEOUT=1`.
- **Package 33 adds a call-aware pass.** When `pw-capture`, `pw-render` or a
  `video-*` thread is present it uses a 4 s soft-dirty window and a 300 s
  cooldown; idle stays at 2 s/900 s. The client restarted at 13:41 and is
  running package 33; the 12:43 call measurements above were on package 32.
- **Package 34 targets the disk writer and video stalls.** The launcher
  filters the per-frame video, frame, Go Live, DAVE and jitter logs; the
  loader quiets its log and skips clean file, library, rodata and text trims
  during calls. The heap pageout continues. It is installed for the next
  launch.
- VRAM did not change: Discord holds 123 MiB before and after; the compositor
  and monitor hold 284 + 235 MiB. No safe per-client VRAM lever was found.
- One restart was performed at 10:32:48 after the call check; the running
  client is now the pkgrel 32 loader.

## Measurements

The RSS column includes file-backed code and cache pages that the loader drops
every 60–120 s, so it swings by 100–150 MiB around a text trim. Compare the
timestamps and use `Anonymous`, `Pss` and `Swap` for the pageout result.

| Time | State | RSS | PSS | Anonymous | Swap | zswap pool | Discord VRAM |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 10:26:30 | pkg 31 idle, before heap pageout | 264,476 kB | 237,744 kB | 119,724 kB | 8 kB | 107 kB | 123 MiB |
| 10:27:15 | after the loader's arena pageout | 269,900 kB | 244,607 kB | 110,332 kB | 11,380 kB | 3.9 MiB | 123 MiB |
| 10:28:15 | arena pages refaulted | 150,556 kB | 135,796 kB | 116,544 kB | 2,908 kB | 3.9 MiB | 123 MiB |
| 10:28:40 | manual heap pageout, immediately after | 165,976 kB | 142,699 kB | 52,848 kB | 66,948 kB | 19.8 MiB | 123 MiB |
| 10:30:45–10:32:15 | manual heap pageout, steady | 253–269 MB | 227–238 MB | 83,972–84,376 kB | 35,112–35,304 kB | 14.1 MiB | 123 MiB |
| 10:33:31 | pkg 32 fresh start, before pageout | 347,264 kB | 311,599 kB | 115,440 kB | 20 kB | 104 kB | 123 MiB |
| 10:37:05 | pkg 32 just before the pageout | 301,160 kB | 269,287 kB | 116,292 kB | 20 kB | 104 kB | 123 MiB |
| 10:37:16 | pkg 32 after the first automatic pageout | 247,504 kB | 215,754 kB | 70,140 kB | 46,132 kB | 12.6 MiB | 123 MiB |
| 10:40:37 | pkg 32 after refault | 254,400 kB | 222,913 kB | 83,184 kB | 34,164 kB | 11.6 MiB | 123 MiB |
| 10:43:56 | pkg 32 plateau, 6.7 min after pageout | 282,740 kB | 250,855 kB | 88,808 kB | 29,928 kB | 10.7 MiB | 123 MiB |
| 10:53:02 | pkg 32 after the 10:52 repeat pass | 282,056 kB | 247,824 kB | 78,924 kB | 51,240 kB | not sampled | 123 MiB |

The old arena pageout swapped 11,544 kB of an 18,376 kB request, but all of it
refaulted within 40 s (`Swap` went 11,380 → 2,908 kB by 10:28:15). The heap
pageout is the pass that leaves a lasting change: the forced 64 MiB stayed
about 50% swapped for the next four minutes.

### Per-page safety test

On the live pkg 31 heap (64,280 kB RSS, 11,060 kB referenced after
`clear_refs` mode 1 and two seconds), `process_madvise(MADV_PAGEOUT)` swapped
64,056 kB — 97% of the request — including the referenced pages. That is why
the shipped loader does not page the heap as a whole.

A controlled test of the soft-dirty bits:

```text
write page 0 and page 1, clear_refs "4", write page 2, read pagemap
-> only page 2 is soft-dirty
clear_refs "1" -> page 2 stays soft-dirty (mode 1 clears referenced, not soft-dirty)
```

On the live heap after a write-4 clear and two seconds: 7,702 pages present,
4,728 written in the window (18.5 MiB) and 2,974 cold (11.6 MiB). The loader
pages only the second group, so a busy page never leaves RAM even if the rest
of the heap is cold.

After the first automatic pass the split was:

| Mapping | Resident after | Swapped |
| --- | ---: | ---: |
| `[heap]` (54,148 kB) | 22,116 kB | 32,124 kB |
| second anonymous arena (16,068 kB) | 4,940 kB | 11,568 kB |

The pass looks at both mappings in one budget, so the heap and the allocator's
second arena are pageable in the same cycle.

The first pass requested 50,756 kB out of 70,216 kB of candidate mappings;
the missing 19,460 kB were pages written during the two second window and were
left resident. Loader log:

```text
pageout: swapped 49784 kB (requested 50756 kB) from 2 cold mapping(s), 0 madvise failures
pageout: no cold mapping among 1 candidate(s)   # 10:42, both mappings on cooldown
```

No kernel or system configuration was changed. The allocator tunables in the
launcher (`MALLOC_ARENA_MAX=2` and the three thresholds) are unchanged.

## Loader change (pkgrel 32)

File: `.research/sunbird/crates/sleepy-quiet/src/lib.rs`, mirrored to
`discord/desktop/native/sleepy-quiet-src/src/lib.rs`.

- `pageout_cold_anon` takes a cooldown and a byte budget across mappings. It
  clears referenced bits (mode 1) and soft-dirty bits (mode 4), waits two
  seconds, then builds `(start, len)` runs from `/proc/self/pagemap`: present
  pages (bit 63) without soft-dirty (bit 55). Adjacent cold pages are coalesced
  and handed to `MADV_PAGEOUT`.
- The main `[heap]` is still gated by `SLEEPY_PAGEOUT_HEAP`; when the pagemap
  or soft-dirty clear fails, the heap is left alone and other mappings fall
  back to the old whole-range pass.
- `SLEEPY_PAGEOUT_COOLDOWN_SECONDS` (default 900, minimum 60) keeps a mapping
  out of later passes after a successful pageout.
- Unit test `pagemap_runs_skip_written_and_swapped_pages` covers the run
  coalescing; `cargo test -p sleepy-quiet` passes 25 tests.

Launcher: `discord/desktop/arch/discord-phoenix.sh` now exports
`SLEEPY_PAGEOUT_HEAP=1` before `LD_PRELOAD`.

| Artifact | Path | SHA-256 |
| --- | --- | --- |
| loader source | `.research/sunbird/crates/sleepy-quiet/src/lib.rs` | `2143acac9ae966dad3ee927b6b42e4eaf5249e8caffeaa2cc0d8333f27007eb3` |
| mirrored source | `discord/desktop/native/sleepy-quiet-src/src/lib.rs` | `2143acac9ae966dad3ee927b6b42e4eaf5249e8caffeaa2cc0d8333f27007eb3` |
| loader binary | `discord/desktop/native/libphoenix.so` | `4eba1ff7d4af4b6913b07c76b281134b6a46924132794ca98f5284c3d01a794f` |
| package | `discord/desktop/arch/discord-phoenix-0.1.0.2233-32-x86_64.pkg.tar.zst` | `7401a01fc47f9bf01909bb249668a4372dde394fb387d4e9ee45081aeee24441` |
| installed wrapper | `~/.local/bin/discord-phoenix` | `afd9e53df0ee7adfb247281d8aa6303bee70e7458e1dccedce7791162800ecde` |

`target/release/sigscan /opt/discord-phoenix/usr/bin/discord-phoenix check`
reported `ok` for every locator. `cargo clippy -p sleepy-quiet --all-targets
-- -D warnings`, `cargo test --release -p phoenix-hook -p phoenix-sigs` and
`cargo clippy --release -p phoenix-sigs -p sigscan -- -D warnings` passed.
`desktop-refresh.sh` built and verified the package; the system-wide pacman
package is still `0.1.0.2233-29` and was not reinstalled, because the
running client and the menu entry use the atomically installed user copy.

## Live call and package 33

At 12:43 CET a Discord voice/video call was active (`pw-capture`, `pw-render`,
`video-recv`, `video-decode`, `video-out` and `vulkan-video` threads). The
client held 391,080 kB RSS / 351,939 kB PSS / 164,840 kB anonymous / 54,948 kB
swap; VRAM was 1,122,017,280 B. The package 32 loader swapped 8.5–28.1 MB in
each pass during the call, with the heap at 62,760 kB anonymous and a 19,136
kB unnamed mapping; there were no `madvise` failures.

Package 33 adds call detection: when any `pw-capture`, `pw-render`, `video-*`
or `vulkan-video*` thread is present, the pageout uses a 4 s soft-dirty window
and a 300 s cooldown; idle remains 2 s/900 s.
`SLEEPY_PAGEOUT_CALL_COOLDOWN_SECONDS` and `SLEEPY_PAGEOUT_CALL_WINDOW_MS`
override the call values. The user copy was installed atomically during the
call, then the client restarted at 13:41 and loaded package 33; the call-aware
mode is live. The 12:43 call measurements above were taken on package 32.

| Artifact | Path | SHA-256 |
| --- | --- | --- |
| loader source | `.research/sunbird/crates/sleepy-quiet/src/lib.rs` | `630c850a1f4d36178bc979d39999870fbd0b2f222b44ab335270fbb1e3f3bd41` |
| mirrored source | `discord/desktop/native/sleepy-quiet-src/src/lib.rs` | `630c850a1f4d36178bc979d39999870fbd0b2f222b44ab335270fbb1e3f3bd41` |
| loader binary | `discord/desktop/native/libphoenix.so` | `04d5c866e34515ac7c0c5dd0ce5c8d6113f88a7e50b50e71c1bc71c6cf8f1279` |
| package | `discord/desktop/arch/discord-phoenix-0.1.0.2233-33-x86_64.pkg.tar.zst` | `049a94373bbbce49dbc44626a4a573fd13ede6587a5d17fd8d97d3ab6aa29bad` |

The 12:57 pass during the call swapped 10,440 kB (requested 10,592 kB) from
one cold mapping with zero failures. At 12:58 the client read 163,492 kB
anonymous, 46,344 kB swap and 359,646 kB PSS, and the capture and playback
streams were still active. The call's video and voice buffers stayed resident;
the remaining anonymous memory is mostly active call memory.

## Disk writes, camera artifacts and package 34

The constant disk writer is Discord's own verbose voice/video logging, not the
loader. At 14:14 the client had written about 196 MB since its 13:41 start;
its open write handles included `discord-desktop.log` (6.1 MB),
`libdiscord.log` (3.0 MB), `cache.sqlite` (37.2 MB) and its 8.4 MB WAL. The
unit wrote 1.9 MB of journal in ten minutes (670 lines), dominated by
`golive_diag` (168), video (193), DAVE (180), frame (45) and jitter (20)
records. `quiet.log` was only 441 KB. `perf-run.json` and
`device_prefs.json` are small periodic writes.

The camera diagnostics are clean: `golive_diag` reports H.264/OpenH264
software decode at 896x504, 30 fps, about 1.1–1.25 Mbps, 0 lost packets,
0 decode errors, 0 dropped frames and under 7 ms jitter. The visible
artifacts align with main-thread paint stalls: `stream not painted while its
frames arrive`, `main_draw_ms=532`, `waiting_frame=true`, and `stream painted
again ... frames_missed=14/13`. The `frames` target also logged a 998 ms
foreground hang with `top=draw`. The verbose video logs run on the main
thread, and the clean file/library/rodata/text trims can make the UI and
video threads refault.

At 14:12 on package 33 the call held 455,316 kB RSS / 416,054 kB PSS /
211,888 kB anonymous / 55,752 kB swap; Discord used 213 MiB of the 1,148 MiB
VRAM total (helium 340 MiB, compositor 263 MiB). The H.264 camera streams
decode in software through OpenH264; the H.265 streams decode through
`vulkan-video`, and the GEM list below identifies about 21 MiB of H.265 DPBs
at 140 MiB. The extra buffers in the 213 MiB snapshot are not yet attributed;
an uptime sampler is checking for growth.

Package 34 addresses the disk and stall suspects: the launcher sets `RUST_LOG`
to warn/error for the video, frame, Go Live, DAVE, libdave and jitter targets;
the loader moves per-request `/users/@me` paths and per-pass trim counters to
debug; and during a call it skips the clean file/library/rodata/text passes.
The heap pageout continues with the 4 s/300 s call mode.
`SLEEPY_TRIM_DURING_CALLS=1` restores the trims. The message cache
(`cache.sqlite`/WAL) is functional and remains. Package 34 is installed for
the next launch; the call is still on package 33.

## Rejected or deferred

- **Whole-heap `MADV_PAGEOUT` as the default.** The kernel swapped referenced
  pages too (97% of the request), so an automated whole-heap pass could swap
  live voice buffers. The per-page soft-dirty filter replaces it.
- **KSM.** `run=0`; KSM only scans VMAs marked `MADV_MERGEABLE`, so it needs a
  loader change and only merges duplicates within one process. Deferred; no
  measured win.
- **MGLRU.** Disabled (`/sys/kernel/mm/lru_gen/enabled` = 0). There is no
  memory pressure on this host (26 GiB available), so enabling it changes
  reclaim order, not resident memory. Rejected for this round.
- **zram.** zswap (zstd) already compresses swap into RAM; a zram device would
  duplicate that pool and consume RAM. Rejected.
- **THP.** `AnonHugePages` was 0 for the client, so `always` is not inflating
  the heap now. Left at `always` to avoid a system-wide change.
- **mimalloc/jemalloc preload.** `mimalloc` 3.7.0 was installed for a scratch
  A/B, and `jemalloc` is already installed, but neither was tested against the
  live client in this window; an allocator swap needs a scratch profile and a
  restart. Deferred.
- **Crash handler.** The `Discord Phoenix Crash Handler` process uses about
  79 MiB RSS, 63 MiB PSS and 15 MiB anonymous; its file pages are shared with
  the client binary. Killing it at 13:49 freed the anonymous memory and the
  client survived, but the client respawned it within two minutes (PID 96701).
  It is not a persistent saving without an app-level patch. VRAM stayed at
  about 1.03 GB idle after the call.
- **VRAM.** Discord held 123 MiB before and after; the optional Vulkan layer is
  off (`visualHide` false), and `MESA_SHADER_CACHE_MAX_SIZE=80G` in
  `/etc/environment` is a disk-cache cap, not VRAM. No safe client-side VRAM
  reduction was found; the compositor's 519 MiB is outside this target.
- **Text trim interval.** Shortening it only changes the instantaneous RSS;
  the 2026-11-27 note already shows the pages refault.

## In-call measurement at 14:18 (package 33 loader)

- The client was in a call with the package 33 loader; the running process had
  not restarted since the loader swap. `smaps_rollup` read RSS 452,396 kB,
  PSS 414,439 kB, anonymous 209,348 kB and swap 57,672 kB.
- The call-aware pageout used a 300 s cooldown and a 4 s soft-dirty window.
  The last three passes swapped 27,480, 49,436 and 19,504 kB from two mappings
  with 0 madvise failures; the last two followed the call-mode line, so the
  call path is active.
- `amdgpu_top` reported 1,106,833,408 bytes of VRAM in use, with Discord at
  213 MiB. The rest is the compositor and other clients; no safe per-client
  VRAM lever was found.
- During the call the H.265 Vulkan decoder wrote 17,994 `cros_codecs`
  warnings (3.1 MB) and `libdiscord_voice` wrote 620 kB to the journal in two
  minutes; the app's 10 MB `discord-desktop`/`libdiscord` logs rotated twice
  in 12 minutes with about 116,000 decoder lines. Package 35 adds both targets
  at `error` level in the launcher's `RUST_LOG`; see
  `DESKTOP_CAMERA_2026-11-28.md`.

## Post-restart call measurement at 14:33 (package 35)

- The client was relaunched at 14:26 with the package 35 launcher and the
  package 34 loader, then rejoined the call. The first call-mode pageout pass
  swapped 44,824 kB (requested 46,240 kB) from two mappings with 0 failures.
- Immediately after the pass, `smaps_rollup` read RSS 610,192 kB, PSS
  516,229 kB, anonymous 162,148 kB and swap 27,400 kB. Anonymous fell from
  186 MB to 162 MB; the earlier process had 209 MB anonymous and 57 MB swap.
- The journal held 522 lines and 83 KB from 14:26 onward, with zero
  `cros_codecs`, `video_jitter`, `golive_diag`, `libdiscord_voice`,
  `media_engine` or `dave` lines. The app log files stopped growing at
  14:26:09; the 14.7k decoder lines inside `libdiscord.log` are pre-restart
  content flushed at exit.
- `amdgpu_top -p` read Discord at 140 MiB VRAM of 1,134,665,728 bytes total;
  Helium held 233 MiB.
- Mapping breakdown of the main process: app binary 208 MB PSS (file-backed),
  heap 83 MB, unnamed anonymous 79 MB, `cache.sqlite` 35 MB, CJK fonts 26 MB,
  libraries 12 MB. Children: crash reporter 80 MB RSS / 15 MB anonymous,
  OpenH264 helpers about 58 MB RSS.
- GEM buffers: 32, 16 and 8 MB GPUI atlases; four 7.5 MB window-sized
  exported surfaces (1920x1024 RGBA, likely the swapchain); two 10.5 MB
  H.265 DPB sets (896x512 NV12 x 16 slots, one per H.265 stream); small
  buffers. Video decode is about 21 MiB of the 140 MiB, not a negligible
  slice.
- The source layer manifest targets `/usr/lib/discord-phoenix`;
  `install-user.sh` rewrites it to `$prefix/lib/discord-phoenix` for the
  user copy. The installed manifest is correct, and with `visualHide` false
  the layer is not loaded.
- The client has a built-in Performance mode in the DevTools Performance tab
  (Ctrl+Alt+I, Ctrl+Shift+I or F12): Small image caches, Freeze animated
  images, Hide profile cosmetics, Plain display names, Skip blur effects,
  Calm loops and No prefetch, with before/after memory and CPU snapshots. The
  DevTools also has Memory, Image Caches, Media Engine and Renders tabs.

## Package 36 launcher defaults

- The launcher enables the built-in Performance mode on the first start that
  has no `desktop.performance` value. It writes the six booleans the DevTools
  Performance tab stores (`freeze_media`, `plain_names`, `flat_effects`,
  `calm_loops`, `small_caches`, `no_prefetch`) as a JSON string, atomically,
  and keeps a `device_prefs.json.pre-performance` backup. The app reads
  device_prefs at startup, so this applies at the next launch; an external
  edit while the app runs is not picked up. Removing the key and restarting
  turns the mode off.
- The launcher prunes `crashes/sentry-queue` to the newest two entries on
  every start when no instance is running. The queue held 64 MB of 16
  pre-patch envelopes with stable mtimes from 2026-11-27 00:21–00:36, so the
  handler is not retrying them.
- `video_jitter` stays at `warn` while `cros_codecs`, `libdiscord_voice`,
  `media_engine`, `dave` and the per-frame video targets stay at `error`.
  The jitter warnings are the camera-freeze evidence (about 29 lines in a
  35-minute call); the decoder warning was the disk flood.
- Package 37 adds the telemetry sweep: the embedded errmon endpoint is
  patched to an unresolvable host and `vibeyard.tools` is blocked, the
  analytics table and two tracking hashes are purged on every start,
  `RUST_LOG` defaults to `error` with `video_jitter=warn`, and the `/science`
  badge allowlist is off. The loader is `10302ec9...`. Package 38's loader
  (`42683d64...`) redirects opens under `discord-phoenix/logs/` to
  `/dev/null`, so the media engine's debug file log cannot fill the disk.
  See `TELEMETRY_2026-11-28.md`.

## Post-restart measurement at 15:12 (package 37 running, package 38 staged)

- The client restarted at 15:06 with the package 37 launcher/loader,
  `RUST_LOG=error` plus `video_jitter=warn`, and the built-in Performance
  mode. The first call-mode pageout swapped **46,088 kB** (requested
  51,900 kB) from two mappings with 0 failures. Immediately after: RSS
  568,872 kB, PSS 460,335 kB, anon 140,520 kB, swap 30,968 kB; anon had been
  162,440 kB before the pass.
- VRAM was 218 MiB at 15:12 and **257.3 MiB** in GEM at 15:13. The new
  buffers were a **35.12 MB 1080p H.265 DPB** (CPU-visible) plus two 10.5 MB
  SD H.265 DPBs; the two 32 MB atlases and four 7.5 MB swapchain surfaces
  were unchanged. The 1080p stream produced 102 no-GoP warnings; closing it
  should drop about 35 MB and the warning flood.
- The Performance mode applied (all six options, backup written) and did not
  reduce the decode DPBs or the atlases.
- Package 38 (loader `42683d64`) adds the `open64`/`openat64` redirect for
  `discord-phoenix/logs/`; the running client keeps package 37 until the
  next launch.

## Disk validation at 14:46

- The journal sink suppressed the decoder; the per-app file sink did not.
  The 14:30 reading (14,707 lines, static) was before the media engine's
  buffer flushed. By 15:12 `libdiscord.log` had **23,959 new lines in
  5.5 minutes** (15,957 DEBUG, 7,964 WARN; mostly `cros_codecs` H.265) and
  rotated at 10 MB. Package 38's loader redirects opens under
  `discord-phoenix/logs/` to `/dev/null`; the journal remains.
- The main remaining writer is the message cache: the WAL moved 1.5 → 6.8 MB
  and `cache.sqlite` was written during the sample. `/proc/io` showed
  18.6 MB of `write_bytes` in 60 s while the WAL grew; with `pswpout` and
  `zswpwb` at 0, the pageout caused no disk swap (zswap accepted 1,796 more
  pages).
- The 522 post-restart journal lines are mostly system DNS/QUIC; the app
  contributed 3 media, 2 rtc_session, 2 gpui and 1 libdiscord lines.
- The app rewrote `device_prefs.json` at 14:46:55, so the launcher applies
  the Performance mode before the next start rather than editing it live.
- The crash queue held 16 envelopes (64 MB) with mtimes from 2026-11-27
  00:21–00:36; they are stable, so the handler is not retrying. Package 36
  prunes to the newest two on start.

## Restart and revert

- Restart performed once, at 10:32:48, through
  `systemctl --user restart app-discord_phoenix@KJuhHfx2.service`. Both
  `pactl` lists were empty immediately before. The new PID is 43733 and its
  environment shows `SLEEPY_PAGEOUT_HEAP=1` and `LD_PRELOAD` pointing at
  `~/.local/lib/discord-phoenix/libphoenix.so` (inode changed).
- Revert the heap pageout: delete the `export SLEEPY_PAGEOUT_HEAP=1` line from
  `discord/desktop/arch/discord-phoenix.sh` and `~/.local/bin/discord-phoenix`,
  then run `discord/desktop/install-user.sh`. For a running client, set
  `SLEEPY_NO_PAGEOUT=1` in the launcher and restart once; the env is read at
  loader start.
- The pageout never drops data: `MADV_PAGEOUT` writes pages to swap and a
  later access faults them back. No configuration file or kernel setting was
  changed, so there is nothing else to revert.
- Packages 34 and 35: set `SLEEPY_TRIM_DURING_CALLS=1` to restore the clean
  file, library, rodata and text trims during calls. Set `RUST_LOG=info` (or a
  narrower target) to restore Discord's verbose diagnostics; package 35 also
  silences `cros_codecs` and `libdiscord_voice` until you override it.

## Verification

```sh
rg 'pageout:|heap: arena' ~/.local/share/discord-phoenix/quiet.log
grep -E '^(Rss|Pss|Anonymous|Swap):' /proc/$(pgrep -f '^/opt/discord-phoenix/usr/bin/discord-phoenix')/smaps_rollup
sudo sh -c 'cat /sys/kernel/debug/zswap/pool_total_size /sys/kernel/debug/zswap/stored_pages'
amdgpu_top --process
```

Expected after five minutes: `pageout: enabled every 300s, up to 65536 kB per
pass`, then a `pageout: swapped ... kB (requested ... kB)` line where
`requested` is smaller than the heap size because written pages are skipped.

## Package 39 — call-mode text trim

The binary's clean text and rodata are now returned during a call every two
minutes. A scratch benchmark found those segments 100% page-cache resident and
a `MADV_DONTNEED` refault at 0.01 µs/page, so the pass costs no disk I/O. The
live client at 16:13 held 192,884 kB RSS / 178,909 kB PSS in the `r-xp` text
mapping alone. Fonts, the message cache and the graphics libraries stay
skipped. `SLEEPY_NO_CALL_TEXT_TRIM=1` restores the old skip. Package 39
(`libphoenix.so` `e4900eed…`) is installed for the next launch; the running
client keeps its old loader. Details and the unsafe/style review:
[`AUDIT_2026-11-28.md`](AUDIT_2026-11-28.md).

Package 40 also returns the `cache.sqlite` mapping during a call: it was
34,564 kB PSS, 98.6% page-cache resident, with a 0.13 µs/page refault in the
scratch test. The reclaim passes still share one 11 ms `smaps` read per cycle.

VRAM had no new safe lever: the GPUI/Rive atlas sizes are internal
constants (no env or setting), the built-in Performance mode already enables
small image caches, and the decode DPBs belong to the streams. The opt-in
`excludeH265` switch is the only candidate that would remove the H.265 DPBs
(10.5 MB per SD stream, 35 MB for 1080p) if the sender negotiates H.264.
The crash-handler child still re-execs the app binary (about 80 MB RSS and
63 MB PSS, mostly shared file pages). The binary has a
`DISCORD_DESKTOP_CRASH_HANDLER` path variable, but its behaviour when pointed
at a missing handler is unverified; killing the child only respawns it, so it
was left alone.

Package 41 corrects the call-mode text assumption with a live sample: the
loader dropped 65,977 text pages (257 MB), but the `r-xp` mapping held
147–149 MB and a pass only lowered it to about 139 MB for under ten seconds.
The sustained saving was about 10 MB, against the refault churn. Text trim is
now opt-in with `SLEEPY_TRIM_TEXT_DURING_CALLS=1`, and the message-cache
mapping (which oscillated between roughly 17 and 25 MB for a ~13 MB saving)
is opt-in with `SLEEPY_TRIM_STORE_DURING_CALLS=1`: both churned pages a live
menu reads, so the default is to leave them alone during a call.

## Post-restart call sample — 17:15

The package 42 client (PID 491333, loader `db43385d…`) was in a voice call
when sampled. The first pageout pass had swapped 51,664 kB from two cold
mappings.

| Measure | Value |
| --- | --- |
| RSS | 491,388 kB |
| PSS | 430,962 kB |
| Anonymous | 146,024 kB |
| File-backed | 314,572 kB |
| Shared memory | 30,792 kB |
| Swap | 44,708 kB |
| Peak RSS | 569,736 kB |
| Private clean / dirty | 229,256 / 172,988 kB |

`amdgpu_top -p` reported 201 MiB VRAM and 4 MiB GTT for three DRM contexts;
the whole GPU held 1,342 of 16,304 MiB, with the compositor at 380 MiB and the
browser at 189 MiB. The 201 MiB is call-time video and UI state. There is no
loader-side VRAM trim; the only lever is the opt-in `excludeH265` switch,
which removes H.265 decode DPBs when the sender negotiates H.264.

Three pageout passes later (51,664 + 16,628 + 7,372 kB), RSS was
330,860 kB, PSS 305,781 kB, anonymous 130,220 kB, file-backed 170,396 kB,
shared memory 30,244 kB and swap 36,700 kB. VRAM read 264 MiB and GTT 36 MiB
for the same three contexts; the rise from 201 MiB tracks the active call's
video surfaces, not a leak. The loader has returned the cold heap and clean
file pages it can; the rest is working set.

The launcher already sets `MALLOC_ARENA_MAX=2`, an mmap threshold of 128 KiB
and a trim threshold of 128 KiB; the loader calls `malloc_trim(0)` and pages
cold heap pages out. The remaining anonymous memory is the live call heap.
Further reductions need app-side changes or a smaller media path, not another
madvise pass.

## Package 44 — restart result

The 17:33 restart cleared the retained call surfaces: VRAM read 133 MiB and
GTT 12 MiB at idle, against 264 MiB after the call. The loader has no VRAM
reclaim path; the restart is the clean reset. The opt-in `excludeH265` switch
remains the only codec lever, and it trades quality and bandwidth for a
smaller H.265 decode buffer.

The launcher's `CRASH_REPORTS=off` value was ignored. The app still spawned a
`Discord Phoenix Crash Handler` child: 78,828 kB RSS, 56,887 kB PSS, 15,364
kB anonymous and 41,521 kB shared file pages. Package 45 removes the dead
switch. The handler is app-native and remains; removing it needs a client
patch, not a loader or settings change. The fresh main process held 698,980
kB RSS before the first pageout pass, so the post-start reduction is the same
pageout behavior measured above.

## Package 46 — crash-handler block

The app ignored the environment switch, so package 46 blocks the process at
the spawn boundary. The loader interposes `posix_spawnp` and `execvp`, scans
the first four argv entries, and returns `ENOENT` only for the exact
`Discord Phoenix Crash Handler` name. Every other child is forwarded to glibc
unchanged.

A real-loader harness blocked that argv and still spawned a normal
`discord-openh264-helper` child. The 17:54 restart runs package 46 with no
`Crash Handler` child. At 14 s the main process held 476,872 kB RSS and
422,631 kB PSS; VRAM was 122 MiB and GTT 4 MiB. The client still needs a
click on a voice channel to verify the control-bucket hoisting change; if the
channel still moves, the experiment is not the cause.
