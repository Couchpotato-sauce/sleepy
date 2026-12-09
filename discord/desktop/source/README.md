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
2.0.101081; the 2498 and 100825 recipes were dropped and the store-persist
recipe checks the exact 101081 build. The remaining five gaps are below.

## Build

```sh
discord/desktop/source/build.sh
```

The script builds the loader for 101081 and builds `sigscan` for the same
target. Do not use a workspace-wide `--all-features` build for the shipped
loader.

### Feature matrix

`phoenix-101081` is the only target feature.

| Command | Purpose |
| --- | --- |
| `cargo build --locked --release --target-dir target -p sleepy-quiet` | Default shipped loader for Linux Phoenix 2.0.101081. |
| `cargo build --locked --release --target-dir target -p sigscan` | Offline locator checker for the same build. |

### 101081 gaps

The 101081 build includes the server-tag, store-persist, access-gate,
GPUI-builder, pending/relationship-count and gateway-registry recipes. The
desktop reaction-image fixes and cosmetic asset sites are gone or stay stock;
both ElementId Div variants are hooked. `sigscan` misses only the five known locators:
Wayland frame, message body, message context menu, native text fields, and
emoji check. See the
[101081 evidence](../../reference/desktop-101081-port-2026-12-09.md). Generic Div id
hide hooks, the `resolve_font` family swap, HTTP/gateway filters, pending
counts and the shape-located build-expiry patch remain compiled. The GPUI builder finds `div_new` by
scanning backward from the `set-devmode` anchor for a `Location` static; the
settings-section shape uses the in-place `cmp` validator.

## Locator seed

The loaders read `../native/quiet-locators.json`. Regenerate it when a
`phoenix-sigs` locator or a loader-local scan changes: bump `locs::VERSION`,
delete the user cache and move the packaged seed aside, run the launcher once,
copy the new cache into `../native/quiet-locators.json`, and reinstall. The
seed is keyed to the Discord file's size and build id, `locs::VERSION`,
`phoenix_sigs::SOURCE`, and the `101081` target, and every hit is revalidated
before use.

## Dependencies

The loader links `iced-x86`, `serde`, `serde_json`, `memchr`, `log` and
`libc`. `flub`, `object` and `misstep` are sigscan-only (`file` feature). There are no git dependencies.
