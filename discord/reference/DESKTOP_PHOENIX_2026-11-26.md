> Historical note (2026-11-26 late): this file records the earlier 2208 pin.
> Desktop now runs Phoenix 2233 with the native loader and GPUI row removal;
> see [`NATIVE_REWRITE_2026-11-26.html`](NATIVE_REWRITE_2026-11-26.html) and
> [`PHOENIX_3574.md`](PHOENIX_3574.md). The 2233 crash described here was the
> old Sunbird runtime; the native HTTP poll layout fix removed it.

# Desktop Phoenix — build pin, 2026-11-26

## Is there a newer build?

No. The newest public desktop build is still **2233**:

- The download page and `dl.redeem.saarland` still link build 2233
  (`linux-x64.AppImage`, SHA-256
  `73808ee53da2ef0dc984571840bec0ed3311fa9e2ef1236ca01c5cd82f559abe`).
- The desktop loader is still `2026.11.25.2333-10f30b3`.
- The runtime repository's newest commit is `10f30b3`, dated 2026-11-25.
- Builds 2234 and later are not on the mirror.

The archived mirror at `dl.qwq.sh` also has an older **2208** build:
`discord-desktop-0.1.0-dev.20261123093910.gb71ec80-linux-x64.AppImage`,
SHA-256 `881c12d426026852043ba7ed146938f793bdaa44c1d7c300ead5368369ea6b3c`.

## Why the package is pinned to 2208

Build 2233 starts, loads the desktop runtime, then dies with SIGSEGV at
address `0x1` or `0x43` shortly after startup. The crash reproduces:

- with the original loader and with the string-renamed loader;
- with no plugins and with the full plugin set;
- with the current profile and with fresh XDG data;
- under Wayland and under X11.

The access-gate-only path (`PHOENIX_GATE_ONLY=1`) survives, so the crash is in
the desktop runtime hooks, not the unlock patch. The runtime's upstream tracker
has this open as issues 34 and 51; there is no fixed build or loader to
download yet.

Build 2208 with the same loader and the packaged plugin set ran for the full test
window without a crash:

```
[phoenix INFO] phoenix started on /opt/discord-phoenix/usr/bin/discord-phoenix (...)
              plugins: ["clear-urls", ..., "view-raw"]
```

The package is therefore pinned to 2208. This is a build-level workaround, not
a fix to the runtime; replace the app tree and rebuild `desktop/arch` when a
fixed build ships.

## Installed package

- `discord-phoenix 0.1.0.2208-2`
- `/opt/discord-phoenix/` — the 2208 client
- `/usr/bin/discord-phoenix` — launcher with the runtime preloaded
- `/usr/lib/discord-phoenix/libphoenix.so` — desktop runtime
- `/usr/share/discord-phoenix/plugins/` — 11 plugins
- `~/.local/share/discord-phoenix/runtime/` — per-user plugin state

The package is built but not installed system-wide in this session. Install it
with `sudo pacman -U desktop/arch/discord-phoenix-0.1.0.2208-2-x86_64.pkg.tar.zst`.
The new launcher prunes the ten removed plugins from the per-user plugin
directory on the next launch.

The loader's visible strings were renamed from its original project name to
Phoenix; the same-length replacement also changed its default update URL, so
loader self-updates are off. The app's own updater cannot read the session
because no OS keychain is running, and `/opt` is root-owned. Update the
desktop by rebuilding the package, not from inside the app.

## NoTrack and Declutter

`desktop/arch/patch-sentry.py` replaces the embedded Sentry DSN host with
`unresolved.invalid.invalid` in the packaged binary. The package also removes
`discord-desktop-crash-handler`, so queued crash envelopes are never written.
The `notrack` plugin filters `/science`, `/analytics`, `/metrics`, `/track` and
`/telemetry`, and keeps only the badge and broadcaster-stream events. The
launcher clears queued Sentry envelopes and the local analytics rows once per
package version.

Desktop Phoenix 2208 has no UI-op stream: `phoenix.ui.hide` and the related
calls are no-op shims. The `declutter` plugin therefore removes the data the
surfaces draw from. The Gift button, Library and Family Center rows, billing
settings and audio menus cannot be hidden with this runtime. The Nitro, Shop
and Quests rows in the DM sidebar are also native GPUI elements; the tested
data, experiment and key-string paths do not remove them. The full switch list,
the tests and the runtime-hook next step are in
[`DESKTOP_EQUICORD_2026-11-26.md`](DESKTOP_EQUICORD_2026-11-26.md).

## Verification

`timeout 15 /usr/bin/discord-phoenix` in a separate profile exited 124 (still
running), logged all 11 plugins, and produced no `fatal signal`, `SIGSEGV`, or
panic. The package build reported `[OK]` for the Sentry DSN patch. Only the
system desktop entry exists: `/usr/share/applications/discord-phoenix.desktop`.
