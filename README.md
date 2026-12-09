# Sleepy Android

Sleepy is a patched Discord Android client based on Discord 359.4 Alpha
(359204). The app uses a native Rust sink, `libplg.so`, with no QuickJS host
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

## Historical device measurements

Historical 358.2 sample (not the current 359204 build): measured on the
Pixel 10 Pro on 2026-12-02 at 23:35 CET, logged in, on the home surface,
after a force-stop and cold start with the installed phone-signed build
`f23ed727…` (279,088,560 bytes,
`versionCode=358200`).

| Measure | Value |
| --- | ---: |
| Cold start | 183 ms |
| PSS | 381,017 kB |
| RSS | 559,628 kB |
| Swap | 0 kB |
| GL mtrack | 58,056 kB |
| EGL mtrack | 53,284 kB |
| Graphics total | 111,340 kB |
| CPU after settling | 0% of one core |
| Startup | 89 gateway events, 2 message slots, 29 cosmetic slots |
| Crash buffer / ANR | empty / none since boot |

The Graphics total overlaps the GL and EGL trackers, so do not add them.
The earlier second-pass sample was 404,514 kB PSS and 595,400 kB RSS; the
labelled 358.2 build is lower after the security and gate changes.
