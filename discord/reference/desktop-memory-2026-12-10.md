# Desktop memory, VRAM and size, December 10, 2026

Measurements come from the running Phoenix 2.0.101368 client (PID 63848) on
the 16,304 MiB RX 9070 XT. State moves with calls and media: samples spanned
671,492–708,612 kB RSS and 550,824–586,441 kB PSS (79–104 threads). The
client was mapped with the previous loader; loader-side changes apply after
the next restart.

## Resident memory

| Metric | Value |
| --- | ---: |
| RSS | 671,492–708,612 kB |
| PSS | 550,824–586,441 kB |
| Anonymous PSS | 188,800–223,040 kB |
| File-backed PSS | 362,016–362,208 kB |
| Peak RSS (`VmHWM`) | 742,808 kB |
| Swap | 0 kB |

PSS by mapping:

| Category | PSS |
| --- | ---: |
| App binary (`bin/discord-phoenix`, 436 MB mapped) | 154.5 MB |
| `[heap]` | 124.0 MB |
| Shared libraries (libLLVM 27.4 MB, libgallium, Mesa, fontconfig, …) | 86.2 MB |
| One unnamed anonymous mapping | 59.9 MB |
| App data (`cache.sqlite` map 32.0 MB) | 35.6 MB |
| Fonts, locale and caches | 10.5 MB |
| IPC and PipeWire memfds, stacks, vvar | 2.3 MB |

The 479 MB of file-backed pages is dominated by the app binary and its
libraries; Linux reclaims those under pressure and the loader must not
`MADV_DONTNEED` live mappings. The 124 MB heap is live client state after the
allocator tuning below.

## VRAM

| Metric | Value |
| --- | ---: |
| Client `drm-memory-vram` | 133,540 KiB |
| Client `drm-memory-gtt` | 2,064 KiB |
| DRM contexts | 1 |
| Global VRAM used / total | 1,293 / 16,304 MiB |

The client's VRAM moves with open media and window surfaces (161,348 KiB in
an earlier sample). The loader has no safe lever over the renderer's swapchain,
glyph atlas and decoded image cache; those follow the client's own media
settings.

## Applied changes

- **Post-READY trim.** The gateway calls `malloc_trim(0)` once on
  `READY`/`READY_SUPPLEMENTAL`, after the client has built its caches.
  `SLEEPY_NO_READY_TRIM=1` opts out.
- **Periodic trim.** The same callback trims free arena pages at most once per
  `SLEEPY_TRIM_SECS` seconds (default 600, `0` disables, maximum 86,400). It
  is not a thread, touches only free pages and never madvises live file
  mappings.
- **SQLite cache override.** The store now defaults to an 8,192 KiB page
  cache (down from 16,384 KiB), saving about 8 MB at the cost of more page
  churn. `SLEEPY_SQLITE_CACHE_KIB` accepts 512–65,536, so `16384` restores the
  old cache without a rebuild.
- **Large-payload trim.** A filtered gateway event above 4 MiB, or a streamed
  HTTP body above 4 MiB, calls `malloc_trim(0)` at most once a minute after
  the JSON working set is released.
- **Response prefilter.** Watched HTTP bodies are byte-scanned with the
  gateway's declutter markers before `serde_json` builds a DOM; marker-free
  bodies skip the parse. The two special paths (guild settings and guild
  channel arrays) still parse.
- **Stream cap.** Streamed bodies collect at most 16 MiB. Larger bodies are
  forwarded chunk by chunk unfiltered, avoiding a 64 MiB duplicate.
- **Allocator environment.** The launcher already exports
  `MALLOC_ARENA_MAX=2`, `MALLOC_MMAP_THRESHOLD_=131072`,
  `MALLOC_TRIM_THRESHOLD_=131072` and `MALLOC_TOP_PAD_=65536`; the arena cap
  matters most with 104 threads.
- **Build size.** `build.sh` now links with lld and
  `--icf=all` when `ld.lld` exists. Identical-code folding saved about
  7.4 KB; the Canary-only loader is 1,211,376 bytes, down from 1,220,392
  before the old-build removal.
  `opt-level = "z"` for `sleepy-quiet` would save a further 57.7 KB but was
  left at `"s"` to keep the hot Div-id and HTTP paths fast.

## REA

`https://github.com/morluto/rea` is a reverse-engineering and reimplementation
toolkit for agents. Its README has no binary-size, memory or speed optimizer
and no Linux ELF patching pipeline to reuse here, so it did not change the
loader.

## Rejected

- `MADV_DONTNEED` or `MADV_PAGEOUT` over the binary, libraries or SQLite
  mapping: they are live file pages, and forcing them out only buys faults.
- A trim thread: the gateway call sites already exist and bound the work.
- Rewriting the 32 MB `cache.sqlite` mapping: SQLite owns that mapping, not
  the loader.
