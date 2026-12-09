# Desktop loader security audit, December 9, 2026

## Scope and method

Read-only review of the 2.0.101081 loader sources in
`discord/desktop/source`, the installed artifacts and the diff since the
December 6 audit. Findings are mapped to OWASP ASVS 5.0, the CWE Top 25 and
the OWASP Top 10. The review covered the `LD_PRELOAD` interposers, unsafe
Rust/FFI, patch-site validation, locator cache/seed trust, file modes and
paths, JSON bounds, dependency advisories and privacy logging. No payloads,
headers or account data were inspected.

## Findings

### 1. Fixed: `serde_json` denial-of-service advisories

`cargo audit` reported three vulnerabilities in `serde_json 1.0.154`:
RUSTSEC-2026-0649 (RawValue validation), RUSTSEC-2026-0650 (stack overflow
parsing untrusted `Value`) and RUSTSEC-2026-0659 (non-UTF-8 bool map-key error
text). The loader parses gateway and HTTP payloads, so the stack-overflow
advisory is in scope. Updated to `serde_json 1.0.157` and `serde 1.0.230`
(the 1.0.229 family was yanked). `cargo audit` now exits 0 with no findings.

### 2. No new issue: unsafe FFI and detours

Every `#[unsafe(no_mangle)]` interposer and every hook detour was rechecked.
Pointers are null-checked, lengths are bound-checked, and the new second
`Div::id(ElementId)` detour reuses the same `element_name` validation: the id
tag is restricted to the two known variants, the name length is 1–63 bytes,
and the name must point into a non-writable, non-executable image segment.
The detours run before Discord's threads or forward the caller's own
arguments unchanged. No CWE-476, CWE-787 or CWE-416 path was found. The
style-default font detour was removed, so the loader no longer writes through
a second `StyleRefinement` entry point; the remaining `Div` and `TextBlock`
writes keep their existing checks.

### 3. No new issue: patch-site validation

`store_persist`, the voice-pin NOP, the five server-tag sites and the
relationship tally still require the exact 101081 build ID, function bounds
and the surrounding bytes before writing. The voice-pin site also requires
the enclosing producer start and a 16-byte id-load/compare/jump shape;
`SLEEPY_NO_VOICE_PIN=1` leaves it stock. `ElementId` hooks require the checked
prologue plus the `add r12, 0x390` style-offset sequence, and now accept one
or two matching monomorphizations only; more candidates stay unhooked. Failed
validation leaves the client stock. No CWE-20 or CWE-682 finding.

### 4. No new issue: cache and seed trust

The seed and cache are read with `O_NOFOLLOW`, a size cap and `0600`
expectations. Addresses are rebased by the image base and every cached hit is
revalidated against the image before use. The cache key covers the image size,
build ID, `locs::VERSION` and the signature-source hash. A cached empty scan
is now reused as a recorded miss; the same key makes that safe. The launcher
still refuses symlinked or writable-by-others config, cache, seed and helper
paths.

### 5. No new issue: JSON bounds and logging

Gateway bodies are capped at 64 MiB; config, seed and cache reads have their
own limits; unparseable payloads pass through unchanged. Logs emit event
names, counts, component ids and fixed error text only. No invoke frames,
dispatch frames, headers, tokens, screenshots or chat content are logged.

### 6. Residual risk: duplicate gateway-table preference

The 101081 domain table appears twice: a full 91-entry table and a stray
one-entry `READY_SUPPLEMENTAL` registration. The registry now walks the larger
table first and keeps its handler. If two equally sized tables disagree, the
locator fails closed. The heuristic is exact-build gated and is documented;
it is not a remote input.

### 7. Residual risk: same-user cache and config

A same-user process can replace the cache or `quiet.json`; the loader trusts
both after its mode checks. This is the existing local-account trust model,
not a new finding.

## Muse hardening pass

The Muse Wonder security agent's medium findings were applied: the gateway
host call and the HTTP poll now run inside `catch_unwind` with fail-closed
lookups; more than two `Div::id` prologue hits leave every candidate stock;
the Android constructor, row reset and UI batch cap fail closed; the APK
download filename is contained; the Mach-O segment size is capped; and the
code-patch window clears `PROT_EXEC`. The supply-chain pin, build-script temp
names and the disclosed Keystore tradeoff remain documented rather than
changed. See the [Muse audit](desktop-muse-audit-2026-12-09.md).

## ASVS, CWE and OWASP mapping

| Area | Reference | Result |
| --- | --- | --- |
| Input validation and safe parsing | ASVS V5, CWE-20/CWE-400, OWASP A03 | Fixed dependency advisories; bounds and pass-through checks hold |
| Memory safety in unsafe/FFI code | ASVS V5.3, CWE-476/787/416 | No finding; checks are fail-closed |
| Configuration and file trust | ASVS V14, CWE-732, OWASP A01/A05 | No finding; modes, ownership and symlink checks hold |
| Logging and privacy | ASVS V7, CWE-532, OWASP A09 | No finding; no payload or header logging |
| Dependency management | ASVS V14.2, CWE-1104, OWASP A06 | Fixed three `serde_json` advisories and the yanked serde family |

## Google developer style

The changed comments and docs keep second person, sentence case, one line per
change and the existing Keep a Changelog headings. No stale 2498/100825 claim
remains in the current desktop guidance. The new `voiceSummary` key follows
the flat camelCase settings convention.

## Gates

`cargo test -p sleepy-quiet`, the release `phoenix-hook`/`phoenix-sigs` tests,
both strict Clippy runs, `check-fixture.sh` and `cargo audit` pass. The fixture
reports exactly the five known locator misses. These are static and sandbox
results; the live client restart check remains with the user.
