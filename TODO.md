# TODO — native rewrite

Updated: 2026-11-26 23:26 CET. Full status and hashes: [TASKS.md](TASKS.md).

## Verify on the phone (when ADB is back)

- [ ] Install the 357.4 APK (re-signed with Sleepy Signer).
- [ ] Log in once and force-stop/relaunch: confirm the login survives.
- [ ] If it does not, capture logcat for the keychain/`wasm_storage` path.
- [ ] Check that quest/storefront requests get the synthetic 204 and that the
      Nitro/Shop/Quests rows are gone.

## Desktop

- [x] Blank Nitro/Shop/Quests/Family Center row space removed from GPUI layout
      (`declutter.promoRows`).
- [ ] Verify Go Live shows 1080p/1440p/Source/60 FPS without Nitro (stream
      quality detour).
- [ ] NoPendingCount (open PR #77) needs GPUI count hooks.
- [ ] HideComposerButtons still needs a GPUI child filter.
- [ ] Install pkgrel 9 system-wide with `sudo pacman -U`; the rebuilt loader
      is already verified in the running session.

## Release

- [ ] Re-sign the 357.4 APK with Sleepy Signer on the phone.
- [x] Update the webhook with the final report and hashes (no APK upload).
- [ ] Run `tools/install-phone.sh` when ADB is connected.
- [x] Do not shut down; the PC stays on for ADB.
