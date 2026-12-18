# Sleepy Android

Sleepy is a patched Discord Android client targeting the current Android
target pinned in [`discord/patches/manifest.json`](discord/patches/manifest.json).
The app uses a native Rust sink, `libplg.so`, with no QuickJS host
and no JavaScript plugin bundle. Updates install over the existing
`com.discord` package and keep the login.

- Build: `discord/scripts/02-patch.sh` and `discord/scripts/03-build.sh`
- Native sink: `discord/patches/native/quiet-src/`
- Settings: `dev.sleepy.discord.SleepySettingsActivity`
- Phone signing: Sleepy Signer, `CN=sleepy`
- Guide: [`discord/README.md`](discord/README.md)
- Source and reproducibility: [`discord/SOURCE.md`](discord/SOURCE.md)
- Rules: [`AGENTS.md`](AGENTS.md)
- Daily commands: [`CLAUDE.md`](CLAUDE.md)
- Tasks: [`TASKS.md`](TASKS.md)

Never uninstall the app. The AndroidKeyStore signing key and the login live on
the phone and do not survive an uninstall.

The desktop client is a separate branch and is not part of this tree.

## Device measurements

Current measurements and pending device checks live in the
[target note](discord/reference/android-target-2026-12-18.md). Older target
builds are not supported.
