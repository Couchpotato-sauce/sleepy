# Android source and reproducibility

This branch contains the Sleepy Android modification source. It does not
redistribute Discord's APK or splits; provide your own copy of the current
Android target (see `patches/manifest.json`), arm64.

## What is here

| Path | What |
| --- | --- |
| `patches/` | Patch suite, native sink source, settings activity, helper dex, manifest and options. |
| `patches/native/quiet-src/` | Rust sink (`libplg.so`) source: gateway, host-call and UI filters. |
| `patches/settings/SleepySettingsActivity.java` | AMOLED settings activity and Google Sans switch. |
| `patches/native/helper/Sleepy.java` | `phx.Sleepy.openSettings` helper dex. |
| `scripts/` | Unlock, decode, patch and build pipeline. |
| `tools/` | Portable toolchain helpers and `build-quiet.sh`. |
| `reference/` | Measurements, audits and style rules. |

## Required external material

- The current Android target arm64 APK and splits (pinned in `patches/manifest.json`).
- JDK, Android SDK (with `zipalign` that supports `-P`), and an NDK for `aarch64-linux-android`.
- `node` for phoenix-unlock and the patch stage's registry scan.
- Sleepy Signer on the phone for the final `CN=sleepy` signature.

The APK and splits are Discord's copyrighted build and are not committed.

## Build

```sh
discord/tools/build-quiet.sh
discord/scripts/02-patch.sh discord/build/android
discord/scripts/03-build.sh discord/build/android
```

`build-quiet.sh` copies the tracked sink source into the phoenix-unlock plugin
workspace, builds `libplg.so` for `aarch64-linux-android`, and writes
`patches/native/libplg-arm64.so`. `02-patch.sh` applies the patch suite.
`03-build.sh` rebuilds and aligns the unsigned APK in `build/android/out/`.
Set `ZIPALIGN` if the build cannot find your SDK tool. Use Sleepy Signer on the
phone for the signature; see the [target note](reference/android-target-2026-12-18.md).

## No JavaScript runtime

Sleepy's filters are Rust inside `libplg.so`. The APK contains no
`libplg.js.so`, no QuickJS host and no Sleepy `.js` plugin files.

Discord's own React Native fallback (`libhermesvm.so`, `libreactnative.so`)
is still present because it ships in the stock APK and the native Phoenix
client may fall back to it. Sleepy does not load a JavaScript plugin runtime
and does not add plugin scripts. Removing Discord's fallback libraries is a
separate, untested change and can break a stock code path.

## Verify

```sh
discord/tools/check-no-js.sh discord/build/android/out/discord-patched-unsigned.apk
```

The check fails if the APK contains `libplg.js.so`, a QuickJS/rquickjs
library, or a Sleepy `.js` plugin entry. It does not fail on Discord's own
React Native/Hermes libraries.
