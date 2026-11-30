# Desktop loader audit — November 30, 2026 (final)

## Scope and result

This pass covers the Linux x86-64 loader, all four workspace crates, the
launcher, the rootless installer, the settings CLI and the system package. It
checks the Phoenix 0.1.0.2334 image with ELF build ID
`cbe4ba16fbcb47d4653b5a666f7dd6f65bcbb825`. It does not certify Discord's
authentication, its private Rust ABI or the closed-source app.

| Artifact | Result |
| --- | --- |
| Loader `native/libphoenix.so` | `b3c706a9…`, 1,296,840 bytes |
| Locator seed | `8dc864f9…`, 22,720 bytes, 23 results |
| System package | `discord-phoenix 0.1.0.2334-2`, installed, 367,915,527 bytes, `57e56527…` |
| Workspace tests | 75 passed (59 loader, 10 signatures, 6 hook) |
| Clippy | clean with `-D warnings` on all targets and features |
| Fixture gate | `check-fixture.sh` accepts exactly the five known misses |
| Warm prepare | median 3.76 ms over 6 runs, peak RSS 67,858 KiB |
| Live client | PSS 412 MiB, VRAM 182 MiB, GTT and swap unchanged |

## Server and clan tags

The Friends and Direct Messages rows built a tag badge from compressed
streamed `/users` objects. The shared decoder-field rename did not stop them;
it changed serialization only and cost two field-table scans. The loader now
takes each row builder's own no-badge branch instead.

- The branch, the owning function, the compare bytes, the destination
  instruction and the mapped bounds are checked against the exact 2334 build.
  A different build is left stock.
- `sigscan check` reports both sites; an isolated start logged `server tags:
  badge skipped in Friends` and `server tags: badge skipped in Direct
  Messages`.
- The logged-in render is not verified. The running client maps the previous
  previous mapping until a restart. The package is installed; restart when
  no call is active to apply it.

Details are in [the tag note](desktop-tags-2026-11-30.md).

## Unsafe code

| Check | Result |
| --- | --- |
| Unsafe blocks | 156, 66 `unsafe fn`, 167 `SAFETY` comments |
| Safety documentation | `undocumented_unsafe_blocks`, `missing_safety_doc` and `unsafe_op_in_unsafe_fn` at deny |
| Lint allowances | 9, each with a reason: long parser and locator functions, one lossless x86 cast, one address truncation |
| Markers | no `TODO`, `FIXME`, `XXX` or `HACK` |

The new writes are two small branch patches made through `write_code` from
the constructor. The image is checked before the write, the write keeps
instruction boundaries, and no host thread runs yet. The helper merges whole
aligned words and restores each page's original protection under a mutex.

The existing host boundaries remain: the custom HTTP `Bytes` vtable cannot
supply the host's `BytesMut` conversion, the variadic open interposers model
fixed arity, and native callbacks rely on the located SysV layouts. No safe
replacement exists for those, and the review does not certify them. A host
panic across a non-unwinding C-ABI detour can abort. The tag badge module is a
documented fixed-address exception for one build; the build ID and per-site
bytes make a wrong build fail closed.

Residual risk: if a page-protection restore fails after a swap, the function
reports the error but the process continues. This predates the change and is
kept because aborting a running client at startup is worse than the reported
state.

## OWASP Top 10:2025 and ASVS 5

The Top 10 and ASVS 5 are review guides here, not a compliance claim for a
local preload library. Findings fixed in this pass:

- **A03/A08, integrity.** The launcher refuses a missing, unreadable or
  non-ELF loader, so it cannot start without hooks. The package refuses a
  non-ELF app or loader, clears set-ID bits and removes group/other write
  permission from the staged tree.
- **A05/A06, input handling.** The settings CLI rejects writes to a section
  instead of replacing it with a string, and it resolves a known key through
  the defaults when a valid sparse file omits that section.
- **A04/A07, sessions.** The launcher counts only processes whose
  `/proc/<pid>/exe` is the app binary, so its own script name no longer
  imitates a running client. This keeps the idle-only cleanup and Performance
  setup correct.
- **A08/A09, integrity and failure.** The launcher replaces a seed whose
  content differs instead of comparing mtimes. The settings CLI and the
  in-app writer share a sibling `quiet.json.lock` from read to rename.
  Device preferences and their backup are set to `0600` even when no update
  is needed.
- **A09/A10, logs and errors.** A malformed `quiet.json` no longer blocks the
  Performance setup, while the cache migration is skipped when the tag
  setting is unknown. A relative `SLEEPY_LOG_PATH` is rejected by the
  launcher. The loader no longer adds a second `discord-phoenix` component to
  `LIBDISCORD_DATA_DIR`.
- **A01/A02, data root.** The launcher refuses a data or cache directory that
  is a symlink, another user's, or writable by other users; copies a seed
  through a temp file and rename; accepts only this user's or root's helper
  without group/other write; and requires an absolute `HOME` under `set -u`.
- **A03/A08, package tree.** The package rejects absolute or `..` symlinks,
  special files, and file capabilities, and the rootless installer verifies
  the loader is a 64-bit x86 ELF before replacing the installed copy.
- **A01/A09, process identity.** The launcher strips the kernel's ` (deleted)`
  suffix, so a package upgrade does not hide the still-running client from
  the idle check.
- **A03/A08, cached transport.** The cached HTTP layout now rechecks the
  request's 0x60-byte header map, the response's word-0 tag, and the two
  allocator entry points against the cold locator's shape. An unprovable
  poll layout keeps the request-only fallback instead of disabling both.
- **A05/A06, patch extent.** The stream-quality entry write requires the
  located address to start a function at least 14 bytes long. The shared
  string reader rejects a heap base that would overflow at `+16`.
- **A09/A10, lock handling.** The settings lock opens with `O_NONBLOCK` and
  `O_CLOEXEC`, so a FIFO cannot freeze the settings page and a child cannot
  keep the lock alive.
- **A09/A10, settings writes.** A failed settings write removes its temp
  file, fsyncs the file before the rename, and logs only the JSON error class
  with line and column, never the value.
- **A08/A09, reload and rollback.** The settings cache keys on inode and
  ctime as well as mtime, so a same-mtime replacement or a permission repair
  triggers a reload. A quiet.json that other users could write is ignored
  instead of being chmodded and trusted. The Performance migration respects
  a deliberate removal when its backup already exists.
- **A03/A08, package identity.** The package now requires the 2334 build ID
  in the app binary, not just any ELF file.
- **A01/A02, configuration.** The rootless installer writes desktop entries
  under the effective `XDG_DATA_HOME` and leaves existing directory modes
  alone.

Residual: the launcher checks the data and cache directories themselves, not
every ancestor above them. The package's local sources still use
`sha256sums=('SKIP' …)`, so a dirty working tree would package silently, and
`cp -a` can preserve extended attributes other than capabilities. The system
seed is root-owned and is copied by the launcher into the user cache. Install
only a trusted package. There is no listener, webview, JavaScript runtime or
second host.

## Unused and duplicate code

- `tagfield.rs` and `TAG_FIELDS` are removed. The locator cache version is 11,
  so old cached tag-field results are ignored.
- Removed the uncalled `sret_byte_stores`, `OBJECT_BUFFERS`,
  `SwitchEntrypoint.enabled_config`, the offline `file_offset` helpers and
  their index vectors, and the dead `experiments` CLI default;
  `HandlerResult::is_ok` is test-only, and `makedepends` no longer repeats the
  runtime `python` dependency. The two 14-byte jump constants now share
  `phoenix_hook::image::ABSOLUTE_JUMP_LEN`.
- `sleepy-quiet` now allows only the 14 style lints its ABI code trips; the
  rest of `pedantic` and `nursery` still applies. The unsafe and safety-doc
  lints stay denied.
- Every dependency is read by a crate: `iced-x86` and `memchr` by the hook,
  `object` by the file parsers, `flub` by signature helpers, `misstep` by
  `sigscan`, and `libc`, `log`, `serde` and `serde_json` by the loader.
- No duplicate helper was found. The gateway, HTTP, Div and cache tag layers
  cover different inputs and stay. The new `tag_badges` module owns the
  exact-build patch table; the expiry and va-scaler patches stay separate
  because their validation and semantics differ.
- `cargo fmt --check` is not a project gate and would reformat the existing
  3-space house style. The workspace has no rustfmt configuration; do not run
  it across the tree without a separate formatting change.

## Startup, memory and VRAM

The benchmark runs the packaged 2334 binary in `bwrap` with no network or
display, separate profiles and the same allocator settings as the launcher.
The tag stage costs about 164 µs for two page writes.

| Measure | Previous loader | Final loader |
| --- | ---: | ---: |
| Stripped size | 1,304,216 bytes | 1,296,840 bytes |
| Warm prepare, median | 3.66 ms | 3.76 ms |
| Peak RSS, headless | 70,652 KiB | 67,858 KiB |
| Full scan, no seed | — | 1.14 s |
| First seeded start | — | 182 ms (cold font cache) |

The live logged-in client at 22:02 reported 501 MiB RSS and 412 MiB PSS
(131 MiB anonymous, 281 MiB file-backed, 5 KiB shared), no swap, 182 MiB
VRAM and 30 MiB shared VRAM. The loader accounts for about 1.3 MiB of
file-backed mapping and allocates nothing that scales with the session. The
GPU allocations belong to Discord's renderer; the loader has no setting that
changes them. Do not add `MADV_DONTNEED` over live mappings, a trim thread or
a swap policy to chase RSS; Linux owns reclaim.

### Options measured and rejected

| Option | Size | Warm prepare | Decision |
| --- | ---: | ---: | --- |
| `sleepy-quiet` `opt-level = 3` | +123,448 bytes | 3.62 ms vs 3.89 ms, A/B | Rejected: 0.27 ms is not worth 9.5% |
| `panic = "abort"` | −65,208 bytes | not measured | Rejected: loses `catch_unwind` |
| `-Wl,--build-id=none` | −144 bytes | unchanged | Not added; negligible |
| Full `opt-level = "z"` | smaller | about 17 ms | Rejected earlier |

The warm stage profile is dominated by `counts` (1.29 ms) and `div rows`
(0.89 ms). Cutting those would mean caching relocated hook plans and a second
fast hook path; that is new unsafe surface for under 1 ms, so it is not
taken. The cold full scan is 1.14 s; a seeded first start is about 184 ms
because of the one-time fontconfig lookup, and later starts skip both.

## Sunbird

Upstream `main` is `23fb3af`, one commit past the earlier review; the newest
tag is still `v0.5.0` at `a501a6b`. The new Android icon-alias change is not
portable. The suite used by Sunbird's pull requests is Clippy on the whole
workspace, workspace tests, and a separate locator job on a real Linux
fixture; the aggregate required check does not include the locator job. This
tree runs the equivalent workspace gates and `check-fixture.sh`, which
requires the Linux fixture and its five known misses instead of accepting a
skipped lane.

Sunbird declares EUPL-1.2 and this workspace declares MIT. No source is
copied; the useful ideas are independently implemented. PR #314 (native MP4
and HTTPS video) is worth tracking if clip playback regresses. PR #310 (WASM
plugin host) is a second host and stays out.

## Validation

```sh
cargo test --locked --workspace --all-features
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --release -p phoenix-hook -p phoenix-sigs
cargo clippy --locked --release --workspace --all-targets --all-features -- -D warnings
discord/desktop/source/check-fixture.sh discord/build/desktop-current/root/usr/bin/discord-phoenix
python3 -I -m unittest discover -s discord/desktop/tests
```

The fixture prints `ok` for every locator except Wayland frame, settings
label, message body, message context menu and native text fields. The
settings tests pass 10 cases, including section rejection, sparse defaults,
lock permissions, first-write directory creation, the dead-key listing,
malformed settings,
tightened preference modes and an explicit Performance rollback.
