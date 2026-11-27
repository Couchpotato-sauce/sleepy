---
name: desktop-equicord-update
description: Refresh the Phoenix 2233 desktop package from the native loader source and verify the installed build.
---

# Native desktop refresh

The desktop client no longer has a JavaScript plugin runtime. Do not copy or
generate `plugins/desktop/*.js`; the filters live in
`discord/desktop/native/sleepy-quiet-src/`.

1. Build the loader from the Sunbird workspace:
   ```sh
   cd .research/sunbird
   cargo build -p sleepy-quiet --release
   cargo clippy -p sleepy-quiet --all-targets -- -D warnings
   cargo test -p sleepy-quiet
   cargo test --release -p phoenix-hook -p phoenix-sigs
   cargo clippy --release -p phoenix-sigs -p sigscan -- -D warnings
   target/release/sigscan /opt/discord-phoenix/usr/bin/discord-phoenix check
   strip --strip-all target/release/libsleepy_quiet.so
   cp target/release/libsleepy_quiet.so ../../discord/desktop/native/libphoenix.so
   ```
   Copy `crates/sleepy-quiet/src` to
   `discord/desktop/native/sleepy-quiet-src/` when the source changed.
   `sigscan check` must report every remaining locator as `ok`; the minimal
   fork drops the button/modal probes on purpose.
2. If the native layer changed, rebuild it in `.research/erebus` with
   `cargo build -p sleepy-hide-layer --release` and copy the result to
   `discord/desktop/layer/`.
3. Run `discord/tools/desktop-refresh.sh`; it builds the pacman package and
   verifies there are no JS plugins, no QuickJS strings, the native layer is
   present, and the Sentry DSN is patched.
4. Install with `sudo pacman -U` and run the user copy with
   `discord/desktop/install-user.sh`. Restart Discord after copying the
   loader; a running process keeps the old mapping.

Keep settings limited to the keys in `quietctl.py`; do not add a runtime,
daemon, or bundled UI. The GPUI `Div::id` hook removes the promo rows from
layout; the paint layer is an optional fallback (`visualHide`, off by default).
The loader also hooks the pending request badges (`hideCounts`), so keep the
count locators in the `sigscan check` report. Memory: the trim runs heap and
file pages every minute and text every two; `SLEEPY_HEAP_TRIM_SECONDS`,
`SLEEPY_TEXT_TRIM_SECONDS`, `SLEEPY_NO_TEXT_TRIM` and `SLEEPY_NO_LIB_TRIM`
control it.
