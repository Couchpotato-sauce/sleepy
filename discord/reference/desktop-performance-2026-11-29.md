# Desktop performance and memory — 2026-11-29

## Repeat-launch benchmark

The native loader reported 31 cache reuses and zero new locators, but it still
searched the executable for the friend-request count's indirect hook, the
quick-reaction signature, and the composer gift branch. The last scan was
repeated because the cache validator expected a function entry, not a branch
inside one.

Test: run the same installed Phoenix 2233 binary with `--help` under `bwrap`
with no network, no display, and separate empty profiles and locator caches.
Use the launcher's glibc settings, enable `SLEEPY_PROFILE=1`, and take the
process's peak RSS and CPU time from `wait4` inside the sandbox. Prime each
locator cache once, then alternate the old and new loaders for five warm runs
each. The machine's file cache is warm; no global caches were cleared.

| Warm start, median | Package 72 loader | Package 73 loader |
| --- | ---: | ---: |
| Loader setup (`prepare`) | 727.05 ms | 13.41 ms |
| Process CPU time | 734.83 ms | 24.35 ms |
| Peak process RSS | 442.15 MiB | 64.55 MiB |
| RSS at end of loader setup | 29.09 MiB | 23.59 MiB |
| Minor page faults | 12,929 | 5,969 |
| Locators reused / found | 31 / 0 | 34 / 0 |

The roughly 378 MiB peak reduction avoids faulting in the executable during
loader setup. It does not reduce the working set by that amount after login.
One cold-cache run per loader took 1.29 s and 1.32 s, respectively, with about
487 MiB peak RSS each. Expect a cold scan on the first start after this
update. All five pending-count hooks installed on cold and warm starts. The
new loader also applied the gift branch patch when composer buttons were hidden.

The count hook cache retains the pointer slot and its referencing displacement.
Both must still resolve to the located function and slot, respectively, before
any write. Changing the cached displacement in the isolated profile caused
one rescan and a repair; the next run reused all 34 locators. Disabling the
cache also left the five hooks working. Request-count settings now share the
render config's atomic snapshot, removing a separate one-second polling
thread. No memory trim, GPU, or voice policy changed.

## Live call baseline

The running package 72 client stayed in a call throughout the five-minute
read-only sample (21 readings, one every 15 s). `smaps_rollup` reported
646–653 MiB RSS and 560–566 MiB PSS; the median was 561 MiB PSS, of which
173 MiB was anonymous, 361 MiB file-backed, and 27 MiB shared memory. Swap
was 22–24 MiB. CPU ran at roughly 27–31% of one core. A mapping sample within
that window accounted for about 233 MiB PSS in the Phoenix executable, 117 MiB
in file-backed fonts, and 27 MiB in the tmpfs SQLite mapping. The loader itself
accounted for about 1.4 MiB PSS. AMDGPU reported 340 MiB resident VRAM and
34 MiB GTT separately from the process's PSS.

All six built-in Performance settings were already on in device preferences.
The host had about 26 GiB available and no measured memory pressure. Faster
text trims would make the reported RSS dip but make active pages fault back
in. A larger swap budget or forcing a different video codec is not justified
by this sample. The tmpfs store takes about 35 MiB of file allocation, trading
RAM for fewer SSD writes; it is not another 35 MiB to add on top of the PSS.
If you want to pursue a steady-state reduction, first compare an idle run and
an identical call workload after the restart. Profile font mappings and GPU
buffers separately; do not prune system fallback fonts or change codecs based
on an RSS snapshot.

## Sunbird changes

Public `main` was [`de6b789`](https://github.com/sunbird-tools/sunbird/commit/de6b78909907d40f4e5d3adf45d34f5cc2fbc05c)
at 14:35 UTC, 42 commits past the recorded `ab7e102` tip. The locator-cache
idea from `ab7e102` is already in Sleepy. The newer ARM, plugin runtime, and
build changes did not yield a safe RAM or responsiveness port for Linux
x86-64 Phoenix 2233.

- [PR #227](https://github.com/sunbird-tools/sunbird/pull/227) includes a
  parallel byte scan for cold starts. Revisit only if cold-start time matters;
  it does not remove the image reads or help a 13 ms warm setup.
- [PR #251](https://github.com/sunbird-tools/sunbird/pull/251) proposes a native
  GStreamer H.264 file-playback fallback. It is not a call codec fix. Upstream
  located it on x86-64 but tested playback on ARM, not on 2233 or x86-64.
- [PR #159](https://github.com/sunbird-tools/sunbird/pull/159) closed unmerged;
  the AV1 change did not address the reported playback issue. The 2334 host
  still needs locator work before it can replace 2233.

## Validation

- `cargo test -p sleepy-quiet` passed 44 tests. Release tests for `phoenix-hook`
  and `phoenix-sigs` passed 13 tests total. Both Clippy gates passed with
  `-D warnings`.
- `sigscan check` reported `ok` for all 25 locators on the installed 2233 binary.
- `desktop-refresh.sh` built and verified package 73 with no JavaScript files,
  QuickJS runtime, or crash-handler binary. The packaged binary and loader
  also passed an isolated cold and warm smoke test; warm setup took 12.83 ms.
- The loader (`c80d06dd…`) is installed in the user prefix by atomic rename.
  The running process kept the same mapped inode. The system package was
  not changed; no live restart or post-login A/B was performed.

## Package 75 — locator seed and Linux-only loader

The cold profile showed where the 1.1 s went: `counts` took 863 ms because the
count hook falls back to `desktop::hook_slots`, which scans the whole executable
for direct references and pointer slots. The other cold stages were 7–120 ms;
warm setup was already 10 ms.

The package now ships `quiet-locators.json` next to `libphoenix.so`. The loader
reads it when the user cache is missing, revalidates every hit against the
image, rebases it from the recorded base, and copies it into the user cache on
that first run. The cache key is now `VERSION:SOURCE:size:build-id`; path and
modification time were removed so a seed survives a pacman install of the same
build. `SLEEPY_NO_LOCATOR_CACHE=1` still forces a fresh scan.

| Isolated packaged start | Direct scan | Packaged seed |
| --- | ---: | ---: |
| `prepare` | 1.066 s | 8.04 ms |
| `counts` stage | 825 ms | 1.18 ms |
| `font` stage | 23.5 ms | 3.61 ms |
| Peak RSS at end of setup | 442,592 kB | 53,652 kB |
| Warm repeat | 7.95 ms | 7.95 ms (user cache) |

The font lookup starts before the seed work and is reaped in `font::install`,
so its subprocess overlaps setup. The seed has 24 results in 23,016 bytes and
the first seed run writes the user cache, so later starts do not depend on the
package file. The package build checks the seed's loader source hash and the
target binary's size, so a stale seed fails the package check instead of
shipping.

Windows and macOS host paths were removed from the loader path:
`hook/image.rs` lost its Apple and Windows loaders and protection code,
`hook/x86.rs` lost the Windows observe/debug hooks, and `sleepy-quiet` keeps
only its Unix branches. The package 75 loader is 1,586,200 bytes, down from
1,630,832 in package 74. Offline `sigscan` and `patcher` file parsers for PE
and Mach-O remain behind `file`; they are not part of `libphoenix.so`.

The optional Vulkan layer is unchanged and still off by default. A read-only
`fdinfo` snapshot during the active call showed 400 MiB VRAM and 22 MiB GTT;
the loader has no setting that changes those allocations.

Package 75 is
`discord/desktop/arch/discord-phoenix-0.1.0.2233-75-x86_64.pkg.tar.zst`
(`960cb81d…`), loader `f8714728…`, seed `868400ec…`. Package 76 supersedes it.

## Package 76 — /dev/null logging and 2334

Package 76 sends the loader log to `/dev/null` by default. `open_log` returns
`None` for that path instead of opening and chmodding the device, and
`logging` sets `LevelFilter::Off` unless `QUIET_STDERR` is set, so the sink
does not format or write a record. Only `discord-desktop.lock` remains under
the app log directory. Set `SLEEPY_LOG_PATH` to a real file, or set
`QUIET_STDERR=1`, when debugging. The app's own media logs stay redirected.

The launcher keeps login, store and cache on disk under
`~/.local/share/discord-phoenix`. That trades the removed 2233 tmpfs
store's roughly 37 MiB of RAM for disk writes, and the `/dev/null` log removes
the tmpfs log path. The loader itself allocates no new memory for either
change. An isolated 2334 `--help` start with the packaged seed reached
`prepare` in 6.55 ms.

The seed has 25 results in 22,994 bytes; a fresh install reuses 30 results in
about 7 ms. The diagnostic boost scans and UI hooks are gone; checked
row and header branch patches, exact label hides and the blanked shared
`Server Boosts` literal replace them, and the launcher no longer rewrites the
guild cache. The detected font family is cached in
`$XDG_CACHE_HOME/discord-phoenix/font-family` with a stamp over the fontconfig
files; a warm start dropped from about 7 ms to 3.71 ms and no longer spawns
`fc-match` (its stage fell to 46 µs). A first start still runs the lookup
once. The modified release profile builds dependencies at `opt-level = "z"`
and `sleepy-quiet` at `opt-level = "s"`. A full `z` build is 1,240,416 bytes
but raises warm prepare to 17 ms because the locator-cache validators slow
down. The `s` build is 1,299,896 bytes; ten warm `--help` runs prepared in
3.71 ms median (3.42–3.94 ms), 18% below the previous 1,586,272 bytes. The
duplicate 459,899,112-byte extracted binary at
`discord/build/desktop-2334/discord-phoenix` was removed; the launcher uses
`root/usr/bin/discord-phoenix`.

| Artifact | Hash |
| --- | --- |
| Package 76 archive | `8d4f4b29f10978d52b6c94be06cbe4a44d91cbf05dd53ad893d963a0f473b832` |
| Loader (package 76) | `41d50da969a51f201c1a283545329d53a7a9240fc97d027d222e17846f7bd972` |
| Loader (installed 2334, anchor locators) | `49962c83e2cb2d01c46c6a06feafa0054ffa3331db7e6d1c78373df7c4742950` |
| 2334 seed | `81dfbec77f4991944d67e6ac71090a97b85f4dc0ff0846a51daa550776e75921` |

Package 76 was installed system-wide at 16:59 and removed at 17:09 with the
2233 fallback. The installed client is `discord-phoenix` in the user prefix.
An isolated launcher run created only the app log lock. The section builder
now takes its own no-header and empty-row branches; startup reports
`boosting: section header skipped` and `boosting: section row skipped`.
The launcher sends app stdout/stderr to `/dev/null`, and
the loader redirects app logs, `voice-logs/`, the crash queue and
`perf-run.json` opens there as well.

## Draw hooks and a central font (19:15)

GPUI rebuilds a view's element tree only when the view is notified; it does
not run `render` on every vsync. Element allocation is cheap, and text shaping
plus Taffy layout dominate a dirty frame. That makes the per-element hooks
cheap: the id classifiers in `divhide.rs` took about 35 ns for one `Div::id`
across `is_row`, `is_boost` and `is_shop` at `opt-level = 3`, and 83 ns at
`opt-level = z`; the shipped `s` build sits between them. The font apply is
three stores. An unchanged view does not run them. See the
[GPUI design](https://docs.rs/gpui-ce/latest/gpui/_documentation/design/),
the [dirty-view notes](https://github.com/intendednull/buiy/blob/main/docs/prior-art/gpui/element-tree.md)
and the [GPUI performance critique](https://web.archive.org/web/20261109094259/https://blog.zortax.de/posts/a-critique-of-gpui).

Fonts are the repeated write that could be centralized. GPUI composes
`Window::text_style()` from `TextStyle::default()` plus container
`TextStyleRefinement`s; Zed sets one `ui_font_family` in settings. Phoenix
uses static `gg sans` slices and an enum-to-family selector at
`base + 0x9ebe954` (default `lea "gg sans"; ret`), so a central hook is
possible. A controlled startup did not call that selector on the login
surface, so it cannot replace the per-element family writes without a
verified build-specific patch. The per-element fallback stays.

Hiding has no GPUI stylesheet or selector: Zed's extension API cannot add UI,
and extensions only provide themes, languages and language servers. The
generic route is the existing `Div::id` filter. A specific section can be
removed with a builder branch patch at zero per-draw cost, as the boost
section now is, but that is per-build work and does not cover dynamic ids.

Zed sources:
[visual customization](https://zed.dev/docs/visual-customization),
[TextStyle](https://docs.rs/gpui-ce/latest/gpui/struct.TextStyle.html),
[extension UI discussion](https://github.com/zed-industries/zed/discussions/18880).

## Size floor and rejected cuts (19:45)

- `panic = "abort"` is 1,230,920 bytes, 64 KB below the shipped loader, but
  `catch_unwind` would no longer contain a panic in the HTTP or gateway
  filters. Rejected.
- `panic_immediate_abort` through `build-std` shrinks similar cdylibs much
  further, but it aborts on any panic and needs a nightly std build. Rejected.
- A seed-only loader without iced-x86 and the locator scanners could drop
  about 150 KB (iced-x86 alone is 114 KB), but every Discord update would
  disable features until a new seed ships. Not taken.
- The optional Vulkan layer and `visualHide` switch are removed. The launcher
  never wired the layer, and the GPUI row hook does the hiding. That removes
  444 KB from the tracked tree.
- lld ICF saved 8 KB; rejected to avoid a second linker requirement.
- The loader exports only the four interposers, so `-rdynamic` and
  `--exclude-libs` have nothing to remove.
- Zed/GPUI rebuilds only dirty views and spends its time in text shaping and
  Taffy layout; the element hooks are far below that cost.
- `target-cpu=native` is 1,289,256 bytes (5.6 KB smaller) but ties the loader
  to this CPU. Rejected for a portable build.
- `-z pack-relative-relocs` is 1,255,392 bytes (39.5 KB smaller) but needs
  glibc 2.36 or newer to load. Rejected for the public build.
