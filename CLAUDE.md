# CLAUDE.md

Sleepy is the owner's patched Discord client for two targets: a native Android
APK (Discord 357.4 Alpha, 357204) and a native Linux desktop loader (Phoenix
2233). Both are deliberately minimal: no JavaScript runtime, no plugin catalog,
no daemon, no webview. Read `AGENTS.md` for the hard rules and device facts;
this file is the fast path for daily work.

## Non-negotiables

- **No JavaScript runtime.** Android uses the Rust `libplg.so` sink; desktop
  uses `libphoenix.so`. Do not add QuickJS, `.js` plugins or a second host.
- **Android signing.** Sign only with Sleepy Signer on the phone
  (`CN=sleepy`) and install over `com.discord`. Never uninstall; that drops the
  login and the AndroidKeyStore key.
- **Privacy.** Never log, print, commit or quote invoke frames, dispatch
  frames, HTTP headers, tokens, screenshots or private chat content. Test
  `phoenix.discord` writes against 404 paths only.
- **Flat settings.** Android reads `quiet.json` at process start; desktop
  reloads it live. Add a key when a filter needs it; keep the settings page
  small.
- **Docs.** Keep a Changelog headings, one line per change, sentence case,
  second person. See `discord/reference/GOOGLE_STYLE.md`.
- **Track requests.** Update `TASKS.md` when a request starts and when it
  ships. Put durable evidence in `discord/reference/`, not in chat.

## First commands

```sh
# Android native sink, helper dex and tests
discord/tools/build-quiet.sh

# Android APK (from the decoded 357.4 tree)
bash discord/scripts/02-patch.sh discord/build/357204
bash discord/scripts/03-build.sh discord/build/357204 discord-alpha-357.4-patched

# Phone signing and install over the existing app
PATH=$HOME/.local/opt/platform-tools:$PATH \
  discord/tools/install-phone.sh discord/dist/discord-alpha-357.4-patched-unsigned.apk

# Desktop loader, tests and package
cd .research/sunbird
cargo test -p sleepy-quiet
cargo clippy -p sleepy-quiet --all-targets -- -D warnings
cargo build -p sleepy-quiet --release
strip --strip-all target/release/libsleepy_quiet.so
cp target/release/libsleepy_quiet.so ../../discord/desktop/native/libphoenix.so
cd ../.. && discord/tools/desktop-refresh.sh && discord/desktop/install-user.sh
```

`02-patch.sh` runs `core.py`, `blocklist.py`, `phoenix.py`, `keychain.py`,
`native-sink.py`, `settings.py` and `system-font.py`. The last two compile
`classes4.dex` and patch Phoenix's Typeface resolver.

## Layout

| Path | What |
| --- | --- |
| `discord/patches/native/quiet-src/` | Android sink source: UI-op, host-call and gateway filters. |
| `discord/patches/settings/SleepySettingsActivity.java` | AMOLED settings activity and the system-font helper. |
| `discord/patches/system-font.py` | Patches `k9.e` to call the helper; idempotent. |
| `discord/patches/native/helper/Sleepy.java` | `phx.Sleepy.openSettings` helper dex. |
| `discord/desktop/native/sleepy-quiet-src/` | Desktop loader source, mirrored from `.research/sunbird`. |
| `discord/desktop/native/quietctl.py` | Desktop settings defaults and CLI. |
| `discord/desktop/arch/` | Pacman package (`pkgrel 27`). |
| `.research/sunbird` | Upstream research checkout. Never push it. |
| `discord/reference/` | Evidence, migration notes and the Google style rules. |

## Android specifics

- The sink verifies the host build ID and the `MESSAGE_CREATE` registry anchor
  in `PHXPLUG-CONFIG2`. A mismatch runs without gateway filters.
- UI promos are matched by exact accessibility id, family prefix or a
  multi-word label. Never add a single-word label like `Shop`; it hides real
  channels. Single-word *ids* such as `Shop`/`Quests` are the Settings rows.
- The native Settings row `Phoenix, Early Access` is rewritten to **Sleepy
  settings** (`sleepy.settings`); its press opens the activity through
  `nativeDispatch`.
- The activity writes `quiet.json` atomically. The Google Sans switch is read
  once per process by `SleepySettingsActivity.systemFontTypeface`; it loads
  `/product/fonts/GoogleSans-Regular.ttf` (Flex fallback).
- `verify-stubs.py` reports 15/392 on 357.4: a pre-existing Hermes remap gap,
  not a regression and not a passing gate.

## Desktop specifics

- The loader hooks `Div::id`, `TextBlock::new`, the GPUI style offsets, the
  pending-count builders, the gateway and the HTTP transport. `sigscan check`
  must report every locator `ok`.
- The system font comes from `fc-match -f %{family[0]} sans-serif`, overridable
  with `SLEEPY_SYSTEM_FONT`; the loader writes `font_family` into every hooked
  style.
- Boost/shop/promo hiding is gated by `declutter.promoRows`,
  `declutter.serverBoost`, `declutter.serverShop` and the upsell prefixes in
  `divhide.rs`.
- The trim thread returns heap/files every 60 s and text every 120 s.
  `SLEEPY_NO_HEAP_TRIM`, `SLEEPY_NO_FILE_TRIM`, `SLEEPY_NO_TEXT_TRIM`,
  `SLEEPY_NO_LIB_TRIM` and the `*_SECONDS` variables control it.
- A running Discord keeps the old loader mapping; restart to apply.

## Validation gates

```sh
cargo test -p quiet && cargo clippy -p quiet --no-deps -- -D warnings   # in plugin workspace
cargo test -p sleepy-quiet && cargo clippy -p sleepy-quiet --all-targets -- -D warnings
cargo test --release -p phoenix-hook -p phoenix-sigs
target/release/sigscan /opt/discord-phoenix/usr/bin/discord-phoenix check
python3 -I discord/patches/system-font.py discord/build/357204/decompiled/base  # [SKIP] on a patched tree
```

On device: check `versionCode=357204`, `adb logcat -s PhoenixJS`, the
`quiet: system font active` line, `quiet: collapsed N promotion node(s)`, and
that **Settings > Sleepy settings** opens the AMOLED activity.

## Skills

- `sleepy-android`: build, sign and verify the APK; references the UI wire
  format and on-device checklist.
- `desktop-equicord-update`: build, package and verify the desktop loader;
  references the GPUI and sigscan notes.
