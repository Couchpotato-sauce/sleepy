# Discord Phoenix — desktop

Sleepy patches the native Linux Phoenix client with a small `LD_PRELOAD`
loader. The client tree is Discord Phoenix 0.1.0.2334; the loader has no
JavaScript runtime, no `.js` plugins and no second host.

- Loader: [`desktop/native/libphoenix.so`](desktop/native/libphoenix.so)
- Source: [`desktop/native/sleepy-quiet-src/`](desktop/native/sleepy-quiet-src/)
- Install: [`desktop/install-user.sh`](desktop/install-user.sh)
- Guide: [`desktop/README.md`](desktop/README.md)
- Settings: [`desktop/native/quietctl.py`](desktop/native/quietctl.py)
- Changelog: [`CHANGELOG.md`](CHANGELOG.md)

## Layout

```
discord/
  desktop/
    arch/                  launcher, desktop entry, icon and Sentry helper
    native/                loader, source, seed and settings CLI
    install-user.sh        rootless install under ~/.local
  reference/               measurements, audits and the desktop notes
```

## Install

```sh
discord/desktop/install-user.sh
```

The launcher starts the extracted Phoenix tree with login, store and cache on
disk under `~/.local/share/discord-phoenix`. The loader log is discarded to
`/dev/null` unless `SLEEPY_LOG_PATH` names a file.

## Settings

`$XDG_CONFIG_HOME/discord-phoenix/quiet.json` reloads while Discord runs. Only
`fakenitro.streamQualityBypass` is read at launch.

```sh
discord-phoenix-quiet list
discord-phoenix-quiet set declutter.serverBoost off
discord-phoenix-quiet toggle silentTyping
```

The canonical defaults are in `desktop/native/quietctl.py` and `config.rs`.

## Support

The current build misses six locators: host allocator, Wayland frame,
settings label, message body, message context menu and native text fields.
Every other locator passes. See
[`reference/PHOENIX_2334_2026-11-29.md`](reference/PHOENIX_2334_2026-11-29.md).
