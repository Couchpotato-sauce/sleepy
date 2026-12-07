# Desktop loader audit, December 6, 2026

## Scope and method

Read-only review of `discord/desktop/source` (Rust), `quietctl.py`, the
launcher, `build.sh` and the install scripts. The free Tinsel Alpha retry
returned five findings for the loader; the desktop security and performance
notes cover the earlier Flint passes. The audit did not run the client or a
release binary.

## Findings and dispositions

- **Duplicate helper (fixed).** `contains_ignore_ascii_case` existed verbatim
  in `divhide.rs` and `filters/http.rs`. It is now one `pub(crate)` helper in
  `lib.rs`, called from both modules.
- **Missing doc comment (fixed).** `config::path()` now states the absolute
  `QUIET_CONFIG` override contract in a `///` comment.
- **Decoration matcher (measure-first).** `is_decoration` runs eleven
  case-insensitive scans over each Div id. A one-pass matcher is a candidate;
  no measured draw-time regression justifies the hot-path change yet.
- **Crash argv walk (verified safe).** `is_handler` reads at most four
  pointers and stops at the first NUL; each string is only dereferenced after
  the NUL check, so a short vector cannot read past its terminator.
- **HTTP string reads (accepted).** `read_str` rejects a null or low pointer,
  a length above the capacity and a length above 64 KiB. The `RawVec` comes
  from the exact build's request layout, so the same-user host is trusted;
  adding a `checked_add` here would not prove the mapping and would cost the
  hot path.

## Security review

- `cargo audit` reports no advisories for the desktop workspace's 23 crates.
- The unsafe surface is the GPUI and HTTP ABI detours; each is build-ID and
  prologue gated and wraps its body in `catch_unwind`. The previous audit's
  `extern "Rust"` and shared-layout findings remain design risks, not new
  issues.
- No new shell injection path was found; the launcher already quotes its
  variables and rejects unsafe directories.

## Style

`rustfmt --check` does not match the tree's three-space house style, so the
audit did not reformat it. The two comment fixes above follow the Google
developer style guide; no `we`/`I` or exclamation-mark comments were added in
this pass.

## Verification

`cargo test -p sleepy-quiet`: 74 passed; clippy with `-D warnings` is clean.
The HTTP candidate-loop change keeps the 2498 locator at `0xb2e8519` with the
same request and result layouts.

## December 7 final audit

Tinsel reviewed the uncommitted 100825 port and the new recipe and trace
files. Fixed in this pass:

- Pending-count cache validation fails closed for unverified builds.
- The shared call index includes the build ID.
- The HTTP guild-channel response marks bare channel arrays and preserves
  other flag bits, with a test.
- Bracketed IPv6 host literals parse without splitting at the first colon.
- A duplicate `SAFETY` line, a split import, a misleading anchor label and
  guarded `expect`s were cleaned up.
- The trace README requires a clean `git diff` before a `sudo` run, documents
  `scroll-switch`, and warns about key residency.
- Changelog and reference claims that the hoist and bottom jump were fixed now
  say unresolved.

Accepted: the 64 MiB gateway and 16 MiB response bounds stay documented
fail-open limits; the recursive gateway walks rely on serde_json's depth limit;
the 2498/100825 recipe files share data declarations; the fused-walk and
decoded-call allocation ideas stay measure-first.

Verification: 79 `sleepy-quiet` tests pass, clippy with `-D warnings` is clean,
`cargo audit` reports no vulnerabilities, and `sigscan check` returns 22 OK and
the five known misses. The final loader is `82df11af…` (1,197,328 bytes).
