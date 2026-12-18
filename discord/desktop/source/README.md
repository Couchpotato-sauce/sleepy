# Desktop loader source

This workspace builds the shipped desktop loader without the `.research`
checkout.

| Path | What |
| --- | --- |
| `crates/sleepy-quiet/` | Loader hooks, filters, settings page and locator cache. |
| `crates/hook/` | Inline hooks, image views, pattern scans and x86 relocation checks. |
| `crates/sigs/` | Phoenix signatures, gateway registry and HTTP layouts. |
| `crates/sigscan/` | Offline `sigscan check` locator verifier. |
| `build.sh` | Tests, lint, feature matrix, release build and copy into `../native/`. |

The release profile builds all crates at `opt-level = "z"`. `build.sh` builds
std with nightly `rust-src` (`build-std` `std,panic_unwind` with the
`panic-unwind` feature, keeping `catch_unwind` without the std backtrace
symbolizer) and links with lld `--icf=all -O2 -z pack-relative-relocs` when
`ld.lld` is available. RELR needs glibc 2.36 or newer; a missing nightly
`rust-src`, or `SLEEPY_STABLE_BUILD=1`, falls back to stable std (larger
loader). The stripped loader is 884,712 bytes; the shipped loader targets
the current desktop target from `../target.conf` only and older desktop recipes are removed. The
remaining gaps are below. See the
[loader size note](../../reference/desktop-loader-size-2026-12-15.md).

## Build

```sh
discord/desktop/source/build.sh
```

The script builds the loader and `sigscan` for the current desktop target. Do not use a
workspace-wide `--all-features` build for the shipped loader. Install
`rust-src` for nightly with `rustup component add rust-src --toolchain
nightly` to get the small build. `patterns.rs` holds the shared packed table
helper.

### Feature matrix

`desktop` is the target feature.

| Command | Purpose |
| --- | --- |
| `cargo build --locked --release --target-dir target -p sleepy-quiet` | Default shipped loader for the current desktop target. |
| `cargo build --locked --release --target-dir target -p sigscan` | Offline locator checker for the current desktop target. |

### Build coverage

The current target build includes the access-gate, GPUI-builder, gateway-registry,
HTTP, ElementId, store-persist, pending and relationship count, page-25
settings and message-row recipes. The staff label hooks through the 24-byte
prologue at `0x1173_618b` and the composer gift button stays stock; all twelve
server-tag no-badge branches are ported. New in this build: `boost_badge.rs`
skips the guild-header boost/Nitro badge and its reserved slot, and
`server_menu.rs` strips both Server Boost and Server Tag. `sigscan` reports five known misses.
See the [desktop target evidence](../../reference/desktop-target-2026-12-18.md). The GPUI
builders are verified by exact function bounds and entry bytes; the
settings-section validator accepts the `movzx`/`mov` page load within the
first 0x300 bytes.

## Locator seed

The loaders read `../native/quiet-locators.json`. Regenerate it when a
`phoenix-sigs` locator or a loader-local scan changes: bump `locs::VERSION`,
delete the user cache and move the packaged seed aside, run the launcher once,
copy the new cache into `../native/quiet-locators.json`, and reinstall. The
seed is keyed to the Discord file's size and build id, `locs::VERSION`,
`phoenix_sigs::SOURCE`, and the `desktop` target, and every hit is revalidated
before use.

## Dependencies

The loader links `iced-x86`, `serde`, `serde_json`, `memchr`, `log` and
`libc`. `flub`, `object` and `misstep` are sigscan-only (`file` feature). There are no git dependencies.
