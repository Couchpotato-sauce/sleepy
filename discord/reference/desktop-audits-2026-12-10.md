# Desktop and Android audits, December 10, 2026

Three independent read-only audits ran after the Canary-only and 359207-only
cleanup. This note records what each found, what was fixed and what remains
accepted. The installed artifacts are loader `48ad3157…` (1,211,376 bytes),
seed `de389f9b…` and package `0.1.0.101368-8` (`7e100833…`).

## Performance

Fixed:
- The streamed-body `malloc_trim` now runs after `on_response` has built and
  freed the JSON DOM, not before it.
- The post-READY trim now runs after the host's READY handler, so it can
  return READY-built free pages.
- The HTTP marker prefilter covers the HTTP-only shop and promo keys
  (`offers`, `announcements`, `categories`, `products`, `items`, `skus`,
  `collections`, `purchases`, `entitlements`, `balance`, `storefront`).

Accepted and measured later:
- The stream wrapper copies each watched body once and buffers up to 16 MiB.
  This is the cost of filtering streamed responses; `SLEEPY_NO_STREAM_FILTER=1`
  removes it. Measure `smaps_rollup`, `VmHWM` and `perf stat` on a search/
  scroll workload before changing the cap.
- Per-element classification now runs the full classifier on the tuple hook
  and a longer tag prefix list. The audit estimates 0.5–2 µs per call and
  recommends an unstripped build plus `perf record` before any rewrite.
- `MALLOC_ARENA_MAX=2` is a deliberate RSS/contention trade and is now
  overridable for A/B runs.

## Security

Fixed:
- The stream wrapper re-emits the host's own end item after a filtered chunk
  instead of fabricating one.
- A panicking host `poll` now writes the located pending tag instead of
  returning an unclassified result buffer.
- The locator-cache temporary file opens with `O_CLOEXEC`.

Accepted with rationale:
- The inner `dyn Stream` item layout (tag at 0, `Bytes` at +8, pending tag
  `u64::MAX`) is verified by hand for this build, not machine-located. Unknown
  tags pass through and stop collection, so a layout change fails open.
- The request body's `Bytes` payload shape is inferred by the request locator;
  replacing a request body remains behind the located host allocator and the
  exact tag checks. A future locator can prove the payload stores.
- `owned_bytes_to_mut` still aborts if host code converts a loader-owned
  `Bytes` to `BytesMut`; the audit found the `BytesMut::from` path bypasses the
  `is_unique` guard. No host caller is known on 101368; revisit if one appears.
- A protection-restore failure after a batched patch reports a write failure
  although the bytes are live. The fail-closed validation keeps the site
  unchanged otherwise.

Verified safe by the audit: the `Bytes`/`Vec` ABI mirrors, the size-0 wrapper
vtable (Rust skips zero-size deallocation), `to_vec` ownership, the send and
poll null/tag checks, the channel-scroll and boost-header write guards, the
ElementId decoder, and the config/log file hardening.

## Cleanliness

Fixed:
- The desktop skill, CHANGELOG, current 101368 notes, desktop README
  measurements and Android changelog/TASKS/README/dist notes now agree on the
  installed builds and hashes.
- Removed the inert **Hide message request counts** row and its helper
  default; 101368 has no message-request badge path.
- Deleted the old Arch packages, leaving only `0.1.0.101368-8`, and removed
  the old 100825 trace tooling.

Remaining follow-up, not behavior changes:
- The non-101368 fallback branches in `sigs/src/desktop.rs` are unreachable
  because the runtime refuses any other build; they can be removed in a
  dedicated locator cleanup.
- The composer startup hook still records a known miss; the Div rules hide
  the gift ids, so removing the startup path would not change 101368
  behavior.

## Android

Fixed: the optional-registry comment names the 359.7 host, the changelog no
longer says 359204 is the supported build, removed-build open tasks are
retired, the staged APK size is 241,763,465 bytes, and the dist/reference
notes no longer claim a deleted `archive/` directory. The audit sampled the
install and gate scripts and found no injection or privilege issue.

## Gates after the fixes

90 loader tests, strict Clippy, the release hook/signature tests, 14 launcher
tests and `cargo audit` pass. `check-fixture.sh` accepts 101368 with five
known misses. A seeded sandbox installs the four channel-scroll routes, the
boost-header skip, the access gate, the HTTP hooks and the 8,192 KiB SQLite
cache, then prepares in 3.27–3.52 ms.
