# Android — task board

Updated: 2026-11-29 20:45 CET

## Current requests

- [ ] **Rebuild and sign the 357.6 APK.** Run `discord/tools/build-quiet.sh`,
      `02-patch.sh` and `03-build.sh`, then install over `com.discord` with
      Sleepy Signer. Check `versionCode=357206` and the `CN=sleepy`
      certificate.
- [ ] **Verify the settings activity and system font on device.** Open
      **Settings > Sleepy settings**, toggle Google Sans, restart, and check
      `quiet: system font active` in `adb logcat -s PhoenixJS`.
- [ ] **Keep `verify-stubs.py` honest.** It reports 27/392 on 357.6 because of
      a pre-existing Hermes remap gap. Do not treat it as a passing gate.

## Delivered

- **Android-only branch.** The desktop loader, docs and skill are no longer
  part of this tree. Desktop work lives on the separate `desktop` branch.
- **Native sink on 357.6.** The Rust `libplg.so` replaces the QuickJS host,
  checks the host build ID and the `MESSAGE_CREATE` registry anchor, and
  filters gateway, host-call and UI surfaces.
- **AMOLED settings.** `SleepySettingsActivity` runs in `:sleepy` and writes
  `quiet.json` atomically.
- **Profile decorations and server tags stay hidden on DM recipient changes.**
  `CHANNEL_RECIPIENT_ADD` and `CHANNEL_RECIPIENT_REMOVE` now pass through the
  gateway field filter.
- **The sink manifest has no ignored build profile.** The quiet crate keeps
  the workspace's release profile and no longer emits Cargo's ignored-profile
  warning.
- **Google Sans switch.** The patched Typeface resolver loads Google Sans from
  `/product/fonts` with a Flex fallback.
- **Build cache.** `03-build.sh` reuses the decoded tree and the built APK
  when nothing changed.

## Delivery

- APK: `discord/dist/discord-alpha-357.6-patched-unsigned.apk` for phone
  signing, and the aligned-signed copy in the same directory.
- Install over `com.discord`; never uninstall.
- Reports:
  [`discord/reference/android-3576-rebase-2026-11-29.md`](discord/reference/android-3576-rebase-2026-11-29.md),
  [`discord/reference/android-build-cache-2026-11-28.md`](discord/reference/android-build-cache-2026-11-28.md).

## Validation

- `cargo test -p quiet`: 24 passed.
- `cargo clippy -p quiet --no-deps -- -D warnings`: clean.
- `adb logcat -s PhoenixJS` shows the gateway hook count, filter install and
  system-font lines.
- `verify-stubs.py`: 27/392 on 357.6, documented above.
