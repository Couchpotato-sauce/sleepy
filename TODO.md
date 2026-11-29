# TODO — native rewrite

Updated: 2026-11-28 18:22 CET. Full status and hashes: [TASKS.md](TASKS.md).

## Verify on the phone (357.5)

- [ ] Install the audit build (`discord-alpha-357.5-audit-unsigned.apk`,
      SHA-256 `5ad8c5dc…`) with Sleepy Signer, then confirm a channel named
      `Shop`, `Quests` or `Nitro` still renders. The phone keeps the
      phone-signed 357.5.0-2 build until this pass.
- [x] Install the final 357.5.0-2 APK with Sleepy Signer (`CN=sleepy`,
      installed 14:10).
- [x] Confirm `versionCode=357205`, 89 gateway events hooked, 2 message slots
      filtered, the native filters installed, system font active and promo
      paths blocked.
- [x] Use the stock video path: the legacy media-scope, EGL-stats and
      camera-stats edits are off. Confirm a camera call.
- [ ] Confirm the login survives and the promo/upsell rows leave Settings.
- [ ] Confirm Google Sans loads and the AMOLED Sleepy activity renders.
- [ ] Confirm the bottom Quests/Shop/Nitro/Wishlist buttons are gone.
- [ ] Observe the haptics strip on a real press (compiled and unit-tested).
- [ ] Observe a shop-enabled guild to confirm the Guild Shop tab is gone.
- [ ] Confirm the Not Staff tag is hidden in a DM header when Experiments is off.

## Verified on 357.4 (2026-11-27)

- [x] Installed with Sleepy Signer; the login survived and the promo rows left.
- [x] Google Sans loaded and the AMOLED Sleepy activity rendered.
- [x] The bottom promo buttons left and the Not Staff tag was hidden.

## Desktop

- [x] Hide the promo, boost and shop families through the GPUI `Div::id` hook.
- [x] Hook the pending counts and add the Sleepy switches.
- [x] Write the desktop system font into the hooked GPUI styles.
- [x] Build `discord-phoenix 0.1.0.2233-32` and install the user copy.
- [x] Client restarted at 10:32:48 on package 32 after the no-call check;
      `pageout: enabled` is logged.
- [x] Confirm the first automatic heap pageout: 50,756 kB requested, 49,784
      kB swapped, 0 failures; anonymous 116,292 → 70,140 kB immediately,
      refaulting to about 88,808 kB, with PSS down about 18 MiB. The 10:52
      repeat pass swapped another 40,792 kB with 0 failures.
- [x] Add call-aware pageout: 4 s soft-dirty window and 300 s cooldown while a
      call is active (idle stays 2 s/900 s); package 33 is installed for the
      next launch.
- [ ] Confirm voice audio in a call on package 33; the 12:43 call ran package
      32, and package 33 has not exercised a call yet.
- [x] Client restarted at 13:41; the call-aware package 33 is live.
- [x] Build package 34 and install the user copy: `RUST_LOG` filters the
      video/frame/DAVE/Go Live/jitter logs; clean file/library/rodata/text
      trims are skipped during calls; the loader log is quieter.
- [x] Build package 39 and install the user copy: the binary's clean rodata
      and text are returned during a call, the font/message-cache/graphics
      passes stay skipped, and the badge detour tolerates a null id.
- [x] Build package 40 and install the user copy: the message-cache pages are
      also returned during a call; oversized payloads pass through; local
      analytics inserts are blocked by SQLite triggers; settings and log
      files are `0600`; the unused libcurl module is gone.
- [x] Build package 41 and install the user copy: the call-mode text and
      message-cache trims are opt-in again after the live sample showed the
      pages refault almost immediately; pageout still runs.
- [x] Build package 42 and install the user copy: the SQLite store, loader
      log, crash queue and `perf-run.json` live on tmpfs; the menu scrollbar
      visibility defaults are patched at loader start.
- [x] Build package 43 and install the user launcher: it seeds the
      `2025-12_voice_channel_hoisting` Not Eligible override in
      `device_prefs.json` and sets `umask 077`.
- [x] Build package 44 and install the user copy: the scrollbar patch drops
      the hidden declaration with the invalid `visibl` value; the user
      confirmed the menu scrollbar after the 17:33 restart.
- [x] Build package 45: remove the div-id debug logging, the hoisting test
      switch, the ignored `CRASH_REPORTS` value and the `QUIET_DEBUG` path.
      The app-native crash handler remains.
- [x] Build package 57 and restart on it: the gateway strips the shop guild
      features, so the Server Shop row next to Browse Channels is gone; the
      user confirmed it. The host and API filters match the Android and
      original Sleepy lists. The 19:02 process runs loader `dbe5c1a2…`; the
      crash-handler child is gone.
- [x] The Server Shop row next to Browse Channels is gone; the user
      confirmed it after the guild-feature strip.
- [ ] Verify the Guild Shop tab and the channel-list boost goal are gone; a
      real channel named `Shop` or `Boost` must still render.
- [ ] Install pkgrel 57 system-wide with `sudo pacman -U` (the user copy is
      installed; the system package is 29). This also replaces the `/opt`
      binary's external-reports literal and applies the scrubbed errmon
      credential.
- [ ] Sign and install the Android `shopboost7` APK when the phone is
      connected. The sink matches `game-shop-row`, the channel-list boost and
      shop ids and the expanded tracker hosts; the APK is unsigned staged
      (`7856562f…`).

- [x] Install the package 46 user copy and restart on it. The 17:54 process
      runs loader `824b83de…`; the crash-handler child is gone.
- [x] The 17:54 restart has `store`, `quiet.log` and `crashes` on tmpfs;
      `perf-run.json` is a regular file after the app's atomic rename, as
      expected.
- [x] `device_prefs.json` and `quiet.log` are `0600` after the restart; the
      settings heartbeat remains the frequent app write.
- [x] `analytics` is 0 and the three `sleepy_no_*` triggers exist after the
      restart.
- [x] The menu scrollbar stays visible without hover; the user confirmed the
      fix after package 44 and it remains in package 46.
- [x] After the package 46 restart, confirm there is no `Crash Handler` child
      under the client. The 17:54 process has no child; the loader blocked
      the spawn and passed a normal harness child.
- [x] The live experiment value is `0` (control bucket).
- [ ] Click and join a voice channel. If the channel still moves to the top,
      the experiment is not the cause and the next pass is a native sidebar
      ordering hook.
- [x] The package 46 process has no diagnostic environment switches and the
      loader log has no `div id:` lines.
- [x] Package 44 restart cleared retained call VRAM: 133 MiB / 12 MiB GTT at
      idle against 264 MiB after the call. Read `amdgpu_top -p` once more in
      the next call; test `excludeH265` only if the H.265 buffers matter.
- [ ] Set `excludeH265` on, restart, and join a call with the H.265 camera:
      the no-GoP warnings should stop and the H.265 DPB VRAM should leave. If
      the camera is black, set it back to off and restart.
- [x] Desktop notifications stay Discord's own; the loader adds no toast.
- [x] Install pkgrel 29 system-wide with `sudo pacman -U` (30–52 are built
      but not installed system-wide).
- [x] Restart after the 14:26 and 15:06 calls; packages 34–38 were applied in
      turn and the 15:06 client runs the package 37 loader.

## Release

- [x] Re-sign the 357.4 APK with Sleepy Signer on the phone (2026-11-27).
- [x] Update the task board; the Phoenix branch is not pushed (removed from GitHub).
- [x] Phone-sign and install the final 357.5.0-2 APK with
      `tools/install-phone.sh` (`discord-alpha-357.5-patched-phone-signed.apk`,
      SHA-256 `ba6877bf…`, installed 14:10).
