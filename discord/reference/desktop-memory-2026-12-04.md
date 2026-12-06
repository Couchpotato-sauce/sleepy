# Desktop Phoenix high memory after the loader update, December 4, 2026

## Symptom

After installing loader `594321d8…`, the desktop client settled at **627,084
kB RSS / 594,379 kB PSS** about three minutes after start, up from the
documented 355,232 kB / 338,639 kB idle sample. `RssFile` was 501,768 kB and
`Pss_File` 469,063 kB; anonymous memory was 125,308 kB and swap stayed 0.
VRAM was 70,112 KiB, unchanged from the 70,056 KiB baseline.

## Cause

The loader's own mapping of the 467 MB `discord-phoenix` binary grew from
about 197 MB PSS to about 400 MB PSS. This was a **cold locator scan**, not a
heap leak:

- The new `font.rs` hook adds the local scan key `scan:font-style-default`.
- The installed seed (`quiet-locators.json`) had only the 16 old entries, so
  the first start after the update had to scan the whole image for the new
  key.
- The scan touches the mapped binary's read-only and executable segments, so
  the kernel keeps those file-backed pages resident in the process. They are
  reclaimable, but they count in RSS/PSS until memory pressure or a restart.

The launcher points `XDG_CACHE_HOME` at
`$XDG_DATA_HOME/discord-phoenix/cache`, so the cache is
`~/.local/share/discord-phoenix/cache/discord-phoenix/quiet-locators.json`,
not the older `~/.cache/discord-phoenix` copy.

## Evidence

| Sample | RSS | PSS | `RssFile` | Binary PSS | VRAM |
| --- | ---: | ---: | ---: | ---: | ---: |
| Cold-scan start, ~3 min | 627,084 kB | 594,379 kB | 501,768 kB | ~400,000 kB | 70,112 KiB |
| Warm-cache restart, 13 s | 395,336 kB | 362,453 kB | 273,336 kB | 204,756 kB | 70,112 KiB |

The warm restart used the same loader and the same app; only the locator cache
changed. Anonymous memory fell from 125,308 kB to 121,992 kB, so the drop is
all file-backed binary pages. Heap, SQLite mmap (`cache.sqlite` ~28.9 MB), and
the GPU driver were unchanged.

## Fix

- The warm cache was copied to the shipped seed:
  `discord/desktop/native/quiet-locators.json`, **22,147 bytes**, SHA-256
  `2aa1521220a77af07fac4b0c031df5e3bc4528b5f3c9789f1e2502be3107b9c7`, 17
  entries including `scan:font-style-default`.
- A clean install now starts with the new key cached and does not cold-scan
  the binary. Existing clients that already cold-scanned keep the pages until
  a normal restart; no loader restart is needed while a call is active.
- No `MADV_DONTNEED` or forced reclaim was added. The pages are clean
  file-backed mappings, and the loader's existing no-forced-reclaim rule
  still applies.

## Second seed miss after the code-size work

Removing `flub` changed `crates/sigs/src/registry.rs`, so
`phoenix_sigs::SOURCE` changed from `3b0ee7f2…` to `3c4dd7b3…`. The seed key
includes that hash, so the installed 17-entry seed stopped matching and the
next start cold-scanned again: the final `980c1047…` loader settled at
**608,672 kB RSS / 577,556 kB PSS** with **119,060 kB** anonymous after
1:57. The runtime cache written by that start has the correct key.

The seed was regenerated from a fresh sandbox start of the final loader:
**22,147 bytes**, SHA-256
`7045b45bd17b70ab63bcbc20505f0b0b82f42999f03d94173e590dd2b06e90c9`, key
`21:2498:3c4dd7b370cbdc43:467412408:7171117527284592882`, 17 entries. Six
sandbox starts with that seed reused all 17 and prepared in **4.27 ms
median** (3.91–4.60 ms). A clean install no longer cold-scans; clients that
already scanned keep the file-backed pages until a normal restart.

## Follow-up

If a future local scan key is added without updating the seed, the first start
will repeat this one-time page-in. Bump the seed whenever `locs::find_bytes`
gains a key.
