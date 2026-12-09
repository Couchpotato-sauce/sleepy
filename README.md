# Sleepy

Sleepy is a patched Discord Phoenix client for Linux x86_64. It runs the
native Phoenix tree with a small `LD_PRELOAD` loader and no JavaScript
runtime: no QuickJS, no `.js` plugins, no webview, and no daemon.

- App: Discord Phoenix 2.0.101081
- Loader: `discord/desktop/native/libphoenix.so`
- Install: `discord/desktop/arch/PKGBUILD` (pacman) or
  `discord/desktop/install-user.sh` (rootless)
- Settings: `discord/desktop/native/quietctl.py`
- Guide: [`discord/desktop/README.md`](discord/desktop/README.md)
- Daily commands: [`CLAUDE.md`](CLAUDE.md)
- Rules: [`AGENTS.md`](AGENTS.md)
- Tasks: [`TASKS.md`](TASKS.md)
- Documentation style:
  [`discord/reference/google-style.md`](discord/reference/google-style.md)

## Repository layout

| Path | What |
| --- | --- |
| `discord/desktop/source/` | Buildable Rust workspace for the loader and `sigscan`. |
| `discord/desktop/native/` | Installed loader, locator seed and `quietctl.py`. |
| `discord/desktop/arch/` | Launcher, desktop entry, icon and `PKGBUILD`. |
| `discord/desktop/install-user.sh` | Rootless install under `~/.local`. |
| `discord/reference/` | Dated evidence, audits and the documentation style rules. |
| `discord/build/` | Extracted Phoenix trees used for porting and sandbox runs. |
| `TASKS.md` | Current requests and delivered work. |

## Performance

The loader size and December 9 sandbox rows are current; other performance
numbers are historical samples from December 2–4, 2026. The
launcher skip measurement is from the December 4 stub harness. See the
[101081 port note](discord/reference/desktop-101081-port-2026-12-09.md) for
current artifact hashes; the [2498 release verification](discord/reference/codex-final-2026-12-04.md)
and the [loader optimization note](discord/reference/desktop-perf-audit-2026-12-04.md)
are historical.

| Workload | Result |
| --- | ---: |
| Stripped 101081 loader size (`433f4076…`) | 1,198,896 bytes |
| Warm loader prepare, 101081 with the packaged seed (2 runs) | 2.98–3.35 ms |
| Cold loader prepare, 101081 sandbox | 251 ms |
| Stripped 2498 loader size (historical, `fe7cf2fe…`) | 1,197,472 bytes |
| Warm loader prepare, 2498 with seed + font override (`38b384be…`, 6 runs) | 3.91 ms median (3.81–4.41 ms) |
| Cosmetic patch installation, same sandbox | 165 µs median (149–183 µs; 922 µs before batching) |
| Warm loader prepare, 2498 sandbox (networkless, font pre-resolved) | 2.93 ms |
| Cold loader prepare, 2498 sandbox | 249 ms |
| Warm loader prepare, last 2334 full-hook measurement (historical) | 4.88 ms |
| Warm loader prepare, previous loader in the same session | median 4.17 ms (4.11–4.19 ms) |
| Store persist write bench, 120 s synthetic replay | 24.4 MB → 3.86 MB (-84.2%) |
| Dock launch overhead, optimized launcher warm path | 40.9 ms median (49.5 ms before) |
| Launcher prepare skip vs forced prepare, stub harness | 15.42 ms vs 63.88 ms median (48.46 ms saved) |
| Dock launch overhead, migration pending | 5.0 s |
| First seeded start, cold font cache | 182 ms |
| Cold locator scan, no seed or cache | 1.14 s |
| Desktop RSS / PSS / VRAM, live `c646fefe…` (idle) | 376,872 kB / 351,189 kB / 69,936 KiB (1.36 GiB board) |
| Desktop RSS / PSS / VRAM, live `c646fefe…` (active) | 407,644 kB / 383,334 kB / 113,892 KiB |
| Desktop RSS / PSS / VRAM, live `fe7cf2fe…` (idle) | 355,232 kB / 338,639 kB / 70,056 KiB (589,960 KiB / 0.56 GiB board) |
| Desktop RSS / PSS / VRAM, live `594321d8…` (warm locator cache) | 395,336 kB / 362,453 kB / 70,112 KiB (1,131,840 KiB / 1.08 GiB board) |
| Desktop RSS after a cold locator scan, `594321d8…` | 627,084 kB (about 400 MB binary PSS; restart clears it) |
| Desktop RSS after a cold locator scan, `980c1047…` (stale seed) | 608,672 kB / 577,556 kB PSS (restart clears it) |
| Live loader prepare at desktop start, `fe7cf2fe…` | 3.55 ms (latest start) |
| Android PSS / RSS / swap, installed sample (December 2) | 381,017 kB / 559,628 kB / 0 kB; 58,056 kB GL mtrack; 183 ms cold start |

The cold scan runs only after a Discord update or a seed miss. A normal start
reads the packed seed and does not scan the 467 MB binary. The loader locates
the host allocator, so HTTP response filters can replace fetched bodies;
server and clan tags are removed from gateway data, messages, profiles and
each profile cache, and the Friends, DM, and tag builders take their own
no-badge or empty paths for compressed streamed user responses; the shared
user row record drops the cloned tag field as well. The Alpha build-expiry
check is removed as well. The
measurements and trade-offs are in the
[desktop performance notes](discord/reference/desktop-performance-2026-11-29.md)
and the [memory and safety audit](discord/reference/desktop-safety-2026-11-29.md).

Android on the `android` branch: the full APK build is 26 s, an unchanged
build is 1 s, and a sink-only rebuild is 3 s. The final unsigned 358.3 Alpha
APK is 263,901,105 bytes and the native sink is 555,496 bytes.

The launcher keeps login, store, and cache on disk under
`~/.local/share/discord-phoenix`. The loader log is discarded to `/dev/null`
unless `SLEEPY_LOG_PATH` names a file.

## Memory and VRAM

The historical live `c646fefe…` client (`0.1.0.2334-4`, zero swap) separates
cleanly across the loader, Phoenix, and the GPU driver:

| Component | Idle sample | Active sample | Owner |
| --- | ---: | ---: | --- |
| Total RSS / PSS | 376,872 / 351,189 kB | 407,644 / 383,334 kB | All mappings |
| `Pss_Anon` / `Pss_File` | 103,648 / 247,540 kB | 113,780 / 269,551 kB | Heap+RELRO / mapped files |
| `discord-phoenix` binary (`r-xp`/`r--p`/`rw-p`) | 197,676 kB PSS | — | Phoenix (incl. 14,036 kB RELRO) |
| Private heap and arenas (`[heap]`, anon `rw-p`, `[stack]`) | 74,440 kB RSS | — | Phoenix + SQLite pager + glibc |
| SQLite `cache.sqlite` + `-shm` `mmap` | 31,160 kB PSS | — | Phoenix (`mmap_size = 1 GiB`) |
| Mesa / `libLLVM` / Vulkan ICDs | 13,495 kB PSS (31,604 kB RSS) | — | GPU driver |
| Fonts and `fontconfig` caches | 12,521 kB PSS (13,220 kB RSS) | — | Phoenix / FreeType |
| Shared `.so` libs + `detectable` game DB | 8,323 kB PSS | — | System libs / Phoenix |
| `libphoenix.so` + trampolines + patched COW | 1,180 + 44 + 148 kB PSS | — | Loader (`0` VRAM) |
| Process VRAM / GTT (`amdgpu` `fdinfo`) | 69,936–69,952 / 2,052 KiB | 113,892 / 2,052 KiB | Phoenix (`wgpu` / Rive) |
| Board VRAM (`mem_info_vram_used`, 15.92 GiB total) | 1,425,680 KiB (1.36 GiB) | 1,436,636 KiB | Compositor, browser, desktop apps |

On the 2498-7 loader (`fe7cf2fe…`), the settled post-READY idle sample
measured RSS 355,232 kB, PSS 338,639 kB, anonymous 106,496 kB, swap 0;
process VRAM/GTT 70,056/2,052 KiB; board VRAM used 589,960 KiB of 15.92 GiB.
The loader prepared in 3.55 ms at that start. The active row above is the
previous-loader session; no active re-measurement was taken.

On the installed loader, the first start after the locator key
changed cold-scanned the 467 MB binary and settled at 608,672 kB RSS /
577,556 kB PSS, because the shipped seed still carried the old
`phoenix_sigs::SOURCE` key. The seed is regenerated (`7045b45b…`, 22,147
bytes) and now reuses all 17 entries. The warm-cache sample above (395,336 kB
RSS / 362,453 kB PSS, 121,992 kB anonymous, 70,112 KiB process VRAM) is from
the `594321d8…` build over the same seed-reuse path. The `38b384be…` build
packs the loader's string lists; a 1 px divider hook was removed after it
left the client with a black screen, so the account-menu separators remain. See the
[memory note](discord/reference/desktop-memory-2026-12-04.md).

Detailed `smaps` totals in the idle breakdown came from a 364,804 kB RSS /
338,983 kB PSS (`92,528 kB` anon, `246,454 kB` file) snapshot right after the
baseline check; the loader owns only `libphoenix.so` (`1,180 kB`), 11 anonymous
4 KiB RX trampoline pages (`44 kB`), `37` copy-on-write patched text pages
(`148 kB`), the `sleepy-config` watcher thread, and small startup/in-flight tables
(with its call index freed and one `malloc_trim(0)` at the end of `prepare`).

- **SQLite, atlases, swapchain, and pools.** Phoenix maps `cache.sqlite`
  (`45.01 MB`) with `PRAGMA mmap_size = 1 GiB` and opens two connections; the
  loader's `cache_size = -16384` patch adds up to 16 MiB of anonymous pager
  cache per connection (`32 MiB` ceiling vs `4,000 KiB` stock). GPUI defaults
  `GPUI_IMAGE_PAGE_BUDGET_MIB` to 64 MiB (`6` idle sweeps) alongside glyph,
  path, effect, and Rive Vulkan atlases; `drm-shared-vram` accounts for 20–30 MiB
  of shared Wayland swapchain buffers and `drm-purgeable-vram` holds 10,752 KiB
  of driver pool. Idle `drm-engine-enc` reflects only the 1.3 ms startup probe,
  with zero video decoder pools allocated outside active streams.
- **Board total.** Phoenix uses 4.9–8.0% of board VRAM; the rest belongs to
  `cosmic-comp`, browsers, editors, Xwayland, and Steam (`fdinfo` sums exceed
  `mem_info_vram_used` because shared Wayland `dmabuf` buffers count on both the
  client and compositor).
- **Decisions.** No memory or VRAM patch was added. `MADV_DONTNEED` over live
  mappings, `MADV_PAGEOUT`/forced swap, a loader trim thread (Phoenix already
  runs `malloc-trim` under `MALLOC_ARENA_MAX=2`), shrinking
  `GPUI_IMAGE_PAGE_BUDGET_MIB`, and adding a second host are rejected because
  they hurt stability or frame/voice latency for minimal steady-state gain.

## Disk activity

Four file families write under `~/.local/share/discord-phoenix/` in the active
`c646fefe…` client:

- **`store/<profile>/cache.sqlite`, `-wal`, `-shm`.** Primary writer; the loader
  widens Phoenix's persist debounce from 2 s to 120 s and SQLite `cache_size`
  from 2,000 KiB to 16,384 KiB while keeping `wal_autocheckpoint = 1000` (~8 MB)
  and Phoenix's 300 s `PRAGMA wal_checkpoint(TRUNCATE)` maintenance cycle.
- **`media/accounts/<id>/{small,large}/`.** Content-addressed avatars and image
  thumbnails (`8,699` files, `145.8 MiB` on disk), written on channel/media
  browsing.
- **`device_prefs.json`.** `13,952 B` at mode `0600`; the loader forces the
  analytics heartbeat saver to its early return, leaving only real setting or
  `device_frecency` saves (one 1-byte size change in 15+ minutes here).
- **Shader caches (`$XDG_CACHE_HOME`).** `mesa_shader_cache/` (`2.09 MiB`) and
  `radv_builtin_shaders/` (`2.01 MiB`); only `radv_builtin_shaders/part0/mesa_cache.idx`
  (`1,084 B`) updated during active rendering.

App logs, `voice-logs/`, `crashes/`, and `perf-run.json` redirect to `/dev/null`
(`0 B` on disk).

| 60-second window (`c646fefe…`) | `write_bytes` | `wchar` | `syscw` | Primary activity |
| --- | ---: | ---: | ---: | --- |
| Idle, between 120 s flushes | +0 | +18,721 | +2,167 | `eventfd`/pipe wakeups (~8 B/write) |
| Idle, across one 120 s flush | +2,682,880 B (2.56 MiB) | +2,670,049 | +3,532 | WAL `0 -> 2.65 MB`, 1 media mtime |
| Active browsing + render (`61 s`) | +3,661,824 B (3.49 MiB) | — | — | WAL `2.65 -> 6.06 MB`, 36+ media, `mesa_cache.idx` |
| Active + 300 s WAL checkpoint | +5,881,856 B (5.61 MiB) | +5,624,179 | +1,903 | WAL `4.02 MB -> 0` into `cache.sqlite`, 5 media |
| Active follow-up | +602,112 B (588 KiB) | +595,443 | +2,222 | WAL `6.06 -> 6.62 MB`, 1 media, `device_prefs.json` |

Across a ~7-minute mixed window, disk writes averaged `1.90 MiB/min`
(`32.4 KiB/s`), down from `9.5–24.3 MB/min` (`0.16–0.40 MiB/s`) before store
persist coalescing. No further write reduction was applied: skipping rare
`device_frecency` no-ops saves `0 B/h` measured, `quietctl.py` and `config.rs`
already skip no-op `device_prefs.json` and `quiet.json` writes on startup and
toggles, moving `store/` to `tmpfs` trades ~45 MB of RAM, weakening SQLite
durability risks corruption, and disabling Mesa shader caches trades disk writes
for shader-compile stutter.

Android work is not part of this repository. It lives on the separate
`android` branch.
