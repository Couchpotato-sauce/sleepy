# Desktop unsafe audit — November 29, 2026

## Scope

The audit covers every `unsafe` function and block in
`discord/desktop/native/sleepy-quiet-src/src`. The source has 146 unsafe
blocks and 60 unsafe function declarations across 24 files. Each block now
has a `SAFETY:` comment; the workspace enables
`clippy::undocumented_unsafe_blocks` and `unsafe_op_in_unsafe_fn`.

The loader deliberately uses unsafe code at the host boundary. The audit
checks pointer validity, length caps, tag-first enum reads, alignment,
lifetimes, ABI shape and hook ordering rather than treating the calls as
unconditional.

## Module review

| Module | Unsafe surface | Verification |
| --- | --- | --- |
| `lib.rs` | `Image::loaded`, access-gate write, malloc_trim, constructor panic boundary | The image is the host's own mapping, written before host threads; the gate address is checked as a function and read before the write; `malloc_trim(0)` has no preconditions. |
| `http.rs` | Host `Bytes` vtable, request/response sret buffers, `Method` and `String` reads | Each enum tag is read before its payload; body variants are checked; the host allocator is required for replacement; empty bodies return a valid dangling pointer; response records are removed on completion. |
| `gateway_hook.rs` | Handler table swap, sret handler calls, event name/data reads | Every registry slot is read and compared before `swap_words`; originals are stored per event; null events forward unchanged; names and payloads are capped at 16 MiB. |
| `shared_string.rs` | Inline, static and heap `SharedString` layouts | The tag selects the layout; pointers are non-null and at least `0x10000`; lengths are below 128 bytes. |
| `font.rs` | `StyleRefinement` font field write | The field offset and 24-byte width are checked against the located style size; the tag is read before the payload; heap-owned families are left alone. |
| `divhide.rs` | `Div::id` and boost-row detours, style mutation, entry patches | The id is read before the original call; the returned Div is non-null; style offsets come from the located build; entry patches publish the trampoline first. |
| `textblock.rs` | `TextBlock::new` detour and two `SharedString` arguments | Both arguments go through the checked `shared_string::bytes`; a wrong shape fails closed. |
| `counts.rs` | Pending-count builder detours | Null results are skipped; the store and result layouts come from the locator. |
| `settings.rs` | GPUI builder calls and the settings page sret | The page binds the located builders and writes static strings; the switch description write is the remaining direct field write. |
| `composer.rs` | Gift-button branch patch | The branch bytes and both targets are checked before the write. |
| `staff.rs` | Experiments flag field | The tag/value offsets come from the located field; the value byte is checked. |
| `stream.rs` | Stream-quality jump patch | The jump site and its target are checked before the write. |
| `ui.rs` | Mana CSS replacements | Only exact strings are replaced; replacement lengths keep the CSS valid. |
| `crash.rs` | Crash-handler spawn match | Only the exact child command is blocked; every other spawn passes. |
| `logfile.rs` | `open64`/`openat64` path match | Only paths under the app log directory are redirected; `O_CREAT` and `O_EXCL` are stripped. |

## Fixed in this pass

- Added the 16 MiB gateway name/payload cap before UTF-8 validation.
- Added a process-unique temporary name and `O_NOFOLLOW` to the locator
  cache, settings writer and font cache.
- Added the missing `SAFETY:` comments and enabled the lint.
- Removed the duplicate safety comment on the access-gate write.

## Residual risks

- Host Rust ABIs are declared as `extern "C"`. The interposed libc functions
  use the C ABI; the Discord-internal hooks rely on the x86-64 SysV register
  layout for the supported builds.
- The settings `Switch` description is written directly. A host setter would
  be safer once its ABI is located.
- `TextBlock::new` is assumed to take two `SharedString` arguments. The
  tag-first guards fail closed for the shapes tested, not for every possible
  wrong shape.
- HTTP body replacement is skipped when the host allocator is missing; URL
  filtering still runs.
- The loader is build-specific. A new Discord build must regenerate the
  locator seed and pass `sigscan check` before the hooks are trusted.

## Verification

- `cargo test -p sleepy-quiet`: 45 passed.
- `cargo clippy -p sleepy-quiet --all-targets --all-features -- -D warnings`:
  clean.
- `clippy::undocumented_unsafe_blocks` and `unsafe_op_in_unsafe_fn`: clean.
- Isolated start: no fatal signal; `prepare` 3.2–3.5 ms from the seed.
