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
