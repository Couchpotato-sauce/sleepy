# Desktop loader source

This workspace builds the shipped desktop loader without the `.research`
checkout.

| Path | What |
| --- | --- |
| `crates/sleepy-quiet/` | Loader hooks, filters, settings page and locator cache. |
| `crates/hook/` | Inline hooks, image views, pattern scans and x86 relocation checks. |
| `crates/sigs/` | Phoenix signatures, gateway registry and HTTP layouts. |
| `crates/sigscan/` | Offline `sigscan check` and locator seed tool. |
| `build.sh` | Tests, lint, release build and copy into `../native/`. |

The release profile builds dependencies at `opt-level = "z"` and
`sleepy-quiet` at `s`. The stripped loader is about 1.30 MB and warm prepare
is about 3.9 ms.

## Build

```sh
discord/desktop/source/build.sh
```

The script writes `../native/libphoenix.so` and leaves the `sigscan` binary in
`target/release/`. The loader hash is printed at the end; the repository copy
was built with rustc 1.100 from this tree.

## Locator seed

The loaders read `../native/quiet-locators.json`. Regenerate it when a
`phoenix-sigs` locator or a loader-local scan changes: bump `locs::VERSION`,
delete the user cache and move the packaged seed aside, run the launcher once,
copy the new cache into `../native/quiet-locators.json`, and reinstall. The
seed is keyed to the Discord file's size and build id, `locs::VERSION` and
`phoenix_sigs::SOURCE`, and every hit is revalidated before use.

## Dependencies

The workspace pins `iced-x86`, `serde`, `serde_json`, `flub`, `object`,
`misstep` and `libc` in `Cargo.lock`. The Android-only `sunhook-sys` git
dependency is declared for the upstream hook crate but is not built on Linux.
