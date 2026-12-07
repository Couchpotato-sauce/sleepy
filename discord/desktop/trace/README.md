# Phoenix 100825: voice and scroll trace

**Offline:** The checked-in `pin_trace.gdb` passes both the `voice` and
`scroll` groups against the extracted 100825 ELF, including the PIE, GOT and
guard-byte checks, and rejects 2498. The corrected scheduler guard is
`41 57 41 56 41 54 53 48 83 ec 48`. No client was attached or run while
validating.

## Run only when you opt in

GDB software breakpoints are used; on this host `ptrace_scope=1`, so run GDB
with `sudo`. Do this only when you are not in a call. Before running under
`sudo`, confirm the script matches the checked-in copy with
`git diff --exit-code -- discord/desktop/trace/pin_trace.gdb`; a debugger that
runs as root must not load a modified file.

1. Open a fresh GDB 18 session with:
   `sudo gdb -q -nx -nh -x discord/desktop/trace/pin_trace.gdb`
   Run `pin-check /path/to/discord-phoenix` on the extracted 100825 ELF and
   require `offline=pass` for the group you intend to use.
2. With the test guild already drawn and no unrelated call in progress, run
   `pin-run PID voice 30`. Enter the test-channel key at the hidden prompt.
   The key is compared in memory only; it is never logged. Observe a baseline
   rebuild, then join and leave without switching views.
3. Run `pin-run PID scroll 30` separately at rest and during join/leave,
   starting away from both ends. Keep the same view and don’t scroll. Use
   `both` to correlate the probes; a bottom attribution can end that run early.
   `scroll-switch` is an optional same-view switch trial that arms the clamp
   probes briefly after a verified retained-handle change.

The capture detaches on the first attributable bottom transition, the time or
hit/output limit, or Ctrl-C. If you see `cleanup=detach_required`, use `detach`
before quitting. `frame` is a scrollbar sample, not a presented frame;
`near_last_max` uses the last measured clamp max. A seek alone, a handle miss,
or `unknown` is not writer evidence. The trace writes no log file and prints
only reduced observations and status: capped counts, enums, booleans, finite
offset/max deltas and return-address classes. It never prints IDs, pointers,
payloads, headers, message text, screenshots or private content. The entered
test-channel key stays in the GDB process for the run and is cleared at exit;
do not run the trace while sharing or recording the screen.
