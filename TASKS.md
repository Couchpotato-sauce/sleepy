# Native Phoenix rewrite — task board

Updated: 2026-11-27 21:50 CET

## Requests — current session

- [x] Install the latest 357.4 build on the phone with Sleepy signing
      (`discord-alpha-357.4-patched-phone-signed.apk`, SHA-256
      `a97204952591291310be072748ef84d3a930ed7dfbebae6597d72b2fdd9e2281`,
      installed 21:27).
- [x] Android: a minimal custom settings menu like the desktop Sleepy tab and
      Sunbird's Phoenix settings. It has Privacy, Interface and Messages
      sections, writes `quiet.json`, and runs in `:sleepy`.
- [x] Port the enabled Equicord plugins the native setup can carry: ClearURLs,
      SilenceUsers and StickerBlocker now run in the gateway hook; the settings
      menu has their switches and ID lists.
- [x] Sunbird: reviewed the new commits and open PRs; the applicable ones and
      the exclusions are in
      [`reference/SUNBIRD_2026-11-27.md`](discord/reference/SUNBIRD_2026-11-27.md).
- [x] Learned from Sunbird's `AGENTS.md`; added the root `AGENTS.md`, the
      `sleepy-android` skill and the refreshed desktop skill.
- [x] Clippy, tests and `sigscan check` pass on the code this build uses. The
      pre-existing `verify-stubs.py` remap gap is recorded below.
- [x] Downloaded the Google developer documentation style guide rules and
      recorded them in `discord/reference/GOOGLE_STYLE.md`.
- [x] Pushed the repository to `origin/sleepy-native-2026-11-27`.
- [x] Kept the no-QuickJS minimal setup on both targets.
- [x] Added the remaining portable Equicord plugins: Android NoPendingCount
      and message toasts, desktop NoPendingCount; the analytics, declutter,
      pending-count and haptics switches now gate their filters.
- [x] Cut desktop memory work: the gateway hot path skips JSON parsing and
      message clones, and the trim pass splits heap/files (60 s) from text
      (120 s) and drops large graphics-library pages. The new loader is
      installed for the next Discord restart; live measurement is pending.
- [x] Included the new applicable Sunbird items: `8f71296`, `9956bc9` and
      PR #77 / `02088c5` NoPendingCount. No commits landed after `ce1388f`.
- [x] Verifier subagent: passed the tests, clippy, script, artifact, hash,
      signature and style checks. Its two findings are fixed: the trim envs now
      gate their own passes, and the current desktop paragraph moved above the
      historical heading.
- [x] Remove server boosts and the Guild Shop on Android and desktop. Android
      hides the `Server Boosts` row, the `Boost` tab and the shop ids; desktop
      hides the boost and shop Div families through two Sleepy switches.
- [x] Add a Sleepy settings entry inside Discord's Android settings. The
      native Phoenix row becomes **Sleepy settings**; its press is swallowed
      and opens the activity.

## Verification round — 2026-11-27

- [x] **Android uses Google Sans, not Roboto.** The system-font helper loads
      `/product/fonts/GoogleSansFlex-Regular.ttf` (falling back to
      `GoogleSans-Regular.ttf`) and applies it to gg sans text. On-device log:
      `quiet: Google Sans loaded` and `quiet: system font active`.
- [x] **The Not Staff tag is hidden when Experiments is off.** It is Discord
      staff UI, not a data field; enabling **Experiments page** brings it back.
      Android keeps the tag-id matchers as a best-effort fallback.
- [x] **Desktop friend notifications fixed.** Relationship/channel responses
      now strip the query string before matching, so `/users/@me/relationships`
      populates the friend set and friend-server messages can toast.
- [x] **The promo buttons are covered again.** Desktop ids such as
      `mkt-nav-wishlist`, `dm-quests-anchor`, `dm-shop-row-item`, nitro
      marketing ids, `game-shop-*`, `gdm-nitro-*` and `wishlist` are hidden by
      the expanded row prefixes. Android still hides the Settings promo rows
      and its home dump has no promo buttons.
- [x] **Two read-only audits completed.** Applied the material findings:
      removed the unused session/header capture and its raw `HeaderMap` reads,
      excluded the invoke body from host-call URL matching, guarded the Sleepy
      row against DMs named Phoenix, added a UI-op nesting limit, fixed the
      `read_str` lifetimes and settings vtable/SharedString layout, made
      `percent_decode` ASCII-safe, verified gateway slots before swapping,
      removed the diagnostic button probe/probe blocks and other dead code,
      and synced the packaged source and reproduction patch.

## Parity and desktop verification — 2026-11-27

- [x] **Server tags and profile decorations are options on both targets.**
      Desktop has `declutter.serverTags` and `declutter.profileDecorations`
      switches plus the existing `declutter.staffTag`; Android strips the
      message/profile fields and hides the profile-page decoration ids.
- [x] **Silent typing is a switch on both targets.** Android now reads
      `silentTyping` and gates `/typing`; desktop already had the switch.
- [x] **Friend notifications are seeded from the local store.** The desktop
      loader reads `relationships` and `meta.me` from Discord's cache once at
      startup (281 friends here), so friend-server toasts and own-message
      suppression work before READY reaches the hook.
- [x] **The nonce path no longer poisons self.** Only a known self author is
      suppressed; a friend message with a nonce still toasts.
- [x] **Desktop installed and restarted.** Package `0.1.0.2233-29` is in
      `/opt` and `~/.local`; the new loader logs `system font: Google Sans
      Flex` and `relationships: 281 store entries`.
- [x] **Memory measured.** After the first trim cycle the final loader runs
      at about 256 MiB RSS / 117 MiB private dirty idle (1:29 uptime).
- [x] **Android APK rebuilt with the new switches.** ADB is disconnected, so
      it is built but not installed yet. The unsigned build is
      `1a9cf8be…`; install it when ADB returns.
- [x] **Not Staff verified in a live DM.** The tag disappeared with the staff
      flag off; the Experiments switch brings it back.
- [ ] Verify a friend-server toast on the next real friend message; the store
      seed and nonce fix are in place.

## Promo, font and docs — 2026-11-27

- [x] **Phoenix work removed from GitHub.** The remote branch
      `sleepy-native-2026-11-27` was deleted; `origin/main` is still the
      original Sleepy v3.15.0 (`191bb8c`). The local branch is kept for
      development; no Phoenix code is pushed.

- [x] **Kill all upselling and promotions.** Android matches the Settings
      overview promo rows (`Shop`, `Quests`, `Nitro`, `Premium`, `Orbs`,
      `Wishlist`, `Boost`, `Boosts`), more profile/trial/gift-promo/storefront
      ids, and drops promotion, trial, upsell, subscription and virtual-currency
      endpoints. Desktop hides the same families through the Div hook and
      empties their HTTP fields. `My Subscriptions` and `Gift Inventory` stay.
- [x] **Keep channel names safe where possible.** The Android matcher uses
      exact ids, family prefixes and multi-word labels; the four bottom-nav
      labels are the exception because Phoenix gives them empty ids. A channel
      named exactly `Shop`, `Quests`, `Nitro` or `Wishlist` would share that
      label; no such channel is known here.
- [x] **AMOLED Sleepy settings.** The page uses a pure-black background,
      Discord-dark cards, blurple switches, a single-column layout and the
      system-font switch. Native Discord UI would need a new Phoenix route, so
      the minimal path is the themed activity.
- [x] **System font on both targets.** Android patches the single Typeface
      resolver through `SleepySettingsActivity.systemFontTypeface`; the first
      call logs `quiet: system font active`. Desktop writes the fontconfig
      default family into every hooked GPUI `Div` and `TextBlock` style.
- [x] **Proper skills and CLAUDE.md.** Both skills now use the official
      frontmatter, third-person descriptions and one-level `references/`
      files. `CLAUDE.md` is the daily command sheet; `AGENTS.md` keeps the
      hard rules.
- [x] **Missing-plugin report.** The enabled Equicord plugins with no native
      equivalent or only a partial one are in
      [`reference/MISSING_PLUGINS_2026-11-27.md`](discord/reference/MISSING_PLUGINS_2026-11-27.md),
      excluding Questify and VoiceJoinMessages.
- [x] **Optimization pass.** The Android UI-op filter no longer builds two
      debug strings per batch; a `changed` flag replaces the comparison. The
      dead parent/pressable/id maps are gone, promo matching is byte-wise and
      allocation-free, and gateway URL cleaning returns `Cow` so an unmodified
      message is not reallocated. A subagent audited both loaders; the material
      findings are applied: the desktop render hooks read published flag
      atomics instead of taking the config mutex per element, declutter uses a
      one-pass `retain`, HTTP header capture only reads API requests and moves
      the pairs instead of cloning, the ID sets are cached per config load, and
      the `not staff`/gift matchers are exact rather than substring. The system
      font now replaces only gg sans/ggsans families, keeps monospace/emoji/icon
      fonts, and skips owned `SharedString`s instead of leaking them.
- [x] **Rebuilt and reinstalled the Android APK.** The phone runs the final
      build at 21:27; the home dump has no Quests/Shop/Nitro/Wishlist buttons,
      the Settings promo rows stay hidden, and the log reports
      `quiet: Google Sans loaded`.
- [x] **Desktop package `0.1.0.2233-29`.** The user copy has the system-font
      writes, the expanded upsell/staff families and the friend-relationship
      query fix; a Discord restart applies them.

## Delivered

### Desktop — Phoenix 2233

- [x] **Build 2233 is the desktop base now.** The 2233 AppImage
      (`0.1.0-dev.20261123215338.gcc530fb`, SHA-256
      `73808ee53da2ef0dc984571840bec0ed3311fa9e2ef1236ca01c5cd82f559abe`)
      is installed at `/opt/discord-phoenix`; the 2208 tree is kept at
      `/opt/discord-phoenix-2208`. The package is `discord-phoenix
      0.1.0.2233-29`; the user copy is live, the system install is below.
- [x] Native `libphoenix.so` is still the only injected runtime: access gate,
      175 gateway handlers, and HTTP send/poll hooks. No JavaScript engine and
      no Sunbird QuickJS runtime.
- [x] **2233 HTTP transport fixed.** `SendFuture::poll` returns 0x1C8 bytes on
      2233; the detour now forwards the caller's own sret buffer and reads the
      status/body through the layout located from `poll`'s stores. This was the
      SIGSEGV at 0x1 in the old 2233 build.
- [x] **Layer scoped to the DM sidebar.** The window's guild channel list has
      the same x/y coordinates as the promo rows; the layer now also checks the
      primitive's content-mask origin, so it no longer hides channel icons or
      text in the server view (the "only an s" corruption).
- [x] **Erebus is gone.** `discord/desktop/layer-src` is a native Vulkan layer
      derived from Erebus's primitive detection: the same bounds rules zero the
      Nitro/Shop/Quests icons, labels and hover quads, with no wasmtime and no
      wasm theme. Layer: `libsleepy_hide.so` plus `VK_LAYER_sleepy_hide.json`;
      the launcher exports it only when `visualHide` is true. The layer is an
      opt-in fallback: the GPUI row hook does the normal hide.
- [x] **Disabled patches removed.** NoReplyMention, NoProfileThemes and
      DeArrow are no longer compiled, configured, or shipped; their old JS
      files were deleted too. The backup marks all three disabled.
- [x] **Telemetry parity with sleepy.** Desktop filters now block the sleepy
      host/path set: Braintree client analytics, Adjust, Spotify, Sentry,
      Firebase/GA, AppsFlyer, Amplitude, Segment, and the `/track`, `scienc0`,
      `/billing`, `/gift-codes`, `/subscriptions`, `/skus`, `/payment-sources`,
      `/user-offer`, `/nitro`, quest/storefront/Orb/shop/entitlement paths.
- [x] **FakeNitro is now only the Go Live quality bypass (open PR #82).**
      The loader locates `meetsApplicationStreamRequirements` from the
      18-entry requirements table and replaces its branchy entry with a detour
      that answers yes while `fakenitro.streamQualityBypass` is on. The
      emoji/sticker/GIF spoofing and their render filters were removed to keep
      the loader slim; the setting is read at launch.
- [x] **Memory.** Clean read-only and clean executable pages are returned with
      `MADV_DONTNEED` after hook installation, in one call per run instead of
      one per page. A mapping whose private-dirty pages exceed the loader's
      own patch set is left alone, so another text writer is never reverted.
      A post-startup trim repeats every two minutes and now also drops the
      message-cache and font file mappings. The launcher fixes malloc's mmap,
      trim and top-pad thresholds, and unhandled gateway events are forwarded
      without JSON parsing. Signed-in 2233 measures **342-388 MiB RSS /
      280-324 MiB PSS** across 28 samples between trims (startup peak
      ~600 MiB before the first trim); the previous build settled at
      517 MiB RSS / 443 MiB PSS, and the old 2208+Erebus build measured
      ~744 MB RSS.
- [x] **Promo rows removed from GPUI layout.** The loader hooks `Div::id` and
      sets `display: none` on the Nitro, Shop, Quests and Family Center row
      Divs (`declutter.promoRows`, default true). Direct Messages follows
      Friends directly; no blank space or hit targets remain. The paint layer
      is optional and off by default (`visualHide=false`).
- [x] **Native Sleepy settings tab.** User Settings page 24 is relabeled and
      rendered with native Mana switches; each switch writes its key to
      `quiet.json`, and the filters reload it. The page exposes the declutter,
      analytics, URL, typing, stream-quality and paint-layer switches without
      a JavaScript runtime. The separate staff flag control was removed; the
      Experiments switch sets the flag only for Discord's Experiments page.
      While that flag is on, Discord's staff-only UI draws a "NOT STAFF" tag on
      DM recipients; it disappears when Experiments is off. The declutter
      filters strip `staff_badge` data and a TextBlock fallback hides the
      settings copy, but the DM header pill is drawn from the staff flag
      itself, so there is no data field left to remove. Hiding it without
      giving up the Experiments page needs a GPUI badge hook.
- [x] **Composer gift button hidden.** The loader locates the `jne` that
      leaves the gift button out of the composer and rewrites it to
      `nop; jmp` at launch (`declutter.composerButtons`). The 2233 DM composer
      now shows GIF, sticker, emoji and apps only; a screenshot confirms the
      gift icon is gone. The patch is read at launch, like the paint layer.
- [x] **NoPendingCount is native on desktop.** The loader hooks the DM badges,
      the friend requests count, the Home count and the Home badge; the
      locators report one badge on 2233 and `sigscan check` covers them. Two
      `hideCounts` switches are in the Sleepy tab.
- [x] **Desktop memory and hot-path work.** The gateway skips JSON parsing for
      presence/voice/member-list payloads without cosmetics and no longer
      clones a message three times; the trim split drops heap/files every
      minute, client text every two, large graphics-library pages and the
      games cache. Baseline and measurement note are below.
- [x] **Clip pipeline and locator fixes.** `9956bc9` skips the `vapostproc`
      lookup (`jne`→`jmp`, found at `0x12d115f8`); `8f71296` keeps byte-scanned
      calls out of the middle of functions.
- [x] **Server boosts and the Guild Shop are hidden.** The Div hook removes
      `guild-powerups*`, `guild-boosting*`, `tab-boost`, `bm-*`,
      `guild-shop*`, `server-shop*` and `game-server-shop*`; the Sleepy tab
      gains `declutter.serverBoost` and `declutter.serverShop` switches.
- [x] Desktop package rebuilt and verified (`pkgrel 29`). The system install
      needs one root command (below); the user copy is current and the loader
      applies on the next Discord restart.

### Android — Discord 357.4 Alpha (357204)

- [x] 357.4 unlock, no QuickJS (`libplg.js.so` absent; host `DT_NEEDED` is
      the native `libplg.so`), native UI-op/HTTP/gateway sink.
- [x] **Installed on the phone.** The current phone-signed build was signed by
      the local Sleepy `SignActivity` with the phone key and installed over
      `com.discord` on 2026-11-27 21:27 without uninstalling. The app is signed
      in and keeps its data.
- [x] **Sleepy settings menu.** The launcher's **Sleepy settings** activity has
      Privacy, Interface and Messages sections: analytics blocking, haptics,
      promo declutter and link cleaning switches, plus silenced-user and
      blocked-sticker ID lists. It writes `quiet.json` atomically; the sink
      reads it at process start, so a change applies after Discord restarts.
      `settings.py` compiles the Java with the bundled ECJ and dexes it with
      the bundled dx; `03-build.sh` adds it stored as `classes4.dex`.
      Verified on the phone: every section renders, and the dex list is
      `classes.dex` through `classes4.dex`.
- [x] **Native gateway filters.** The sink hooks the gateway registry before
      Phoenix's first event, verifies the host build ID, and filters
      `MESSAGE_CREATE`/`MESSAGE_UPDATE` for ClearURLs, SilenceUsers and
      StickerBlocker. On-device log: `89 gateway events hooked; 2 message slots
      filtered`. The build ID is `d4185b6e5ea1…` for 357.4.
- [x] **Pending counts, toasts and working switches.** The UI matcher hides
      the friend/message request badges by exact id; new direct and group
      messages show a toast; the analytics, declutter, pending-count, haptics
      and toast switches now gate their filters.
- [x] The install waiter no longer exits when the signed file does not exist
      yet (`set -e` plus a failed `wc` was ending it); it prints progress and
      completed the 21:27 install.
- [x] **Sleepy settings is in Discord's settings.** The native Settings row
      "Phoenix, Early Access" is relabeled **Sleepy settings** (id
      `sleepy.settings`, subtitle "Native filters"). Its press event is
      intercepted in `nativeDispatch` and opens
      `dev.sleepy.discord.SleepySettingsActivity`; verified on the phone
      (`quiet: opened Sleepy settings`).
- [x] **Server boosts removed.** The `Server Boosts` row
      (`guild.action:server_boosts`) and the `Boost` tab (`tab-boost`) are
      gone; verified in the server home and menu.
- [x] **Guild Shop surfaces removed.** `guild-shop*`, `game-server-shop*`,
      `server-shop*` and the powerups/boost rows are collapsed by exact id or
      family prefix. No shop-enabled guild was available to observe the tab.
- [x] **Display names restored.** The loader no longer strips `global_name`
      from user objects, so people who use a display name keep it. The old
      `alwaysShowUsername` switch is gone.
- [x] **Sunbird branding removed from the app.** The loader no longer links
      `phoenix-ui-desktop`; notifications run `notify-send --app-name=Discord`,
      and the release binary contains no `Sunbird` string.
- [x] **Own messages are not toasted.** A MESSAGE_CREATE with a nonce is the
      sender's own; the toast records that author as self and drops it. READY
      and `/users/@me` also populate the self id.
- [x] **Android UI-op rewriter uses strict matches.** The first broad matcher
      hid settings, channel names and profile text. The sink now matches only
      exact accessibility ids (`dm-nitro-row`, `dm-shop-row`, `dm-quests`,
      `dm-orbs`, `orbs-balance`, `wishlist-tab`, `nitro-tab`, `quests-tab`,
      `promo-card`, ...), exact labels and `ic_mana_*` icons, and never promotes
      a hit to an ancestor. Verified on the phone: Orbs Balance and Wishlist
      are hidden, while Settings, channel names and profile names render.
- [x] 357.4 OkHttp blocklist is applied: `j90/p0` Response, 13-argument
      constructor, 51 host rules and 68 API path rules. The final
      `classes.dex` contains `BlockedResponse` and the patched `ke/e`
      interceptor.
- [x] Sentry is fully stripped: Java/JS init is disabled, every DSN literal
      in smali and the Hermes bundle is blanked, the manifest DSN is removed,
      `NativeCrashReporting` no longer loads, and
      `libcrash-reporting.so`/`libsentry*.so` are gone from the APK.
- [x] Sleepy-parity native telemetry patches are in the APK:
      TelemetryRingModule (`append`, `clear`, `snapshot`), MetricMonitorModule
      listeners, JankSession/JankStats, TTIManager, PushNotificationMonitor,
      CrashReporting/Sentry, AppsFlyer/InstallReferrer/AdsModule, GA/GMS
      components `enabled=false`, AD_ID permission removed, Firebase/GA hosts
      blocked.
- [x] Secure-storage data key no longer depends on AndroidKeyStore
      (`patches/keychain.py`); not device-tested yet.

## Remaining / limits

- [x] **Desktop system install:** `discord-phoenix 0.1.0.2233-29` is
      installed system-wide and as the user copy; the restarted client logs
      `relationships: 281 store entries` and `system font: Google Sans Flex`.
- [x] **Phone-signed install.** The local Sleepy 3.15.9 build (versionCode
      31519) has `SignActivity`; it signed the unsigned APK with the phone
      keystore (`CN=sleepy, OU=Personal Patch`) and the result installed over
      `com.discord`. Future updates can use `tools/install-phone.sh` without
      uninstalling.
- [x] **Phone login survives.** The app was updated in place and is signed in;
      the DM list and profile render after the 21:27 install.
- [ ] ToastNotifications is partial on Android: direct and group messages
      toast; friend-server messages, Do Not Disturb, streamer mode, position
      and timeout are not implemented. VoiceJoinMessages, the FakeNitro tier
      and the EquiTweaks adopt-tag prompt remain unported (`READY` does not
      pass through the hooked registry; the adopt-tag id is not captured).
- [ ] The haptics prop strip is compiled and unit-tested, but a haptic press
      has not been observed on the device to confirm the host honours the
      removed props.
- [x] The new desktop loader is installed system-wide and in `~/.local`;
      the restarted client loads it. Idle memory after the trim cycle is about
      256 MiB RSS / 117 MiB private dirty. A voice-call measurement is still
      pending.
- [ ] The Android settings page is an AMOLED custom activity, not a Phoenix
      native route. A native Discord page would need a new UI-op route and
      press handler; the themed activity keeps the minimal build.
- [ ] No shop-enabled guild was available to observe the Android Guild Shop
      tab; the matcher covers `guild-shop*`, `server-shop*`,
      `game-server-shop*` and `tab-shop`.
- [ ] The new Android APK (server-tag/profile-decoration/silent-typing/
      friend-toast switches) is built but not installed; ADB is disconnected.
- [ ] The Android Sleepy settings entry replaces Phoenix's Early Access page;
      that page is not reachable separately in this minimal build.
- [ ] `tools/build-quiet.sh` now needs `javac` and an Android SDK platform
      `android.jar` to rebuild the helper dex (`phx.Sleepy`). `ANDROID_JAR` or
      `ANDROID_SDK` overrides the search.
- [ ] `verify-stubs.py` does not pass on the 357.4 tree (15/392). The table's
      ids no longer match the bundle's function names; re-derive it from a
      pristine bundle. Phoenix's native UI does not use the React Native
      fallback these stubs target.
- [ ] A fresh decode needs the `MainApplication` `:sleepy` skip (RN/SoLoader
      thread, Discord init, TTI latch) applied again; it is currently only in
      the working tree, not in a patch script.
- [ ] The settings dex assumes the base has three dex files; a future Discord
      that ships a real `classes4.dex` would need the next free slot. The
      build fails rather than replacing it.
- [ ] FakeNitro's emoji/sticker/GIF spoofing was removed on purpose (the user
      has the other Nitro perks), so only the stream-quality bypass is native.
      The HD preset's `canUsePremiumFeature` gate from PR #82 is not hooked.
- [ ] Stock Sleepy Signer 3.15.9 from the store has no `SignActivity`; the
      local `intelligent-hopper` build (versionCode 31519) keeps it. Reinstall
      that build if the store app replaces it.
- [ ] The APK still carries `res/xml/splits0.xml`; it is an Android split
      resource, not telemetry, and removing it can break resource resolution.

## Verification

| Artifact | SHA-256 |
| --- | --- |
| `discord/desktop/arch/discord-phoenix-0.1.0.2233-29-x86_64.pkg.tar.zst` | `fe069ba3b44b5f61cb138b94375bfabf481a97324dc87cc0dadd7c4a66d26e2f` |
| `discord/desktop/native/libphoenix.so` | `6e6c91445681bbb18e0b57d11ea9c6b67c1a1b6fd1b05f12ce488f0191d37aee` |
| `discord/dist/discord-alpha-357.4-patched-phone-signed.apk` (installed 2026-11-27 21:27) | `a97204952591291310be072748ef84d3a930ed7dfbebae6597d72b2fdd9e2281` |
| `discord/desktop/layer/libsleepy_hide.so` | `0cc723d38e62b23d1865b6921dc1376a3ca79718dc82b00b157441599b3df2c3` |
| `discord/dist/discord-alpha-357.4-patched-aligned-signed.apk` | `d6ca401a7f017c41faf44201b21e15ce03da699558f48c64f69bf7da8c9794b3` |
| `discord/dist/discord-alpha-357.4-patched-unsigned.apk` | `1a9cf8be11ed370e0723ea90ff93c03936675937409f72324b5960f0e7bb3135` |
| `discord/patches/native/libplg-arm64.so` (unconfigured template) | `a3d10ba6850c3b9e4ed6a246043c50f7d4e311b69f7175bcd236e5e4ecb0441b` |
| Phoenix 2233 AppImage | `73808ee53da2ef0dc984571840bec0ed3311fa9e2ef1236ca01c5cd82f559abe` |

- `cargo test -p quiet`: 18 passed; `cargo clippy -p quiet --no-deps -- -D warnings` clean.
- On the phone: `89 gateway events hooked; 2 message slots filtered`; the
  Settings row **Sleepy settings** is present, the Server Boost row and the
  Boost tab are gone, and the Settings overview has no `Shop`/`Quests` rows.
  The final home dump has no Quests, Shop, Nitro or Wishlist bottom-nav
  buttons. The log reports `quiet: system font active` and
  `quiet: Google Sans loaded`; the activity renders the AMOLED page with the
  **Use Google Sans** switch.
- Desktop: the new loader writes the fontconfig family (`Google Sans Flex` on
  this machine), hides the expanded promo/staff ids, and fixes the
  relationship-response path used by friend-server toasts; the user copy is
  installed and will apply on the next Discord restart.
- `cargo test -p sleepy-quiet`: 23 passed; `cargo clippy -p sleepy-quiet --all-targets -- -D warnings` clean.
- `cargo clippy --release -p phoenix-sigs -p sigscan -- -D warnings` clean;
  `sigscan check` on desktop 2233 reports every remaining locator `ok`,
  including `pending counts` (badge entry/17, request count slot/1,
  Home entry/14, Home badge entry/14) and `va scaler` (`[eb]` at
  `0x12d115f8`).
- Desktop baseline before this round: 667-695 MiB RSS / 586 MiB PSS in a
  voice call. The final loader measures about 256 MiB RSS / 117 MiB private
  dirty idle after the first trim cycle; a voice-call measurement is pending.
- `verify-stubs.py` on the 357.4 tree reports 15/392: the target table's ids no
  longer match the bundle's function names. The React Native fallback is not
  the UI Phoenix draws, so the native filters do not depend on it. This is a
  pre-existing remap gap, not a regression from this build.
- 2233 run: signed in, 175 gateway handlers, HTTP send + one poll slot
  hooked, stream quality hooked, Sleepy settings page rendered, gift button
  branch rewritten, no fatal signal. Between two-minute trims: 342-388 MiB
  RSS / 280-324 MiB PSS. 65982 clean text pages and 854 file mappings were
  dropped in the first pass.
- Live blocked requests on 2233: `/quests/@me`, `/quests/get-decisions`,
  `/storefront/promotions`, `/collectibles-shop`,
  `/partner-sdk/storefront-config`, `/promotions`, `/users/@me/entitlements`,
  `/content-inventory/users/@me`, `/science`, Spotify.
- 357.4 APK: `versionCode=357204`, no `libplg.js.so`, host `DT_NEEDED`
  `libplg.so`, `BlockedResponse` present. Dex list is exactly
  `classes.dex` … `classes4.dex`; `classes4.dex` holds only
  `SleepySettingsActivity` and its listener; the manifest `activity` has
  `android:process=":sleepy"` and `Theme.Material.NoActionBar`.
- The signed APK passes `zipalign` and APK Signature Scheme v2/v3 with the
  build key `CN=Discord Patched`. The phone key remains on the phone; use
  `tools/install-phone.sh` for the installable copy.

## Toggles

`$XDG_CONFIG_HOME/discord-phoenix/quiet.json` is reloaded while Discord runs.

```sh
discord-phoenix-quiet list
discord-phoenix-quiet set declutter.quests off
discord-phoenix-quiet toggle silentTyping
discord-phoenix-quiet set fakenitro.streamQualityBypass off  # next launch
discord-phoenix-quiet set visualHide false                   # next launch
```

## Delivery

- Desktop package: `discord/desktop/arch/discord-phoenix-0.1.0.2233-29-x86_64.pkg.tar.zst`; system and user copies live.
- Android APK: `discord/dist/discord-alpha-357.4-patched-unsigned.apk`
  (`1a9cf8be...`) for phone signing,
  `discord/dist/discord-alpha-357.4-patched-aligned-signed.apk`
  (`d6ca401a...`) for static verification, and the installed phone-signed copy
  (`a9720495...`). The new APK is built but not installed until ADB returns.
- Reports: `discord/reference/NATIVE_REWRITE_2026-11-26.html`,
  `discord/reference/SESSION_2026-11-27.html`,
  `discord/reference/SUNBIRD_2026-11-27.md` and
  `discord/reference/GOOGLE_STYLE.md`.
- Loader source: `discord/desktop/native/sleepy-quiet-src/` plus
  `discord/desktop/native/sunbird-quiet.patch` for the sigs, hook and module
  changes.
- Layer source: `discord/desktop/layer-src/`.
