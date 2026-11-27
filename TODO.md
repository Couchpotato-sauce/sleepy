# TODO — native rewrite

Updated: 2026-11-27 21:33 CET. Full status and hashes: [TASKS.md](TASKS.md).

## Verify on the phone

- [x] Install the 357.4 APK with Sleepy Signer.
- [x] Confirm the login survives and the promo/upsell rows leave Settings.
- [x] Confirm Google Sans loads and the AMOLED Sleepy activity renders.
- [x] Confirm the bottom Quests/Shop/Nitro/Wishlist buttons are gone.
- [ ] Observe the haptics strip on a real press (compiled and unit-tested).
- [ ] Observe a shop-enabled guild to confirm the Guild Shop tab is gone.
- [ ] Confirm the Not Staff tag stays hidden in a DM header.
- [ ] Install the new Android APK when ADB returns.

## Desktop

- [x] Hide the promo, boost and shop families through the GPUI `Div::id` hook.
- [x] Hook the pending counts and add the Sleepy switches.
- [x] Write the desktop system font into the hooked GPUI styles.
- [x] Build `discord-phoenix 0.1.0.2233-27` and install the user copy.
- [x] Restart Discord and verify the new loader; idle memory is about
      256 MiB RSS / 117 MiB private dirty.
- [ ] Receive a friend message and confirm the desktop toast.
- [x] Install pkgrel 27 system-wide with `sudo pacman -U`.

## Release

- [x] Re-sign the 357.4 APK with Sleepy Signer on the phone.
- [x] Push the branch and update the task board.
- [ ] Run `tools/install-phone.sh` again only after a new APK is built.
