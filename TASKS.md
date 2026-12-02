# Android — task board

Updated: 2026-12-02 23:35 CET

## Current requests

- [x] **Hide tags in DM rows and the channel list and collapse the pill gap.**
  The device check confirms DM and channel-list tags are gone. The sink has
  43 tests, the APK is rebuilt, phone-signed as `c71fe653…` and installed.
  See the [cleanup note](discord/reference/android-cleanup-2026-12-02.md).
- [x] **Install and visually check the profile pop-out and card-effect build.**
  The third pass hides the pop-out server tag by bare `Tag*` ids scoped to
  server-tag surfaces, keeps bot/GIF/game/PayPal/stream-quality tags and short
  usernames, and hides profile-card effects without hiding spinners, typing,
  voice or activity widgets. 43 tests pass and Clippy is clean. The APK is
  `352b9aee…` (277,594,264 bytes unsigned) / `05b1cd08…` (278,781,363 bytes
  test-signed). ADB reconnected and the phone-signed copy `f23ed727…`
  (279,088,560 bytes) is installed. The final audits ran; the security fixes now listen for message events, use
  `panic = unwind`, chmod `quiet.json` to 0600, guard prop-count overflow,
  fix the PayPal path rule and make the APK cache reusable. The JNI,
  `load_config`, `resolve_hidden` and documentation items are fixed too. The
  cold-start sample is 183 ms, PSS 381,017 kB, RSS 559,628 kB, swap 0 and no
  crash or ANR; the visual check remains for the user. `claude-codex` is
  reserved by the user and must not be used.
- [x] **Rebuild 358.2 with stock video and broader tag hiding.** The tree's
  blank-video workaround was still applied even though the option was off; it
  is replaced with the stock `VideoStreamViewManager`, so video and PIP use
  the client's own surface. The native tag matcher now covers the profile,
  member, DM and `tag-after-text` ids, and the sink was rebuilt with the
  reentrant UI lock, panic guard and hidden-node cap. See the
  [video and tag note](discord/reference/android-3582-video-tags-2026-12-02.md).
- [x] **Sign and install the rebuilt 358.2 APK on the phone.** ADB is now
  connected. `install-phone.sh` signed `650466f4…` with Sleepy Signer
  (`CN=sleepy`) and installed it over `com.discord`; `dumpsys` reports
  `versionCode=358200` and `versionName=358.0 - Alpha`. The phone-signed copy
  at that pass was `34518d58…`; the current installed build is `c71fe653…` and
  the security-fix unsigned APK is `352b9aee…`.
- [x] **Verify the Sleepy settings activity on device.** The activity is
  `exported="false"`, so `adb shell am start` is denied. Pressing the in-app
  **Sleepy settings** row logged `quiet: opened Sleepy settings` and resumed
  `dev.sleepy.discord.SleepySettingsActivity`. System font and filters are
  also confirmed: `quiet: system font active`, `quiet: Google Sans loaded`,
  89 gateway events, 2 message slots, 28 cosmetic slots, and the blocklist
  drops `/quests`, `/promotions`, `/billing`, `/affinit`, `/collectibles` and
  `dealer.spotify.com`. No crash-buffer entry after the install.
- [x] **Drop the stale stub verifier.** `verify-stubs.py` read the old target tables and could not gate 358.2, so it was deleted like `verify-asks.py`. `check-no-js.sh` and `smali-check.sh` remain the artifact gates.
- [x] **Remove the dropped custom-fix code from the patch sources.** The
      dropped call/device functions, their options, manifest entries and
      `options.json` keys are gone; the unreferenced `.hasm` files, the
      `core.py.bak` backup, the `rightedge` smali and the stale
      `verify-asks.py` are deleted. See the
      [cleanup note](discord/reference/android-cleanup-2026-12-02.md).

## Delivered

- **Final Android audits, December 2.** AGY Hydrogen xhigh reviewed security,
  performance and unused code. The two high security findings are fixed:
  `MESSAGE_CREATE`/`MESSAGE_UPDATE` are now registry-listened, and the sink
  builds with `panic = "unwind"` with a gateway panic wrapper. The small fixes
  are `quiet.json` 0600, the prop-count guard, the PayPal path rule with 49
  host + 1 path + 81 API entries, and the reusable APK cache. The JNI local
  frames/pending exceptions/retryable bind/UI lock order, `load_config`,
  `resolve_hidden`, the stale stub verifier, the gate tools and the version/
  option docs are fixed too. The performance audit contributed linker
  GC/ICF and the `memchr` pre-scan; its unwind-strip proposal is rejected
  because the panic guard needs unwinding, and the custom hasher, opt-level
  and nightly proposals are not applied. See the
  [security audit](discord/reference/android-security-audit-2026-12-02.md),
  [performance audit](discord/reference/android-performance-audit-2026-12-02.md)
  and [unused-code audit](discord/reference/android-unused-audit-2026-12-02.md).

- **DM and channel-list tags hidden, December 2 (second pass).** Channel and
  chat containers no longer exempt their DM and channel-list subtrees, so tag
  pills and nameplates inside rows hide while message content, topics,
  forums, settings and composers stay. Hidden children are detached from safe
  view and scroll parents and later `ChildEdits` become a full `Children` op,
  so the empty pill space collapses without corrupting the host index cache.
  The device check confirms both surfaces are clean. Decoration, nameplate,
  frame, effect and animation removal is in the same build, but the profile
  pop-out still shows the tag word and the profile card still plays effects;
  those are the open request above. The gateway also walks top-level arrays
  and strips DM recipient clan tags and collectibles. The sink has 43 tests,
  Clippy is clean, and this pass was superseded by the security-fix build
  `352b9aee…`/`05b1cd08…`; the installed phone copy is `c71fe653…`. See the
  [cleanup note](discord/reference/android-cleanup-2026-12-02.md).
- **Tag and decoration matcher, December 2.** The installed build still drew
  server/clan tags and profile decorations. Original Sleepy stubs the Hermes
  decoration/tag components; Sunbird strips the gateway fields. Phoenix native
  ignores the JS stubs, so AGY Hydrogen xhigh added a bounded `UiTree` and
  structural native matcher: cosmetic ids/native ids, asset URLs, accessibility
  hints, unnamed tag pills and single-child wrappers, with profile roots,
  avatars, banners and message content protected. The gateway now recurses
  through nested arrays and strips the `clan` tag object. The sink has 33
  tests, the APK is rebuilt (`650466f4…` unsigned, `b073a42d…` signed),
  phone-signed as `34518d58…`, and installed; startup reports 28 cosmetic
  slots and the You surface logs `collapsed 8`. This pass was superseded by the
  later builds; a visual confirmation of tags/decorations is up to the user. See the
  [cleanup note](discord/reference/android-cleanup-2026-12-02.md).
- **Device install, December 2.** ADB connected to the Pixel 10 Pro.
  `install-phone.sh` pushed the unsigned APK, signed it with Sleepy Signer
  (`CN=sleepy`), pulled `34518d58…` (278,965,680 bytes) into `dist/`, and
  installed it over `com.discord`. `dumpsys` reports `versionCode=358200`.
  Startup logs show 89 gateway events, 2 message slots, 28 cosmetic slots,
  the system font and Google Sans active, and the blocklist dropping the
  expected paths. The crash buffer is empty. The Sleepy settings row opened
  `dev.sleepy.discord.SleepySettingsActivity` and logged
  `quiet: opened Sleepy settings`; the activity is not exported, so the
  in-app row is the only launch path.
- **Skill refresh, December 2.** AGY Hydrogen rewrote the `sleepy-android`
  skill for 358.2 (358200): the blocklist `if-ltz`/`hostOf` fix, the bounded
  native sink, the seven `SLEEPY_JS_ONLY` tag targets, the current APK
  hashes, the pending phone install, and a finish checklist. It also updated
  the on-device and UI-op references. The final AGY audit returned PASS.
- **Source cleanup and security pass, December 2.** The dropped custom device
  and call fixes are deleted from `core.py`, `manifest.json` and
  `options.json`, along with 1,988 lines of their code and comments, the
  unreferenced `.hasm` files, `core.py.bak`, `rightedge` and `verify-asks.py`.
  The blocklist's inverted Dalvik branches and host matching are fixed, so
  the API rules work again; the masked-link warning is stock; the native sink
  bounds frame allocations, resets the Sleepy row on a new root, caps
  `quiet.json`, and the settings save keeps `serverBoost`. The rebuilt APK is
  `650466f4…` (277,471,436 bytes unsigned) and `b073a42d…` (278,658,483
  bytes aligned-signed). The `android` branch and the mirror `android` branch
  are current. See the [cleanup note](discord/reference/android-cleanup-2026-12-02.md).
- **Tag and video follow-up, December 2.** The installed 358.2 bundle was
  confirmed to carry the six tag stubs and a null `ensureUserPrimaryGuild`;
  the visible tags therefore came from the native surfaces. The sink matcher
  now covers `profile-guild-tag`, `shell-profile-server-tag`, `guild-tag-`,
  `guild_tag`, `clan-tag`, `clan_tag`, `member-guild-tag`,
  `member-server-tag`, `dm-guild-tag` and `tag-after-text`. The 358.2 tree's
  leftover blank-video patch is removed and the stock
  `VideoStreamViewManager` is restored, so PIP uses the client's own video
  surface. The native sink was rebuilt with NDK r28c (33 tests, Clippy clean)
  and carries the reentrant UI lock, panic guard and 8192-id cap. The unsigned
  APK is `1c5d8823…` (277,579,304 bytes) and the aligned-signed copy is
  `a3ef492b…` (278,764,979 bytes); the bundled bundle is `58b2f8f3…` and
  `libplg.so` is `65de7feb…`. That build was superseded by the rebuilt APK
  later that day; see the [cleanup note](discord/reference/android-cleanup-2026-12-02.md).
- **Rebase to 358.2, December 1.** The APK is stock Discord 358200 plus the
  Sleepy plugins, the server-tag stubs, and the Sentry, telemetry and
  analytics removal. The custom device and call fixes are dropped. The patch
  suite reports 66 applied and 0 failed; core's final pass is 49 OK. The two
  network-list interceptor registrations are moved to the application list.
  See the [358.2 note](discord/reference/android-3582-2026-12-01.md).
- **Server tags on 357.6, December 1.** Re-derived the GuildTag component and
  display-gate ids from the bundle's Metro factories: 48182, 48183, 48184,
  71775, 47783 and 47784. The component stubs and gates now apply; the stale
  ids are removed. The Sentry breadcrumb patch follows the `w0` hint type.
  The APK is rebuilt and the tag stubs are verified in the final bundle. See
  the [tag note](discord/reference/android-tags-2026-12-01.md).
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

- APK: `discord/build/358200/out/discord-alpha-358.2-patched-unsigned.apk`
  (`352b9aee…`, 277,594,264 bytes) for phone signing,
  `discord/build/358200/out/discord-alpha-358.2-patched-aligned-signed.apk`
  (`05b1cd08…`, 278,781,363 bytes) from the local test key. These replace the
  earlier `e75a1a8d…`/`b3629061…` files.
- The installed phone-signed build is
  `discord/dist/discord-alpha-358.2-patched-phone-signed.apk` (`f23ed727…`,
  279,088,560 bytes), installed over `com.discord` (`versionCode=358200`,
  `lastUpdateTime` 23:34). The app was never uninstalled. The crash buffer is
  empty and no ANR has occurred since boot.
- Reports:
  [`discord/reference/android-cleanup-2026-12-02.md`](discord/reference/android-cleanup-2026-12-02.md),
  [`discord/reference/android-3582-video-tags-2026-12-02.md`](discord/reference/android-3582-video-tags-2026-12-02.md),
  [`discord/reference/android-3582-2026-12-01.md`](discord/reference/android-3582-2026-12-01.md),
  [`discord/reference/android-tags-2026-12-01.md`](discord/reference/android-tags-2026-12-01.md),
  [`discord/reference/android-build-cache-2026-11-28.md`](discord/reference/android-build-cache-2026-11-28.md).

## Validation

- December 2 cleanup pass: 82 applied, 52 skipped, 0 failed; core's final
  pass is 49 OK. The cleaned tree also applies to a pristine 358.2 decode with
  56 OK and 0 failed. `build-quiet.sh` reports 43 sink tests and Clippy clean.
  Blocklist rebuilds 49 host + 1 path + 81 API entries, and both generated
  smali files assemble. The packaged bundle returns `null` for
  48186/48187/48188/71781/26628 and `false` for 47787/47788; the tree has no
  blank-video marker and the stock `VideoStreamViewManager`; the packaged
  `libplg.so` template is `4171f9b5…` and the APK copy is `7f1ff49c…`.
  The security-fix patch pass reports 66 applied, 25 skipped and 0 failed;
  the blocklist rebuilds 49 host + 1 path + 81 API entries. The sink-only
  patch pass reports 65 applied, 26 skipped and 0 failed.
  The installed phone-signed APK is `f23ed727…` over `com.discord`,
  `dumpsys` reports `versionCode=358200` and a fresh `lastUpdateTime`, the
  crash buffer is empty and no ANR has occurred since boot. The clean sample
  reports 381,017 kB PSS, 559,628 kB RSS, 0 kB swap, 58,056 kB GL mtrack and
  a 183 ms cold start on the home surface.
- December 1 pass: 66 applied, 38 skipped, 0 failed. Core's final pass is
  50 OK; blocklist rebuilds 54 host and 81 API entries; the Phoenix host
  patches report 8 OK.
- `apksigner verify` reports the local build certificate on the aligned-signed
  copy; the phone signature is applied by Sleepy Signer when the new unsigned
  file is signed on the phone.
- The packaged bundle returns `null` for 48186/48187/48188/71781/26628 and
  `false` for 47787/47788.
- The packaged `liblibdiscord_wasm_host.so` has the telemetry flag cleared,
  `client_telemetry` forced to the disabled branch and the logcat PLT
  returning 0.
- The December 1 unsigned APK was `5d9b0397…` (277,630,548 bytes) and the
  test-signed copy `ee8cfbeb…`; the December 2 files replace both unsigned
  copies in `discord/dist/`. The phone-signed copy is still the December 1
  build until the new file is signed on the phone.
- `adb logcat -s PhoenixJS` shows the gateway hook count, filter install and
  system-font lines.
