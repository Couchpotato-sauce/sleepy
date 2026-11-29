# Desktop OWASP audit — November 29, 2026

## Scope

The audit covers the tracked desktop client:

- `discord/desktop/source/crates/sleepy-quiet/` (loader source)
- `discord/desktop/native/quietctl.py` (settings CLI)
- `discord/desktop/arch/discord-phoenix.sh` (launcher)
- `discord/desktop/install-user.sh` (rootless installer)
- the gateway, HTTP and settings paths reached from the loader

The loader is a local `LD_PRELOAD` library in the user's own process. There is
no network listener, no daemon, no webview and no JavaScript runtime.

## Summary

| OWASP category | Verdict | Evidence |
| --- | --- | --- |
| A01 Broken access control | Low | The loader acts only when `/proc/self/exe` is `discord-phoenix`; child processes pass through the interposers. The local cache and seed are user-owned and checked. |
| A02 Cryptographic failures | Low | The loader has no cryptography or key storage. Discord owns the token and the `0600` secrets file. |
| A03 Injection | Low | URLs are matched by exact Discord authority and `/api/vN/` path; embed rewrite domains are validated; gateway and HTTP bodies are capped. |
| A04 Insecure design | Low | No JavaScript runtime, no second host, no plugin catalog; unsafe seams have checked tags and lengths; absolute environment paths only. |
| A05 Security misconfiguration | Low | The installer sets `umask 077` and explicit directory modes; config and cache files are `0600`; logs go to `/dev/null` by default. |
| A06 Vulnerable components | Not fully checked | The workspace pins crates in `Cargo.lock`; `cargo audit` is not installed in this environment. |
| A07 Authentication failures | Not applicable | The loader does not authenticate users; Discord owns the session. |
| A08 Software and data integrity | Low | Locator seeds are keyed to the image, revalidated and opened without symlinks; cache writes are atomic and private. |
| A09 Logging and monitoring | Low | The default log is off; debug paths strip query strings; tokens and headers are never logged; log redirection covers the `open64`/`openat64` calls the app uses. |
| A10 SSRF | Low | HTTP filtering only recognizes exact Discord hosts; unrelated URLs pass through untouched. |

## Fixed in this pass

- Environment paths (`HOME`, `XDG_*`, `LIBDISCORD_DATA_DIR`, `SLEEPY_LOG_PATH`,
  `QUIET_CONFIG`) must be absolute. A relative value falls back to the
  per-user default instead of trusting the working directory.
- Parent directories are chmodded only when the loader or the CLI created
  them. An existing `$HOME` or shared directory keeps its mode.
- Config, locator cache and font cache reads open with `O_NOFOLLOW`, check the
  file descriptor with `fstat`, require a regular file owned by this user, and
  enforce a size cap. FIFOs, devices and symlinks are rejected.
- The locator cache, settings writer and font cache use process-unique
  temporary names and `O_EXCL`; a concurrent instance cannot interleave a
  partial file into the rename.
- The installer sets `umask 077`, creates the library directory `0700`, checks
  that the target directories belong to the user, installs the locator seed
  `0600`, and writes the desktop entry through a temporary file.
- `fc-match` resolves through `/usr/bin/fc-match` or `/bin/fc-match` when
  present, not an arbitrary `PATH` entry.
- The gateway name and payload cap (16 MiB) now applies before the UTF-8 scan.
- The in-flight response table drops new entries after its 64-entry ceiling
  instead of growing without bound.
- Embed rewrite domains must be valid hostnames: no userinfo, port, path or
  empty label.
- The Sentry patch writes a temporary file, fsyncs and renames, preserving the
  binary mode.
- The launcher escapes the app root before using it in `pgrep` and passes `--`
  to `grep`.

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
- Locator cache reads reject symlinks, non-regular files, other owners, files
  over 1 MiB, and addresses below `0x10000`; saved values are revalidated
  before any code write.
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
  tag-first guards fail closed for the tested shapes, not for every wrong
  shape.
- HTTP path matching uses the raw path. A percent-encoded or dot-segment path
  can weaken the promo and analytics filters; normalize before matching in a
  future pass.
- The poll detour treats any word that is not pending or error as a completed
  response. The located layout has no separate Ok tag; an unknown host variant
  could make the status/body reads wrong.
- `fc-match` still falls back to `PATH` when neither absolute path exists.
- `cargo audit` was not available. Run it in CI or when the tool is installed.
- The prebuilt loader is reproducible from `discord/desktop/source`; the
  published workspace builds the same `49962c83...` hash with rustc 1.100.
  Record the toolchain and hash when publishing a binary.

## Verification

- `cargo test -p sleepy-quiet`: 50 passed.
- `cargo clippy -p sleepy-quiet --all-targets --all-features -- -D warnings`:
  clean.
- `cargo clippy` with `undocumented_unsafe_blocks`: clean.
- `discord/desktop/native/quietctl.py` compiles with `python3 -m py_compile`.
- Isolated start: seed reused, `prepare` about 3.7 ms, no fatal signal.
