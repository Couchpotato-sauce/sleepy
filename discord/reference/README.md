# Reference notes

Dated notes hold evidence and measurements for the current Android build.
The changelog and the top-level README are the user guides.

## Current build

- [Current Android target port](android-target-2026-12-18.md) —
  tracker inputs, unlock rename, patch results, notification push-host fix,
  build-expiry bypass, ChildSubset and bloat parity, Astra black-screen review,
  artifacts, residuals and pending device checks.
- [Android audit, December 18](android-audit-2026-12-18.md) — ASVS 5.0, CWE,
  style, APK size and runtime review; applied fixes, residuals and metrics.
- [Astra black-screen review](android-blackscreen-2026-12-18.md) and
  [phone A/B plan](android-blackscreen-phone-2026-12-18.md) — ranked
  sink findings, validation, fixed `SleepyProbe` diagnostics
  (`android-blackscreen-probe.patch`), control build
  (`android-blackscreen-control.patch`) and event watcher
  (`android-blackscreen-watch.py`).
- [Discord 360201 rebase and call-switch hardening](android-360201-2026-12-15.md) —
  previous target, kept for its measurements and device history.
- [Android telemetry audit](telemetry-audit-2026-12-15.md) — Muse Wonder 1.0
  findings, applied fixes, deliberate residuals and upgrade gates.
- [Discord 360200 rebase](android-360200-2026-12-14.md) — previous target,
  kept for its measurements.
- [Call switch and voice drawer](android-call-switch-drawer-2026-12-14.md) —
  native voice panel, dock, drawer and prejoin ids, the sink fix, tests and
  the pending phone check.
- [Discord 359209 rebase](android-359209-2026-12-11.md) — the previous
  target, kept for its measurements.
- [Discord 359207 rebase](android-359207-2026-12-10.md) — the previous
  target, kept for its measurements.
- [Security and performance audit](android-audits-2026-12-09.md) — ASVS,
  CWE, OWASP, Google style, dependencies and the token-cache measurement.
- [Branch audit](android-branch-audit-2026-12-09.md) — desktop leftovers,
  duplicate target keys, split verification and the no-JS gate.

## Historical

Older dated notes stay in place for their measurements. Notes for 359209 and
earlier describe superseded profiles; the patch suite accepts only the current Android target.
Retired build material has been removed; the current target evidence is in
the new note.
