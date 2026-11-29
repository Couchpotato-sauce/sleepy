# Desktop disk writes — 2026-11-28

Follow-up to `TELEMETRY_2026-11-28.md`. Goal: stop the constant writes that
wear the SSD while keeping the memory trims.

## Measured writer at 16:53 (package 40 client)

`/proc/420307/io` moved from 280,698,880 to 287,916,032 `write_bytes` in 30 s:
**7.2 MB in 30 seconds, about 14 MB/min**. The open handles and file sizes
identified the writer:

| Path | Size / behaviour |
| --- | --- |
| `store/…/cache.sqlite-wal` | 3.2 MB and growing; the checkpoints rewrite the 37 MB main DB |
| `store/…/cache.sqlite-shm` | 32 KB, updated continuously |
| `perf-run.json` | 2,732 bytes, rewritten every ~60 s |
| `quiet.log` | 461 KB, grows with the loader's pageout lines |
| `crashes/sentry-queue/` | four 17 KB envelopes written at 16:41 |
| `device_prefs.json` | 14 KB, static since 16:51 (not periodic) |
| `session.json`, `secrets.json` | 277 and 221 bytes, static since start |

The journal holds only the app's error/jitter lines; the per-app logs are
already redirected to `/dev/null` by the loader.

## Change (package 42)

The launcher migrates these to `/dev/shm/discord-phoenix-$UID` once, when no
instance is running, and replaces them with symlinks:

- `store/` (the whole SQLite cache: DB, WAL and SHM),
- `quiet.log`,
- `crashes/`,
- `perf-run.json`.

The directory is `0700`. The loader's store trim also recognises the tmpfs
path. After a reboot the symlinks point at missing files; the launcher
recreates the directory and the app rebuilds the cache. The login
(`secrets.json`), `session.json`, `modules/state.json` and `device_prefs.json`
stay on disk because they must survive a reboot and are not written
periodically.

## Remaining writes

- `device_prefs.json` on every settings change, including the analytics
  session heartbeat every few seconds during a call; 14 KB per write, about
  56 KiB/min.
- `perf-run.json` every ~61 s; 2.7 KB per write. The app's atomic rename
  replaces the tmpfs symlink, so this one reaches the disk.
- `secrets.json`/`session.json` on login or reconnect; sub-kilobyte.
- Journal lines: app errors and `video_jitter` warnings, a few KB per call.
- systemd journal itself is outside this target.
- Crash dumps now live in tmpfs and disappear on reboot; the upload hosts
  stay dead.

## Verification

```sh
readlink ~/.local/share/discord-phoenix/store ~/.local/share/discord-phoenix/quiet.log \
  ~/.local/share/discord-phoenix/crashes
stat -c '%s %y %n' ~/.local/share/discord-phoenix/perf-run.json
find /dev/shm/discord-phoenix-$(id -u) -maxdepth 2 -printf '%m %p\n'
ss -ltnp | grep discord-phoenix
```

The client must be restarted with package 42 before the migration runs; the
running package-40 process keeps its disk-backed store until then.

## Measured after the 17:03 restart

The tmpfs store, loader log, crash queue and `perf-run.json` were symlinked at
start. The cache WAL, checkpoints and loader log now write to shmem and do not
touch the disk. Two app writes remain on the disk:

| Path | Behaviour |
| --- | --- |
| `device_prefs.json` | The app writes `device_prefs.json.tmp` and renames it over the file. `LAST_CLIENT_HEARTBEAT_SESSION` changes every ~6 s during a call, and `libdiscord.voice.device_frecency` changes when the call opens; each rewrite is 14 KB, about 56 KiB/min. |
| `perf-run.json` | The app writes `perf-run.json.tmp` every ~61 s and renames it. The first rename replaces the launcher's symlink with a regular file, so the 2.7 KB write reaches the disk. |

`device_prefs.json` is the analytics session heartbeat and device state, not
an upload; the HTTP gate drops analytics and the Sentry queue is on tmpfs. It
is also the file that carries the hoisting override, so it stays on the disk
on purpose.

A 30-second per-process `write_bytes` sample ranked the writers as Discord
56 KiB, the browser 316 KiB, the coding session 164 KiB and the editor
68 KiB. A separate 60-second root-device sample showed 10.5 MB written, but
that included the build and session activity; Discord was not the writer. The
remaining app writes are small settings-state updates, not the message cache.

## Package 43

No loader change. The launcher now merges the hoisting experiment override and
sets `umask 077`; `device_prefs.json` and its backup are `0600`. See
[`DESKTOP_HOISTING_2026-11-28.md`](DESKTOP_HOISTING_2026-11-28.md).
