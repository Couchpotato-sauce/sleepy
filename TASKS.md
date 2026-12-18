# Android — task board

Updated: 2026-12-18

## Current requests

- [x] **Improve the Android patch and plugin test harness for version bumps.**
      Added `discord/tools/test_patch_suite.py`, which maps every manifest patch id, patch script,
      `quiet.json` flag and filter feature to concrete log, source or Rust-test checks and reports
      all failures together. `check-upgrade.sh` now runs it alongside telemetry and APK gates
      without stopping at the first failure. Added `discord/tools/check-all.sh`, which runs the
      sink tests and Clippy in `SLEEPY_CHECK_ONLY=1` mode plus `check-upgrade.sh`. Added the
      `invoke_config_flags_control_typing_and_analytics` test. `check-all.sh` passes with 147 quiet
      + 6 hook tests and all 12 patches, 9 scripts, 11 flags and 11 features; final artifacts are
      unchanged (`30bf54af…` unsigned, `fc1cff0a…` phone-signed, template `509c4f7c…`).

- [x] **Hide the remaining Android Wishlist and Checkpoint UI.**
      The 360205 binary carries composite accessibility IDs the old exact/prefix rules missed:
      `profile-wishlist-card`, `profile-wishlist-item`, `profile-wishlist-add-item`,
      `profile-wishlist-remove`, `profile-wishlist-edit`, `edit-wishlist`, `edit-wishlist-scroll`,
      `wishlist-preview`, `wishlist-public`, `wishlist-suggestions-*`, `wishlist-viewer-coachmark`,
      `WishlistItem`, `CheckpointUserStatusMenuItem`, `CheckpointUserProfilePopoutCard` and
      `CheckpointCardTexture`. The promo matcher now treats `wishlist` and `checkpoint` as whole
      ID components (still guarded by the row-prefix check, so `channel-wishlist`,
      `channel-checkpoint` and `dm-wishlist` stay visible). `build-quiet.sh` passes 147 quiet +
      6 hook tests and strict Clippy; `check-upgrade.sh` passes. Final artifacts: unsigned APK
      `30bf54af…` (238,004,519 bytes), phone-signed APK `fc1cff0a…` (239,195,449 bytes), template
      sink `509c4f7c…` (566,448 bytes), packaged sink `b60c11ae…` (566,448 bytes). Sleepy Signer
      installed it over `com.discord` at `versionCode=360205`; startup logged `collapsed 37 UI
      node(s)` with no filter warnings.

- [x] **Fix Android 360.5 junk filters still showing server tags, Orbs and Quests buttons.**
      The home startup batch was treated as a call surface by three false markers, making it
      mirror-only and skipping UI declutter: generic `activity-panel` tokens, array-valued
      Motion `portalKey`/`portalSlot` props, and the generic `voice-dock` shell. The sink now
      ignores those generic markers while keeping real call surfaces protected (specific
      `voice-dock-*` children such as `voice-dock-pip-overlay` and `voice-dock-press-fill`
      remain markers), with regression coverage in `home_activity_panel_and_motion_portal_arrays_do_not_mark_a_call_batch`.
      `build-quiet.sh` passes 146 quiet + 6 hook tests and strict Clippy; `check-upgrade.sh`
      passes. Final artifacts: unsigned APK `4abb3117…` (238,004,407 bytes), phone-signed APK
      `314a500a…` (239,195,449 bytes), template sink `d1804248…` (566,336 bytes), packaged sink
      `3a95da3a…` (566,336 bytes). Sleepy Signer signed and installed the final APK over
      `com.discord` at `versionCode=360205`; startup on device logged `collapsed 37 UI node(s)`
      with no `call UI source=marker`, `UI filtering off` or host build ID mismatch lines.

- [x] **Sign and install the Android 360205 build on the connected phone.**
      Sleepy Signer signed `dist/discord-patched-phone-signed.apk`
      (`3dd2ffa2…`, 239,248,697 bytes) and `adb install -r` replaced `com.discord` at `versionCode=360205`
      without clearing data. Fixed the launch `VerifyError` by nop-padding `PhoenixLaunch` gates, then found the
      360.5 Dex patch only forced `m` while `q` still read the legacy `launch_client` preference; the patch now
      forces both `PhoenixLaunch` `(Context)Z` gates so foreground and push paths take Phoenix. Fixed the
      `hook-audit-fixes.patch` build ID parser reading note fields at byte instead of word offsets, which had
      disabled gateway filters. Device launch now reaches `com.discord/.nativeapp.MainActivity` with 91 gateway
      events hooked, `bridge: nativeDispatch re-bound`, system font and Google Sans active, and no
      `UI filtering off` or build ID mismatch lines. Notification permission, channels and the push token are
      present; a real background push, Sleepy settings row and black-screen call-switch matrix remain pending.
- [x] **Use the generic Android target, drop older versions, and audit Android with Gemini 4 Neon XHigh.**
      Target metadata lives in `patches/manifest.json`; the build tree is `discord/build/android`,
      downloads are in `downloads/android/`, and staged output is `dist/discord-patched-unsigned.apk`.
      The separate ASVS 5.0, CWE, Google style and size audit fixes are recorded in the
      [Android audit](discord/reference/android-audit-2026-12-18.md) and
      [target note](discord/reference/android-target-2026-12-18.md). The APK is decoded with
      `--no-debug-info` and keeps `extractNativeLibs="false"` with stored 16 KiB-aligned libraries;
      final artifacts are unsigned APK `4abb3117…` (238,004,407 bytes), template sink `d1804248…`
      (566,336 bytes), packaged sink `3a95da3a…` (566,336 bytes) and phone-signed APK
      `314a500a…` (239,195,449 bytes). `build-quiet.sh` passes 146 quiet + 6 hook tests with strict Clippy;
      `check-upgrade.sh`, `check-no-js.sh`, `verify_dex.py`, `zipalign -c -P 16 4` and
      `test_telemetry_strings.py` pass. Phone install and launch are verified; see the target note for
      the remaining manual checks.
- [x] **Update Android to Discord 360.5 Alpha (360205), fix notifications, port build expiry and ChildSubset, and match desktop declutter.**
      Downloaded the 360205 tracker inputs under `downloads/tracker-360205/` (SHA256SUMS verified),
      unlocked and decoded `discord/build/360205` (`versionCode 360205`, `360.5 - Alpha`, 45 libs,
      6,574 res; `libapp.so` build ID `4b7bfe73…`, wasm host `cd80e831…`). Updated the version gates,
      OkHttp profile (`n90`/`s90`/`oe`, 51 host + 1 path + 72 API entries), inline access gate
      `0x32224ec`, external-reports hosts `0x348048`/`0xbbef6`, renamed the dex patch to
      `phoenix-unlock-360205-dex.patch`, and added `build-expiry.py` (state entry `0xdcec84`).
      Fixed push notifications by removing Firebase Installations and Remote Config from both the
      OkHttp blocklist and the native sink host table while keeping analytics hosts blocked and the
      manifest push components intact. Ported `Op::ChildSubset = 12`, profile dividers, composer
      gift/voice controls and voice-summary hiding. Updated `test_telemetry_strings.py`,
      `check-upgrade.sh`, `manifest.json` (keep-expired-builds) and `OPTIONS.md`. Fresh decode
      `02-patch.sh` reports 79 applied, 19 skipped, 0 failed (`CORE DONE: 61 OK, 0 FAIL`); idempotent
      rerun 68/27/0. `build-quiet.sh` passes 145 quiet + 6 hook tests and strict Clippy; template
      `878b8ea0…` (562,608 bytes), packaged sink `b5fcc90c…` (562,608 bytes); unsigned APK
      `56a4f16a…` (242,309,671 bytes) staged in `discord/dist/`; `check-upgrade.sh` passes. The
      360201 tree, tracker download and dist artifacts are removed. See the [360205 note](discord/reference/android-target-2026-12-18.md).

- [x] **Have GPT-6.3-Astra investigate the Android black screen and apply verifiable sink fixes.**
      Astra (Codex GPT-6.3-Astra, max reasoning) inspected 360205's call/video/PiP/EGL paths
      (`voice/qb`, `voice/l2`, `voice/c0`, `ag/w0`, `hg/e`), reviewed the sink against 360201
      captures and added 26 tests (25 regressions that failed on earlier sink snapshots plus one
      all-switch coverage test); the corrected sink passes all 145 quiet tests. Fixes:
      `piphost`/`tileoverlayportal` call surfaces, layout-collapse release when a hidden spacer or
      all-cosmetic wrapper becomes a fill or gains content, per-prop animation restore that does not
      overwrite newer playback state, bounded exit-order cleanup and revive slot handling, promo
      classification clearing on a new primary id, layout resync on stop paths, all-off settings
      / full prop-count / reused-id guards, stale excluded-subtree flags, Root(0) recovery order
      and parent re-open when the only decoration is recreated or renamed. Validation: 145 quiet + 6 hook tests and strict Clippy.
      No stock renderer patch was justified without new device traces; the sanitized probe patch is
      saved at `discord/reference/android-blackscreen-probe.patch` for the next ADB session.
      The black screen stays unconfirmed on device until the staged APK is signed and installed.

- [ ] **Sign and install the 360.5 APK on the phone and verify notifications and black screen.**
      ADB has no device attached. Push `discord/dist/discord-alpha-360.5-patched-unsigned.apk`
      (`56a4f16a…`, 242,309,671 bytes) with `tools/install-phone.sh`, sign with Sleepy Signer
      (`CN=sleepy`, pinned cert `409d4c20…`) and install over `com.discord` without uninstalling.
      Verify `versionCode=360205`, hooks and zero `UI filtering off` lines, a background FCM push,
      declutter parity, the call-switch/drawer/PiP/interrupted-exit matrix, and apply the probe
      patch only if a freeze reproduces.

- [x] **Finish on-device 360201 verification.** (Superseded by the 360205 rebase; the phone still runs that build.) The last phone install is the 12:30 build (`CN=sleepy`, pinned cert `409d4c20…`, `lastUpdateTime` 2026-12-15 12:30:52, phone-signed `714f2bba…`, 242,662,130 bytes); startup checked `versionCode=360201`, 91 gateway events hooked, 0 `UI filtering off` lines, bridge bound, system font active and Google Sans loaded. The rebuilt unsigned APK `ac52ff75…` (241,485,108 bytes; template `b0658295…`, packaged sink `153de740…`, 550,392 bytes) is staged in `dist/`; ADB is disconnected, so sign it on the phone and install it over `com.discord` first. Then check manually: server tags (including forum channels) and Orb/upsell/quest/bounty surfaces gone, APP/BOT/OP badges remain, passkey and subscription dialogs remain, 20 call switches with voice-user-sheet/drawer/stage/PiP/interrupted-exit transitions, all-toggles-off Settings, **Sleepy settings** during a call, bold/semibold weights, and an A/B check of the stock `Surface::createEvilTwin` video race. See the [360201 note](discord/reference/android-360201-2026-12-15.md).

- [x] **Correct the 360201 tag, bloat and freeze fixes after the Neon/Astra reviews.**
      Reverted the seven generic `Message.getTag*` gates because they hid APP/BOT/SYSTEM badges and did not touch Phoenix chat; only the three clan getters and two decoration getters stay gated. Protected passkey, connection, activity-sharing and subscription-management dialogs; made message and row-prefix checks apply across every id prop; added `guild-cap-upsell`, `guild-profile-upsell*`, `bounties-*`, `quest-dock-*`, `powerups-*`, emoji/sticker offers, referral banner and coachmark ids; kept call-related soundboard/premium-stream upsells protected; and let server tags hide in forum channels while forum tag pickers stay visible. Sink fixes: the active root is never hidden, deleted ids stay in resynced child lists and detached translation is retained only for complete lists, revive reattaches parents after the subtree is restored, revive-only batches protect call paths, `maskedVideo` is decorative, animation stop flags restore their original values, Java `applyOps` exceptions clear the mirror and stop filtering, and the JNI host-method ids use a lock-free fast path with Acquire/Release ordering, a deduplicated 512-entry cache and exception checks. Upgrade gates now verify all 66 UI prop slots plus haptics against `sh/o2.smali`, the real `voice/l6`/`voice/na`/`c6/b1` video path and PiP manifest, exact smali and compiled DEX accessor bodies, packaged libs matching the decoded tree, and telemetry/UI literals. `build-quiet.sh` passes 117 quiet + 6 hook tests and strict Clippy on quiet and hook; a clean decode patch run reports 78 applied, 18 skipped, 0 failed; unsigned APK `ac52ff75…` is staged and `check-upgrade.sh` passes. ADB was disconnected, so this APK is unsigned and the old `714f2bba…` phone build remains installed; the stock `Surface::createEvilTwin`/surface teardown race stays open for phone A/B. See the [360201 note](discord/reference/android-360201-2026-12-15.md).

- [x] **Restore the 360201 server-tag, Orb and upsell removals and add upgrade gates.** (Superseded by the correction pass above; the generic `getTag*` gates were reverted.)
      The 360201 rebuild patches the seven 360.1 native chat `Message` tag accessors (`getTag*`) in addition to the legacy clan-tag fields, so `MessageTagView` and its accessibility path return null while `serverTags` hides. The Rust UI matcher now tokenizes CamelCase/underscore ids and hides whole `orb`/`upsell`/`promo`/`nitro` tokens plus `guild-upsell` prefixes, covering the 360201 `OrbsMenuFrame`, `orb-wallet-*`, `quest-orbs-*`, `GuildProfileCreateTagUpsell`, `profile-display-name-styles-promo` and related surfaces without hiding ordinary rows; 32 more 360201 call/voice surface ids keep call batches protected. `test_telemetry_strings.py` now asserts the native tag accessors stay gated by `nativeCosmeticFlags`. `build-quiet.sh` passes 110 quiet + 6 hook tests and strict Clippy; `02-patch.sh` reports 74 applied, 26 skipped, 0 failed; `check-upgrade.sh` and `check-no-js.sh` pass; unsigned APK `a815ddc2…` (241,485,108 bytes) staged in `dist/`. Device signing/install is pending ADB; the black-screen video-race item stays open. See the [360201 note](discord/reference/android-360201-2026-12-15.md).

- [x] **Shrink and clean up the Android sink and patch suite, and apply the Muse Wonder residual fixes.**
      Neon XHigh removed dead helpers/imports and the direct `serde` dependency, packed matcher tables (relative relocations 1,258 -> 422), cut `picker.dex` 12,328 -> 2,384 bytes and made UI/invoke/URL/gateway hot paths faster; the template fell from 596,864 to 542,672 bytes (-9.1%) while keeping `opt-level = "s"` (`z` regressed UI filtering 68-74%). Muse Wonder 1.0 audited the five open Android freeze/telemetry items; Neon then implemented stripped-media restoration with a 64-unit cap and three tests, bounded overflow resync with two tests, the safe RN devsupport FrameTimingsObserver no-op, and shape/upgrade gates. FrameTrace `q3.smali` commits were left stock after verifying they are ProductionWrite (not FrameTrace); PlayCore AssetPacks, Leyline x7, Firebase `fz/c` direct `HttpURLConnection`, and the stock `Surface::createEvilTwin` race remain documented residuals. `build-quiet.sh` passes 109 quiet + 6 hook tests and strict Clippy; `02-patch.sh` reports 67 applied, 26 skipped, 0 failed; `check-upgrade.sh` passes; unsigned APK `f5b5390e…` (241,485,108 bytes) is staged in `dist/`. See the [360201 note](discord/reference/android-360201-2026-12-15.md) and [telemetry audit](discord/reference/telemetry-audit-2026-12-15.md).

- [x] **Update Android to Discord 360.1 Alpha (360201) and harden the call-switch sink.**
      Tracker 360201 base and splits verified under `downloads/tracker-360201/`; a new unlock patch forces `PhoenixLaunch.m(Context)Z` on after the old log anchor was removed, decode reports `versionCode=360201` / `360.1 - Alpha`. Updated `core.py`, `blocklist.py`, `phoenix.py`, `libapp-gate.mjs` and sink config for 360201; `02-patch.sh` applies 67 targets with 0 failures (`CORE DONE: 55 OK, 0 FAIL`), `libapp.so` and the wasm host rewrite the external-reports host, and Firebase Installations/Remote Config hosts are blocked. Sink hardening from the Neon XHigh and GPT-6.3-Astra reviews: real 360201 voice/user-sheet/stage/stream ids and four-token joins, sharedPresenter/cameraZoomSlot/surfaceView/maskedVideo call markers, active root promotion and stale-sibling child filtering, delete/revive protection, poisoned-lock shutdown, stateless all-toggles-off settings, settings-in-call discovery, mirror-only edit-budget fix and safer spacer inference. `build-quiet.sh` passes 109 quiet tests, 6 hook tests and strict Clippy; `check-upgrade.sh` passes; unsigned APK 241,485,108 bytes staged. The 360200 build, tracker downloads and old dist files are removed. Residual items (stock video surface race, bounded overflow resync fallback, PlayCore/FrameMetrics, Firebase Installations direct HttpURLConnection) are recorded in the note. See the [360201 note](discord/reference/android-360201-2026-12-15.md).

- [ ] **Verify the 360200 call switch on the phone.** Both black-screen
      captures show continued rendering and video surface changes. The sink
      now protects the video path across moves and restores earlier hides
      and shortened lists. The unsigned build `cd95c267…` passes 97 quiet
      tests, 6 hook tests, strict Clippy, alignment, and the no-JavaScript
      check. The last confirmed phone build remains `2009ca1f…`. See the
      [evidence and device checks](discord/reference/android-call-switch-drawer-2026-12-14.md#live-captures-at-194338-and-194533-cet).

- [x] **Hide the 360200 Nitro gift button and the remaining server tags.**
      Muse Wonder 1.0 traced the live 360200 `libapp.so` ids:
      `gift-button`/`gift_button` (`gift_button.rs`, `GiftButtonView`),
      `gift-slot`, `gift-icon`, `GiftIconCoachmark` and `gift-intent-*`,
      plus `server-tag-row-chiplet`, templated `server-tag-*`/`guild-tag-*`,
      `reply-guild-tag`, `profile-user-tag`, `tag_chiplet`, `primary_guild`
      hints and the `clan_tag_chiplet_view.xml` bare `tag` child. The sink
      now checks accessibility, native and generic ids for promo ids, hides
      the gift button and its slot/coachmark and gift-intent CTAs while
      keeping gift pickers and gift-named rows, and hides any `chiplet` token,
      bare `tag` compound and `primary guild` hint while keeping tag search,
      pickers, management rows and role/bot/forum tags. `build-quiet.sh`
      passes 87 quiet + 6 hook tests with strict Clippy; template `15343b21…`
      (572,992 bytes), packaged sink `1fcd5e05…` (572,992 bytes); `02-patch.sh`
      64 applied, 27 skipped, 0 failed; unsigned APK `449ee7ed…` (241,460,150
      bytes); `zipalign` and `check-no-js.sh` pass; phone-signed `2009ca1f…`
      (242,644,536 bytes) is installed over `com.discord` at
      `versionCode=360200`. These artifacts supersede `b3af1a28…`,
      `5f83cae0…` and `b7824508…` in the older entries below. Device visual
      checks remain. See the [360200 note](discord/reference/android-360200-2026-12-14.md).

- [x] **Review and harden the 360200 call switch and voice drawer with Astra.**
      Codex GPT-6.3-Astra at max reasoning reviewed the sink and edited
      `lib.rs`: call ids now match complete token runs shared by the batch
      and mirror paths, the tree keeps a persistent call-surface set, and
      shortened-parent edits, caps, stale hides, settings-row reuse and
      unhide paths have tighter checks and regression tests. Host tests:
      84 quiet and 6 hook tests, strict Clippy; template `b3af1a28…`
      (570,640 bytes); `02-patch.sh` 64 applied, 27 skipped, 0 failed; APK
      `5f83cae0…` (241,457,798 bytes, packaged sink `4d48ee62…`, 570,640
      bytes); `zipalign` and `check-no-js.sh` pass. The signed install
      `b7824508…` (242,644,536 bytes) is on the phone at
      `versionCode=360200`. Astra hit its usage limit during its own arm64
      build step; the validation and rebuild were completed here. See the
      [call-switch note](discord/reference/android-call-switch-drawer-2026-12-14.md).

- [x] **Fix the unresponsive call switch and gray voice drawer on 360200.**
      Fresh string extraction from `libapp.so` shows the live call UI uses
      `voice-panel-*`, `voice-dock-*`, `voice-drawer-*`, `voice-pip-*`,
      `prejoin-*` and `activity-panel-*` ids, none of which were call
      surfaces in the sink, so call-switch, dock and drawer batches took
      the cosmetic filter and could be detached, zeroed or stalled. The
      sink now recognizes those families by complete id tokens (including
      compact and camel-case forms), forwards their batches untouched, and
      keeps `voice-channel` list rows filterable. A persistent call-surface
      set drives marker-less updates, stale-hide clearing, child-list and
      unhide paths; `MainActivity` `configChanges` stays stock because a
      call switch is not a configuration change. 84 quiet and 6 hook tests
      pass with strict Clippy; the unsigned APK is `5f83cae0…`
      (241,457,798 bytes, packaged sink `4d48ee62…`, 570,640 bytes),
      `zipalign` and `check-no-js.sh` pass. The phone-signed APK
      `b7824508…` (242,644,536 bytes) installed over `com.discord` at
      `versionCode=360200` on 2026-12-14; check the call switch, voice
      drawer, PiP button and notification on the phone. See the
      [call-switch note](discord/reference/android-call-switch-drawer-2026-12-14.md).

- [x] **Update Android to Discord 360.0 Alpha (360200) and review upstream.**
      The Vendetta tracker base and splits verify under
      `downloads/tracker-360200/`; `01-decode.sh` reports `versionCode=360200`
      and `versionName=360.0 - Alpha`. The host build ID is
      `16d03aa86305…`; the OkHttp profile follows `m90`/`r90`/`ne`; the
      `libapp.so` inline access grant at `0x2793a10` is skipped (stock
      `0x54000140` -> NOP `0xd503201f`); the telemetry ring is `t`/`z` and
      `getDisplayNameStyles` returns `Lia/c;`. `02-patch.sh` reports 64
      applied, 27 skipped, 0 failed; the gateway anchor falls back to
      `READY_SUPPLEMENTAL` at `0x80fb68` because `MESSAGE_CREATE` and
      `MESSAGE_UPDATE` are absent. The hardened call-switch fix rebuilt the
      sink template to `b3af1a28…` (570,640 bytes, packaged `4d48ee62…`)
      and the APK to `5f83cae0…` (241,457,798 bytes); `build-quiet.sh`
      passes 84 quiet and 6 hook tests with strict Clippy, and
      `zipalign -c -P 16 4` and `check-no-js.sh` pass on the staged
      `discord/dist/` APK. The phone-signed copy `b7824508…`
      (242,644,536 bytes) is installed over `com.discord` at
      `versionCode=360200`. The 359209 tree, tracker download and old dist
      artifacts are removed. The upstream review found no portable Android
      change; the narrow glyph-cluster free audit found only stale task-board
      references, now fixed. Device checks remain. See the
      [360200 note](discord/reference/android-360200-2026-12-14.md).

- [x] **Check Sunbird Gerrit changes 2750 and 2543.**
      #2750 (`desktop: draw account-row buttons in Discord's node tree`,
      open at patchset 2) handles account rows built in the `Rc<Node>` tree
      since 101321 and adds an account-actions locator. Sleepy adds no
      account-row buttons, so it is locator reference only. #2543 (`sigs:
      find the access evaluator a patched apk already rewrote`, merged) reads
      dispatcher call steps because a patched evaluator's `mov w0,#1; ret`
      is dropped as an outlined stub. Sleepy writes the inline 360200 grant
      directly and has no rescan path, so no port was needed.

- [x] **Protect the call stage from the UI filter.**
      `libapp.so` names the call stage with `stage-call-*`, `voice-stage*`,
      `call_stage` and `callstage` ids, but none were in the sink's call
      markers. A stage batch could therefore be filtered and its child list
      rewritten while the shell released the video surface, which is the
      black call screen with working taps. Added nine markers and the
      stage/voice token and compact sequences; 62 quiet + 6 hook tests pass.
      Sink template `db93eab5…`, unsigned APK `235eba99…` (249,360,672
      bytes); install waits for the current voice call to end. See the
      [call-stage note](discord/reference/android-call-stage-2026-12-12.md).

- [x] **Restore stock PiP.**
      Clicking the native PiP button or the call notification action went
      black because PiP was disabled in the manifest while the call UI still
      built its snapshot/cover and requested params. The stock `fb` transition
      and `ExternalPipModule` are restored and both activities set
      `supportsPictureInPicture="true"`. Unsigned APK `2e3d489c…`
      (249,431,836 bytes), sink unchanged `b226582e…`. Install and test the
      PiP button, the notification action, and call switching. See the
      [call-stage note](discord/reference/android-call-stage-2026-12-12.md).

- [x] **Add an inline access-gate fallback.**
      Ported astral-app/astral #1073 to `patches/libapp-gate.mjs`. When the
      `0xcdc364` evaluator prologue changes, the patcher now finds the
      experiment-string `ADRP+ADD`, the `B.EQ`, the `mov w8,#2` grant and its
      `strb w8,[xN]` store, and NOPs the single branch; zero or multiple
      matches fail closed. `--self-test` covers the decoders and a synthetic
      grant. The scan finds one real branch at `0x217b86c` in both the stock
      and patched 359209 `libapp.so`; the evaluator patch still runs first.

- [x] **Fix the call-join freeze and the call-switch black screen.**
      The view-wire mirror cleared on every root op, but the host resets its
      view map and child cache only on root `0`; a non-zero root re-parents the
      overlay node and keeps both. A call batch also bypassed the childEdits
      translation, so an edit against a parent the filter had shortened threw
      `childEdits past view` and reset the UI. The sink now clears only on root
      `0`, mirrors near-cap batches, stops filtering when it cannot mirror a
      batch, and rewrites only the detached-parent childEdits in a call batch.
      62 quiet and 6 hook tests pass with strict Clippy; the sink template is
      `7dda4e70…` and the unsigned APK is `77b92413…` (249,431,836 bytes). The
      build still needs Sleepy Signer and the device checks. See the [359209
      note](discord/reference/android-359209-2026-12-11.md).

- [x] **Fix the in-call tap black screen.**
      The manifest keeps PiP off, so `fb.h` is now a no-op and the React
      `ExternalPipModule.enterPipMode` rejects its callback and runs the
      normal `onPipModeChanged(false)` cleanup instead of leaving the opaque
      cover. The sink also protects call/PiP ids and forwards the missing
      marker compounds. The suite applies 67 targets; the APK is
      `6b1f6a9d…` (249,356,736 bytes). The phone install and launch are
      verified; the real call-switch check remains. See the [359209
      note](discord/reference/android-359209-2026-12-11.md).

- [x] **Hide the Android Checkpoint 2026 entry.**
      The live accessibility id is `CheckpointProfileEntrypoint`, which has
      no separator after `checkpoint`. The promo matcher now carries the
      exact id and a `checkpointprofile` prefix. The sink template is
      `ac6f6405…`; the installed `75d61a20…` build shows no Checkpoint node
      while `Badge Directory` and `Edit Profile` remain.

- [x] **Rebase to Discord 359209 and drop 359207.**
      The Vendetta tracker base and splits verify under
      `downloads/tracker-359209/`; `01-decode.sh` reports `versionCode=359209`
      and `versionName=359.9 - Alpha`. The OkHttp package stays `m90`; the
      chain proceed is `y0` and the fourth stats registration is `jg/p`. The
      `libapp.so` access evaluator at `0xcdc364` returns true after the
      Vendicated resolver check; the older Option site at `0x217b834` is
      restored to stock.
      `02-patch.sh` reports 67 applied and 0 failed; the sink template is
      `ac6f6405…` and the unsigned APK `6b1f6a9d…` (249,356,736 bytes) is
      staged in `dist/`. The phone was connected on 2026-12-11: Sleepy Signer
      signed `75d61a20…` and installed it over `com.discord`;
      `versionCode=359209` and a clean launch were verified. The manual
      call-switch and settings checks remain. See the
      [rebase note](discord/reference/android-359209-2026-12-11.md).
- [x] **Run the 359209 audits.** OWASP ASVS, CWE, Google developer style,
      dead-code removal, unsafe review and Kimi 3.1 Pro/claude-codex second
      opinions ran. The fixes pin split sums, refuse split symlinks, require
      a pinned APK digest and signing key, write patched files atomically,
      bound the sink scan and skip the unchanged-batch clone. Accepted
      boundaries are in the desktop audit note.
- [x] **Remove the old Android build trees and artifacts.**
      Deleted `discord/build/358207`, `discord/build/359204`, the archived
      APKs, every older tracker download and `reference/legacy`. Only the
      359209 tree, tracker source, staged unsigned APK and signed current
      artifact remain; the patch suite gates 359209 only.
- [x] **Rebase to Discord 359207 and drop older targets.**
      The Vendetta tracker base and splits verify under
      `downloads/tracker-359207/`. The OkHttp profile follows the `m90`
      package, the chain `r90/e` proceed `w0`, the interceptor `le/e` and the
      registrations `q9/o`, `df/m`, `rb/c` and `jh/c`; TelemetryRing moved to
      `u` with config `a0`. The `libapp.so` access evaluator at `0x219a8d8`
      returns `Some(true)` after its prologue and
      `2026-11-phoenix-app-access` reference check. `02-patch.sh` reports
      63 applied and 0 failed; the sink is `d28182ed…` (565,352 bytes) and the
      unsigned APK `e57ddaea…` (241,763,465 bytes) is staged in `dist/`. The
      phone keeps the signed 359.4 build until Sleepy Signer installs 359207.
      See the [rebase note](discord/reference/android-359207-2026-12-10.md).
- [x] **Verify the call and PiP audit leads and prune the remaining dead tools.**
      Mixed-case call-surface ids now forward (`CallView`, `PIPWindow`), the
      prop-overflow check runs before the mirror is touched, streaming
      parents keep their child lists, hidden media nodes keep their source,
      and a reused Sleepy-row id clears on Create. The sticky-flag,
      `filter_invoke`, lock-hold and unmirrored-call-batch leads are recorded
      with code evidence in the [branch audit](discord/reference/android-branch-audit-2026-12-09.md);
      a protected-parent detach guard was tried and rejected by seven tests.
      `notify.sh` and `apkmirror_recon.py` are removed; all five sink
      dependencies are used. 58 host tests and strict Clippy pass; no APK
      was rebuilt, and device call/PiP checks remain.
- [x] **Audit the mobile tree for desktop leftovers and ASVS hygiene.**
      Removed the desktop `plugin_set.py` helper and seven duplicate Hermes
      target keys. The APK download helper prints the SHA-256 and accepts an
      `APKMIRROR_SHA256` pin; unlock and decode verify `SHA256SUMS`; the
      unlock stage refuses plugins and resets its checkout; the no-JS gate
      scans shipped libraries and runs in the build; the build rejects unsafe
      output names; and UI decoding stops one op past its cap. The dead
      Hermes stub tables, `.hasm` images, remap tools and ten no-op options
      are removed; the manifest is 11 patches with one toggle. Call, video and
      PiP batches are forwarded untouched, and the UI-tree lock is released
      before encoding. The arm64 sink `02ec9728…` (565,352 bytes) and unsigned
      APK `d8059927…` (267,154,984 bytes) are rebuilt; Sleepy Signer signed it
      as `b68ba196…` (268,334,722 bytes) and installed it over `com.discord`
      at 21:01. The 58 host tests and the no-JS gate pass; device call/PiP
      checks remain. See the
      [branch audit](discord/reference/android-branch-audit-2026-12-09.md).
- [x] **Keep the reference and dist trees navigable.**
      Added `discord/reference/README.md` with the current rebase and audit
      notes. The old-build cleanup later removed `discord/dist/archive/` and
      left `dist/` with the 359207 unsigned artifact.
- [x] **Run the 359204 security and performance audit.**
      The patch suite applies 0 failures, the sink is 563,248 bytes with 53
      quiet and 6 hook tests, and the signed APK is installed. ASVS, CWE,
      OWASP and Google style have no high finding. See the
      [audit note](discord/reference/android-audits-2026-12-09.md).
- [x] **Rebase to Discord 359204.**
      The Vendetta tracker base and splits verify; the OkHttp profile follows the
      `l90` package, the gate is open at `libapp.so:0x1c30894`, and the suite
      applies 65 targets initially and 0 failures on reapply. The 359204 unsigned
      APK is `7b414b81…` (267,152,880 bytes). See the
      [rebase note](discord/reference/android-359204-2026-12-09.md).
- [x] **Sign and install the 359204 APK on the phone.**
      Sleepy Signer signed the staged copy with `CN=sleepy`; it is installed as
      `com.discord`, `versionCode=359204`, and starts. The 359204 signed APK
      is `a2496fff…` (268,330,626 bytes); unsigned is `7b414b81…`. The phone
      had only a separate `com.discord.phoenix` 358207 package, which was left
      untouched. The profile tag check passed; the remaining visual, tap, call
      and ANR checks remain for the user.
- [x] **Hide the unlabelled profile tag chip.**
      An ADB accessibility dump showed the visible chip has no resource id and
      its text has row-name props, so the id matcher could not see it. The sink
      now recognises the unstyled content row around a server-tag badge and a
      short tag text, and hides the styled wrapper, its text and its padding;
      usernames, role tags and short names outside a styled pill stay visible.
      All 53 quiet tests and strict Clippy pass. The signed APK is installed;
      the profile tag check passed.
- [x] **Apply the Muse security fixes and stage the hardened APK.**
      `init` and the row resets now fail closed, an oversized UI batch is
      rejected before decoding, and the sink is `e5e94eb7…` (563,872 bytes).
      The unsigned APK `cb291f12…` is staged; the phone was disconnected
      before Sleepy Signer could install it.
- [x] **Cache id tokens in the UI filter.**
      `upsert_props` runs many matchers on the same accessibility id, and each
      matcher rebuilt the lowercase token vector. The sink now caches the last
      eight ids and their tokens per thread. A 200,000-lookup host benchmark
      measured 34 ns cached against 879 ns uncached; the sink grows by 4,920
      bytes to 563,248. All 53 tests and strict Clippy pass; the signed APK is
      installed.
- [x] **Audit animated profile effects and server tags in the native sink.**
      Every known surface identifier is covered: `matches_decoration_id`
      covers `profile-effect-layer`, `profile-avatar-decoration`,
      `profile-nameplate`, `profile-frame-*` and `row-name-effect`;
      `matches_server_tag_id` covers the profile, member, DM, message-author
      and chiplet tag ids; bare `TagText`/`TagIcon`/`TagGraphic`/`TagContainer`
      use the contextual path. No new gap was found in the 358207 bundle. The
      staged APK `cdc0dacc…` (271,992,820 bytes) carries the sink; ADB is still
      disconnected, so an install watcher signs and installs it when the phone
      appears.
- [x] **Assess the Android black-screen and call-freeze paths.**
      The revive-subtree, forward-at-cap and opacity/alpha/scale removals are
      in the staged sink. The PiP black screen matches the Android 17 DP11 HWUI
      `AutoBackendTextureRelease` abort in the stock video `TextureView` path;
      no safe in-app fix exists without a device trace, so no video patch
      ships. See the [black-screen note](discord/reference/android-blackscreen-pip-2026-12-06.md).
- [x] **Bump to Discord 358207.**
      The Vendetta tracker base and splits verify with the stock certificate;
      the optional-host unlock, patch changes, sink injection and build gates
      pass. The unsigned APK is `cdc0dacc…` (271,992,820 bytes) at
      `discord/dist/discord-alpha-358.7-patched-unsigned.apk`; no phone was
      attached, so signing and install are pending. The 358207 host registry
      has no `MESSAGE_CREATE`/`MESSAGE_UPDATE` slots, so the gateway message
      filter is off; cosmetic gateway events still run. See the
      [358207 note](discord/reference/android-358207-2026-12-06.md).
- [x] **Remove older Android build support.**
      `core.py`, `phoenix.py` and `blocklist.py` accept only 358207; the 3582,
      3583 and 3584 OkHttp profiles, instruction patches and string profiles
      are gone, and the phone installer defaults to 358.7.
- [x] **Fix the call-time channel tap and UI-filter freeze paths.**
      The 358207 UI wire is still version 1; revive clears the sink's hidden
      state, the UI filter forwards at its cap instead of pruning live rows,
      and the opacity/alpha/scale hide props are gone. Sink template
      `8134dcb5…`; the rebuilt APK is `cdc0dacc…` (271,992,820 bytes). See the
      [call UI note](discord/reference/android-call-ui-2026-12-06.md).
- [x] **Run the Android tooling audit.**
      Tinsel found the duplicate `TARGETS` keys, the unused `skipped` global,
      the SHA-1 footer call and the stale blocklist comment; the fixes are in.
      The sink now uses `memchr::memmem`/`memchr2` for needle searches and has
      a bounds/case test. Sink template `8134dcb5…` (556,936 bytes), packaged
      sink `3b5dd513…`, APK `cdc0dacc…` (271,992,820 bytes); 51 quiet and 6
      hook tests pass. See the
      [358207 note](discord/reference/android-358207-2026-12-06.md).
- [x] **Fix the 358207 Phoenix access gate.**
      The gate moved to `libapp.so`; the only function referencing the
      `2026-11-phoenix-app-access` table now returns `Some(true)` at RVA
      `0x2878094`. The tracked `libapp-gate.py`/`.mjs` patch runs from
      `02-patch.sh`; the staff check stays stock. The gate-fixed APK is
      `cdc0dacc…` (271,992,820 bytes); ADB disconnected before sign/install.
      See the [358207 note](discord/reference/android-358207-2026-12-06.md).
- [x] **Audit the remaining call freezes and black screens.**
      Flint found eight leads. The revive path only cleared the revived node,
      not descendants hidden by `collect_descendants_hidden`; that is fixed and
      tested. The sink template is `8134dcb5…`, the gate+revive APK is
      `cdc0dacc…` (271,992,820 bytes). The child-list, zero-layout, cap,
      gateway-call-event and panic-atomicity leads remain measure-first. The
      APK still needs sign/install when ADB reconnects.
- [x] **Retire the 358207 tap/call task.** Removed with 358207 support; the
      359207 build is staged for the next device pass.
- [x] **Investigate black screens and PIP with free Tinsel Alpha subagents.**
      The PiP black screen matches the Android 17 DP11 HWUI
      `AutoBackendTextureRelease` abort, with the stock
      `VideoStreamViewManager` and no Sleepy PiP edit. The Flint 1.1 retries
      flagged two candidates. The opacity/alpha/scale hide props are now
      gone as part of the call UI fix; that is hardening, not a verified PiP
      fix. MainActivity `configChanges` still omits density,
      layoutDirection, colorMode and fontScale (low), and stays unchanged
      without a device trace. See the
      [audit note](discord/reference/android-blackscreen-pip-2026-12-06.md).
- [x] **Rebase to Discord 358204 and validate the unsigned APK.** The Vendetta
  tracker base and arm64, English, hdpi, and xxhdpi splits verify with the stock
  certificate. The unlock, decode, native sink and patch suite pass (70 applied,
  0 failed), and the unsigned APK is staged at `discord/dist/`. See the
  [358204 rebase note](discord/reference/android-358204-2026-12-04.md).
- [x] **Phone-sign and install 358204.** ADB connected to the Pixel 10 Pro;
  Sleepy Signer signed `discord-alpha-358.4-patched-phone-signed.apk`
  (`28e955ab…`, 267,173,729 bytes) with `CN=sleepy` and the installed key;
  `adb install -r` kept `com.discord` at `versionCode=358204` (last update
  2026-12-04 20:23). See the
  [358204 rebase note](discord/reference/android-358204-2026-12-04.md).
- [x] **Retire the 358204 visual check.** Removed with 359204 support. Check your profile, the profile pop-out, the
  member list, the DM header, and message authors with both cosmetic switches
  on, then verify the preserved tags, media, activity, and message content.
  The 358.3 visual checklist carries over.
- [x] **Retire the 358.4 profile-cosmetic follow-up.** Removed with 359204 support. The first 358.4 install still drew
  animated profile decorations and the profile server-tag word plus its gap.
  The sink now excludes cosmetic ids from profile/card/row surface marks and
  lets compact non-username tag text under a profile surface count as a tag
  leaf. A profile-header regression test fails on the old guard and passes
  now; the animated-decoration test passes on both shapes. The rebuilt sink
  is `b6efe335…`, the unsigned APK is `4e1838e9…`, and the phone-signed
  `732caf87…` (267,128,673 bytes) is installed at 20:55. Visual verification
  of animated decorations and the tag gap is pending. The installer now waits
  30 s of stable signer output instead of 10 s, after the first pull came back
  truncated.
- [x] **Rebase to Discord 358203 and validate the unsigned APK.** Started and
  staged December 3. The rebase fixes the moved Leyline bridge and opcode,
  clears matched gateway cosmetics, and guards the native chat author binder.
  The Vendetta tracker base and splits verify with the stock certificate.
  See the [358203 rebase note](discord/reference/android-358203-2026-12-03.md).
- [x] **Phone-sign, install, and visually verify 358203.** Closed as superseded
  by the 358.4 rebase before a phone was available; the visual checks move to
  358.4 above. The December 2 profile pop-out and effect pass does not count as
  a fix.

- [x] **Hide tags in DM rows and the channel list and collapse the pill gap.**
  The device check confirms DM and channel-list tags are gone. The sink has
  43 tests, the APK is rebuilt, phone-signed as `c71fe653…` and installed.
  See the [cleanup note](discord/reference/android-cleanup-2026-12-02.md).
- [x] **Install the 358.2 profile pop-out and card-effect build.** Sleepy
  Signer signed `f23ed727…` (279,088,560 bytes) and installed it over
  `com.discord`. The 43 tests, Clippy, and startup checks passed, but the
  reported visible tag and effects invalidate the third pass as a cosmetic
  fix. The visual follow-up is the open 358203 request above. `claude-codex`
  remains reserved by the user.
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

- **JNI hook hardening (2026-12-03).** Hook JNI/bridge entry points now catch
  unwinds, recover poisoned mutexes where safe, and check JNI function-table
  slots before calling them. On failure they log once and pass through or skip
  safely, keeping hook state consistent and preserving filter behavior. See
  [android-jni-hardening-2026-12-03.md](discord/reference/android-jni-hardening-2026-12-03.md).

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

- **358203 unsigned (JNI-hardening pass, historical):** the removed
  `discord/dist/discord-alpha-358.3-patched-unsigned.apk` was 263,901,105
  bytes, SHA-256 `90c16cdc7d485d22160f30a51f882871eb37db0f011d7a72d651ca68beba903e`.
  It was `com.discord`, `versionCode=358203`, arm64. This pass hardened the hook
  JNI boundaries only; filters and behavior were unchanged. See the
  [rebase note](discord/reference/android-358203-2026-12-03.md).
- **358200 historical:** the December 2 unsigned APK was `352b9aee…`
  (277,594,264 bytes); the phone-signed copy `f23ed727…` (279,088,560 bytes)
  was installed over `com.discord` at 23:34. No 358203 install replaces it.
- Earlier reports:
  [`discord/reference/android-cleanup-2026-12-02.md`](discord/reference/android-cleanup-2026-12-02.md),
  [`discord/reference/android-3582-video-tags-2026-12-02.md`](discord/reference/android-3582-video-tags-2026-12-02.md),
  [`discord/reference/android-3582-2026-12-01.md`](discord/reference/android-3582-2026-12-01.md),
  [`discord/reference/android-tags-2026-12-01.md`](discord/reference/android-tags-2026-12-01.md),
  [`discord/reference/android-build-cache-2026-11-28.md`](discord/reference/android-build-cache-2026-11-28.md).

## Validation

- **358203 JNI hardening (2026-12-03):** hook tests pass (6: panic boundary,
  poison recovery, `jni_fn` check, registry boundary pattern, scan); 47 sink
  tests pass; `cargo clippy -p quiet --no-deps -- -D warnings` passes.
  `build-quiet.sh` rebuilt the arm64 template, `02-patch.sh` reported 70
  applied, 26 skipped, 0 failed, and `03-build.sh` replaced only `libplg.so`
  in the built APK. New unsigned APK:
  `discord/build/358203/out/discord-alpha-358.3-patched-unsigned.apk`
  (263,901,105 bytes, SHA-256
  `90c16cdc7d485d22160f30a51f882871eb37db0f011d7a72d651ca68beba903e`).
  APK not signed, not installed, no phone validation.
- **358203 prior pass:** 47 sink tests pass; Clippy, dependency audit, and the
  arm64 release build pass. The full patch pass reports 70 applied, 26 skipped,
  and 0 failed (clean replay: 72 applied, 24 skipped, 0 failed). All 33 changed
  or added smali files assemble. APK alignment, ZIP CRC, version and ABI, dex
  layout, and `check-no-js.sh` pass. The APK is unsigned; startup, visual,
  crash, and ANR verification are pending.
- Historical December 2 cleanup pass: 82 applied, 52 skipped, 0 failed; core's final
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
- Historical December 1 pass: 66 applied, 38 skipped, 0 failed. Core's final
  pass is 50 OK; blocklist rebuilds 54 host and 81 API entries; the Phoenix host
  patches report 8 OK.
