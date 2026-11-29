# Desktop full audit — 2026-11-29

This pass covers the loader workspace, the launcher and the offline tools. The
parallel claude-codex session produced the sidebar audit
([`desktop-sidebar-audit-2026-11-29.md`](desktop-sidebar-audit-2026-11-29.md));
its findings are integrated here. It also started three scoped audit agents
(hook/sigs/sigscan, loader UI/config, packaging/docs); all three ended with
the provider's 429 usage limit before returning findings, so this document
covers those scopes from the final tree. No live client was started, attached
to or restarted.

## Applied

- **Server Boosts.** The sidebar kind-0x0a branch is unconditional, so the
  section never enters the layout vector. The builder header, row and label
  patches also run as an independent second layer, so a surface that builds
  the section directly still skips it. The old registration patch, return hook,
  raw field zeroing, 2233 boost-row/goal helpers and the experiment-based
  hoisting module are removed.
- **Voice order.** Guild `channels` arrays are sorted by `position` with the
  channel id as a stable tiebreak. Positions and the visual experiment are left
  stock. Removing `position` was rejected because the decoder maps an absent
  position to zero, not to the old value.
- **Dead code.** Removed `read_memory`, `PLUGIN_BUNDLE`, `GatewayHandler`, the
  redundant boost/shop id tables, the unused `serde_json/raw_value` feature and
  the duplicate `strip_only`/`strip_and_sort` helpers.
- **Unsafe.** Removed the non-unwinding builder detour and its raw output
  writes. Every remaining unsafe block has a safety comment; the new kind
  branch checks `is_code`, the exact bytes and the target landing site.
- **OWASP.** Blocked-host matching strips URL userinfo; request bodies over
  16 MiB skip parsing; paths are percent-decoded and dot segments resolved
  before matching; log opens reject FIFOs and non-owner files; packed
  relocation counts, groups and segment sizes are capped; staff clears publish
  the tag before the value.
- **Launcher.** A relative `XDG_DATA_HOME` is rejected; a missing `pgrep` is
  treated as a running client instead of deleting queued logs.
- **Caches.** `locs::VERSION` is 6; the seed is regenerated for the current
  sigs source and revalidated before use.
- **Style.** Module declarations, comments and reference names follow the
  project's sentence-case and Google style rules.

## Residual risks

- The launcher still uses `pgrep` and shell path operations; a hostile
  same-user data directory is outside its trust model. Use `openat`-based
  handling if that model changes.
- `TextBlock::new` still assumes two `SharedString` arguments. The tag-first
  guards fail closed for the tested shapes, not prove the ABI.
- HTTP body replacement is unavailable when the host allocator locator misses;
  request URL filters still run.
- The offline `file` parser caps segment sizes at 1 GiB. A malformed PE or
  Mach-O with a larger declared size reports `TooLarge` instead of allocating.
- The host panic across `extern "C"` and the staff write race described in
  [`desktop-unsafe-2026-11-29.md`](desktop-unsafe-2026-11-29.md) remain.

## Validation

- `cargo test -p sleepy-quiet`: 49 passed.
- Stable and nightly workspace Clippy pass with `-D warnings`.
- Release `phoenix-hook` and `phoenix-sigs` tests pass.
- `sigscan check`: the six documented locator misses remain; every other
  locator passes.
- Isolated starts log `boosting: section kind skipped`, `section rows skipped`,
  `section header skipped` and `label blanked`, reuse the seed and exit without
  a fatal signal. `SLEEPY_NO_BOOST_KIND=1` exercises the builder layer alone.
- Loader `43b3465b857c83d463cf1aa17aa5fcc9376e4b02b38edd995bf5ab1c03f86176`,
  1,301,256 bytes; seed
  `040984397114d604f0f8525101ab7f9e38ce14965fb1ec5b1821c3220b676446`,
  22,665 bytes.
