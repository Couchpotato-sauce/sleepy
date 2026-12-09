# Desktop `--help` aborts, December 9, 2026

## Symptoms

Two core dumps from the 101081 tree, five seconds apart, both from a sandbox
`--help` start:

- PID 76276, 13:06:36 CET, SIGABRT, 9.2 MB.
- PID 76363, 13:06:41 CET, SIGABRT, 9.2 MB.

Both command lines are
`discord/build/desktop-101081/root/usr/bin/discord-phoenix --help`. No other
Discord Phoenix core dump exists on this boot, and the Sentry queue is empty.

## Stacks

The aborting thread is `vaapi-alignment`. Its stack enters
`libdiscord_media_core.so`, then `vaInitialize`, then
`radeonsi_drv_video.so`'s `__vaDriverInit_1_24`. Inside an LLVM 23.1
`pthread_once`, `__cxa_pure_virtual` calls `std::terminate`, which raises
`SIGABRT`.

The main thread is already in `exit` → `__cxa_finalize`, destroying the
process's LLVM statics while the VAAPI thread is still inside the driver's
one-time initializer. That ordering is the failure: the driver's static
lifetime is being torn down underneath a live initializer.

## Cause

This is an exit-during-driver-init race in Mesa's radeonsi VAAPI backend with
LLVM 23.1, not a loader patch. `--help` exits the process while media startup
is still bringing up VAAPI. The loader does not touch `vaInitialize`; the only
VAAPI work it does is the `vapostproc` branch skip that stops clips freezing,
applied in the media library at startup.

Two checks support that reading:

- The stock binary, run with the same private XDG directories and no
  `LD_PRELOAD`, exited 0 under the same `bwrap --unshare-net` harness.
- Two warm starts with the current loader also exited without a new core
  dump, so the race is intermittent rather than deterministic.

## Impact and action

Normal client runs do not exit during startup, so this should not affect the
long-running client. The loader does not change VAAPI initialization and no
loader change is warranted. If the live client ever aborts, keep the core and
check whether the aborting thread is `vaapi-alignment`; a normal-usage hit
would need a Mesa or media-core workaround, not a loader patch.
