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
  filter tables, duplicate literals and the Android token cache.
- [Muse security and performance audit](desktop-muse-audit-2026-12-09.md) —
  applied panic boundaries, Android reset/cap fixes and rejected size ideas.
- [VC-list jitter review](desktop-vc-jitter-2026-12-09.md) — voice-summary and
  voice-category-anchor hides, the joined-channel NOP and model passes.
- [Sunbird and Gerrit review](sunbird-gerrit-2026-12-09.md) — upstream
  changes considered for the port.

## Historical

Older dated notes stay in place for their measurements. Notes that describe
the 2498 or 100825 trees are porting references only; they are not current
behaviour.
