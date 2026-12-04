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
`sleepy-quiet` at `s`. The default shipped loader targets Linux Phoenix
0.1.0.2498; the 2334 and 2383 recipes were dropped and the store-persist
recipe checks the exact 2498 build. The remaining five gaps are below.

## Build

```sh
discord/desktop/source/build.sh
```

The script builds the loader for 2498 and builds `sigscan` for the same
target. Do not use a workspace-wide `--all-features` build for the shipped
loader.

### Feature matrix

`phoenix-2498` is the only target feature.

| Command | Purpose |
| --- | --- |
| `cargo build --locked --release --target-dir target -p sleepy-quiet` | Default shipped loader for Linux Phoenix 0.1.0.2498. |
| `cargo build --locked --release --target-dir target -p sigscan` | Offline locator checker for the same build. |

### 2498 gaps

The 2498 build includes the server-tag, store-persist, access-gate,
GPUI-builder and pending/relationship-count recipes. The desktop reaction-image
fixes and the diagnostic optimistic-delete locator are gone. `sigscan` misses
only the five known locators: Wayland frame, settings label, message body,
message context menu, and native text fields. See the
[2498 evidence](../../reference/desktop-2498-2026-12-03.md). Generic Div id
hide/font hooks, HTTP/gateway filters, pending counts and the shape-located
build-expiry patch remain compiled. The GPUI builder finds `div_new` by
scanning backward from the `set-devmode` anchor for a `Location` static; the
settings-section shape uses the in-place `cmp` validator.

## Locator seed

The loaders read `../native/quiet-locators.json`. Regenerate it when a
`phoenix-sigs` locator or a loader-local scan changes: bump `locs::VERSION`,
delete the user cache and move the packaged seed aside, run the launcher once,
copy the new cache into `../native/quiet-locators.json`, and reinstall. The
seed is keyed to the Discord file's size and build id, `locs::VERSION`,
`phoenix_sigs::SOURCE`, and the `2498` target, and every hit is revalidated
before use.

## Dependencies

The workspace pins `iced-x86`, `serde`, `serde_json`, `flub`, `object`,
`misstep` and `libc` in `Cargo.lock`. There are no git dependencies.
