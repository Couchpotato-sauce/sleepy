# sleepy-hide-layer

A small Vulkan layer derived from Erebus's `erebus-backend-vulkan` and
`primitive_detection`. It scans the same GPUI primitive uploads, but instead of
running a wasm theme through wasmtime it applies the three `tools.sleepy.hide`
bounds rules in [`src/hide.rs`](src/hide.rs): the Nitro, Shop and Quests icons,
their label glyphs and their hover quads become transparent.

Build it inside an Erebus checkout (the crate uses the workspace's
`erebus-theme` dependency):

```sh
cp -a layer-src /path/to/erebus/packages/sleepy-hide-layer
cd /path/to/erebus
cargo build -p sleepy-hide-layer --release
```

The packaged `layer/libsleepy_hide.so` is that release build. The launcher
exports `VK_LAYER_PATH` and `VK_INSTANCE_LAYERS=VK_LAYER_sleepy_hide` only
when `visualHide` is true; the layer is an opt-in fallback for the GPUI row
hook.
