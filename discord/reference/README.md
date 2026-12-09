# Reference notes

Dated notes hold evidence and measurements for the current desktop build.
They are not user guides; the changelog and the top-level README are.

## Current build

- [Phoenix 2.0.101081 port](desktop-101081-port-2026-12-09.md) — build,
  locator recipes, artifacts and gates.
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
- [Sunbird and Gerrit review](sunbird-gerrit-2026-12-09.md) — upstream
  changes considered for the port.
- [Embed font fix](desktop-embed-font-2026-12-09.md) — the `resolve_font`
  family swap, its locator and the sandbox checks.
- [Branch audit](desktop-branch-audit-2026-12-09.md) — Linux-only cleanup,
  dead and duplicate code, unsafe boundaries and the applied fixes.
- [`--help` aborts](desktop-crash-2026-12-09.md) — the two VAAPI exit races
  and why they are not a loader crash.

## Historical

Older dated notes stay in place for their measurements. Notes that describe
the 2498 or 100825 trees are porting references only; they are not current
behaviour.
