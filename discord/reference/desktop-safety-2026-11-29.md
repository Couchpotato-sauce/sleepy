# Desktop memory and safety audit — 2026-11-29

Package 75 adds the locator seed, the Linux-only cleanup and the remaining
audit fixes; its measurements are in
[`desktop-performance-2026-11-29.md`](desktop-performance-2026-11-29.md#package-75--locator-seed-and-linux-only-loader).

## Scope

This audit covers the native loader, its HTTP and gateway interposers, the
GPUI hooks, the settings page, the exported C symbols, the optional Vulkan
layer and the package scripts for Phoenix 2233 on x86-64. It is a source audit
plus isolated startup tests, not a logged-in A/B run.

## Forced reclaim removed

The trim thread dropped clean file mappings with `MADV_DONTNEED` and paged
anonymous memory out with `MADV_PAGEOUT`. Two findings made the policy unsafe
to keep:

- A private file page modified after `fork()` is accounted as `Shared_Dirty`,
  not `Private_Dirty`. A synthetic read-only mapping with one private change
  reported `Private_Dirty=0`; `MADV_DONTNEED` still discarded the change. The
  `smaps` snapshot cannot prove a mapping has no private data.
- Soft-dirty records writes, not reads. A page that is actively read but not
  written in the observation window could be selected, and a call that starts
  during the window was not covered. Detection also missed thread names outside
  the sampled list and did not cover `malloc_trim`.

The measured saving was small and short-lived. The 2026-11-28 host test held
about 26 MiB less anonymous memory but only about 16 MiB less physical RAM
after zswap, and roughly half returned within three minutes. A call-mode text
pass dropped 257 MB and about 10 MB stayed after ten seconds.

The loader now returns its locator index and runs one `malloc_trim(0)` after
the startup scans. It does not trim live file mappings, reset process-wide
reference bits, or page out anonymous memory. The launcher no longer exports
`SLEEPY_PAGEOUT_HEAP`. The `SLEEPY_*_TRIM*` and `SLEEPY_PAGEOUT*` switches no
longer exist.

## Interposer and ABI fixes

- `Image::loaded` stores live segments as address and length
  (`SegmentBytes::mapped`), not a `Cow` slice that stays borrowed across a
  patch. Each scan creates a short view.
- Trampolines are mapped read-write, filled and sealed read-execute. A
  published trampoline is leaked if the entry patch fails, so no stored
  pointer dangles; they were previously mapped RWX.
- The cached gateway registry must index every event; an incomplete name index
  falls back to a fresh walk.
- The HTTP detour reads an enum tag before its payload, reads each field
  through its own pointer, and never constructs a reference to an enum whose
  inactive payload may be uninitialized. The legacy poll layout is no longer
  read or written; only the located 2233 layout is used.
- Replaced `Bytes` returns a valid dangling pointer for an empty `Vec`. Body
  replacement uses the located host allocator (`0x970e711` on 2334), so a
  host `Vec` is never allocated by the loader's allocator.
- Response tracking removes the record on a completed error and is enabled
  only when the poll hook is installed.
- API recognition requires an exact Discord authority and an `/api/vN/` path,
  so unrelated third-party URLs are not filtered.
- Gateway handlers forward the caller's result buffer as the sret argument.
  Inactive result words are never read as initialized integers.
- DOM body reads are gated on the tag byte before the pointer and length.
  Static payloads with a small pointer and non-ASCII payloads are rejected.
- The settings page builds only static `SharedString`s from literals; it no
  longer forges a host `Arc<str>` and drop.
- The loader no longer rewrites `LD_PRELOAD` from a constructor. `ACTIVE` is
  set only when `/proc/self/exe` is `discord-phoenix`; `open64`, `openat64`,
  `posix_spawnp` and `execvp` pass through everywhere else. `posix_spawnp`
  returns the positive `ENOENT`/`ENOSYS` value its callers expect.
- Log redirection strips `O_CREAT`/`O_EXCL` before opening `/dev/null`.
- Cached locator results are checked with the same field bounds as the cold
  decode: distinct style and switch fields, field widths, non-overlapping HTTP
  request fields, and non-overlapping response status and body. The cache
  version is now 2, so local scan changes invalidate cached misses.
- The composer `Div::id` hooks were removed. Their two prologue families build
  24-byte tuple-like `ElementId` values, not `SharedString`s; reading the first
  pointer byte as a SmolStr tag could dereference a length as a pointer. Only
  the signature-checked gift branch remains.

## VRAM

The loader does not allocate or free GPU memory, and this pass changed no codec
or window defaults. A read-only `fdinfo` snapshot of the single AMDGPU client
during the active call reported 400 MiB VRAM and 22 MiB GTT; an earlier sample
reported 340 MiB and 34 MiB. Both are workload-dependent. In order of evidence,
the available reductions are to receive fewer video streams or lower their
source resolution, to test H.265 exclusion as a media experiment (off by
default, quality and CPU trade-offs), and to use a smaller window. Hiding a
video tile has not been shown to unsubscribe or free its decoder buffers.

## Quick reaction

The old `0xd77007e` redirect belongs to the message hover toolbar, not the
right-click menu. The packaged binary and loader leave it stock. The current
Phoenix build fixes the blank first right-click slot.

## Package 74 validation

- `cargo test -p sleepy-quiet` passed 44 tests; Clippy passed with
  `-D warnings` for all targets. Release `phoenix-hook` and `phoenix-sigs`
  tests passed 13 tests; the release sigs/sigscan Clippy gate passed.
- `sigscan check` reported every locator `ok`, including the located HTTP
  result (`size 0x1c8`, `status 0x1c0`, `body 0x178`), the host allocator, the
  settings layout and the context menu.
- An isolated packaged cold/warm run used `--help`, no network and no display.
  Cold setup took 1.074 s and found 24 locators; the next run took 10.11 ms,
  reused all 29 cached results and found none. All five count hooks, the
  gateway (175 events), HTTP send plus one poll slot, the font, the two
  `Div::id` hooks, the staff block, the settings section and the va scaler
  installed.
- The media engine's app logs under `discord-phoenix/logs/` were redirected;
  only `discord-desktop.lock` remained.
- `strace -e madvise` over the packaged start recorded no `MADV_PAGEOUT` or
  `MADV_DONTNEED`; the only calls were glibc's `MADV_GUARD_INSTALL`.
- Warm-start RSS at the end of setup was 53,360 kB, up from 23,590 kB in
  package 73, because clean file-backed pages from the dynamic loader and the
  scan are no longer discarded. Cold-start RSS was 442,592 kB. These are
  reclaimable file pages, not anonymous growth; the host had no memory
  pressure.
- Package 74 is `discord/desktop/arch/discord-phoenix-0.1.0.2233-74-x86_64.pkg.tar.zst`
  (`86d709fd…`); the loader hash is
  `a91f347b60bf4abe3fa3ffa358ffce1a4ca21b9ae57a070b3a7ed143afb1b016`.
  The user copy is installed by atomic rename; the running client keeps its
  previous mapping until the next start. No live restart or logged-in test was
  performed.

## Package 76

Package 76 changes logging only. The launcher exports
`SLEEPY_LOG_PATH=/dev/null`; `open_log` returns `None` without opening or
chmodding the device, and the logger is set to `Off` unless `QUIET_STDERR` is
set, so no record is formatted. The package 76 loader is
`62da348a4700aa1a43691925ee051fd659eee741da22ef957971111b69dcb980`; the
48 loader tests and the all-targets Clippy gate pass. The user launcher runs
Phoenix with its own disk-backed data directory; the 2233 package is removed.
The 2334 Server Boosts and goal hooks were deleted after testing: their
builders return row/context buffers, not GPUI Divs, so the style write
dereferenced an invalid pointer and crashed. The gateway filter normalizes
live premium fields; checked row and header branch patches plus exact
TextBlock label hides replace the hooks. The header patch takes the builder's
stock no-header path and lands exactly on `func + 0x374`. No default
path adds a new `unsafe` hook. Trampolines are published before the entry
patch; a failed patch leaks one page instead of leaving a dangling published
pointer. Poll output and gateway events are null-checked, zero-length mapped
segments are skipped, and `swap_words` rejects unaligned or out-of-image
slots.

## Server Boosts label

Package 76 left the label path open. The section builder loads the
`Server Boosts` literal directly, and four analytics paths concatenate it
with experiment ids. The loader now finds the label `lea` from its target,
finds the header and row exits and branches from their bytes, and blanks the
13-byte literal with spaces through `write_code`. No fixed `func` offset is
needed. The write happens once during prepare against a mapped read-only
page; no new `unsafe` hook is added. The resulting loader is
`49962c83e2cb2d01c46c6a06feafa0054ffa3331db7e6d1c78373df7c4742950`,
1,299,896 bytes. The 50 loader tests and the all-targets Clippy gate pass.
Ten isolated warm starts prepared in 3.71 ms median (3.42–3.94 ms), and each
logged the row skip, header skip and label blank. The running client keeps its
previous mapping until the next start.

## Remaining risks

- The settings page still writes the `Switch` description field directly. The
  2233 setter also updates a field at `+0x30` and clears `+0x48`/`+0x140`; the
  page has rendered with the direct write, but a host setter is the safer
  long-term path.
- `TextBlock::new` is still assumed to take two `SharedString` arguments. The
  tag-first guards make a wrong argument fail closed in the cases tested, not
  prove the ABI.
- If a future build's host allocator is not located, HTTP body replacement is
  skipped and the request URL filters still run. The 2334 allocator is located
  and validated.
- The vendored `sunbird-quiet.patch` was not regenerated for the hook and image
  changes. The shipped loader is built from `discord/desktop/source`.
- The optional Vulkan layer and the package shell scripts were not re-audited
  in this pass; the layer remains off by default.
