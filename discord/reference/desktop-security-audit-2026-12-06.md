# Desktop security audit, December 6, 2026

## Scope and method

Read-only review of the loader, seed and locator-cache trust, launcher,
rootless and system installs, `quietctl.py` and the patch gates. A free Tinsel
Alpha run returned a progress trace with the same leads; the free Flint 1.1
retry timed out without a report. `claude-codex` verified the prior findings
and the hardening posture. No file, package or running process was
changed.

## Previous findings status

| Finding | Status |
| --- | --- |
| `alloc_or_oom` null dereference | Hardened: `settings.rs:423-425` logs and aborts instead of dereferencing null. The abort is deliberate; a null return cannot proceed safely. |
| Unchecked APS2 shifts in the offline parser | Fixed: `crates/sigs/src/file.rs:534-550` rejects truncation and overlong varints. |
| Missing directory-owner checks in the launcher | Fixed: `arch/discord-phoenix.sh:39-57` checks owner and group/other write on every writable path; the loader, seed and helper are checked too. |
| Missing `catch_unwind` around UI detours | Fixed: the gateway, `Div::id`, `TextBlock`, settings, font, counts and HTTP detours catch and forward. |
| Stale documentation claims | The current desktop README and CLAUDE/AGENTS descriptions match the 2498 loader; the remaining `1,201,880` references describe the packaged `fe7cf2fe…` loader, not the installed `051725a6…` one. |

## Current posture

- The loader only patches the exact 2498 build ID, checks every stock byte
  sequence before writing, and leaves a site stock on a mismatch. There is no
  JavaScript runtime, remote fetch or second host.
- The locator cache is user-owned under `$XDG_CACHE_HOME` and bound to the
  Discord file size, build ID, `locs::VERSION` and `phoenix_sigs::SOURCE`; a
  bad cache falls back to a scan. The packaged seed is root-owned and copied
  with mode 0600 after `file_safe`/`dir_safe` checks.
- `quiet.json` is created 0600 and capped; an invalid file fails closed.
  `read_private_file` opens with `O_NOFOLLOW`/`O_NONBLOCK`, requires a regular
  file owned by the effective user, rejects group/other write (or access when
  private), and caps the size; `QUIET_CONFIG` goes through it. The font lookup
  tries `/usr/bin/fc-match` and `/bin/fc-match` first and falls back to `PATH`
  only if neither absolute binary exists; the target Arch system has the
  absolute path. `SLEEPY_SYSTEM_FONT` is an explicit user override.
- Unsafe FFI sites check nulls and the GPUI style path refuses a `Div` whose
  constructor writes past the 0x100-byte runtime buffer.

## Verifier

`claude-codex` confirmed the prior findings are fixed and found no high issue.
The private-file helper is confirmed: `O_NOFOLLOW`, regular-file and owner
checks, mode checks and a size cap; `QUIET_CONFIG` uses it. The remaining
trust boundary is same-user cache and config writes, which the loader cannot
distinguish from the user.

## Residual risks and recommendations

1. **Same-user cache poisoning is outside the security boundary.** Any process
   running as the user can write the locator cache and `quiet.json`; the loader
   recovers by scanning or failing closed, but it cannot distinguish a
   malicious same-user file. Document that boundary; do not add a daemon.
2. **Fuzz the seed and APS2 parsers.** The parser rejects truncation, but a
   coverage-guided pass over `quiet-locators.json` and a malformed
   `liblibdiscord_wasm_host.so` would confirm no panic or over-read before a
   cache-format bump.
3. **Keep cache writes atomic and 0600.** The launcher already uses
   `mktemp`/`install`/`mv`; keep that pattern if the seed or locator cache
   schema changes.
4. **Run `cargo audit` on the locked graph** before the next release. The
   December 2 pass found no advisories; refresh it with the seed change.

No high-severity issue was found in this pass. The remaining work is
hardening and documentation, not a security fix.
