# Desktop audit, December 18, 2026

Gemini 4 Neon XHigh audited the generic desktop target read-only against OWASP
ASVS 5.0, the CWE Top 25, the Google developer documentation style guide and
size, speed and memory opportunities. Findings were checked against the source
and built fixture before fixes; remaining items are recorded below.

## Baseline and final artifacts

| Artifact | Before | After |
| --- | ---: | ---: |
| `discord/desktop/native/libphoenix.so` | 911,088 B (`749cae52…`) | 884,712 B (`441056190b4150f72c6220b513aea66100dfabe3d1b48f2f7118de5c48def744`) |
| `discord/desktop/native/quiet-locators.json` | 31,604 B (`f5fa946d…`) | 31,604 B (`5a9ba057f8b9efe758c0e7bcdafad59731927f3a6ab06e11bb34da0a22f9d8fe`) |
| `discord/desktop/arch/discord-phoenix-0.1.0.101978-1-x86_64.pkg.tar.zst` | 382,957,441 B | 382,950,414 B (`7bf5c88f90512eb1ff58e30b707885ee7f48fb6efa181531fc15f8df6a862b3b`) |

The seed key is
`34:desktop:936610ddf13cbba9:462900016:12175340058489710947` (19 entries).
Tests: 125 unit (1 ignored), 133 file-bench (1 ignored), 14 hook/sigs,
20 quietctl and 14 launcher. Strict Clippy, `cargo audit --no-fetch`,
`check-fixture.sh` (five known misses) and `check-upgrade.sh` pass. A seeded
sandbox start reused 19 locators in 5.8–6.1 ms; a cold sandbox start took
2.10 s.

## Applied security and reliability fixes

- The streamed response wrapper replaces the fixed 40-byte `Item` return with
  the host's own Rust sret buffer, so a larger error variant or inactive union
  bytes cannot overflow or race. Canceling a stream before the end item no
  longer calls the chunk drop vtable on inactive end-item payload; a poison
  test covers cancellation.
- The heap `ElementId` SmolStr decoder now reads the `Arc<str>` payload at
  `ArcInner<str> + 16` with checked canonical bounds; the test uses a real arc
  base rather than a `String` pointer. Static names keep the immutable-segment
  check.
- The HTTP poll panic path clears the in-flight response record; the stream
  wrapper and drop path catch panics; the request filter fails closed when a
  replacement body cannot be allocated, and `notrack`/declutter/embed filters
  match trailing-newline lists, uppercase paths, empty event sets and links
  with userinfo safely.
- `Segment::contains` uses an inherent `SegmentBytes::len` without creating a
  slice over live writable `.data`/`.bss`. The offline ELF parser rejects
  big-endian files, checks `p_memsz >= p_filesz`, address overflow and a
  cumulative 1 GiB `PT_LOAD` budget; chunk reads check canonical bounds and
  `try_reserve`; count pointer writes require alignment.
- The launcher uses `id -u` instead of the spoofable `$UID`, passes `LC_ALL=C`
  to every batched `stat`, validates the client binary and stderr log, and
  checks the app binary owner/mode. `quietctl` replaces Linux's unsupported
  `os.chmod(..., follow_symlinks=False)` with an `O_NOFOLLOW`/`O_NONBLOCK`
  descriptor and `fchmod(0o600)`, closes its stamp descriptor at most once and
  checks the settings parent directory.
- `divhide::log_ui` uses absolute XDG directories, `symlink_metadata`,
  `O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC`, mode `0600` and an owner check.
  `logfile.rs` rejects `..` segments and absolute `perf-run.json` paths,
  pre-resolves `fopen`/`fopen64` in the constructor, sets `ENOSYS`, strips C11
  `x` mode on `/dev/null`, and `execvp` no longer logs after `fork`.
- The HTTP locator validator requires real functions, aligned non-code poll
  slots pointing at `poll_fn`, and required cached misses (access gate,
  gateway registry, HTTP transport) are ignored instead of silently disabling
  filters. `config::private` rechecks mode after `fstat`.
- `PKGBUILD` verifies the binary size and SHA-256 from `target.conf`, checks
  the x86-64 ELF header, uses NUL-safe symlink scans, validates app-tree
  directories and requires `getcap` (with `libcap` in `makedepends`).

## Size, startup and memory changes

- `build.sh` adds `-Zlocation-detail=none` and cargo/rustup path remapping.
  `Cargo.toml` enables `log/release_max_level_info` and iced-x86
  `no_xop`/`no_d3now`; the redundant package profile is removed. The loader
  drops to 884,712 bytes and carries no local build paths (`strings` finds
  no home paths).
- Evaluated and deferred: dropping iced `instr_info` (~45–65 KB, needs a
  direct operand walker), removing `std::process::Command` for fontconfig
  (~15–25 KB), a shared trampoline slab, compact locator cache RVAs, and
  skipping `serde_json::Value` parsing on clean messages. These need focused
  follow-up tests; the current changes keep the verified hook recipes intact.

## Documentation and residual risk

- Documentation fixes restore the corrupted desktop wording, correct README
  target paths and the layout tree, merge duplicate changelog sections, update
  the final artifact hashes/seed and listener names, and redact local paths and
  server names from reference notes.
- Residual: `font::detour` still writes the host `Font.family` through the
  shared `&Font` reference; a copy-based fix requires confirming the host
  `Font` size in the binary recipe. `gpui_ok`, `stream_quality` and
  `va_scaler` do not all re-digest function bodies; post-init `getenv` calls
  and `server_menu` compaction panic guard remain. No global concurrent
  stream-byte budget was added. The launcher keeps `--secrets file` for
  non-keyring Linux sessions. These are documented boundaries, not silent
  passes.
