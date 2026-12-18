# Reference notes

Dated notes hold evidence and measurements for the current desktop build.
They are not user guides; the changelog and the top-level README are.

## Current build

- [Desktop target port](desktop-target-2026-12-18.md) — current canary
  build recipes, seed, artifacts and validation.
- [Desktop audit, December 18](desktop-audit-2026-12-18.md) — ASVS 5.0,
  CWE, style and size review; applied fixes and remaining boundaries.
- [Upstream Phoenix mods review, December 18](desktop-upstream-2026-12-18.md) —
  new astral, sunbird, phencord and patcher commits checked against the current desktop and Android targets, with the two Android
  ports recorded.
- [Phoenix 2.0.101729 port and audit fixes](desktop-101729-2026-12-15.md) —
  previous canary build and port history.
- [Desktop and Android telemetry audit](telemetry-audit-2026-12-15.md) —
  Muse Wonder 1.0 findings, applied fixes, residual alternate transports
  and the new upgrade gates.
- [Desktop loader size and speed](desktop-loader-size-2026-12-15.md) —
  build-std, RELR and `opt-level = "z"` measurements, Huffman evaluation,
  Astra cleanup and the final 912,000-byte loader.
- [Upstream Phoenix mods review, December 15](desktop-upstream-2026-12-15.md) —
  recent changes in astral, sunbird, phencord, ProtonDev-sys and the other
  checkouts, checked against 101729 and 360201.
- [101605 voice rows and menu scrolling](desktop-voice-ui-101605-2026-12-14.md) — previous
  loader, branch targets, offline replay, and remaining live checks.
- [Phoenix 2.0.101605 port](desktop-101605-2026-12-14.md) — previous canary build,
  access gate, settings/GPUI recipes, tag branches, HTTP/persist/count
  recipes, original channel sites, artifacts, and gates.
- [Upstream review, December 14](desktop-upstream-2026-12-14.md) — recent
  changes in sunbird, astral, phencord, DiscordPhoenixPatcher and the other
  checkouts, checked against 101605 and 360200.
- [Phoenix 2.0.101441 port](desktop-101441-2026-12-11.md) — the previous
  canary build; kept for its measurements.
- [101441 audits](desktop-101441-audits-2026-12-11.md) — ASVS/CWE/style,
  unsafe and memory reviews; applied fixes, rejected ideas and accepted
  boundaries for desktop and Android.
- [Phoenix 2.0.101368 port](desktop-101368-2026-12-10.md) — the previous
  canary build; kept for its measurements.
- [Desktop and Android audit](desktop-101368-audit-2026-12-10.md) — the
  December 10 ASVS/CWE review, applied fixes and accepted risks.
- [Security audit](desktop-security-audit-2026-12-09.md) — dependencies,
  unsafe boundaries and ASVS/CWE/OWASP review.
- [Performance audit](desktop-perf-audit-2026-12-09.md) — prepare time,
  binary size and the release profile.
- [String and size audit](desktop-string-size-audit-2026-12-09.md) — packed
  filter tables and duplicate literals.
- [Muse security and performance audit](desktop-muse-audit-2026-12-09.md) —
  applied panic boundaries and rejected size ideas.
- [VC-list jitter review](desktop-vc-jitter-2026-12-09.md) — voice-summary and
  voice-category-anchor hides, the joined-channel NOP and model passes.
- [Desktop and Android audits](desktop-audits-2026-12-10.md) — separate
  performance, security and cleanliness audits, applied fixes and accepted
  risks.
- [Desktop UI cleanup](desktop-ui-2026-12-10.md) — channel-list marker,
  seek and reveal sites, boost header skip, Checkpoint promo and profile
  divider hides, and the old-build removals.
- [Desktop memory and VRAM](desktop-memory-2026-12-10.md) — the running
  client's PSS breakdown, its DRM memory, the post-READY and periodic trims,
  the SQLite cache override and the lld ICF size saving.
- [Sunbird and Gerrit review](sunbird-gerrit-2026-12-09.md) — upstream
  changes considered for the port.
- [Embed font fix](desktop-embed-font-2026-12-09.md) — the `resolve_font`
  family swap, its locator and the sandbox checks.
- [Branch audit](desktop-branch-audit-2026-12-09.md) — Linux-only cleanup,
  dead and duplicate code, unsafe boundaries and the applied fixes.
- [`--help` aborts](desktop-crash-2026-12-09.md) — the two VAAPI exit races
  and why they are not a loader crash.

## Historical

Older dated notes stay in place for their measurements. The
[101441 port](desktop-101441-2026-12-11.md), the
[101081 port](desktop-101081-port-2026-12-09.md) and the notes that describe
the 2498 or 100825 trees, and the [101368 port](desktop-101368-2026-12-10.md),
are porting history only; the loader accepts the current desktop target from `target.conf` and nothing
else. Older extracted trees are removed; the running client's previous tree
stays until it restarts.
