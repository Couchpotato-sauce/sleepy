# Discord Phoenix — desktop

Sleepy patches the native Linux Phoenix client with a small `LD_PRELOAD`
loader. The client tree is the current Discord Phoenix desktop target from
`desktop/target.conf`; the loader has no
JavaScript runtime, no `.js` plugins, and no second host.

- Loader: [`desktop/native/libphoenix.so`](desktop/native/libphoenix.so)
- Source: [`desktop/source/`](desktop/source/)
- Install: [`desktop/install-user.sh`](desktop/install-user.sh)
- Guide: [`desktop/README.md`](desktop/README.md)
- Settings: [`desktop/native/quietctl.py`](desktop/native/quietctl.py)
- Changelog: [`CHANGELOG.md`](CHANGELOG.md)

## Layout

```
discord/
  desktop/
    arch/                  launcher, desktop entry, icon, and PKGBUILD
    native/                loader, seed, and settings CLI
    source/                buildable Rust loader workspace and sigscan
    install-user.sh        rootless install under ~/.local
  reference/               measurements, audits, and the desktop notes
```

## Install

```sh
cd discord/desktop/arch
makepkg -f
sudo pacman -U discord-phoenix-*.pkg.tar.zst
```

The package installs the app tree at `/opt/discord-phoenix` and the launcher
at `/usr/bin/discord-phoenix`. For a rootless copy, run
`discord/desktop/install-user.sh`.

The launcher starts the extracted Phoenix tree with login, store, and cache on
disk under `~/.local/share/discord-phoenix`. The loader log is discarded to
`/dev/null` unless `SLEEPY_LOG_PATH` names a file.

## Settings

`$XDG_CONFIG_HOME/discord-phoenix/quiet.json` reloads while Discord runs. Restart
after changing **Unlock stream quality** or to apply the startup patches for
**Server tags** and **Profile decorations**. The launcher also reads
`declutter.serverTags` and `declutter.profileDecorations` for cache migrations.

```sh
discord-phoenix-quiet list
discord-phoenix-quiet set declutter.serverBoost off
discord-phoenix-quiet toggle silentTyping
```

The canonical defaults are in `desktop/native/quietctl.py` and `config.rs`.

## Support

Only the target in `desktop/target.conf` is supported. The build misses five locators: Wayland
frame, message body, message context menu, native text fields, and emoji
check. The other checks pass. See the
[target note](reference/desktop-target-2026-12-18.md).
