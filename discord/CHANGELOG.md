# Changelog

All notable changes to this build are recorded here.

This file follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and
the [Google developer documentation style guide](https://developers.google.com/style).
Versions are listed newest first. Sign unsigned builds with Sleepy Signer before you install them.

Write entries for the reader, not for the author:

- One line per change. State what changed, not how it was found.
- Put the user-visible effect first. Keep implementation detail in
  `reference/`, and link to it.
- Use `Added`, `Changed`, `Deprecated`, `Removed`, `Fixed`, and `Security`.
  Omit a heading when it has no entries.

## [Unreleased]

### Added
- Your Android upgrade gate now runs with one command, `discord/tools/check-all.sh`, which covers the native sink tests and Clippy, all 12 manifest patches, all 9 patch scripts, all 11 `quiet.json` flags and 11 filter features, and reports every failure in one pass.
- Your Android native sink now asserts the `quiet.json` defaults and the silent-typing and analytics invoke flags in `invoke_config_flags_control_typing_and_analytics`.

### Fixed

- Your Android profile, popouts and home UI no longer show Wishlist or Checkpoint surfaces: the promo matcher now treats `wishlist` and `checkpoint` as whole ID components, covering composite IDs such as `profile-wishlist-card`, `edit-wishlist`, `wishlist-preview`, `CheckpointUserStatusMenuItem` and `CheckpointUserProfilePopoutCard` while channel, DM and other row IDs that contain those words stay visible.
- Your Android home screen now filters server tags, Orbs, Quests and other bloat again: ordinary 360.5 home nodes with `activity-panel` IDs, array-valued Motion portal props or the generic `voice-dock` shell no longer disable the UI filter for the whole startup batch.
- Your Android client launches Phoenix on 360.5 again: the Dex patch now forces both `PhoenixLaunch` `(Context)Z` launch gates and pads the rest of each method with `nop`, so the Android 17 verifier accepts it and both foreground and push paths take Phoenix.
- Your Android plugin gateway filters load on 360.5: the sink reads the in-memory GNU build ID note fields at word offsets again, so the host build ID matches `PHXPLUG-CONFIG2`.
- Your rebuilt Android APK is signed on the phone and installed over `com.discord` at `versionCode=360205`; launch logs show 91 gateway events hooked, the bridge re-bound, Google Sans active, `collapsed 37 UI node(s)` on the first home batch, and no `UI filtering off` or `call UI source=marker` lines.
- Your Android notifications work again: Firebase Installations and Remote Config stay reachable in both the OkHttp interceptor and the native sink host table, and the manifest keeps the push service, messaging service and permissions.
- Your Android client now preserves 360205 wire op 12 (`ChildSubset` / handedOn) without discarding the UI batch, and treats a subset naming a call path as a call surface.
- Your Android client no longer disconnects after the 360205 build expires: the `libapp.so` expiry state function returns the not-expiring tag.
- Your Android PiP hosts and video tile overlay portals stay protected from late promos and collapse.
- Your Android hidden spacers and all-cosmetic wrappers are restored when they become a fill or gain real content, and stopped animations no longer overwrite newer playback state.
- Your Android filter stop paths restore host-side hidden layout overrides, and all-switches-off settings handling no longer truncates over-cap batches, wraps full prop counts or rewires call controls.
- Your Android recycled promo ids clear their old classification when they gain a new primary id, so a call view that reuses one is not hidden again.
- Your Android recycled content and settings nodes clear stale cosmetic hidden flags, and recreating or renaming the only decoration in a collapsed wrapper reopens both child lists.
- Your Android filter stop recovery leaves a leading `Root(0)` reset first instead of prepending a resync the reset would discard.
- Your Android chat keeps APP, BOT, SYSTEM and OP badges while server tags stay hidden: only the three clan-tag getters and two profile-decoration getters consult `nativeCosmeticFlags`, and the generic `Message.getTag*` getters stay stock. The upgrade check asserts both the gated and untouched bodies.
- Your Android chat hides server tags inside forum channels too while forum tag pills and pickers stay visible.
- Your Android UI hides Orb wallets, quest docks, bounties, Powerups upsells, guild profile and cap upsells, emoji and sticker offers, referral banners and coachmarks; passkey, connection, activity-sharing and subscription-management dialogs stay visible, and row or message ids override promo matching across every id property.
- Your Android call soundboard and premium stream upsell surfaces stay protected like other voice surfaces.
- Your Android window no longer turns black after Discord promotes the active root, because the root is excluded from every hide pass and restored without dropping its visibility.
- Your Android child-list resyncs keep deleted ids for Discord's indexed edits, revive restores parent links after the whole subtree returns, and migration to a call path keeps a shortened list translatable until a complete list arrives.
- Your Android hidden animations and media restore their original playback flags when they enter a call or revive, and a Java `applyOps` exception clears the mirror and stops rewriting.
- Your Android bridge filters skip reflection for every non-host JNI call once both host method ids are known, use Acquire/Release ordering, and check for a Java exception after `applyOps`.
- Your upgrade check now verifies all 66 UI prop slots plus haptic slots against 360201's table, the live `voice/l6`/`voice/na`/`c6/b1` video path and PiP manifest, exact smali and compiled DEX accessor bodies, and that packaged native libs match the decoded tree.
- Your Android call user sheet, focus card, stream tiles and voice panel ids stay protected from cosmetic filtering, and the upgrade suite now covers the 360.1 tag accessors.
- Your Android client now targets Discord 360.1 Alpha (`360201`) only: the `libapp.so` inline access gate at `0x2caf470` and external-reports host at `0x320748` are patched alongside the wasm host, and the 360200 tree, tracker downloads and dist artifacts are removed.
- Your call user sheet, focus card, stream/stage tiles, drawers, docks, panels and soundboard-nitro surfaces now stay protected while you switch calls; `sharedPresenter`, `cameraZoomSlot` and `surfaceView` count as call surfaces, and a closed menu never stays hidden after its view is deleted and revived.
- Your server names and headers keep their state when Discord promotes a non-zero root or deletes one sibling: promoted roots are never replayed into an old child list, stale parents restore only live children, and a poisoned UI mirror stops filtering instead of reusing damaged state.
- Your **Sleepy settings** row stays reachable during an active call and when every UI switch is off, and its bold/semibold text weights render with the requested CSS weight again.
- Your external-reports host is rewritten in `libapp.so` too; Firebase Installations and Remote Config stay reachable for push notifications.
- Your upgrade checks now run `tools/check-upgrade.sh`, which fails on missing patch outcomes, live reports hosts or manifest regressions.
- When you switch calls, Sleepy skips cosmetic changes to batches that move video tiles, their containers, or their overlay slots. See the [call-switch evidence and pending device checks](reference/android-call-switch-drawer-2026-12-14.md#live-captures-at-194338-and-194533-cet).
- If Discord reuses a hidden view for your call, Sleepy restores its original visibility, dimensions, and position in the child list.
- Hiding a decoration preserves the animation data that later updates in your screen transition can reference.
- Your Android chat composer no longer shows the Nitro gift button: the promo matcher checks accessibility, native and generic ids, covers the 360200 `gift-button`, `gift-slot`, `gift_icon_coachmark` and `gift-intent` ids and the Gift labels, and keeps gift pickers, `settings.gift_inventory` and gift-named rows visible.
- Your Android profile, member and voice rows no longer show leftover server-tag chiplets and tags: the matcher covers the 360200 `server-tag-row-chiplet`, templated `server-tag-*`/`guild-tag-*`, `primary_guild` hint and bare `tag` child ids while tag search, pickers, management rows and role, bot and forum tags stay visible.
- Your prejoin screen, call stage, dock, and voice settings drawer are excluded from cosmetic filtering.
- You can still filter unrelated items with names such as `invoice-card` and `callListener`.
- Your PiP button and call notification use Discord's native picture-in-picture transition.
- Your Android access gate falls back to the inlined grant branch when the evaluator prologue changes: the patcher finds the experiment-string `ADRP+ADD`, the `B.EQ`, the `mov w8,#2` grant and its store, and fails closed on zero or multiple matches.
- Opening a call panel keeps your existing view and child lists until Discord resets the root.
- When you switch calls, Sleepy restores shortened child lists before Discord uses their original indices again.
- The sink stops UI filtering when it cannot mirror a batch, instead of rewriting a later child list against a stale mirror.


- **Your call, video and PiP batches now forward however Discord capitalises or spells their ids.** The surface check ignores ASCII case and matches both hyphenated and unseparated forms, so `CallView` and `call-view` both pass through a hide.
- **A batch with too many props no longer leaves your UI mirror half-updated.** The check runs before the mirror is touched, and the forwarded frame matches what the mirror recorded.
- **A streaming parent keeps all of its children, and a hidden media node keeps its source.** Detaching or media-stripping now skips stream surfaces, while profile and row tag gaps still collapse.
- **A reused settings-row id no longer rewrites an unrelated node.** A fresh node that reuses the Sleepy row's id clears the stale row instead of taking its label.
- **The server-tag word and its gap stay hidden in your profile.** Cosmetic ids no longer mark a profile, card or row surface, so the tag pill's row-sized text reaches the tag-text check instead of being treated as profile content. The profile-header regression test fails on the old guard and passes now; the animated-decoration check still needs a visual pass. See the [358.4 note](reference/android-358204-2026-12-04.md).
- **The phone installer no longer pulls a half-written APK.** It waits 30 s of stable Sleepy Signer output instead of 10 s, which covers the pause before the trailing signature block.
### Changed
- Your Android target is generic: `patches/manifest.json` carries the current package, versionCode, build IDs and obfuscation profiles, the tree is `discord/build/android`, outputs are `discord-patched-*`, and the patch suite accepts only that target.
- Your Android APK is 4.3 MB smaller because smali is decoded without debug info; native libraries stay stored and 16 KiB aligned with `extractNativeLibs="false"`, so installs do not extract another 145.5 MB.
- Your Android sink is hardened at JNI, ELF and filter boundaries: null/overflow guards, fail-closed replacements, panic-safe handler state, bounded ELF tables, case-insensitive invoke and ClearURLs matching, and a 250,000-value decoder budget.
- Your Android patch and signing gates rewrite the OTA and reports hosts to reserved `.invalid` names, reject extra/symlinked splits, verify signed payloads and alignment, and no-debug decode keeps the keychain and font patches working.

- Your Android declutter now hides profile and account popout dividers, composer gift and voice-message controls, and voice participant summaries while keeping ordinary dividers, voice-message playback and call panels.
- Your Android build targets the current Android target in `patches/manifest.json` (Discord 360.5 Alpha, versionCode 360205) arm64 only: the `n90` OkHttp profile, inline access grant at `0x32224ec`, external-reports host, build-expiry bypass at `0xdcec84` and `READY_SUPPLEMENTAL` gateway anchor `0x7ab9b0` are ported; the staged unsigned APK is `30bf54af…` (238,004,519 bytes), phone-signed APK `fc1cff0a…` (239,195,449 bytes), template sink `509c4f7c…` (566,448 bytes) and packaged sink `b60c11ae…` (566,448 bytes). The 360201 tree, tracker download and dist artifacts are removed. See the [target note](reference/android-target-2026-12-18.md) and [audit](reference/android-audit-2026-12-18.md).
- Your Android build is Discord 360.1 Alpha (`360201`) arm64 only: unsigned APK `ac52ff75…` (241,485,108 bytes) staged in `dist/`, template sink `b0658295…` (550,392 bytes), packaged sink `153de740…`, 117 quiet tests and 6 hook tests. The 360200 build, tracker downloads and old dist artifacts are removed; older dated notes stay as history. See the [360201 note](reference/android-360201-2026-12-15.md) and [telemetry audit](reference/telemetry-audit-2026-12-15.md).
- Your Android sink is 9.1% smaller and faster to filter: packed matcher tables replace pointer arrays and linear scans, the embedded helper dex drops from 12,328 to 2,384 bytes, unused `serde` and dead matcher/helper paths are removed, and the hot UI, invoke, URL and gateway paths allocate less.
- Your hidden decorations that later become call media restore their original image and animation properties, and an overflowed filter batch resyncs shortened child lists before stopping instead of leaving the host mirror partial.
- Your Android devsupport FrameTimingsObserver listener is a no-op, and the upgrade gate checks the live `voice/l6`/`voice/na`/`c6/b1` video path and React masked shape, `q3.smali` ProductionWrite commits and telemetry invariants.
- The earlier 360201 build `714f2bba…` (242,662,130 bytes) was signed on the phone with Sleepy Signer and installed over `com.discord`; startup verified 91 gateway events hooked, zero `UI filtering off` lines, the bridge bound, and Google Sans loaded. The rebuilt unsigned APK `ac52ff75…` is staged in `dist/` and still needs on-device signing and install once ADB returns; the call-switch visual matrix remains pending.
- Your Android profile no longer shows the Checkpoint 2026 entry, card, share card, tabs or spinner: the promo matcher covers `CheckpointProfileEntrypoint` and the wider checkpoint id family, and keeps unrelated names like `checkpointed` visible.
- **Your patch suite writes each decoded file atomically and the network blocklist cannot be skipped.** A crash keeps the old smali file, a pre-created symlink is replaced instead of followed, and a missing blocklist fails the build instead of reporting success. The gate patch uses an exclusive random temp file.
- **Your sink builds against patched serde crates.** serde_json 1.0.157 and serde 1.0.230 replace the vulnerable 1.0.154 and yanked 1.0.229 pair, and `cargo audit` is clean.
- **Your 359204 profile tags now hide their text and padding too.** The sink recognises the unlabelled tag chip around a server-tag badge and a short tag text, so the chip's text and padding go together, while usernames, role tags, bot tags, pickers and settings stay visible.
- **Your UI filter reuses each accessibility id's tokens instead of rebuilding them for every matcher.** A cached lookup measured about 25 times faster than an uncached one, so tag and decoration checks allocate less while you scroll.
- **The 359204 sink now fails closed around its constructor and resets its Sleepy row with the tree.** A panic in `init` cannot abort the host, a cleared or pruned tree clears the row and dispatch listener together, and an oversized UI batch is rejected before decoding. The hardened unsigned APK is `cb291f12…` (267,153,504 bytes); the signed install is pending adb.
- **The rebuilt 359204 APK is phone-signed and installed.** Sleepy Signer used `CN=sleepy`; the signed copy is `a2496fff…` (268,330,626 bytes), installed as `com.discord` at `versionCode=359204`.
- **Your 359204 gateway anchor falls back to `READY_SUPPLEMENTAL`.** `MESSAGE_CREATE` and `MESSAGE_UPDATE` are absent, so the gateway message filter stays off and the UI filters run.
- **The earlier 359.4 patch profiles were removed in the 359207 rebase.** The 358.2 through 359.4 profiles and fallbacks are gone.
- **Your UI filter no longer keeps a revived node hidden.** A revive clears the whole subtree's hidden and detached state.
- **Your UI filter revive terminates on a cyclic child list.** The traversal keeps a visited set, and the test covers a grandchild and a cycle.
- **The libapp gate patch writes the library atomically and checks both patch words.** A missing base path or a failed node run reports `[FAIL]`.
- **The 358207 build no longer requires a `MESSAGE_CREATE` gateway anchor.** The unlock patch leaves the anchor at zero, and the sink disables its gateway filters.
- **Your UI filter forwards and turns itself off at its cap.** It no longer rewrites a partial child list, and the opacity, alpha and scale hide props are gone.
- **Your 358207 build can pass the Phoenix access gate again.** The gate moved to `libapp.so`; the patch opens its access evaluator and leaves the staff check stock.
- **The rebuilt 358207 unsigned APK is `cdc0dacc…` (271,992,820 bytes).** Sign it with Sleepy Signer over `com.discord`.
- **Your rebuilt 358207 APK is phone-signed and installed.** Sleepy Signer used `CN=sleepy`, and `adb install` kept `com.discord` at `versionCode=358207`; the tap and call checks remain.
- **Your sink matches host and path needles with the SIMD searcher.** The per-needle window scans are gone, and the matcher tests cover case and bounds.
- **Your Android tooling no longer carries duplicate target keys, an unused counter or a FIPS-failing SHA-1 call.** The Hermes footer checksum now declares that it is not a security use.
- **The APK download helper prints the file's SHA-256 and accepts an `APKMIRROR_SHA256` pin.** A mismatch fails the download before the file is written.
- **The unlock and decode stages verify the downloaded splits against `SHA256SUMS`.** A missing or mismatched file fails before patching.
- **The unlock stage refuses plugins and resets a dirty toolchain checkout.** No intermediate APK carries the upstream JavaScript host, and the tracked patches apply to the pinned base on every run.
- **The APK gate scans every shipped library for QuickJS symbols, and the build runs it on reused and new APKs.** A statically linked host can no longer pass a filename-only check.
- **The build script rejects an output name with a path separator or other unsafe character.**
- **The UI filter stops decoding one op past its cap.** A 16 MiB frame of tiny ops cannot allocate millions of `Op` values, and the caller still fails closed.
- **The patch suite keeps only the live 359.4 patches.** The dead Hermes stub tables, remap tooling, `.hasm` images and ten no-op options are gone; `EXTERNAL_BROWSER` is the only toggle left.
- Your call, video, and PiP updates continue to update the UI mirror even when Sleepy skips cosmetic filtering.
- **The rebuilt 359.4 APK is installed.** The unsigned build is `d8059927…` (267,154,984 bytes), the phone-signed copy is `b68ba196…` (268,334,722 bytes), and the sink is `02ec9728…` (565,352 bytes).
- **You can build for Discord 358.7 Alpha (`358207`) on arm64.** The tracker base and splits verify, the patch suite applies 64 targets with no failures, and the unsigned APK is staged for Sleepy Signer.
- **Your Phoenix unlock follows the 358.7 host change.** Access moved to the bundle's rollout config, so the patcher skips the removed host anchors and keeps the `PhoenixLaunch` patch.
- **Your network blocklist and keychain patches follow the 358.7 renames.** The OkHttp chain proceed, stats registration and `SecretKeySpec` accessor are matched by shape.
- **Your sink loads through `libjnigraphics` when the host drops `liblog`.** The renamed dependency keeps the host's AndroidBitmap imports resolvable.
- **The gateway message filter is off when this build has no message slots.** The 358207 host registry omits `MESSAGE_CREATE` and `MESSAGE_UPDATE`; cosmetic gateway events still run and the UI filters remain. See the [358207 note](reference/android-358207-2026-12-06.md).
- **You can build for Discord 358.4 Alpha (`358204`) on arm64.** The tracker base and splits verify, the patch suite applies 70 targets with no failures, and the unsigned APK is ready for Sleepy Signer.
- **Your 358.4 APK is phone-signed and installed.** Sleepy Signer used the phone's `CN=sleepy` key, and `adb install -r` kept `com.discord` and its data at `versionCode=358204`; visual checks are pending.
- **Your network blocklist follows the 358.4 OkHttp rename.** All four stats interceptors sit on the application list again.
- **Your native telemetry and log patches follow the 358.4 host layout.** The new instruction addresses are verified byte for byte before writing.
- **Your UI filters keep working on 358.4.** The Leyline bridge, the version 1 wire format, and opcode 11 (`revive`) match the new tree; the sink decoder is unchanged.
- **Your rebuilt 358.4 APK is installed for the profile cosmetic follow-up.** The phone-signed build is `732caf87…` (267,128,673 bytes); the unsigned build is `4e1838e9…`, and the sink template is `b6efe335…`.

### Removed

- **The unreferenced build notifier and APKMirror recon helper are removed.** No script or document calls either one.
- **The desktop `plugin_set.py` helper is removed.** The branch carries no desktop tooling.
- **The Hermes body-edit harness, remap tools and `.hasm` images are removed.** 359.4 has no JavaScript function stubs.
- **The unreferenced `changes-artifact.html` is removed.** It advertised the retired plugin host.

## [358.3 Alpha] - 2026-12-03

### Changed

- **You can build for Discord 358.3 Alpha (`358203`) on arm64.** The APK build aligns an unsigned output; use Sleepy Signer on your phone to sign it.
- **Your Discord fallback keeps its stock Hermes code apart from the Sentry DSN edit.** The 358.2 numeric stub table is not applied to 358.3.

### Fixed

- **Your native filters recognize the moved Leyline bridge and keep filtering batches that contain the new opcode.** See the [358203 rebase note](reference/android-358203-2026-12-03.md).
- **Hide server tags and Hide profile decorations also cover the native message-author binder.** Matched gateway updates clear cached cosmetic fields, and matched Phoenix layers have their playback disabled; on-device visual checks are pending.

## [358.2 Alpha] - 2026-12-02

### Changed

- **The `:sleepy` settings process no longer relies on a `MainApplication` guard.** The 358.2 tree has no `:sleepy` branch in `attachBaseContext`; the activity runs in its own process and the settings row opens it directly.
- **The dropped device and call fixes are removed from the patch sources.** Their functions, options, manifest rows and build keys no longer ship, so the tree is closer to stock Discord plus the Sleepy plugins.
- **The blocklist matches host rules on the authority and the API flag on the path.** See the [cleanup note](reference/android-cleanup-2026-12-02.md).
- **The rebuilt 358.2 APK is installed on the phone.** Sleepy Signer signed it with the phone key (`CN=sleepy`) and `adb install -r` kept `com.discord`; the phone-signed copy is `c71fe653…` (278,994,352 bytes). The local test-key build is `0bfe5bfc…` (278,683,059 bytes).
- **The 358.2 build uses the stock video surface again.** Video tiles and PIP use Discord's `TextureView` renderer; see the [video and tag note](reference/android-3582-video-tags-2026-12-02.md).
- **The native sink is rebuilt from the current source.** The APK carries the
  reentrant UI lock, the panic guard and the 8192-id hidden-node cap.
- **The APK is rebased on Discord 358.2 Alpha (358200).** The native sink
  targets the new host build; the telemetry, blocklist and keychain patches
  are re-derived for the new dex and host library. The suite reports 66
  applied and 0 failed.
- **The custom device and call fixes are dropped.** Camera mirror, right-edge
  back, foreground-service type, incoming-call image fetch, video surface and
  EGL workarounds, capture resolution, surface teardown, React Compiler,
  experiment pins and translation stripping are no longer applied. See the
  [358.2 note](reference/android-3582-2026-12-01.md).
- **The stats interceptor is registered on the application list.** Two 358.2
  clients added it to the network list, where the blocklist's synthetic 204
  would throw; both calls now use the application-list adder.
- **The Sleepy settings activity has no launcher icon.** It stays reachable
  from Discord's Settings row.
- **The Android build reuses unchanged outputs.** An unchanged tree reuses the
  built and signed APK; a sink-only change replaces `libplg.so` inside the
  existing APK instead of running apktool again.

### Fixed

- **The native bridge frees its JNI local references and retries a failed registration.** Reflection runs in a local frame, pending exceptions are checked between calls, the guest host is stored once under a lock, and `NATIVE_BOUND` is set only after `RegisterNatives` succeeds.
- **UI batches and Java apply calls take the UI lock before filtering.** A concurrent batch can no longer invert the tree order between Rust and `UIManager`.
- **`quiet.json` is read through a bounded `File::open` handle, not a metadata-then-read pair.** A file that changes between the calls cannot exceed the 1 MiB cap.
- **The settings gate tools follow the current tree.** `smali-check.sh` discovers every `smali*` directory, `tree_manifest.py` skips only the top-level `build/`, and `check-no-js.sh` also rejects `.mjs` and `.cjs`.
- **Message events now reach the native filters.** The gateway install listens for `MESSAGE_CREATE` and `MESSAGE_UPDATE`, so link cleanup, silenced authors and blocked stickers run again.
- **The native panic guard works in release builds.** The sink builds with `panic = "unwind"` and the gateway filter catches a panic and forwards the frame instead of aborting the app.
- **`quiet.json` is written with mode 0600.** The settings activity sets the mode before the rename.
- **A filtered batch with more than 65,535 properties is forwarded unfiltered.** The wire format's 16-bit property count can no longer truncate.
- **The PayPal logger path is blocked by its full path, and the host list drops three subsumed entries.** The interceptor rebuilds 49 host, 1 path and 81 API rules.
- **An unchanged Android tree reuses the built APK.** The cache stores the post-build unsigned hash, so the signed output is no longer rebuilt every run.
- **Server tags no longer draw in DM rows or the channel list.** The native UI tree hides tag pills inside rows and detaches hidden children so the empty pill space collapses, while avatars, channel rows, message content, emoji, stickers and call streams stay. The gateway also walks top-level arrays and strips DM recipient clan tags and collectibles.
- **The 358.2 profile pop-out and card-effect fixes do not pass visual verification.** The third pass shipped native matchers and synthetic tests, but users could still see the tag text and playing effects; see the [358203 rebase note](reference/android-358203-2026-12-03.md).
- **The installed 358.2 build starts with its native filters active.** Startup reports the hooked gateway events, message slots and cosmetic slots, the system font active, and the expected blocklist drops; the crash buffer is empty.
- **Requests without a query string no longer throw in the blocklist, and API rules work again.** The response helper's branches were inverted, so `/api/` was never recognised.
- **A tracking host named in a path or search term no longer drops an unrelated request.** Host rules read the authority, not the whole URL.
- **The Sleepy settings save keeps `serverBoost` and other keys it does not show.** It merges the existing file instead of writing a fresh object.
- **A new UI tree clears the Sleepy settings row binding.** A reused view id can no longer open the Sleepy settings page from a normal tap.
- **Server tags no longer draw after message text or on the native member and
  DM tag surfaces.** The native matcher covers the `tag-after-text`,
  `profile-guild-tag`, `shell-profile-server-tag`, `guild-tag`, `clan-tag`,
  `member-*` and `dm-*` ids, and the shared user record's tag normalizer stays
  null. The profile pop-out text remains open and is the next pass. See the
  [video and tag note](reference/android-3582-video-tags-2026-12-02.md).
- **Server tag chips no longer draw in the guild-tag components.** The 358.2
  GuildTagBadge, BaseGuildTagChiplet, GuildTagChiplet and
  VoiceGuildTagChiplet components return null, the two display gates return
  false, and the gateway field strip stays. See the
  [tag note](reference/android-tags-2026-12-01.md).
- **Android scrolling no longer freezes the interface or aborts the app.**
  The UI lock is reentrant, so a nested UI batch cannot deadlock the thread
  against itself, and a native filter failure forwards the frame instead of
  aborting the process. The hidden-node set is capped at 8192 ids.
- **Profile decorations and server tags are stripped from Android gateway
  payloads.** The filter covers READY, guild, member-list, presence, voice,
  relationship and channel events, not only messages.
- **DM recipient changes clear profile decorations and server tags.** The
  gateway filter also covers `CHANNEL_RECIPIENT_ADD` and
  `CHANNEL_RECIPIENT_REMOVE`.
- **Server boosts no longer appear in the Android channel list.** The native
  sink matches the boost goal, row, banner and progress ids. Guild payloads
  also report boosted servers as unboosted, so the goal has no data to draw.
- **Server Subscriptions is hidden on Android.** The native sink matches the
  `guild.action:role_subscriptions` row and the subscription and shop ids, and
  guild payloads drop the related features.
- **The channel-list Server Shop is hidden.** The native sink matches
  `game-shop-row`, `game-shop-` and the channel-list Shop and Store ids.
- **The Android host filter covers the full tracker list.** The native sink
  and OkHttp interceptor block Google Tag Manager, DoubleClick, Crashlytics,
  PayPal conversion and the other analytics hosts.
- **The Android promo matcher follows the Nitro pattern.** The `nitro`,
  `premium`, `upsell` and `upgrade` prefixes cover the same default ids as the
  Sunbird plugin.
- **The channel list and other views no longer race UIManager.** Direct
  applyOps batches take the same lock as the invoke path, collapsed promo rows
  stay collapsed across partial updates, and hidden nodes no longer get an
  opacity layer.
- **The Android APK is staged unsigned.** Sign
  `discord-alpha-358.2-patched-unsigned.apk` with Sleepy Signer before
  installing it over `com.discord`.

### Removed

- **Sleepy's in-app message toasts are gone.** Android uses Discord's own
  notifications and notification channel sounds. The Message notifications
  and Friend server notifications switches are removed from Sleepy settings.

### Security

- **Android host calls that the native filter blocks are no longer sent.**
  A dropped `GuestHost.invoke` returns the failed-call result instead of
  reaching the Java module, and the Java interceptor lists the same paths.
- **A search for `track`, `trial` or a tracker host is not dropped.** The
  interceptor matches host rules on the authority and path rules on the
  pathname.
- **Oversized gateway payloads and response bodies are forwarded unparsed.**
  The Android bridge caps a payload at 16 MiB.
- **The blocklist API rules apply again.** The response helper misread every path as non-API, so the rules never matched.
- **A malformed UI frame cannot reserve memory before EOF.** Length-prefixed allocations are bounded by the bytes remaining, and invalid UTF-8 is rejected.
- **A failed signing step no longer leaves an old signed APK for the next build to reuse.** The build writes its signed-output stamp only after signing succeeds.
- **`cargo audit` reports no vulnerabilities in the 31 locked sink crates.**

## [357.5.0-2] - 2026-11-28

### Changed

- **The legacy call fixes are off by default.** The media-scope supervisor,
  EGL-stats and camera-stats edits no longer apply; the stock video path is
  used. Set `DISCORD_LEGACY_CALL_FIXES=on` to restore them.
- **The camera frame-rate log patch is off by default.** It only runs with the
  legacy call fixes.
- **The APK is rebuilt from the clean unlocked tree.** The normal promo,
  gateway, host-call and font filters are unchanged; the phone-signed copy is
  installed.




















## [357.5.0-1] - 2026-11-28

### Changed

- **The Android build is Discord 357.5 Alpha (357205).** The APK is rebuilt
  from the tracker's 357205 splits; the four hashes match Sunbird's build
  registry.
- **The Phoenix native filters follow the new host library.** The telemetry
  flag, the `client_telemetry` branch, the native log stub and the host string
  patches are re-derived for 357.5; every byte check passes.
- **The network blocklist follows the renamed OkHttp classes.** Request is
  `j90/i0`, Protocol is `j90/h0` and Response is `j90/o0`; the synthetic 204
  uses the new constructor.
- **Secure storage, the system font and the media scope follow their new
  classes.** The data key stays raw in `hq.c()`, the Typeface resolver is
  `m9.f`, and the scope factory is `h80.z`.
- **The JavaScript edits that no longer match the 357.5 bundle are skipped.**
  The native sink still hides the promo and monetisation surfaces.
- **The APK is built but not installed.** ADB was disconnected; run
  `tools/install-phone.sh` when the phone is connected.

### Fixed

- **The phone installer names the 357.5 build.** It defaults to the 357.5
  unsigned APK and writes a `357.5` phone-signed copy.

See [`reference/phoenix-3575.md`](reference/phoenix-3575.md) for the offsets
and verification.




## [357.4.0-7] - 2026-11-27

### Added

- **Server tag and profile decoration switches.** Android strips those fields
  from messages and hides the profile-page decoration ids.
- **Silent typing is a switch.** The `/typing` host call is gated by
  `silentTyping`; it is on by default.
- **Friend-server notifications.** The sink records relationships and READY
  friends and can toast a friend's server message.

### Changed

- **The new APK is built but not installed.** ADB was disconnected after the
  final build; install it when the phone is connected again.


## [357.4.0-6] - 2026-11-27

### Added

- **Android uses Google Sans.** The system-font switch loads
  `/product/fonts/GoogleSans-Regular.ttf` (with a Flex fallback) instead of
  Roboto.
- **The bottom nav is decluttered.** Quests, Shop, Nitro and Wishlist labels
  are hidden; the Settings promo rows stay hidden.
- **The Not Staff tag is hidden.** `dm-header-staff-tag`, `member-group-staff-tag`,
  `staff-tag`, `not-staff` and `non-staff` are matched.

### Fixed

- **Invoke filtering ignores message and upload bodies.** The host-call filter
  scans the header and args only, so a message containing `/premium` or a host
  name is not dropped.
- **A DM named Phoenix is not repurposed.** The Sleepy row matcher requires the
  full `Phoenix, Early Access` label or a Settings/Phoenix id.
- **Gateway and shared-string safety.** The gateway anchor is checked for
  overflow, the UI-op decoder has a nesting limit, and malformed percent
  escapes no longer panic.


## [357.4.0-5] - 2026-11-27

### Added

- **A system-font switch.** The build patches Phoenix's Typeface resolver so
  Discord text uses the device font instead of gg sans; restart to apply.
- **An AMOLED Sleepy settings page.** The activity uses a black background,
  Discord-dark cards, blurple switches and a single-column layout.
- **Promo settings rows are hidden.** The Settings overview's `Shop`, `Quests`,
  `Nitro`, `Premium`, `Orbs`, `Wishlist`, `Boost` and `Boosts` rows leave the
  list; `My Subscriptions` and `Gift Inventory` stay.

### Changed

- **The sink blocks more promotion endpoints.** Outbound promotions,
  subscriptions, SKUs, payment sources, offers, trials, upsells, virtual
  currency and IAP paths are dropped with the other analytics and shop calls.
- **The promo matcher covers more surfaces.** Profile, trial, gift-promo,
  storefront and collectibles ids are matched by exact id or family prefix;
  single-word labels stay unmatched so channel names are not hidden.


## [357.4.0-4] - 2026-11-27

### Added

- **Sleepy settings in Discord's settings.** The native Settings screen's
  Phoenix row becomes **Sleepy settings**; pressing it opens the Sleepy
  activity.
- **Server boosts and the Guild Shop are hidden.** The Server Boosts row, the
  Boost tab, the powerups rows and the shop surfaces collapse.

### Changed

- **The native sink carries the settings helper.** The helper dex gains
  `phx.Sleepy`, built by `tools/build-quiet.sh` from the committed source.

## [357.4.0-3] - 2026-11-27

### Added

- **Hide pending request counts.** The friend and message request badges stay
  hidden while the requests themselves remain listed. The switch is in Sleepy
  settings.
- **Android message toasts.** New direct and group messages show a toast while
  Discord is open. The switch is in Sleepy settings.

### Fixed

- **The Sleepy switches now control the filters.** Declutter and analytics
  blocking were always on, and the haptics switch did nothing; each switch now
  gates its filter. Haptics are removed from the UI batches the host receives.


## [357.4.0-2] - 2026-11-27

### Added

- **A native Sleepy settings screen.** Open **Sleepy settings** from the
  launcher to switch analytics blocking, haptics, promo decluttering and link
  cleaning, and to list silenced users or blocked stickers. Changes apply after
  Discord restarts.
- **Native gateway filters.** ClearURLs strips tracking parameters from message
  text and embeds. SilenceUsers and StickerBlocker drop or rewrite a message
  before Phoenix stores it.
- **The sink checks Discord's build ID.** A host library that does not match
  the patched build runs without gateway filters instead of attaching to the
  wrong bytes.

### Changed

- **The settings activity is compiled by the build.** `settings.py` compiles
  the Java and adds `classes4.dex`; the dex list stays `classes.dex` through
  `classes4.dex`.
- **The native sink is larger.** It grows to 420,928 bytes with the JSON
  gateway filters.

### Security

- **A silenced user's message never reaches Phoenix's store.** The gateway hook
  drops the event on the store thread before the original handler runs.

## [357.4.0] - 2026-11-26

### Added

- **Native Android promotion sink.** `libplg.so` is a 350 KB Rust library that
  collapses Nitro, Shop, Quests, Orbs and composer gift UI and drops analytics,
  shop and quest host calls. It replaces the QuickJS plugin host.
- **Native Sleepy settings tab.** User Settings page 24 opens a native page of
  Mana switches; each switch writes its key to `quiet.json` and the filters
  reload it. The separate staff flag control is removed; an Experiments switch sets the
  flag only for Discord's Experiments page. The declutter filters strip staff
  badge data; while Experiments is on, Discord still draws a NOT STAFF pill on
  DM recipients. No webview or JavaScript runtime is added.
- **Phone-signed 357.4 install.** The local Sleepy 3.15.9 build keeps
  `SignActivity`; it signed the APK with the phone key and installed over
  `com.discord` without uninstalling.
### Changed

- **Target Discord 357.4 Alpha (357204).** PhoenixLaunch now patches both
  boolean anchors; the 357.4 host, OkHttp and typing offsets are re-derived.
- **Broader telemetry blocklist.** 51 analytics/ad hosts and 68 Discord API
  paths are blocked, including Firebase/Google Analytics, AppsFlyer, Adjust,
  Sentry, Mux/Litix, Datadog, Braze, Amplitude and Segment.
- **Hooks no longer leave the scanned executable resident.** Linux uses
  `MADV_DONTNEED` on clean text and read-only mappings after hook installation,
  keeping the pages this loader patched. Runs are batched, and a mapping with
  unexplained dirty pages is left alone.
- **The paint layer is opt-in.** `visualHide` defaults to false; the GPUI row
  hook is the normal hide, and the layer runs only when the setting is true.

### Removed

- **FakeNitro emoji and sticker spoofing.** Only the native Go Live
  quality bypass remains, keeping the native sink slim.
- **NoReplyMention, NoProfileThemes and DeArrow.** These are disabled in the
  supplied backup, so their filters, settings and JS files are gone.
- **QuickJS from the Android APK.** There is no `libplg.js.so`, no bundled JS
  plugin bundle and no JavaScript plugin pages. Quiet Phoenix's promo hiding and
  endpoint blocking are native; its message-level JS plugins are not included.
- **Sentry crash reporting.** Every DSN in smali and the Hermes bundle is
  blanked, the manifest DSN is removed, and `libcrash-reporting.so` and the
  Sentry native libraries are gone from the APK.

### Fixed

- **Sleepy settings opens instead of a blank window.** In the `:sleepy`
  process, `MainApplication` now skips the React Native/SoLoader thread in
  `attachBaseContext`, skips Discord init in `onCreate`, and releases the TTI
  latch that blocked activity creation for 30 seconds.
- **The settings activity ships inside the dex sequence.** Its classes are
  assembled from `smali_classes4/` as `classes4.dex`, so Android always loads
  them; a hand-inserted `classes4.dex` had worked only by accident.
- **The Android Declutter switch starts on.** A missing `quiet.json` now reads
  as on, matching the native sink's default instead of showing off.
- **357.4's two PhoenixLaunch anchors no longer abort the unlock.** Both
  boolean methods return true.
- **The paint layer no longer hides server channel icons or labels.** It
  checks the primitive's content-mask origin, so only DM sidebar rows match.
- **Clean text release cannot revert another writer's code.** A mapping whose
  private-dirty pages exceed the loader's own patch set is skipped.
- **Android promotion hiding uses exact matches.** The first broad matcher
  also removed settings, channel names and profile text. The sink now matches
  exact accessibility ids, labels and icon URIs and never promotes a hit to an
  ancestor; Orbs Balance and Wishlist stay hidden while names and settings
  render. The endpoint blocklist still drops analytics, shop and quest calls.
- **Display names render normally.** The loader no longer removes
  `global_name` from user objects.
- **Notifications ignore your own messages and carry Discord's name.** They use
  `notify-send --app-name=Discord`; the Sunbird UI crate is no longer linked.

## [357.3.2] - 2026-11-26

### Added

### Changed

- **Phoenix Toolkit is 1.1.0 and the phone build removes the Equicord-plugin
  mirrors that were disabled in the backup.** Spoiler mode, social embed fixes
  and dashless channel names remain.
- **The rebuilt APK is ready for on-device signing.**
  `dist/discord-alpha-357.3-patched-aligned-signed.apk` is the aligned input
  for Sleepy Signer; the unsigned copy is also in `dist/`. The previous
  `phone-signed` APK is archived as
  `dist/archive/discord-alpha-357.3-patched-phone-signed-2.1.0-superseded.apk`.

### Removed

- **Phoenix Toolkit removed:** ReviewDB, pronouns, custom timestamps, Translate,
  View Raw, Text Replace, Global Badges, Message Logger, send latency,
  DeArrow and blocked-message hiding. Those Equicord plugins are disabled in
  the backup, and the build now shows blocked messages.

## [357.3.1] - 2026-11-26

### Added

- **Quiet Phoenix 2.1.0 ports the Equicord plugins Phoenix can support.**
  Settings → Phoenix gains link cleaning, silenced users, sticker blocking,
  pending-count hiding, clan-tag and username-style hiding, Library and Family
  Center row hiding, the adopt-tag prompt switch, message toasts, and
  voice-join messages.
- **Quiet Phoenix hides extra composer and call buttons.** One switch removes
  the Gift and Apps buttons, a separate switch (off by default) removes the
  voice-message button, and another removes the start-call and video-call
  buttons.
- **FakeNitro reports Nitro tier 2 to this device.** Phoenix offers the Nitro
  client controls; Discord can still reject the entitlement.
- **The phone-signed build updates the existing app in place.** Sleepy's
  on-device AndroidKeyStore key signs it, so `com.discord` keeps its app data.
### Changed

- **Quiet Phoenix is version 2.1.0 and Phoenix Toolkit is version 1.0.0.**
  The new switches default to the values in sleepy's Equicord backup, and the
  toolkit switches default to the ported plugin's defaults.
- **Two Phoenix plugins are bundled.** `00-unlock.sh` bundles every JavaScript
  file in `plugins/phoenix/`, so both plugin pages appear under
  Settings → Phoenix.

## [357.3] - 2026-11-25

### Added

- **Phoenix has a runtime mod menu.** Quiet Phoenix 2.0.1 adds switches for
  silent typing, games friends are playing, Wishlist and Board tabs, message
  cards, app-rating prompts, the ICYMI feed, jump-to-present, call-screen
  extras, and Conjure AI. They live under Settings → Phoenix and apply without
  rebuilding the APK.
- **Sleepy's Discord mod set is available for the React Native fallback.**
  `DISCORD_SLEEPY_MODS` applies 209 constant stubs re-derived from sleepy's
  353.2.0 catalog, covering its declutter, upsell, premium, quest and
  separator switches.

### Changed

- **Target Discord 357.3 Alpha (357203).**
- **phoenix-unlock patched the new host library structurally** — access
  `0x2ef1ac8`, `is_staff` `0x20ba73c`, plugin gateway `0x676d090` — without a
  new upstream commit.
- **Hermes targets were re-derived for the 357.3 bundle.** 183 IDs: 124 agreed
  from both remaps, 59 name-only, zero conflicts and zero unresolved.
- **Native host patches were re-derived.** Telemetry flag `0x2228390`,
  `client_telemetry` gate `0x2225284`, log PLT `0x65cf6b0`, and the external
  reports, Adjust and Spotify host strings.
- **The OkHttp blocklist follows 357.3's obfuscation.** Responses are `j90/o0`,
  requests `j90/i0`, chain `o90/e`, and the stats interceptor is `ke/e`.
- **Sentry and TelemetryRing targets follow 357.3's R8 names.** The event-type
  parameter classes moved, and TelemetryRing is now `crash_reporting/s`.
- **The media scope supervisor was re-derived.** SupervisorJob and the
  pre-handler are `h80/r1` and `i80/b`; `y40/g` is CoroutineContext.
- **The camera-mirror forwarder is found structurally.** Its name changed from
  `v` to `q`; the patch now locates the `nativeVideoTileSetMirror` call.
- **The patch suite retries deferred shared-body targets.** The core stage now
  runs twice, so a large target set cannot leave first-pass stubs unapplied.
- **All 357.0 behaviour carries over**: right-edge helper, media supervisor,
  Add Friends protection and Quiet Phoenix's original filters.

### Fixed

- **Empty DM calls stay open again.** The call-idle patch resolves on 357.3
  after being skipped for 357.0. Outgoing typing suppression remains skipped
  for the React Native bundle.
- **Silent typing covers Phoenix.** The host library's `/typing` route is
  rewritten, and the plugin's switch restores or re-applies it at runtime.
- **Channels named like promotions keep their titles.** Channel-list rows and
  the channel header are exempt from the promo-text filter, so channels such as
  `boosts`, `shop` and `gifts` no longer render blank. The message-card matcher
  is restricted to explicit message-reaction, reply, embed, gift and activity
  ids.
- **The permanent logcat child no longer starts.** 357.3 moved the reader into
  `qd/c.t()J`; the suite now returns 0 from it, and the caller stops after ten
  immediate exits. Bug-report `-d` dumps are left alone.

### Removed

- **The ten React Native body edits remain retired.** Their stored before-images
  still do not match the 357.3 bundle.
- **The OTA kill-switch patch is not re-derived for 357.3.** Do not build this
  version with `PHOENIX_ENABLE_OTA=1`; the old anchor belongs to 356207.

## [357.0] - 2026-11-23

### Changed

- **Target Discord 357.0 Alpha (357200).**
- **phoenix-unlock patched the new host library structurally** — access
  `0x2b14ce0`, `is_staff` `0x1d4db5c`, plugin gateway `0x6014920` — without a
  new upstream commit.
- **Hermes targets were re-derived for the 357.0 bundle.** 183 IDs: 130 agreed
  from both remaps, 53 name-only, zero conflicts and zero unresolved.
- **Native host patches were re-derived.** Telemetry flag `0x1eb3f74`,
  `client_telemetry` gate `0x1eb0e68`, log PLT `0x5e92a00`, and the external
  reports, Adjust and Spotify host strings.
- **The OkHttp blocklist rebuilt without a profile change.** 357.0 kept the
  `ie/e`, `g90/*` and `m90/e` R8 names.
- **All 356.7 behaviour carries over**: right-edge helper, camera unmirror,
  media-scope supervisor, Add Friends protection and Quiet Phoenix 1.7.2.

### Removed

- **The OTA kill-switch patch is not re-derived for 357.0.** Do not build this
  version with `PHOENIX_ENABLE_OTA=1`; the old anchor belongs to 356207.

## [356.7] - 2026-11-22

### Added

- **Phoenix is unlocked.** Discord's Phoenix native client starts on an account
  without Phoenix access, with the Staff Settings and DevTools sections enabled.
- **The Phoenix plugin host is enabled.** You can install JS plugins from
  Settings → Phoenix.
- **More interface patches are on by default.** Static sticker previews,
  higher stream and video upload tiers, masked-link warning bypass, blocked
  users' messages, and list dividers.
- **Quiet Phoenix is bundled.** The plugin adds switches for promotion
  surfaces, profile decorations, Super Reactions, list dividers and typing
  indicators, and neutralizes the matching nodes in Phoenix's UI op stream. It matches
  accessibility ids, labels and visible text outside message rows, and
  re-checks nodes when their props are updated.
- **Phoenix OTA has an optional kill-switch bypass.** Build with
  `PHOENIX_ENABLE_OTA=1` to bypass the local check. The OTA Test page still
  reports the local flag as off, and the Vibeyard manifest host requires a
  staff access token.
- **A pinned phoenix-unlock stage** (`scripts/00-unlock.sh` and
  `tools/phoenix-unlock.sh`) merges the splits and applies the upstream Phoenix
  patches before this suite runs.

### Changed

- **Target Discord 356.7 Alpha (356207).**
- **Hermes targets were re-derived for the 356.7 bundle.** 183 function IDs
  were remapped; six conflicts were resolved by decompiling both candidates.
- **The OkHttp blocklist follows 356.7's obfuscation.** The interceptor is
  `ie/e.a`, and the `g90`/`m90` types replace 354.1's `k50`/`p50` names.
- **Fragile targets are located structurally.** Contacts, the RN Fabric flag
  provider, Sentry's crash-persistence signature, the foreground-service
  promotion method, and the incoming-call image fetch now follow their
  descriptors instead of a name that changes each release.
- **Phoenix native telemetry is off.** The host library's client-state gate is
  stored as zero at construction, and `client_telemetry` always takes its
  disabled result.
- **Phoenix's native logcat writer is silenced.** Its `__android_log_write`
  PLT entry returns 0; Java and plugin logs are unaffected.
- **Two optional JS targets are skipped on 356.7.** Outgoing typing
  suppression and the DM call-idle patch resolve to thousands of candidate
  functions, so the suite reports a skip instead of guessing. The plugin's
  typing switch still hides incoming indicators.
- **`01-decode.sh` decodes `apk/unlocked.apk` when it exists.** Without it, the
  script keeps the old split-merge path for inspecting a build before unlock.

### Fixed

- **A failing media child no longer cancels every media call.** The app scope
  now carries a SupervisorJob and the Android exception pre-handler, using
  356.7's renamed coroutine classes.
- **Your camera preview is not mirrored.** The native video tile's mirror flag
  is forced off, so the preview matches the stream other people receive.
- **Add Friend controls are not treated as promotion clutter.** Quiet Phoenix
  skips any node whose subtree carries Add Friends, Find Friends or a friend
  request, and the contact-sync CTA is no longer nulled.
- **Swipe from the right edge to go back.** A small host-activity filter turns
  a right-edge leftward swipe into the visible Back / Navigate up action.
  Swipe-to-reply in DMs keeps its native behaviour.
- **Quiet Phoenix hides profile decorations**, including avatar decorations,
  nameplates, profile frames, profile effects and badges.
- **Quiet Phoenix hides non-clickable promotion containers**, including the
  quest dock and Orb chips, instead of only actionable buttons. Chat messages
  and decorative image badges are left alone.
- **Quiet Phoenix no longer blanks the screen or the account sheet.** It hides
  a matched container itself, never a screen-level ancestor, and ignores a
  label-only match on a large container that aggregates its children's text.
- **Quiet Phoenix leaves chat messages alone.** Message-row ids are recognized
  as message content, so a message that mentions a store term is not hidden.
- **Quiet Phoenix clears the layout slot of a hidden promotion.** Flex, margins
  and padding are zeroed too, so no blank gap is left beside the settings icon
  or the buttons that remain.
- **The empty Billing Settings header is collapsed** once its rows are hidden.
- **Calls keep the microphone foreground-service type when backgrounded**, using
  356.7's renamed promotion method.
- **Incoming calls draw without waiting on the caller's avatar**, using the
  renamed continuation type. The caller's name still appears.
- **Opening a link always leaves Discord**, by delegating `openInAppURL` to
  `openInChromeURL`.
- **Sentry's last-crash persistence is stubbed**; the Sentry event type is read
  from the build instead of hardcoded.
- **The last two Sentry bridge call sites are inert.** The screenshot lambda
  settles its latch without capturing, and the breadcrumb lambda is a no-op.
- **The network blocklist applies again** to every client that shares the stats
  interceptor, and its two network-list registrations are moved to the
  application list so a synthetic 204 is legal.
- **The blocklist interceptor passes Android's verifier.** 356.7's `ie/e.a` is
  an instance method, so the chain is `p1`, not `p0`; the first build using
  `p0` failed at class verification on device.

### Removed

- **Coroutine exception logging stays off.** The media-scope supervisor is
  restored, but the diagnostic log line is deliberately not added.
- **The native experiment pins are retired for 356.7.** The central experiment
  class was removed.
- **The JavaScript metric-aggregator stubs are retired.** The class is no
  longer in the 356.7 bundle.
- **Ten React Native body edits are retired for 356.7.** The stored before-images
  no longer match the bundle: the profile tabs, markup-cache bound, wishlist
  index, four Settings rows, Server Boost row and guild-tag upsell. The patch
  reports a skip rather than forcing them; they affect the RN fallback only.

### Security

- **Phoenix's external-reports endpoint is unreachable.** Both host-library
  copies of `phoenix-external-reports.vibeyard.tools` are rewritten to an
  invalid domain, and the host is added to the Java blocklist.
- **Native Adjust attribution and Spotify API hosts are unreachable.** The host
  library's own copies are rewritten, not just the Java interceptor rules.
- **Quiet Phoenix diagnostics are off by default and no longer print message
  text.** Message subtrees are skipped, and other text is logged as a character
  count only. Turn on **Verbose diagnostics** on its page when needed.
- **Final builds use `build/signing.keystore`, not phoenix-unlock's public
  signing key.** Uninstall a phoenix-unlock web build before installing one of
  these; updates between Sleepy builds install in place.

## [354.1] - 2026-11-04

### Added

- **An interactive patch manager** (`tools/patches.py`) that lists patches,
  toggles options, and regenerates [`OPTIONS.md`](OPTIONS.md).
- **A keyboard-driven selector** (`tools/patches.py edit`): arrows move, space
  toggles, Enter shows details, `s` saves.
- **Remaining promotion surfaces are hidden**: the Nitro upsell pill, the
  contact-sync prompt, the group-chat Nitro banner, emoji and sticker search
  promotions, and the Appearance activity previews.
- **Quiet Super Reactions** stops looping decorations.
- **Hide list dividers** removes separator lines in settings lists.
- **Hide your typing indicator** stops outgoing typing events.
- **Keep empty DM calls open** removes the client-side three-minute timeout.
- **Static sticker previews** stops sticker animation.
- **Higher stream quality** exposes the high and mid stream tiers.
- **Higher video upload quality** exposes the increased upload quality tier.
- **Skip masked-link warnings** opens masked links without the warning.
- **Show blocked users' messages** expands blocked-message groups.

### Changed

- **Target Discord 354.1 Alpha (354201).** The manifest, README, and generated
  options now name this version.
- **Hermes targets were re-derived for the new bundle.** The profile-tab edits,
  wishlist index, markup cache bound, and the four Settings-row edits were
  regenerated against 354.1 bodies; all eight apply.
- **Smali targets follow 354.1's obfuscated dex.** Patches that used to name a
  class now find it by method descriptor or a distinctive string, and a target
  that no longer exists is reported as retired instead of failing the build.
- **The native experiment arms are pinned again.** RMLE mounting mode 3 and the
  Fresco, Hermes, chat mosaic, and per-screen jank arms match the 349.5 build;
  the three new 2026-10 experiments stay at stock. See
  [`reference/experiments-3541.md`](reference/experiments-3541.md).
- **New 354.1 promotion surfaces are hidden**: the Nitro-locked toast,
  guild-profile tag upsell, premium try-it-out section/upsell/modal, referral
  action sheet, Orbs Arcade section, and Hexagon campaign surfaces.

### Fixed

- **The blocklist interceptor is registered as an application interceptor**
  again, so its local 204 responses are legal rather than a fatal OkHttp
  contract violation.
- **Calls keep the microphone/camera foreground-service type when
  backgrounded**, using 354.1's refactored `ServiceCompat` chain.
- **Opening a link always leaves Discord**, including the in-app URL method.
- **AppsFlyer's init, start, and deep-link subscription are inert.**
- **Contacts are never read**: the map and both photo helpers return empty or
  null while their React callbacks still settle.
- **The permanent logcat child process does not start.**
- **TelemetryRing's append and init are no-ops.**
- **New 354.1 billing paths and the PayPal SDK analytics logger are blocked.**
  The Orbs Arcade endpoints are blocked as well as gated off. See
  [`reference/telemetry-3541.md`](reference/telemetry-3541.md).
- **The media engine scope survives a failing child.** It now uses a
  supervisor plus a coroutine exception handler, so a camera failure no longer
  cancels all media calls or reaches the process crash handler.
- **Unhandled coroutine exceptions are logged as `DiscordCoroutines`.** The
  media scope still contains the failure, but it is no longer invisible.
- **Incoming calls draw without waiting for the caller's avatar.** The image
  fetch no longer runs on the interface thread; the caller's name still appears.

### Removed

- **Shared OkHttp cache memoisation** is retired; 354.1 has no provider class.
- **Native MonitoringAgent** is retired; 354.1 removed the class.
- **JankSessionRecorder** is retired; 354.1 removed the class.
- **Blocking OTA recovery** is retired; 354.1 removed ActivityDelegate.
- **Media-callback Sentry diagnostic** is retired; 354.1 has no such call.
- **Discord's EglRenderer fork edit** is retired; 354.1 uses stock WebRTC.
- **Spotify activity filter** is retired; the 354.1 filter shape changed.
- **Floating-nav Quests button** is retired; 354.1 no longer builds it.

## [349.5] - 2026-10-04

### Added

- **Open links in your browser** (on by default). Tapping a web link now hands
  it to your default browser instead of opening Discord's in-app tab. You can
  turn this off in the patch options; see [`OPTIONS.md`](OPTIONS.md).
- **Profile decorations are hidden.** Avatar decorations, nameplate gradients,
  profile frames, guild and clan tags, and the badge row no longer draw.
- **Quests are gone from Settings**, along with the Quests screen itself.
- **The guild shop is hidden.**

### Changed

- **Profile tabs show Main and Activity only.** The Board and Wishlist tabs are
  gone from your own profile and from other people's.
- **Unused translations are removed**, cutting 8.25 MB from the download.
- **Removed screens no longer leave dead buttons behind.** Tapping where they
  were does nothing.

### Fixed

- **The Wishlist and Board tabs survived on profile screens.** The patches that
  remove them were aimed at a copy of the code that never runs. See
  [`reference/wishlist-3495.md`](reference/wishlist-3495.md).
- **The wishlist suggestions grid was matched to the wrong function** — a data
  hook rather than the grid itself. Stubbing it would have handed its callers
  `null` where they expect a subscription result.
- **Turning the camera on could drop the call.** The media engine was still
  built on a job that cancels all 64 of its methods the first time any one of
  them fails, so a camera that failed to start left the call unable to recover.
  The fix for this stopped applying during the 349.5 update and reported a skip
  instead of failing. See
  [`reference/media-scope-regression.md`](reference/media-scope-regression.md).
- **Video calls built a log string every two seconds, per camera.** It was
  written to a sink nothing reads. The buffer the freeze-detection branch
  relies on is kept, so the camera still starts.
- **The message cache grew without limit.** Cached message formatting was never
  evicted, because its size cap was set to infinity and reading an entry
  refreshed it forever. It is now capped like Discord's other message cache.
- **Startup loaded a performance recorder it then never used.** The recorder's
  setup was already a no-op, but the class was still loaded at launch to call
  it.
- **Startup loaded seven exception classes for a feature that is switched
  off.** The crash reporter's initializer exists to build a list it only needs
  in order to decide what to report. Nothing is reported in this build.
- **An incoming call could freeze the app.** The incoming-call screen waited on
  a network image fetch, on the interface thread, before it drew. It now draws
  immediately and shows the caller's name without their avatar.
- **Crash recovery could freeze the app on launch.** After a crash, the app
  waited on an update check before it drew the first screen.
- **The app requested an emoji font it never uses** on every launch.

### Removed

- 1,683 unused per-locale resource files.

## [348.5] - 2026-09-28

### Added

- **Crash reporter removed at every layer** — the native library, the Java
  integration, and the JavaScript SDK. The two Sentry `.so` files are no longer
  packaged, saving 258 KB.
- **Five dead permissions removed** from the manifest: `READ_CONTACTS`,
  `BIND_GET_INSTALL_REFERRER_SERVICE`, `ACCESS_ADSERVICES_ATTRIBUTION`, and the
  Huawei and Samsung app-market permissions. Each was verified to have no
  reachable code behind it first.

### Fixed

- **The blocklist missed two purchase endpoints.** `/users/@me/claim-premium-collectibles-product`
  and `/users/@me/valid-collectibles-gift-recipients-batch` are now blocked.
- **The crash-reporter host rule did not match modern addresses**, so a regional
  reporting endpoint would have been allowed through.
- **A failed media connection could kill the whole media engine** for the rest
  of the session. One failed child no longer cancels its siblings.
- **Camera log spam** wrote two strings and a log line every two seconds per
  camera, for the duration of every video call.
- **Video calls now capture at 640×360 @ 24 fps** instead of 1280×720 @ 30,
  which is most of the battery and heat cost of a call.

## [347.5] - 2026-09-20

### Added

- `tools/remap_hermes.py`, `tools/verify-stubs.py`, `tools/telemetry_audit.py`,
  and `tools/smali-check.sh`. `verify-stubs.py` checks the stubs in the *built*
  APK rather than in the patcher's report, and exits non-zero on failure.

### Fixed

- **A new Discord version silently disabled two patches.** The OkHttp cache
  patch named an obfuscated class directly, and one stub shape used an opcode
  that does not exist. Both now resolve from the decompiled tree.
- **Function IDs are re-mapped automatically** after a version bump. All 94
  targets previously stopped matching at once.
- **A stall made the app stall harder.** The profiler that recorded a stalled
  JavaScript thread ran *because* the thread had stalled, on that thread.

### Changed

- **Removing a dead JSON.stringify from the gateway path was reverted.** It
  passed every static check and still crashed the app about a second after
  launch. Recorded in `reference/hbc-body-edit-hazard.md`.

## [346.2] - 2026-09-09

### Fixed

- **A live telemetry upload was still running.** The `client_telemetry`
  heartbeat posted to `/api/v9/beaker`, which was not blocked. The shared POST
  path behind both `/science` and `/beaker` is now stubbed.
- **Notifications were broken by the previous build**, which had disabled the
  push token request. Reverted.
- **The app froze on its loading screen.** Stubbing one function silently
  disabled 57 unrelated calls, because Hermes stores identical function bodies
  once. The patch suite now refuses to patch a shared body.
- **A stub check matched real code** and silently skipped the main analytics
  emitter.

### Removed

- **The link rewriter.** It hooked outgoing requests and stopped messages
  sending. Removed along with its patch file.

## [344.2] - 2026-08-26

- NoType implemented natively, with no mod loader.
- Blocklist refactored to a shared 204 response covering 34 rules.
- Root telemetry modules no-opped; log noise silenced.
- Privacy and stability patches carried over from 341.13.

## [342.14] - 2026-08-21

- Discord science killed, Spotify removed, quests stripped, Firebase Analytics
  transport removed, promotions stubbed.
- Resource monitors no-opped.

## [341.13] - 2026-08-21

- First build: crash reporter fully disabled, AppsFlyer disabled, advertising ID
  permission removed, Play split metadata stripped, ExoPlayer drawable aliases
  restored.
- Fixes for the LSPatch loader crash and a React Native exception storm.
