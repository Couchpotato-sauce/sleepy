# Launcher and quietctl warm-path optimization — 2026-12-03

## Scope

Bounded efficiency pass for the desktop launcher and `quietctl.py _prepare`.
No hook/sigs changes, no TASKS.md/TODO.md edits, no daemon/JS/second host/new
binary, no install, no commit.

Files changed:

- `discord/desktop/arch/discord-phoenix.sh`
- `discord/desktop/native/quietctl.py`
- `discord/desktop/tests/test_launcher.py` (new)
- `discord/reference/launcher-opt-2026-12-03.md` (this note)

## What changed

### `discord/desktop/arch/discord-phoenix.sh`

- Consolidated repeated ownership/symlink/mode/directory checks into
  `path_uid_perm`, `dir_safe`, and `file_safe`. Each path check uses one
  `stat -c '%u %a %F' --` call (no `-L`, so symlinks report their own type and
  are rejected). The previous pattern used separate `stat -c %u` and
  `find -maxdepth 0 -perm /022` calls per path.
- Cached `euid=$(id -u)` once for the launch.
- Cached base/cache safety results (`base_safe`, `cache_safe`) and rechecked
  `$data`/cleanup dirs only when cleanup runs. This removes redundant
  re-validation on the warm idle path while keeping the cleanup gates.
- Loader validation now uses one `file_safe ... allow-root` check plus the
  existing ELF-header `od` check and `-r` check. It no longer performs
  separate owner/find/stat checks.
- Seed copy uses `file_safe "$seed_src" allow-root` and `dir_safe` for the
  destination directory; it keeps the `-nt` newer-cache guard and the atomic
  `mktemp` + `install -m600` + `mv -fT` + cleanup-on-failure flow.
- Helper validation uses `file_safe ... allow-root` and `dir_safe ... allow-root`
  instead of two `find -perm /022` checks and two `stat -c %u` checks. It
  still requires `-x` and only runs `_prepare` through `/usr/bin/python3 -I`.
- Helper discovery avoids `command -v` when `$HOME/.local/bin/discord-phoenix-quiet`
  is already executable; it falls back to `command -v` only when needed.

### `discord/desktop/native/quietctl.py`

- Added `_read_json(path)` returning `(value, st_mode)` and made `read_json`
  a thin wrapper. This preserves the existing strict read checks in one place.
- `enable_performance` now uses `_read_json` for `device_prefs.json`, so the
  mode comes from the same `fstat` used for the security checks. It removes
  one redundant `os.stat` on the common warm path. The backup mode is still
  checked and tightened only when needed.
- No behavioral change to `_prepare` decisions: malformed `quiet.json` still
  disables cache migration but still allows performance maintenance; tag
  migration still runs only when idle, valid, and `serverTags` resolves true;
  `excludeH265` still emits `h265`.

## Preserved checks / behavior

Launcher:

- `HOME` must be absolute; `XDG_DATA_HOME` must be absolute or empty.
- App root, loader dir, and data base must be absolute; loader dir rejects
  whitespace/colon as before.
- App root and loader dir must be safe directories: not symlinks, owned by euid
  or root, and not group/other writable.
- `root/usr/bin/discord-phoenix` must exist and be executable.
- Loader must be a regular non-symlink readable file, owned by euid or root, not
  group/other writable, and start with the expected 64-bit little-endian x86-64
  ELF shared-object header bytes.
- `SLEEPY_LOG_PATH` must be absolute or empty.
- Data base and cache dirs are created with `umask 077`, then validated as euid-
  owned, non-symlink, non-group/other-writable directories.
- Seed copy only happens when the seed is a safe root/euid-owned regular file,
  not group/other writable, and the cache is missing or older. Copy is atomic
  via `mktemp` in the destination dir, `install -m600`, `mv -fT`, and temp-file
  cleanup on failure.
- Migration wait happens only when a profile marker is missing; client detection
  still uses `pgrep -u` and `/proc/<pid>/exe` basename comparison, including the
  ` (deleted)` suffix case.
- Idle cleanup still requires safe base/data dirs and only cleans safe
  `crashes`/`voice-logs` dirs and `perf-run.json`.
- `.log-div-ids` marker still exports `SLEEPY_LOG_UI=1`, sets default
  `SLEEPY_LOG_PATH` to `$base/div.log` when unset, and removes the marker.
- Helper must be executable, regular, non-symlink, not group/other writable,
  in a safe non-symlink dir, with helper and dir owned by euid or root. `_prepare`
  runs before `LD_PRELOAD` and only through `/usr/bin/python3 -I`.
- `LIBDISCORD_VIDEO_DENY_CODECS=H265` is exported only when `_prepare` prints
  `h265`.
- `LD_PRELOAD`, XDG/data/cache/log/malloc/RUST_LOG exports, and exec arguments
  are unchanged: `--secrets file "$@"`, stdout/stderr to `/dev/null` unless
  `QUIET_STDERR=1`.

quietctl `_prepare` / file checks:

- `read_json`/`_read_json` still open with `O_RDONLY|O_NOFOLLOW|O_NONBLOCK`,
  require a regular euid-owned file with no group/other bits, size <= 1 MiB,
  read <= limit+1, UTF-8 JSON object root.
- `save` still uses a locked/owned settings dir flow from callers, mkstemp
  0600 temp file, fsync, and atomic replace.
- `enable_performance` still tightens prefs/backup modes to 0600 and preserves
  the first backup/no-op/merge semantics.
- `migrate_tags` still requires owned store/profile paths, marker/idempotence,
  sqlite `trusted_schema=OFF`, batched reads before writes, and no DB value
  logging.

## Tests

Added `discord/desktop/tests/test_launcher.py` (12 tests):

- warm launch reaches exec marker and exports expected env/args context
- rejects symlinked loader
- rejects group-writable loader
- rejects bad ELF loader header
- rejects symlinked data dir
- rejects group-writable cache dir
- rejects non-absolute `HOME`
- seed copy is atomic and keeps newer cache; copies when source is newer;
  copied seed mode is 0600
- exports `LIBDISCORD_VIDEO_DENY_CODECS=H265` when config requests it
- does not export H265 by default
- ignores unsafe/group-writable helper (no H265 export, launch still proceeds)
- `.log-div-ids` marker sets `SLEEPY_LOG_UI=1`, default div log path, and is
  removed

Existing `discord/desktop/tests/test_quietctl.py` still passes (10 tests).

Commands run:

```sh
sh -n discord/desktop/arch/discord-phoenix.sh
sh -n discord/desktop/install-user.sh
python3 -m py_compile discord/desktop/native/quietctl.py discord/desktop/tests/test_quietctl.py discord/desktop/tests/test_launcher.py
python3 -m pytest discord/desktop/tests/test_quietctl.py discord/desktop/tests/test_launcher.py -v
```

Results:

- `sh -n`: pass
- `py_compile`: pass
- `pytest`: 22 passed

## Measurements

Measured on 2026-12-03 in this container with a temporary fake app tree. The
launcher benchmark stubs the final `exec` after the launcher reaches it, so it
measures shell + `_prepare` overhead, not Discord startup. Each case used warm
pre-created data/cache dirs, 30 launcher samples and 40 `_prepare` samples after
one warmup per sample.

| Path | Before median | After median | Before mean | After mean | Notes |
|---|---:|---:|---:|---:|---|
| Launcher warm path (stubbed exec) | 49.49 ms | 40.86 ms | 49.50 ms | 40.81 ms | ~17% median reduction; fewer shell forks/stats |
| `quietctl.py _prepare` | 18.54 ms | 18.81 ms | 18.74 ms | 19.04 ms | Noise/neutral; Python startup dominates |

The launcher improvement comes from consolidated path validation and fewer
forked `stat`/`find`/`command -v` calls. The `_prepare` change is intentionally
small and semantics-preserving; it removes a redundant prefs `stat` but does not
materially change the Python-startup-dominated warm cost.

## Security notes

- No checks were weakened. Symlinks are rejected by `stat -c %F` (no `-L`).
- Group/other write bits are rejected, including the owner-write/group-write
  edge case (`0707`/`0702`-style modes) by checking both mode digits.
- No new binary, daemon, JS runtime, or second host was added.
- No commit/push/install/restart performed.
