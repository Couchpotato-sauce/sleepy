# Phoenix RAM and VRAM, 2026-12-12

Read-only measurement of the running Sleepy-patched Phoenix 2.0.101441
client (`PID 34617`, started 14:34:16, in a voice call) while the installed
loader was still the previous build. Muse Wonder (max), two Muse Ember 1.1
agents and the Command Code free models were used in parallel; the Wonder
pass produced the quantified result below.

## Method

- `/proc/34617/status`, `smaps_rollup`, `smaps`, `fdinfo` and
  `/sys/class/drm/card0/device/mem_info_vram_used` only.
- Twelve-second sampling; no attach, ptrace, restart or loader replacement.
- No chat content, tokens, headers, frames or account identifiers.
- Datamining tree: `Wumpus-Central/discord-phoenix-datamining`, build
  `20261212115349` (`nativeBuildNumber 3031`, Windows). It is newer than
  101441, so it was used for architecture names only and every claim was
  checked against the 101441 tree.

## Headline numbers

| Measure | Value |
| --- | ---: |
| RSS | 742,032 KiB |
| PSS | 601,281 KiB |
| Anonymous | 263,692 KiB |
| File-backed PSS | 336,048 KiB |
| Private clean | 315,368 KiB |
| Swap | 0 |
| Per-process VRAM | 345,056 KiB |
| per-process GTT | 2,064 KiB |
| System RAM | 30 GiB, 5.6 GiB used |
| GPU | AMD Navi 48, 17,095,983,104 B VRAM, ~1.37 GB system-wide used |

RSS overstates the cost: `libLLVM` alone shows 89,484 KiB RSS but 8,675 KiB
PSS, and `libgallium` 26,648 KiB RSS but 6,081 KiB PSS. The honest
per-process figure is ~590 MiB PSS.

## Findings

1. **The loader is not the cause.** Loader-attributable steady cost is at
   most ~8 MiB: the 1,184 KiB loader image, an SQLite page-cache uplift of
   at most 6,192 KiB over stock, a transient 16 MiB streamed-body buffer,
   and small one-time leaks. The locator index is freed and the periodical
   trim returns free arena pages. The loader owns no DRM file.
2. **VRAM is call churn, not growth.** Per-process VRAM fell from
   342,692 KiB to 241,828 KiB in 72 s and then held near 242 MB while video
   threads dropped from 24 to 21. GTT stayed at 2,064 KiB. No monotonic
   growth appeared.
3. **The RAM floor is touched code.** The main binary's `r-xp` mapping is
   206,192 KiB resident (83.8% of its 246,128 KiB VM), its read-only data is
   another 43,792 KiB, and `cache.sqlite` is a 32,768 KiB read-only file
   mapping. Those clean pages are reclaimable; they are not dirty memory.
4. **The variable part is heap and anonymous memory.** `[heap]` is about
   96,760 KiB and `[anon]` about 144,868 KiB, largely Private_Dirty. It
   breathes by roughly 12 MiB with video-thread churn and did not grow over
   the sample window.
5. **Disk caches do not explain RAM.** The media cache is 359 MiB on disk
   (15,132 files) but no media file is mapped in this process. Purging it
   frees disk, not RAM or VRAM.
6. **Call helpers sit outside the headline PID.** Five
   `discord-openh264-helper` children used about 55 MiB PSS together and
   exit with the call; they belong in a cost-of-call figure, not in the
   590 MiB PSS.

## What the newer build adds (structure only)

The datamining tree exposes `memory_release` (level, released, pressure),
`hidden_purge`, media loader/decode pools (`media_load`, `media_decode`,
`perf::image` with `kib`/`forgot`), `gpu_texture` sizes, `decode_cap`
fields and `gpu_residency`. These are useful measurement hooks after the
call; the newer build's diff is entirely after 101441, so none of it is a
patch for this build.

The independent passes agreed on the headline: Muse Ember A measured the
RAM plateau and bounded loader share, Muse Ember B measured the VRAM
sawtooth, glyph-cluster checked the cache and stream bounds,
beam-contributor audited the loader paths, subq-savant found no
post-101441 diff that applies, and crux-alpha mapped the upstream release
and media targets. One unproven loader-side candidate remains from
beam-contributor: the font swap overwrites a heap `SharedString` without
releasing its `Arc`, but the Discord families are normally inline, so the
magnitude is unknown. Crux also rejects `desktop-oop-media`: out-of-process
media needs a second process and conflicts with the no-daemon rule.

## Next evidence, not a patch

After the call, relaunch on the same binary and record an idle baseline,
then a voice-only call and a video call. Enable the binary's existing
`perf::mem`, `perf::image`, `media::decode` and `gpu_texture` counters for
that run. Only then decide whether to pursue a received-video tile cap or
an image-cache budget; both are unproven until those counters name the
field. Leaving the loader alone during the call is the correct action.
