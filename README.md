# Sleepy

Sleepy is a patched Discord Phoenix client for Linux x86_64. It runs the
native Phoenix tree with a small `LD_PRELOAD` loader and no JavaScript
runtime: no QuickJS, no `.js` plugins, no webview and no daemon.

- App: Discord Phoenix 0.1.0.2334
- Loader: `discord/desktop/native/libphoenix.so`
- Install: `discord/desktop/install-user.sh`
- Settings: `discord/desktop/native/quietctl.py`
- Guide: [`discord/desktop/README.md`](discord/desktop/README.md)
- Daily commands: [`CLAUDE.md`](CLAUDE.md)
- Rules: [`AGENTS.md`](AGENTS.md)
- Tasks: [`TASKS.md`](TASKS.md)
- Documentation style:
  [`discord/reference/google-style.md`](discord/reference/google-style.md)

## Performance

Measured on November 29, 2026, with loader `2e2c7758…`:

| Workload | Result |
| --- | ---: |
| Stripped loader size | 1,303,008 bytes (18% below 1,586,272) |
| Warm start, 10 runs | median 3.86 ms (3.49–8.12 ms) |
| First start with the regenerated seed | 7.7 ms |
| Cold locator scan, no seed or cache | 1.17 s |
| Desktop RSS / PSS / VRAM, last logged-in sample | 391 MB / 352 MB / 68 MiB |

The cold scan runs only after a Discord update or a seed miss. A normal start
reads the packed seed and does not scan the 460 MB binary. The loader locates
the host allocator, so HTTP response filters can replace fetched bodies;
server and clan tags are removed from messages, profiles, member rows, guild
features and the older cache. The measurements and trade-offs are in the
[desktop performance notes](discord/reference/desktop-performance-2026-11-29.md)
and the [memory and safety audit](discord/reference/desktop-safety-2026-11-29.md).

Android on the `android` branch: the full APK build is 26 s, an unchanged
build is 1 s, and a sink-only rebuild is 3 s. The staged 357.6 APK is 255 MiB
and the native sink is 437,536 bytes.

The launcher keeps login, store and cache on disk under
`~/.local/share/discord-phoenix`. The loader log is discarded to `/dev/null`
unless `SLEEPY_LOG_PATH` names a file.

Android work is not part of this repository. It lives on the separate
`android` branch.
