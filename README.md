# Sleepy

Sleepy is a patched Discord Phoenix client for Linux x86_64. It runs the
native Phoenix tree with a small `LD_PRELOAD` loader and no JavaScript
runtime: no QuickJS, no `.js` plugins, no webview and no daemon.

- App: Discord Phoenix 0.1.0.2334
- Loader: `discord/desktop/native/libphoenix.so`
- Install: `discord/desktop/install-user.sh`
- Settings: `discord/desktop/native/quietctl.py`
- Guide: [`discord/desktop/README.md`](discord/desktop/README.md)
- Daily commands: [`CLAUDE.md`](CLAUDE.md)
- Rules: [`AGENTS.md`](AGENTS.md)
- Tasks: [`TASKS.md`](TASKS.md)
- Documentation style:
  [`discord/reference/GOOGLE_STYLE.md`](discord/reference/GOOGLE_STYLE.md)

The launcher keeps login, store and cache on disk under
`~/.local/share/discord-phoenix`. The loader log is discarded to `/dev/null`
unless `SLEEPY_LOG_PATH` names a file.

Android work is not part of this repository. It lives on the local `android`
branch and the separate `../sleepy-android` worktree.
