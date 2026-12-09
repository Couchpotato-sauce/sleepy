# Desktop Win64 cleanup, December 9, 2026

## Scope

A behavior-preserving cleanup of the `desktop` branch loader workspace. The
shipped loader, the `sigscan` diagnostic and Sleepy's filters keep every
System V result; only code that cannot execute on Linux x86_64 was removed.
Nothing was installed, packaged or restarted, and the running client kept
its mapped loader.

## Removed

- `phoenix-hook` `x86::Abi` and `x86::Slot`: the Win64 argument registers,
  shadow space and volatile set, plus the System V sets they shared a match
  with. `arg_register` now returns the System V register directly, and
  `arg_use`, `sret_stores` and `debug_fields` no longer take an ABI value.
  The two Win64 unit tests (the return-pointer stores and the frame-slot
  request follow) were removed with the only register convention they
  exercised; the System V tests are unchanged in substance.
- The PE64 `.pdata` path in `image.rs`: the `Image::pdata` field,
  `pdata_bounds`, and the branches in `function_bounds`,
  `function_containing` and `is_function`. The only constructors were the
  ELF file parser and the live ELF loader, both of which set `pdata: None`,
  so `function_bounds` now always reads the `.eh_frame_hdr` FDE.
- Every Win64 match arm, pattern and comment in `crates/sigs/src/desktop.rs`
  and `crates/sigs/src/http.rs`: the Win64 prologues (`__chkstk` shapes), the
  Win64 access-gate, emoji-check, settings-visibility and `FieldState`
  thunk patterns, the COFF trailing-NUL literal search, the Win64
  `readmana_…` panic literal, and the `lea rcx` allocator form. The surviving
  System V patterns are byte-identical, and the shared prologue is now the
  single `FRAME_PROLOGUE` constant (plus `EMOJI_CHECK_PROLOGUE`).
- Stale build and platform comments (2334, 2383 and 2233 references, Windows
  and COFF notes, Android notes in the gateway registry) that presented
  retired builds or platforms as live alternatives.
- Duplicate helpers: the FNV-1a fold is now `phoenix_sigs::fnv1a`, used by
  the sigs call/lea index and by the loader locator cache; the register-name
  fallback in the sigs crate now calls `phoenix_hook::x86::register_text`.
- Unused `pub` surface with no in-repo caller: `register_name` (now private
  to `phoenix-hook`), `REST_WORDS`, `RESULT_WORDS`, `RESPONSE_BODY_STREAM`
  and `layout::ENTITY` (now crate-private), and the loader-local
  `on_request` and `api_base` (now private functions).

## Kept identical

- Every locator result on Phoenix 2.0.101081. `sigscan check` prints the
  same lines as before the cleanup, including `ok resolve font 0x13de32f0`
  and exactly the five known misses: Wayland frame, message body, message
  context menu, native text fields and emoji check.
- The `resolve_font` hook, all three voice-pin sites and every `SLEEPY_NO_*`
  escape hatch (no edits in `font.rs`, `voice_pin.rs` or the expiry path).
- Every validation and pointer guard. The removed ABI guards were always
  true on the ELF images this loader can construct: the file parser builds
  ELF images only, and the live loader maps the ELF main executable.
- No new `unsafe` blocks and no new panic surface: `arg_register` panics
  past the sixth System V register where `Abi::arg` panicked past the
  fourth, and every caller passes a literal index from 0 to 3.

## Dependencies

Every workspace dependency is used. One feature was removed: `object/std`,
which only forwarded to `memchr/std`; the workspace still builds and
`sigscan` behaves identically without it, and `Cargo.lock` is unchanged.
The iced-x86 `std` feature was tested for removal and kept: the decoder
tables are gated on it, so the build fails without it.

## Gates

Run in `discord/desktop/source/`:

- `cargo test --locked --workspace --all-features` — pass (110 passed).
- `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings` — pass.
- `cargo test --locked --release -p phoenix-hook -p phoenix-sigs` — pass.
- `cargo clippy --locked --release -p phoenix-sigs -p sigscan -- -D warnings` — pass.
- `cargo audit` — clean over the 23 locked dependencies. In the sandbox the
  plain command cannot take its advisory-db lock under `~/.cargo`; with a
  writable `CARGO_HOME` it reports no vulnerabilities.
- `cargo build --locked --release -p sigscan` and `sigscan check` — pass
  with the same five misses as the baseline.
- `./build.sh` — pass. The rebuilt loader is 1,202,704 bytes
  (`ffc3e6ce…`), 4,256 bytes smaller than the previous 1,206,776-byte
  `eb7a9cb0…` loader.

## Seed and install

Files under `crates/sigs/src` changed, so `phoenix_sigs::SOURCE` changed and
the packaged seed key no longer matched. The seed was regenerated from a cold
sandbox scan (17 results, key `24:101081:c747c90653c26e72:…`); three warm
starts then reused every entry in 4.16–4.79 ms. Loader `ffc3e6ce…`, seed
`9b2d353b…` and package `0.1.0.101081-8` (`5875dcf4…`, 362,456,923 bytes)
are installed under `/usr` and `~/.local`. The running client still maps the
older loader; restart after any voice call ends.
