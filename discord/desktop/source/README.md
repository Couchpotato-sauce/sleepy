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

The release profile builds dependencies at `opt-level = "z"` and
`sleepy-quiet` at `s`. The shipped loader targets Linux Phoenix 2.0.101605
only; older desktop recipes are removed. The remaining gaps are below.

## Build

```sh
discord/desktop/source/build.sh
```

The script builds the loader and `sigscan` for the 101605 target. Do not use a
workspace-wide `--all-features` build for the shipped loader.

### Feature matrix

`phoenix-101605` is the only target feature.

| Command | Purpose |
| --- | --- |
| `cargo build --locked --release --target-dir target -p sleepy-quiet` | Default shipped loader for Linux Phoenix 2.0.101605. |
| `cargo build --locked --release --target-dir target -p sigscan` | Offline locator checker for 101605. |

### Build coverage

The 101605 build includes the access-gate, GPUI-builder, gateway-registry,
HTTP, ElementId, store-persist, pending and relationship count, page-25
settings and message-row recipes. The staff label hooks through the 24-byte
prologue at `0xaa8d547` and the composer gift button stays stock; the nine
server-tag no-badge branches are ported. `sigscan` reports five known misses.
See the [101605 evidence](../../reference/desktop-101605-2026-12-14.md). The GPUI
builders are verified by exact function bounds and entry bytes; the
settings-section validator accepts the `movzx`/`mov` page load within the
first 0x300 bytes.

## Locator seed

The loaders read `../native/quiet-locators.json`. Regenerate it when a
`phoenix-sigs` locator or a loader-local scan changes: bump `locs::VERSION`,
delete the user cache and move the packaged seed aside, run the launcher once,
copy the new cache into `../native/quiet-locators.json`, and reinstall. The
seed is keyed to the Discord file's size and build id, `locs::VERSION`,
`phoenix_sigs::SOURCE`, and the `multi` target, and every hit is revalidated
before use.

## Dependencies

The loader links `iced-x86`, `serde`, `serde_json`, `memchr`, `log` and
`libc`. `flub`, `object` and `misstep` are sigscan-only (`file` feature). There are no git dependencies.
