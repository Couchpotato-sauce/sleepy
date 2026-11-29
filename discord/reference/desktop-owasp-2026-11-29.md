# Desktop OWASP audit — November 29, 2026

## Scope

The audit covers the tracked desktop client:

- `discord/desktop/native/sleepy-quiet-src/` (loader source)
- `discord/desktop/native/quietctl.py` (settings CLI)
- `discord/desktop/arch/discord-phoenix.sh` (launcher)
- `discord/desktop/install-user.sh` (rootless installer)
- the gateway, HTTP and settings paths reached from the loader

The loader is a local `LD_PRELOAD` library in the user's own process. There is
no network listener, no daemon, no webview and no JavaScript runtime.

## Summary

| OWASP category | Verdict | Evidence |
| --- | --- | --- |
| A01 Broken access control | Pass | The loader acts only when `/proc/self/exe` is `discord-phoenix`; child processes pass through the interposers. |
| A02 Cryptographic failures | Pass | The loader has no cryptography or key storage. Discord owns the token and the `0600` secrets file. |
| A03 Injection | Pass with controls | URLs are matched by exact Discord authority and `/api/vN/` path; gateway and HTTP bodies are parsed with size caps. |
| A04 Insecure design | Pass with controls | No JavaScript runtime, no second host, no plugin catalog; unsafe seams have checked tags and lengths. |
| A05 Security misconfiguration | Pass | Install files are `0600`/`0700`; logs go to `/dev/null` by default; no debug listener. |
| A06 Vulnerable components | Not fully checked | The workspace pins crates in `Cargo.lock`; `cargo audit` is not installed in this environment. |
| A07 Authentication failures | Not applicable | The loader does not authenticate users; Discord owns the session. |
| A08 Software and data integrity | Pass with controls | Locator seeds are keyed to the image and revalidated; cache writes are atomic and reject symlinks. |
| A09 Logging and monitoring | Pass | The default log is off; debug paths strip query strings; tokens and headers are never logged. |
| A10 SSRF | Pass | HTTP filtering only recognizes exact Discord hosts; unrelated URLs pass through untouched. |

## Fixed in this pass

- Gateway names and payloads larger than 16 MiB are rejected before the
  UTF-8 scan, so the filter cap cannot be bypassed by a giant host buffer.
- The locator cache, settings file and font cache use a process-unique
  temporary name and `O_NOFOLLOW`. A second instance cannot interleave a
  half-written cache into the atomic rename.
- Safety comments now cover every `unsafe` block; the workspace enables
  `clippy::undocumented_unsafe_blocks`.

## Confirmed controls

- `claim()` limits hooks to the client process. `open64`, `openat64`,
  `posix_spawnp` and `execvp` pass through in every other process.
- Log redirection strips `O_CREAT` and `O_EXCL` before opening `/dev/null`.
  The loader never opens a writable log path by default.
- The API matcher requires an exact Discord authority and an `/api/vN/` path.
  A search for `track`, `trial` or a tracker host is not dropped by a
  substring match.
- Gateway and response bodies larger than their caps are forwarded unparsed.
  Malformed UTF-8 and unknown enum tags fail closed.
- Locator cache reads reject symlinks, files over 1 MiB, and addresses below
  `0x10000`; saved values are revalidated before any code write.
- The settings page builds only static `SharedString`s and writes `quiet.json`
  with `0600` permissions.
- The installer sanitizes `HOME` and the app root, writes through a temporary
  file, and replaces files by rename.

## Residual risks

- Host Rust ABIs are declared as `extern "C"`. The four interposed libc
  functions use the C ABI; the Discord-internal hooks rely on the x86-64 SysV
  register layout for the supported builds.
- The settings `Switch` description is written directly; a host setter would
  be safer if its ABI is located.
- `TextBlock::new` is assumed to take two `SharedString` arguments. The
  tag-first guards fail closed for the tested wrong shapes but do not prove
  the ABI.
- `cargo audit` was not available. Run it in CI or when the tool is installed.
- The optional Vulkan paint layer is removed, so the painted fallback is no
  longer part of the threat surface.

## Verification

- `cargo test -p sleepy-quiet`: 45 passed.
- `cargo clippy -p sleepy-quiet --all-targets --all-features -- -D warnings`:
  clean.
- `cargo clippy` with `undocumented_unsafe_blocks`: clean.
- `discord/desktop/native/quietctl.py` compiles with `python3 -m py_compile`.
