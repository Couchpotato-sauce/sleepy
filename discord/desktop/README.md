# Desktop Phoenix 2233

| Path | Purpose |
| --- | --- |
| `arch/` | `PKGBUILD`, launcher, desktop entry and icon for the pacman package |
| `native/libphoenix.so` | release native loader (access gate, gateway, HTTP, GPUI row hide) |
| `native/sleepy-quiet-src/` | loader source; a workspace crate from the Sunbird fork |
| `layer/libsleepy_hide.so` + `layer/VK_LAYER_sleepy_hide.json` | optional native Vulkan paint layer |
| `layer-src/` | layer source; build inside an Erebus checkout |
| `install-user.sh` | rootless copy under `~/.local` |

The shipping path is the loader's GPUI `Div::id` hook: it sets `display: none`
on `dm-nitro-row`, `dm-shop-row`, `dm-quests` and `dm-family-center`, so the
rows leave layout completely. The Vulkan layer is a painted fallback and is
off unless `visualHide` is true.

The loader also injects a native **Sleepy** tab into User Settings page 24.
Its Mana switches write `quiet.json` directly; the filters reload it. The page
uses only Discord's own `Div`, `TextBlock` and `Switch` builders, so it adds no
webview, server or JavaScript runtime.

Build the loader from the Sunbird workspace and copy the stripped library:

```sh
cd .research/sunbird
cargo build -p sleepy-quiet --release
strip --strip-all target/release/libsleepy_quiet.so
cp target/release/libsleepy_quiet.so ../../discord/desktop/native/libphoenix.so
```

Build the package with `cd arch && makepkg -f --nodeps`; install with
`sudo pacman -U`. Run `discord/tools/desktop-refresh.sh` for the automated
build-and-verify path.
