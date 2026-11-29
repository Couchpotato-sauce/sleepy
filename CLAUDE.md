# CLAUDE.md

Sleepy patches the Discord Android client with a native Rust sink. The target
is Discord 357.6 Alpha (357206) on arm64. Read `AGENTS.md` for the hard rules;
this file is the fast path for daily work.

## Non-negotiables

- **No JavaScript runtime.** The APK has no QuickJS host and no `.js` plugins.
  Filters are Rust in `libplg.so`.
- **Android signing.** Sign only with Sleepy Signer on the phone
  (`CN=sleepy`) and install over `com.discord`. Never uninstall; that drops
  the login and the AndroidKeyStore key.
- **Privacy.** Never log, print or commit invoke frames, dispatch frames, HTTP
  headers, tokens, screenshots or private chat content. Test `phoenix.discord`
  writes against 404 paths only.
- **Flat settings.** The app reads `quiet.json` at process start. Add a key
  when a filter needs it; keep the settings page small.
- **Docs.** Keep a Changelog headings, one line per change, sentence case,
  second person. See `discord/reference/google-style.md`.
- **Track requests.** Update `TASKS.md` when a request starts and when it
  ships. Put durable evidence in `discord/reference/`, not in chat.
- **Android only.** Desktop work lives on the separate `desktop` branch.

## First commands

```sh
# Native sink, helper dex, tests and lint
discord/tools/build-quiet.sh

# APK from the decoded 357.6 tree
discord/scripts/02-patch.sh discord/build/357206
discord/scripts/03-build.sh discord/build/357206 \
  discord-alpha-357.6-patched

# Phone signing and install over the existing app
PATH=$HOME/.local/opt/platform-tools:$PATH \
  discord/tools/install-phone.sh \
  discord/dist/discord-alpha-357.6-patched-unsigned.apk
```

`02-patch.sh` runs `core.py`, `blocklist.py`, `phoenix.py`, `keychain.py`,
`native-sink.py`, `settings.py` and `system-font.py`. The last two compile
`classes4.dex` and patch Phoenix's Typeface resolver.

## Layout

| Path | What |
| --- | --- |
| `discord/patches/native/quiet-src/` | Native sink source: UI-op, host-call and gateway filters. |
| `discord/patches/settings/SleepySettingsActivity.java` | AMOLED settings activity and system-font helper. |
| `discord/patches/system-font.py` | Patches `k9.e` to call the helper; idempotent. |
| `discord/patches/native/helper/Sleepy.java` | `phx.Sleepy.openSettings` helper dex. |
| `discord/scripts/` | Unlock, decode, patch and build pipeline. |
| `discord/tools/` | Portable toolchain and build helpers. |
| `discord/reference/` | Evidence, measurements and style rules. |
| `discord/SOURCE.md` | Source layout, external material and build steps. |
| `TASKS.md` | Current requests and delivered work. |

## Android specifics

- The sink verifies the host build ID and the `MESSAGE_CREATE` registry anchor
  in `PHXPLUG-CONFIG2`. A mismatch runs without gateway filters.
- UI promos are matched by exact accessibility id, family prefix or a
  multi-word label. Never add a single-word label such as `Shop`; it hides real
  channels. Single-word ids such as `Shop` and `Quests` are the Settings rows.
- The native Settings row `Phoenix, Early Access` is rewritten to **Sleepy
  settings** (`sleepy.settings`); its press opens the activity through
  `nativeDispatch`.
- The activity writes `quiet.json` atomically. The Google Sans switch is read
  once per process by `SleepySettingsActivity.systemFontTypeface`; it loads
  `/product/fonts/GoogleSans-Regular.ttf` with a Flex fallback.
- Video tiles render through a plain `View` while
  `DISCORD_BLANK_VIDEO_VIEWS` is on (default). Android 17 DP11 aborts the
  RenderThread in `AutoBackendTextureRelease` when HWUI releases Discord's
  video TextureView layer; forcing the stock frames path wedges the window
  buffer queue. Audio calls, chat and the rest of the UI are unaffected.
- Notifications are Discord's own. The sink does not show in-app toasts or
  hook `READY`/`RELATIONSHIP_ADD`.
- `03-build.sh` keys apktool's staging tree to `tools/tree_manifest.py`; an
  unchanged decoded tree reuses it, while a changed or deleted file clears it.
  `libplg.so` and `build/` are not in the key.
- `verify-stubs.py` reports 27/392 on 357.6: a pre-existing Hermes remap gap,
  not a regression and not a passing gate.

## Validation gates

```sh
cargo test -p quiet
cargo clippy -p quiet --no-deps -- -D warnings
discord/tools/smali-check.sh <file.smali>
discord/tools/check-no-js.sh <apk>
```

On device: check `versionCode=357206`, `adb logcat -s PhoenixJS`, the
`quiet: system font active` line, `quiet: collapsed N promotion node(s)`, and
that **Settings > Sleepy settings** opens the AMOLED activity.

## Skill

- `sleepy-android`: build, sign and verify the APK; references the UI wire
  format and on-device checklist.
