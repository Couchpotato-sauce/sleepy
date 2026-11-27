# Desktop Phoenix 2233

| Path | Purpose |
| --- | --- |
| `arch/` | `PKGBUILD`, launcher, desktop entry and icon for the pacman package |
| `native/libphoenix.so` | release native loader (access gate, gateway, HTTP, GPUI row hide, pending counts) |
| `native/sleepy-quiet-src/` | loader source; a workspace crate from the Sunbird fork |
| `native/sunbird-quiet.patch` | all loader, sigs and hook changes against upstream `10f30b3` |
| `layer/libsleepy_hide.so` + `layer/VK_LAYER_sleepy_hide.json` | optional native Vulkan paint layer |
| `layer-src/` | layer source; build inside an Erebus checkout |
| `install-user.sh` | rootless copy under `~/.local` |

The shipping path is the loader's GPUI `Div::id` hook: it sets `display: none`
on `dm-nitro-row`, `dm-shop-row`, `dm-quests` and `dm-family-center`, the
server boost surfaces (`guild-powerups-*`, `guild-boosting-*`, `tab-boost`, …)
and the Guild Shop surfaces (`guild-shop*`, `server-shop*`, `tab-shop`, …), so
the rows leave layout completely. The Vulkan layer is a painted fallback and is
off unless `visualHide` is true.

The loader also injects a native **Sleepy** tab into User Settings page 24.
Its Mana switches write `quiet.json` directly; the filters reload it. The page
uses only Discord's own `Div`, `TextBlock` and `Switch` builders, so it adds no
webview, server or JavaScript runtime. The tab includes the pending
friend/message request count switches, which hook the badge and count builders
natively, plus **Server boosts**, **Server shop**, **Server tags**, **Profile
decorations**, **Not Staff tag**, **Message notifications** and **System
font**.

The system-font switch rewrites `StyleRefinement.text.font_family` on every
hooked `Div` and `TextBlock` to the desktop family from
`fc-match -f %{family[0]} sans-serif`. Set `SLEEPY_SYSTEM_FONT` to override it.
The family is read once at launch; toggle the switch and restart Discord.

The trim thread returns heap and file pages every minute and the client's clean
text every two. `SLEEPY_HEAP_TRIM_SECONDS` and `SLEEPY_TEXT_TRIM_SECONDS` tune
the intervals; `SLEEPY_NO_HEAP_TRIM=1` disables the heap pass,
`SLEEPY_NO_FILE_TRIM=1` the cache/font/graphics-library pass,
`SLEEPY_NO_TEXT_TRIM=1` the client-text pass, and `SLEEPY_NO_LIB_TRIM=1` keeps
only the graphics-library pages resident.

Build the loader from the Sunbird workspace and copy the stripped library:

```sh
cd .research/sunbird
cargo build -p sleepy-quiet --release
strip --strip-all target/release/libsleepy_quiet.so
cp target/release/libsleepy_quiet.so ../../discord/desktop/native/libphoenix.so
cp -a crates/sleepy-quiet/. ../../discord/desktop/native/sleepy-quiet-src/
```

A fresh checkout of upstream `10f30b3` also needs
`native/sunbird-quiet.patch` (`git apply`) for the sigs and hook changes the
loader uses.

Build the package with `cd arch && makepkg -f --nodeps`; install with
`sudo pacman -U`. Run `discord/tools/desktop-refresh.sh` for the automated
build-and-verify path.
