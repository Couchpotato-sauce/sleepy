# Launcher fast-path optimization, December 10, 2026

## What changed

The launcher now validates the prepare stamp **before** any client scan. A
current stamp means there is no maintenance to do, so the warm path skips
`pgrep`, the `/proc` walk, the crash/voice-log cleanup and the helper
owner/mode validation. The stamp still covers the helper, `quiet.json`,
`device_prefs.json`, the profile count, every migration marker and the
per-profile cache state; the cheap `.server-tags-v3` marker scan still runs
before the stamp is accepted.

The path checks are batched into one `stat` call per group:
`root`/`libdir`/loader, `base`/`cache`, and the prepare-state
`prefs`/`backup`/stamp/data set. This removes the per-path `stat` forks while
keeping the same owner, mode, type and symlink rules.

## Measurements

A fixture with a fake app tree, a real helper and a valid stamp, 15 runs each,
timed with the shell builtin (clean environment):

| Launcher | Median warm pre-exec |
| --- | ---: |
| Previous script | 15.5–16.5 ms |
| Current script | 6.6–7.0 ms |

The warm path dropped from about 20 process creations to 10 (the remaining
forks are three `stat` calls, one `cksum`, `od`, `tr`, the shell and the app
exec). The earlier Python harness measured 31.5 ms for the previous script and
15.4 ms for the current one with its full environment; the absolute number
depends on the environment size, while the fork reduction is the same.

`python3 -m unittest discover -s discord/desktop/tests` passes 14 tests,
including the new checks that a current stamp skips `pgrep` and a changed
`quiet.json` leaves the fast path.

## What remains

The study (Claude and Muse Ember) puts the launcher-owned floor below one
millisecond only with a static exec shim; the remaining shell forks cost about
0.6 ms each in this fixture. The loader's 3.2 ms prepare and the app's own
startup dominate an end-to-end launch, so 200x total startup is not
achievable. The next sound step is the compiled stub with loader-owned
maintenance, not more shell micro-optimization.
