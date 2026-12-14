# Sleepy

Sleepy is a patched Discord Phoenix client for Linux x86_64. It runs the
native Phoenix tree with a small `LD_PRELOAD` loader and no JavaScript
runtime: no QuickJS, no `.js` plugins, no webview, and no daemon.

- App: Discord Phoenix 2.0.101605 (Canary); older desktop builds are not supported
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

See the [voice UI checks](discord/reference/desktop-voice-ui-101605-2026-12-14.md) for the current loader.
The timing measurements below predate these changes. See the
[initial 101605 port](discord/reference/desktop-101605-2026-12-14.md) and
[memory note](discord/reference/desktop-memory-2026-12-10.md).

| Workload | Result |
| --- | ---: |
| Stripped 101605 loader size (`62be5b04…`) | 1,201,072 bytes |
| Warm loader prepare, 101605 with the packaged seed | 8.6 ms (19 reused) |
| Cold loader prepare, 101605 sandbox | 1.40 s |
| Store persist write bench, 120 s synthetic replay | 24.4 MB → 3.86 MB (-84.2%) |
| Dock launch overhead, optimized launcher warm path | 40.9 ms median (49.5 ms before) |
| Launcher prepare skip vs forced prepare, stub harness | 15.42 ms vs 63.88 ms median (48.46 ms saved) |
| Dock launch overhead, migration pending | 5.0 s |
| First seeded start, cold font cache | 182 ms |
| Cold locator scan, no seed or cache | 1.40 s |


The cold scan runs only after a Discord update or a seed miss. A normal start
reads the packed seed and does not scan the 452 MB binary. The loader locates
the host allocator, so HTTP response filters can replace fetched bodies, including streamed responses;
server and clan tags are removed from gateway data, messages, profiles and
each profile cache, and the Friends, DM, and tag builders take their own
no-badge or empty paths for compressed streamed user responses; the shared
user row record drops the cloned tag field as well. The Alpha build-expiry
check is removed as well. The
measurements and trade-offs are in the
[desktop performance notes](discord/reference/desktop-performance-2026-11-29.md)
and the [memory and safety audit](discord/reference/desktop-safety-2026-11-29.md).

The launcher keeps login, store, and cache on disk under
`~/.local/share/discord-phoenix`. The loader log is discarded to `/dev/null`
unless `SLEEPY_LOG_PATH` names a file.

## Memory and VRAM

The last measured Phoenix 2.0.101368 client used 708,612 kB RSS / 586,441 kB
PSS with 223,040 kB anonymous and 362,208 kB file-backed PSS. The 101605
client is not measured until the next restart. By mapping:
154.5 MB app binary, 124.0 MB heap, 86.2 MB shared libraries, 59.9 MB one
unnamed anonymous region, 35.6 MB app data and 10.5 MB fonts/caches. The
client's DRM context held 133,540 KiB VRAM and 2,064 KiB GTT; the 16,304 MiB
card showed 1,293 MiB used system-wide.

The loader trims free arena pages once after `READY` and then at most every
`SLEEPY_TRIM_SECS` seconds (default 600, `0` disables); it also trims after a
filtered payload above 4 MiB. The store defaults to an 8,192 KiB SQLite page
cache (`SLEEPY_SQLITE_CACHE_KIB` raises or lowers it), and the launcher keeps
`MALLOC_ARENA_MAX=2` plus fixed mmap/trim thresholds. The complete breakdown,
the omitted ideas and the VRAM owner are in the
[memory note](discord/reference/desktop-memory-2026-12-10.md).

## Disk activity

Four file families write under `~/.local/share/discord-phoenix/` in the
active client:

- **`store/<profile>/cache.sqlite`, `-wal`, `-shm`.** Primary writer; the loader
  widens Phoenix's persist debounce from 2 s to 120 s and SQLite `cache_size`
  from 2,000 KiB to 8,192 KiB while keeping `wal_autocheckpoint = 1000` (~8 MB)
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

| 60-second window | `write_bytes` | `wchar` | `syscw` | Primary activity |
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
