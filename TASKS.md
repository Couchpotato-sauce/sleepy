# Native Phoenix rewrite — task board

Updated: 2026-11-29 18:55 CET

## Requests — current session

- [ ] **Sunbird review, Server Boosts header and loader size (2026-11-29).**
      Sunbird `origin/main` is 18 commits past the last review. The useful
      x86 change locates the Wayland frame and primary display through the
      typed index; the Linux video work adds a software H.264 fallback in
      sunbird's own runtime. Nothing there touches the boost section.
      Draw-hook review: GPUI only rebuilds dirty views, the id classifiers
      take about 35 ns, and text shaping dominates. Zed extensions cannot add
      UI. A central font selector exists at `base + 0x9ebe954`, but a
      controlled startup never called it on the login surface, so the
      per-element font writes stay. The
      header is now removed by forcing the builder's own `je` at
      `func + 0x25A` to its no-header target `func + 0x374` with the
      six-byte `E9 15 01 00 00 90`; the earlier five-byte jump plus `nop`
      landed one byte short and crashed. The row branch patch stays. The
      detected font family is cached with a fontconfig stamp, so warm starts
      no longer spawn `fc-match`; warm prepare is 3.2–3.5 ms. The release
      profile builds dependencies at `opt-level = "z"` and `sleepy-quiet` at
      `s`: the stripped loader is 1,296,152 bytes, 18% below 1,586,272. A
      full `z` build saves another 56 KB but raises warm prepare to 17 ms.
      The duplicate 459,899,112-byte extracted binary was deleted. Loader
      `6f29882d…` is installed by atomic rename; the running client keeps its
      old mapping until its next start.

- [ ] **Desktop safety, memory, and quick reactions (2026-11-29).** Audit
      native FFI and the desktop support code, reduce avoidable reclaim work,
      measure RAM and VRAM, and fix the blank first context-menu reaction.
      Status: the composer `Div::id` hooks are removed (their arguments were
      not `SharedString`s), the font field is read tag-first, HTTP and gateway
      results use tag-directed reads and the host's sret buffer, child
      processes pass through the interposers, and the forced trim/pageout
      thread is gone. Package 75 adds the locator seed, Linux-only cleanup and
      the remaining audit fixes. The old quick-reaction rewrite targeted the
      hover toolbar and is removed; the right-click menu cause is still open.

- [ ] **Phoenix 2334 reaction and Server Boosts (2026-11-29).** Sunbird lists
      `0.1.0.2334` as the newest Linux build; there is no `0.1.0.2234`. The
      user confirmed that 2334 fixes the blank first reaction. The 2233
      package and fallback are removed; `discord-phoenix` runs the extracted
      tree with clean disk-backed login/store/cache. The 2334 UI builders do
      not return GPUI Divs; the diagnostic hooks were deleted after crashing.
      The gateway filter normalizes live premium fields. Checked row and header
      branch patches remove the section; exact TextBlock labels stay hidden.
      The launcher cache rewrite was removed because it cost startup and
      changed no pixels.
      Six locators still miss on 2334.

- [ ] **Linux-only audit and cleanup (2026-11-29).** The 2334-only return
      hooks and diagnostics are deleted; trampolines publish before the entry
      patch; `hook_entry_with` leaks a page on a failed patch instead of
      dangling; poll and gateway callbacks null-check; zero-length mapped
      segments and `swap_words` slots are guarded. Apple/mobile locators and
      the Win32 window-validation locator are gated out; the offline
      `sigscan`/`patcher` parsers keep PE and Mach-O behind `file`. The unused
      iced-x86 encoder features are gone. Locator cache VERSION is 4, seed
      `fcebe4ff…` (25 results, 22,994 bytes), clean `discord-phoenix` paths.
      44 loader tests and Clippy pass; warm prepare is about 7 ms. Remaining:
      the goal card layout and the Win64/PE ABI gating in the loader.

- [x] **Silent log and package 76 (2026-11-29).** The loader log defaults to
      `/dev/null`; the loader opens no log file and sets the logger to `Off`,
      so no record is formatted. Package 76 shipped loader `41d5…` with the
      silent logger and was later removed together with the 2233 package. The
      2334 main launcher keeps its data on disk and starts in 6.55 ms from the
      seed. Tests and Clippy pass. See
      [`discord/reference/DESKTOP_PERFORMANCE_2026-11-29.md`](discord/reference/DESKTOP_PERFORMANCE_2026-11-29.md#package-76--devnull-logging-and-2334).

- [x] **Desktop seed, Linux-only cleanup and package 75 (2026-11-29).** The
      package now ships a locator seed, so the first start after an install
      takes 8.04 ms and 53.7 MB instead of 1.07 s and 443 MB; the font lookup
      overlaps setup. Windows and macOS host paths were removed from the
      loader, the Android shadowhook stays, trampolines publish before the
      entry jump, div-hide hits must be functions, the cached settings page
      load is rechecked, and HTTP body replacement only touches Bytes/Empty.
      Gates: 44 loader tests, 13 release hook/sigs tests, both Clippy gates,
      all 25 sigscan locators, and isolated first/second start. The user copy
      and seed are staged; the running client keeps its old mapping. See
      [`discord/reference/DESKTOP_PERFORMANCE_2026-11-29.md`](discord/reference/DESKTOP_PERFORMANCE_2026-11-29.md#package-75--locator-seed-and-linux-only-loader).

- [x] **Desktop audit and package 74 (2026-11-29).** Removed the unsafe
      composer `SharedString` hooks, the forced trim/pageout thread and the
      hover reaction redirect. HTTP, gateway, font and SharedString reads are
      tag-directed; live image segments no longer keep slices across patches;
      trampolines are W^X; sret and child-interposer boundaries are fixed.
      Package 74 passed 44 loader tests, 13 release hook/sigs tests, both
      Clippy gates, every sigscan locator, and an isolated cold/warm startup
      (1.074 s cold, 10.11 ms warm, 29 locators reused). The user copy is
      staged; the running client keeps its old loader until the next start.
      See [`discord/reference/DESKTOP_SAFETY_2026-11-29.md`](discord/reference/DESKTOP_SAFETY_2026-11-29.md).

- [x] **Desktop performance and Sunbird review (2026-11-29).** Package 73
      removes three repeat-start scans; the isolated warm benchmark dropped
      from 727 ms to 13 ms in loader setup and from 442 to 65 MiB peak RSS.
      The live call held 561 MiB median PSS; no trim or codec policy changed.
      Sunbird `de6b789` has no safe performance port for 2233. Tests, Clippy,
      all 25 locators, and the package passed. The user copy is installed;
      the running client's loader is unchanged until the next launch. See
      [`discord/reference/DESKTOP_PERFORMANCE_2026-11-29.md`](discord/reference/DESKTOP_PERFORMANCE_2026-11-29.md).

- [ ] **Persistent mute and soundboard buttons.** Requested after the 357.6
      work: mute/disable-soundboard controls usable outside a call and when
      another user has blocked you, on desktop and Android. **Blocked by the
      architecture, not effort:** both clients render their UI inside
      Discord's own React/GPUI host; the loader can rewrite or hide what the
      host renders but cannot add new buttons or reach the voice engine
      controls without a second UI host, which the no-JavaScript-runtime rule
      forbids. The feasible paths are Discord's own keybinds (desktop mute and
      deafen work outside a call) or lifting the no-plugin-runtime rule to
      ship a UI layer. Needs a product decision before code.

- [ ] **Cosmetics, settings icon, Android boosts and the 357.6 base (14:05).**
      Hide the Sleepy settings launcher icon (still reachable from Discord's
      Settings), hide profile decorations and server tags on desktop and
      Android, finish the Android server boost/boost goal removal, check
      Sunbird's new commits and PRs, audit the hooks and plugins, and rebase
      the APK to the latest version Sunbird supports (357.6, `357206`).
      Status:
      - **Settings icon** — `settings.py` now declares the activity
        `exported=false` with no MAIN/LAUNCHER filter (an old declaration is
        replaced, not left in place). It opens only from the Sleepy settings
        row.
      - **Decorations / server tags** — the desktop loader already strips
        `avatar_decoration_data`, `collectibles`, `nameplate`,
        `display_name_styles`, `profile_effect`, `theme_colors`,
        `profile_frame`, `primary_guild`, `guild_tag` and `clan_tag` from the
        gateway events and HTTP JSON responses. The Android sink only stripped
        message payloads; it now also hooks READY, guild, member-list,
        presence, voice, relationship and channel events and strips the same
        keys, with a byte-marker pre-check so events without cosmetics skip
        the JSON parse.
      - **Android video crash (black screen)** — root cause is the Android 17
        DP11 HWUI `AutoBackendTextureRelease` abort when a Discord video
        `TextureView` layer is released (`Invalid GrBackendTexture`,
        63×63/672×384), with the alternative renderer wedging the window
        buffer queue (`dequeueBuffer -110` every 4 s). New patch
        `DISCORD_BLANK_VIDEO_VIEWS` (default on) makes
        `VideoStreamViewManager` create a plain `View` and no-ops its view
        hooks, so no TextureView, SurfaceTexture or HWUI video layer exists.
        Audio, chat and the rest of the client are unaffected; video tiles
        render blank until the ROM or Discord fixes the layer release.
      - **Desktop joined-channel hoisting** — the old `device_prefs`
        `libdiscord.experiment_overrides` pin is inert: that key is a
        bug-report field, not the experiment switch, and the client still
        hoists. The loader's gateway now forces `channel_hoisting=false` on
        every user-guild-settings object in READY and
        `USER_GUILD_SETTINGS_UPDATE`. Needs a restart to load; unverified on
        screen until then.
      - **Android boosts / boost goal** — the sink matcher already covers the
        boost channel rows, goal banner, applied-boosts, guild-boosting and
        Settings ids; the 357.6 tree keeps that matcher. The gateway now also
        reports boosted guilds as unboosted (premium tier/count/progress
        zeroed, `boost_goal` and the boost badges removed, boost features
        stripped), so the goal has no data even if a new id appears.
        `quiet.json` key `serverBoost` gates it. Server Subscriptions is
        removed the same way: the matcher covers the
        `guild.action:role_subscriptions` row (its real id, read from the live
        UI), the `guild-role-subscriptions*`, `server-subscriptions*` and
        `premium_guild_subscriptions*` ids, and guild payloads drop the
        `ROLE_SUBSCRIPTIONS_*`, `GUILD_PRODUCTS`, `GUILD_SHOP`,
        `SERVER_SHOP`, `CREATOR_STORE_PAGE` and creator-monetization
        features.
      - **Sunbird** — `origin/main` is 296 commits ahead of our branch, mostly
        Linux arm64 work; `web/discord.json` now offers Android **357.6**
        (`357206`, host build `14c6c56e…`, verified with v0.4.1). The four
        splits match Sunbird's published sha256 values. Re-derived for 357.6:
        `phoenix.py` instruction offsets (flag `0x22dabdc`, gate `0x22d7938`,
        log PLT `0x67846f0`) and content-checked string patches (external
        reports ×2, Adjust, Spotify, typing route, and the new `/beaker`
        block); `blocklist.py` chain proceed `E0`; `keychain.py` discovers the
        secure-storage class (now `lr`, helpers `ai.o`/`ai.p`).
      - **Android build cache** — `03-build.sh` now reuses the built APK when
        the tree, sink and dex hashes are unchanged (1 s), rewrites only
        `libplg.so` when just the sink changed (3 s), and otherwise rebuilds
        with the staging cache (26 s). Stamps are `out/.sleepy-*`.
      - **Quick reaction** — the old `0xd77007e` rewrite belonged to the
        hover toolbar preview, not the right-click menu, so it is removed from
        the package and the loader. The blank first menu slot remains open;
        see `discord/reference/QUICK_REACTION_2026-11-28.md`.
      - **Sunbird PRs** — reviewed #229 (nonitroads: Nitro/trial API blocks,
        quest hiding, gift button removal, regex hiding, `/nonitroads`
        status). It is closed and its coverage matches the loader's existing
        declutter, promo and composer filters, so nothing was ported. The open
        PR list is Linux arm64 and the plugin runtime (#245, #241, #239,
        #227, #228, #216, #219); none applies to the x86_64 loader.
      - **Audit** — Android sink 22 tests and clippy `-D warnings` pass;
        desktop `cargo test -p sleepy-quiet` and clippy pass; phoenix-hook and
        phoenix-sigs tests pass; `sigscan check` reports every locator `ok`.
        The new gateway paths cap payloads at 16 MiB before parsing, use a
        byte-marker pre-check, and add no new `unsafe`.

      Build state: Android APK unsigned `0b60f99e…`, aligned-signed
      `a93636cd…`, `versionCode=357206`, phone-signed `c4656061…`, installed
      over `com.discord` at 15:45:30. On device the sink reports 89 gateway
      events hooked with 2 message slots and 17 cosmetic slots filtered, the
      system font is active, only `MainDefault` resolves as a launcher
      activity (the Sleepy icon is gone), and the crash buffer has no entry
      since the install. Desktop package 72
      (pkgrel 72) is built and the user copy installed; the running client
      loads it on its next restart, which must not happen during a call.
      Evidence:
      [`discord/reference/ANDROID_3576_REBASE_2026-11-29.md`](discord/reference/ANDROID_3576_REBASE_2026-11-29.md),
      [`discord/reference/DESKTOP_HOISTING_2026-11-29.md`](discord/reference/DESKTOP_HOISTING_2026-11-29.md),
      [`discord/reference/AUDIT_2026-11-29.md`](discord/reference/AUDIT_2026-11-29.md).

- [x] **Android build cache and call audit (23:15).** `03-build.sh` keys
      apktool's staging tree to a content manifest of the decoded tree,
      excluding `build/` and `libplg.so`. An unchanged tree reuses the staging
      tree (32 s first build, 8 s cached); a changed or deleted file clears it.
      A libplg-only change is still imported, verified with a marker byte. A
      captured call connected in about 1.16 s (`op4` → `VOICE_SERVER_UPDATE`
      258 ms, dial 904 ms), so the voice-server wait is gateway allocation,
      not a load delay. Android logged `Surface::createEvilTwin` and
      `ConsumerBase abandoned` from Discord's `TextureView` video tiles; the
      same deferred-layer path as the HWUI abort, but no abort in this capture.
      Audio HAL downmix warnings are system-side. Evidence:
      [`discord/reference/ANDROID_BUILD_CACHE_2026-11-28.md`](discord/reference/ANDROID_BUILD_CACHE_2026-11-28.md).

- [x] **Android UI stability and call wait (22:55).** UI-op apply calls now
      take the same `UI_LOCK` as the invoke path, collapsed promo nodes stay
      collapsed across later partial updates, hidden nodes no longer get
      opacity (which forced an offscreen HWUI layer), and the fallback no
      longer matches voice/stage/thread/call rows. The RenderThread abort in
      `AutoBackendTextureRelease` is an Android 16 beta HWUI bug releasing a
      deferred `TextureView` layer (Discord video tiles) and is not a Rust
      panic. Forcing the stock TextureView path (23:04 build, `e7fa1a3b…`)
      made it worse: during the next call the window buffer queue starved
      (`dequeueBuffer failed, error = -110` every 4 s), every frame took one
      dequeue timeout and the system raised an input-dispatch ANR, so the
      patch is now off by default and the tree restored. The direct renderer
      build logged 4 `Surface::createEvilTwin` warnings but no stall in the
      previous capture, and the abort has not recurred since the zero-opacity
      hide stopped adding an HWUI layer to every hidden row. A system fix is
      still needed if the abort persists. The "Waiting for Voice Server"
      state is the gateway's `VOICE_SERVER_UPDATE` wait; the sink and
      blocklists do not touch voice events or hosts, so there is no safe
      local shortcut. APK `50306bfb…`, phone-signed and installed over
      `com.discord` (`versionCode=357205`). Evidence:
      [`discord/reference/ANDROID_UI_STABILITY_2026-11-28.md`](discord/reference/ANDROID_UI_STABILITY_2026-11-28.md).

- [x] **Locator cache poisoning fixed (22:05).** The first package-69 start
      showed the promo rows, boosts, shop and font hooks failing with
      `cached … out of range`. The `file-bench` run had written the file
      image's base-0 locator results into the live cache, so the loader
      rebased small offsets as if they were addresses. The cache is cleared,
      the benchmark now uses
      `/tmp/quiet-locators-bench.json`, the live loader rejects a base-0
      cache, and a saved value that fails its own validation is located
      again instead of disabling that feature for the session. Desktop
      package 70 (`c6e4506c…`, loader `62366c1f…`) is installed; restart
      once, when not in a call, to load it.

- [x] **Notifications use Discord only (21:50).** Removed Sleepy's custom
      message toasts and the two notification rows on desktop and in the
      Android Sleepy settings. The loader no longer builds a notification
      queue, reads the local relationship store, or caches channel types; the
      Android sink no longer hooks READY/RELATIONSHIP_ADD or shows an in-app
      toast. The old Sunbird `phoenix_ui_desktop` plugin path that logged
      message text is absent from the loader. Discord's own notifications and
      sounds are used instead. On the phone, channels `messages` and
      `directMessages` report importance 4 with
      `content://settings/system/notification_sound`, no user lock, DND off,
      and notification volume 5/7, so the sound path is active. Android is
      installed over `com.discord` (`versionCode=357205`). Desktop package 70
      (`c6e4506c…`, loader `62366c1f…`) includes the removal and is
      installed; Android unsigned is `50306bfb…` and the phone-signed copy is
      `f7fb06b2…`. Evidence:
      [`discord/reference/NOTIFICATIONS_2026-11-28.md`](discord/reference/NOTIFICATIONS_2026-11-28.md).

- [x] **Second audit, unsafe review and optimization (21:25).** Three
      read-only reviews covered unsafe soundness, OWASP/security and
      performance. The material fixes are in
      [`discord/reference/AUDIT_2026-11-28_PASS2.md`](discord/reference/AUDIT_2026-11-28_PASS2.md):
      the inline `SharedString` variant is decoded (the old reader could read
      a wild pointer and missed short ids), the settings `Arc<str>` allocates
      the rounded layout the host frees, an unknown poll layout skips the
      response hook, the `to_mut` slot aborts instead of returning a malformed
      `BytesMut`, and every cached patch target is validated. The
      clean-page pass no longer reverts the Sleepy label or scrollbar CSS.
      Android dropped host calls are now actually blocked, the Java
      interceptor matches authority/path instead of the whole URL, and has
      the 81 API entries. Toasts use `libnotify` in process, so message text
      leaves `notify-send`'s argv. Desktop package 68 (`3f1b01ce…`, loader
      `23e31fb1…`) is built and the user copy is installed; Android
      `discord-alpha-357.5-patched-unsigned.apk` (`71eeb8d6…`) is rebuilt
      and still needs Sleepy Signer. Tests: 41 loader, 18 sink, 12 hook/sigs;
      every sigscan locator `ok`; bench 318 ms cold, 51 µs warm. The cleanup
      also removed the loader's dead-code allow, the unused `self_id`, the
      never-filled gateway queue, four dead legacy `core.py` patches, the
      dead `_is_js_stub` tool helper and the unused imports.

- [ ] **Package 69 restart check.** The user copy is installed; the running
      client keeps package 66 until it next starts. On the next launch, read
      `locators: …`, `quiet: prepare took …` and any `profile:` line over
      5 ms in `~/.local/share/discord-phoenix/quiet.log`, confirm the Sleepy
      settings label and the menu scrollbar, check that a direct message
      shows Discord's own notification with sound, and open the reaction menu
      for the quick-emoji diagnostic. Restart only when no voice call is
      active.

- [ ] **Quick reaction first slot (21:00).** The loader logs
      `quick emoji id seen (borrowed)` or `(shared)` when the
      `quick-emoji-…` element reaches a hook; the current log has neither
      yet because the menu has not been opened since package 66. Package 68
      also decodes the inline `SharedString` form, so a short `quick-emoji`
      id can now reach the hook. If it is still broken and neither line
      appears after the restart, the fix is in Phoenix's first-slot branch at
      `0xd77005e`–`0xd770084`, not our hooks. Evidence:
      [`reference/QUICK_REACTION_2026-11-28.md`](discord/reference/QUICK_REACTION_2026-11-28.md).

- [x] **Package 66 — boosts and goal removed (20:55).** The gateway now
      reports a guild's boost state as off (`premium_tier` and
      `premium_subscription_count` 0, `premium_progress_bar_enabled` false,
      `premium_guild_since` null) while `declutter.serverBoost` is on, so
      Phoenix treats the guild like one with no boosts; the feature strip and
      the `boosts-row` hook stay. The locator cache also saves the
      `boosts-row`, prologue and scrollbar scans and verifies cached hits
      against the needle. `SLEEPY_PROFILE=1` logs each prepare stage and the
      RSS delta; a `quiet: prepare took …` line is always logged. The first
      quick-reaction id (`quick-emoji-…`) is exempt from the system-font write
      and logs `quick emoji id seen` once per hook so a broken first slot can
      be traced. Package 67 (`b43c034e…`, loader `e85ef66d…`) is built and the
      user copy is installed. Evidence:
      [`reference/DESKTOP_LOCATOR_CACHE_2026-11-28.md`](discord/reference/DESKTOP_LOCATOR_CACHE_2026-11-28.md),
      [`reference/SHOP_BOOST_2026-11-28.md`](discord/reference/SHOP_BOOST_2026-11-28.md) and
      [`reference/QUICK_REACTION_2026-11-28.md`](discord/reference/QUICK_REACTION_2026-11-28.md).
      Package 66 adds the goal-row skip: the action-row list's `boost-goal`
      block is gated by the same branch a guild without a goal takes, so the
      loader forces that branch (`74` to `EB`) instead of changing layout.
      The user confirmed both rows are gone after the package-66 restart; the
      log shows `server boosts row collapsed` and
      `boosting: goal row skipped`. Package 67 logs any prepare stage that
      takes 5 ms or longer (`profile: …`), so the next start shows what is
      left of the 781 ms prepare.

- [x] **Locator cache (20:30).** Following Sunbird `ab7e102`, the loader
      saves the results of its expensive locators in
      `$XDG_CACHE_HOME/discord-phoenix/quiet-locators.json`, keyed to the
      Discord file, its build id and `phoenix_sigs::SOURCE`, and rebases the
      addresses to the new ASLR base. The benchmark on the real 443 MB binary
      measures 362–369 ms cold and 51–59 µs warm with identical results;
      `SLEEPY_NO_LOCATOR_CACHE=1` forces a fresh scan. Evidence:
      [`reference/DESKTOP_LOCATOR_CACHE_2026-11-28.md`](discord/reference/DESKTOP_LOCATOR_CACHE_2026-11-28.md).

- [x] **Sunbird PR check (20:25).** Upstream `main` is still `ab7e102`;
      no new commits. New PR #231 is a Windows-only Brazil screen-share
      voice-region proxy; #215 and #212 are Windows plugin/message work;
      #210, #227 and #159 are unchanged. No native port this round.
      Evidence:
      [`reference/SUNBIRD_2026-11-28.md`](discord/reference/SUNBIRD_2026-11-28.md).

- [x] **Server Boosts row hook (20:09).** The row applies its `boosts-row`
      id through a `SharedString` `Div::id` monomorphization that the
      composer hook does not cover. The loader now finds the row helper by
      the unique `boosts-row` literal, checks the `lea` displacement, and
      collapses the returned Div while `declutter.serverBoost` is on. The
      same helper serves every action row, so the detour hides only when the
      caller's flag marks the Server Boosts kind. The locator resolves to one
      site (`0xdbb9efb`) in 2233. Package 67 (`b43c034e…`, loader
      `e85ef66d…`) is built and the user copy is installed; the running
      client keeps the previous loader until its next launch. The stale
      `guild-action-rows-exposed` and `channel-list-opt-in` experiment
      overrides are removed from `device_prefs.json`.

- [x] **Server shop and boost rows (18:03).** `declutter.serverBoost` and
      `declutter.serverShop` are now explicit in `quiet.json`. The desktop
      `Div::id` filter adds `channel-list-boost-goal`, `boost-goal`,
      `boost-row`, `boost-banner`, `boost-progress`, `guild-boost`,
      `premium-guild-`, the exact `Boost`/`Boosts`/`Server Boost` ids and the
      exact `Shop`/`Store` ids, plus the `shop-`/`store-` families. The Android
      matcher adds the same channel-list boost ids and prefixes. Desktop
      package 47 (`6e11fae1…`, loader `caa1eb55…`) is installed and the client
      restarted on it. Package 48 adds underscore ids and a scoped
      case-insensitive fallback for an unknown shop/boost surface; it is
      installed and the client restarted at 18:11. A voice/member/dm row is
      excluded from the fallback, so a channel named `Shop` or `Boosters`
      still renders. Evidence in
      [`reference/SHOP_BOOST_2026-11-28.md`](discord/reference/SHOP_BOOST_2026-11-28.md).

- [x] **Sunbird late review (18:20).** Upstream moved from `06bfa87` to
      `d56f2a9` with five runtime-desktop/sigs-index commits. None touches
      `crates/sleepy-quiet` or the 2233 locators; the new sigs-index parser
      and chat/clickable/commands locators serve the JavaScript runtime; the
      loader already handles push/pop constants itself. The
      open PRs were rechecked; #159 (libav AV1) remains the only
      native-adjacent candidate and still needs a 2233 locator, so it stays
      deferred. No port this round. Evidence:
      [`reference/SUNBIRD_2026-11-28.md`](discord/reference/SUNBIRD_2026-11-28.md).

- [x] **Sunbird follow-up (18:50).** `ab7e102` adds runtime locator-result
      caching; it is JavaScript-runtime tooling and has no native port. PR
      #229 is a JavaScript plugin whose API, gift-button and default Nitro-id
      behavior is already covered natively; the new `nitro`/`premium`/
      `upsell`/`upgrade` prefixes close its default pattern. Its configurable
      extra ids and status commands are plugin-only and stay out.

- [x] **Package 57 and Server Shop fix (19:02).** The Server Shop next to
      Browse Channels is fixed at the source: the gateway removes
      `GUILD_PRODUCTS`, `CREATOR_STORE_PAGE` and the subscription shop
      features from `GUILD_CREATE`, `GUILD_UPDATE` and `READY` payloads when
      `serverShop` is on, so the row has no feature to render. The same pass
      removes `TIERLESS_BOOSTING`, `TIERLESS_BOOSTING_SYSTEM_MESSAGE`,
      `GUILD_BOOSTING` and `GUILD_BOOSTS` when `serverBoost` is on; the live
      Chillzone cache now has no shop or boost features and the user confirmed
      the Server Shop row is gone. The `nitro`,
      `premium`, `upsell` and `upgrade` prefixes also cover PR #229's default
      Nitro pattern. The host and API blocklists cover every host and path in
      the Android blocklist and the original Sleepy rule set, the package
      binary patches the external-reports host, the launcher clears queued
      Sentry envelopes, and `allowBadgeTracking` defaults off. Loader
      `dbe5c1a23b77f82b7467e6f8912cb4db69cb89639709b634d8b1c103793d9ee6`,
      package
      `a9c4a502b1c48e713ce33e25ec353969bad7ef9f06ac15c117f50181ce300cdc`.
      The 19:02 restart has no crash-handler child. Memory after the restart:
      391,560 kB RSS / 377,818 kB PSS at 31 s, then 324,816 kB RSS /
      311,109 kB PSS after the pageout pass; VRAM 123 MiB and GTT 4 MiB.

- [x] **Android APK `shopboost7` (18:58).** The sink adds `game-shop-`,
      `game-shop-row`, `/game-shop`, the Spotify token/statistics/survey
      paths and the expanded tracker hosts; the blocklist adds Google Tag
      Manager, DoubleClick and Google Syndication. Unsigned APK
      `7856562f7547bf860443eb24dc201c8509077b41ecf9653f4eda711c4ac9d5dc`;
      the aligned copy is signed with the local test key and cannot install
      over `CN=sleepy`. The sink template is
      `2de53357d9539e3de7957785d3e0a56ce9b50d5e9f144f564431920ddc4b41b8`.
      `shopboost8` (19:20) supersedes it: unsigned
      `6ce1ca27d63aebb2829bcce661015b5730d915411954e2702ea7f0893f423f46`;
      the aligned copy is test-key signed and cannot install. Sign and install
      with Sleepy Signer when the phone is connected.

- [x] **Package 50 live (18:20).** The channel-list Server Shop next to
      Browse Channels is the dynamic `game-shop-row`; the `SharedString`
      `Div::id` hook now applies the same promo/shop/boost matchers. Loader
      `4ef6d5450dd031334fe850b5f98351504d161bce300d0dcb4869884d4f1ac9af`,
      package
      `0c205ed845ec485b430ef68a88d732c3e92dc2a4faaa33eb712959c460fe2997`.
      The 18:20 restart has no crash-handler child.

- [x] **Android APK staged (18:03).** The sink includes the channel-list
      boost ids and exact Shop/Boost ids; its 18 tests pass. Unsigned APK
      `92f23af8c8f0389408dfa414c17143aa4000ea2a6937f62b6f61dba7ed566493`;
      the aligned copy uses the local test key and is not installable over
      `CN=sleepy`. Sign the unsigned copy with Sleepy Signer when the phone is
      connected. Evidence:
      [`reference/SHOP_BOOST_2026-11-28.md`](discord/reference/SHOP_BOOST_2026-11-28.md).

- [x] **Crash handler removed; hoisting control staged (17:56).** The app
      ignores `CRASH_REPORTS`; package 46 interposes `posix_spawnp` and
      `execvp` and returns `ENOENT` only for the exact
      `Discord Phoenix Crash Handler` argv. A real-loader harness blocked
      that spawn and passed a normal child. The client restarted at 17:54 on
      package 46: the child is gone, the private environment has no diagnostic
      switches, and the live experiment override is `0` (control bucket).
      Memory at 14 s was 476,872 kB RSS / 422,631 kB PSS; VRAM 122 MiB and
      GTT 4 MiB. Click and join a voice channel to verify the move is gone; if
      it still moves, the experiment is not the cause and the next pass is a
      native sidebar ordering hook. Loader
      `824b83dea2d02baa4de114bf98d8cfc19e91c5057e437a955621d12673fe7851`;
      tests (31), clippy and every sigscan locator pass.
      [`reference/DESKTOP_MEMORY_2026-11-28.md`](discord/reference/DESKTOP_MEMORY_2026-11-28.md),
      [`reference/DESKTOP_HOISTING_2026-11-28.md`](discord/reference/DESKTOP_HOISTING_2026-11-28.md).

- [x] **Package 46 live.** Package
      `e019db7ecb7e280f1db2c23932eaaf5ccb442a6fc75e2d8d039c3d939b22c631`;
      loader and launcher are installed and the restarted client runs it.

- [x] **Scrollbar fixed; diagnostics removed (17:40).** Package 44 writes
      `visibl`, an invalid CSS value, so the parser drops the hidden
      scrollbar declaration; the user confirmed the menu scrollbar after the
      17:33 restart. Package 45 removes the div-id debug logging in
      `divhide.rs` and `composer.rs`, the hoisting test switch, the ignored
      `CRASH_REPORTS` value and the `QUIET_DEBUG` path. The app-native crash
      handler remains; it needs a client patch. Loader
      `86b5a3ee7b6730b6a5dc40fabb95a99aad4e84a78afdc912d5f9fc761f3de25a`;
      tests (30), clippy and every sigscan locator pass. The clean launcher
      is installed; the loader install is pending because a call is active,
      so the running client keeps the package 44 loader. Evidence:
      [`reference/DESKTOP_MENU_2026-11-28.md`](discord/reference/DESKTOP_MENU_2026-11-28.md),
      [`reference/DESKTOP_MEMORY_2026-11-28.md`](discord/reference/DESKTOP_MEMORY_2026-11-28.md).

- [x] **Package 45 built.** Package
      `f9f56bf7ff36ffbe8cc73baa183f58d17804e5ce4504eeddf095726d76676d55`;
      the launcher is installed and the loader waits for the call to end. The
      change is cleanup only; the scrollbar fix and hoisting pin remain.

- [x] **Voice-channel hoisting, disk and memory check (17:18).** The channel
      move is Discord's `2025-12_voice_channel_hoisting` guild experiment. The
      launcher now merges the experiment override into `device_prefs.json`
      before `exec` and pins it to **Not Eligible** (`-1`), preserving any
      other overrides; the live `device_prefs.json` and tmpfs `cache.sqlite`
      carry the same value. The user launcher is installed and package 43 is
      built; a running client reads the value only at startup. The package
      also sets `umask 077` and fixes the settings and login files to `0600`.
      Disk: the cache WAL, checkpoints, loader log and crash queue stay on
      tmpfs; the residual app
      writes are the 14 KB `device_prefs.json` heartbeat (about 56 KiB/min)
      and the 2.7 KB/min `perf-run.json`, whose atomic rename replaces the
      symlink. A 30 s per-process sample put Discord at 56 KiB against the
      browser's 316 KiB. Memory: after three pageout passes, 330,860 kB RSS /
      305,781 kB PSS / 36,700 kB swap; VRAM read 201–264 MiB and GTT 4–36 MiB
      as the call's video surfaces changed; the passes returned 75,664 kB.
      No safe loader-side VRAM lever remains. Evidence:
      [`reference/DESKTOP_HOISTING_2026-11-28.md`](discord/reference/DESKTOP_HOISTING_2026-11-28.md),
      [`reference/DESKTOP_DISK_2026-11-28.md`](discord/reference/DESKTOP_DISK_2026-11-28.md),
      [`reference/DESKTOP_MEMORY_2026-11-28.md`](discord/reference/DESKTOP_MEMORY_2026-11-28.md).

- [x] **Package 43 staged.** Launcher-only change; loader stays
      `db43385d33803959a27a3d96c1f337e397464f2cfaad645be4c874a119d303c4`,
      package
      `569db82d137d2d130c048ddfed934167de72517e8e738455747d1e36a550cf5b`.
      The user copy is installed; the running client keeps the package 42
      launcher until the next start.

- [x] **Disk writes, scrollbar visibility and aggressive reclaim (17:05).**
      Measured the remaining writer at **14 MB/min**: the message-cache WAL,
      checkpoints, `perf-run.json`, `quiet.log` and crash envelopes. Package
      42 migrates the store, `quiet.log`, `crashes/` and `perf-run.json` to
      `/dev/shm/discord-phoenix-$UID` (`0700`) and symlinks them; only the
      rare login/session/device-prefs writes remain on disk. The clarified
      menu issue is the scrollbar's hover-gated visibility: the loader now
      rewrites the two `visibility:hidden` default rules to
      `visibility: unset` and the three `scrollbar-color:transparent
      transparent` fallbacks to padded `scrollbar-color:auto`, all
      same-length, with `SLEEPY_NO_SCROLLBAR_PATCH=1` as the opt-out. Trimming
      stays: pageout and idle clean passes are unchanged, call-mode text/store
      remain opt-in, and the store pass recognises the tmpfs path. No atlas
      size lever exists; the H.265 receive switch stays opt-in for VRAM. The
      running client keeps package 41 until the next launch.

- [x] **Package 42 staged.** Loader
      `db43385d33803959a27a3d96c1f337e397464f2cfaad645be4c874a119d303c4`,
      package
      `e5eb8f454a9195462e85c1692d73f3b4ba1fdb3c933f2407d2d1259eb7245978`;
      the user copy is installed for the next launch. Evidence:
      [`reference/DESKTOP_DISK_2026-11-28.md`](discord/reference/DESKTOP_DISK_2026-11-28.md),
      [`reference/DESKTOP_MENU_2026-11-28.md`](discord/reference/DESKTOP_MENU_2026-11-28.md).


- [x] **Context-menu shake and newer desktop build (16:50).** The menu is a
      native mana-html/GPUI popover with a thin scrollbar; no safe locator or
      style offset for its scrollbar was found, and the public build is still
      **2334** (no 2335), whose menu layout still has the open overflow issue
      #167. The new call-mode clean passes were the one change that could
      aggravate menu stutter: a live sample after the 16:36 restart showed a
      257 MB text drop with only about 10 MB sustained after ten seconds, and
      the message-cache mapping oscillating by about 8 MB. Package 41 makes
      both call-mode trims opt-in (`SLEEPY_TRIM_TEXT_DURING_CALLS=1`,
      `SLEEPY_TRIM_STORE_DURING_CALLS=1`) and restores the package-38 call
      behavior; the proven anonymous pageout stays. The running client keeps
      package 40 until the next launch. Evidence is in
      [`reference/DESKTOP_MENU_2026-11-28.md`](discord/reference/DESKTOP_MENU_2026-11-28.md);
      A/B steps are in [`TODO.md`](TODO.md).
- [x] **Package 41 staged.** Loader
      `9cc4590a3e0ae6ab73287f982d4fb92e92d6acab12cd77d2239f69b9593b844c`,
      package
      `917e866c5a6c9fada4a123cc72ec118b7579227b4f617988089267737a9ecac3`;
      the user copy is installed for the next launch.

- [x] **OWASP, camera, weight and telemetry pass (16:35).** The OWASP review
      is in [`reference/AUDIT_OWASP_2026-11-28.md`](discord/reference/AUDIT_OWASP_2026-11-28.md):
      manifest, network config, exported components, OSV scan, storage,
      logging and embedded secrets. Fixed the re-created local analytics rows
      with SQLite triggers, scrubbed the errmon credential at package build,
      made `quiet.json`/`quiet.log` owner-only, capped oversized payloads,
      removed the unused libcurl module and cleaned the phone staging files.
      The camera root cause is confirmed as sender-side H.265 keyframes
      missing VPS/SPS/PPS (245 jitter warnings and 208 no-GoP drops since
      15:06); an opt-in `excludeH265` launcher switch is wired but unverified
      and off by default. Package 40 adds the call-mode message-cache trim,
      the payload caps and the security fixes. The live client stayed in its
      call; no restart or loader replacement happened.
- [x] **Package 40 memory and weight.** The call-mode pass now also returns
      the 34 MB `cache.sqlite` mapping (98.6% page-cache resident, 0.13
      µs/page refault), the loader lost the unused libcurl module, and the
      reclaim cost was measured: one `/proc/self/smaps` read is 11 ms and
      1.7 MB, so the extra 60 s pass is negligible. Loader `928c4762…`,
      package `cd12fd23…`; the user copy is installed for the next launch.

- [x] **Memory, audit and upstream pass resumed (16:05).** Continued
      `4c796de4`: found and shipped the call-mode binary text trim, audited
      the desktop and Android mods, reviewed every own unsafe site, checked
      the owned source against the downloaded Google guides, and reviewed
      the five Sunbird commits after `a02d2be`. The live client stayed in its
      call; no restart, kill or mapped-loader replacement happened. Evidence
      and hashes: [`reference/AUDIT_2026-11-28.md`](discord/reference/AUDIT_2026-11-28.md).
- [x] **Call-mode text trim shipped (package 39).** A scratch benchmark found
      the client binary's clean text segments 100% page-cache resident and a
      DONTNEED refault at 0.01 µs/page, so package 39 runs the binary's clean
      rodata and text passes during a call while still skipping the font,
      message-cache and graphics-library passes. `SLEEPY_NO_CALL_TEXT_TRIM=1`
      restores the old skip. The user loader is installed atomically; the
      running client (package 37 loader, call active) keeps its old mapping
      until the next launch. At 16:13 the binary text alone was 192,884 kB
      RSS / 178,909 kB PSS.
- [x] **Native audit completed.** Desktop loader, support hook crates,
      Android sink, vendored JNI hook, Java and Python were read; the fixed
      items are the Android channel-name promo guard, a null badge id, two
      unchecked page-size casts, account/author ids in the info log, Java
      overlong lines and Python refcounted file handles. Open items and
      residual ABI limits are recorded in the audit note.
- [x] **Sunbird review for the 16:05 tip.** `a02d2be` → `06bfa87cc1fa` is
      five runtime/plugin commits; the only `sigs` changes are a visibility
      change and the gateway receive-stream locator the runtime uses. No
      native port. PR #159 (libav AV1 playback) is the only native-adjacent
      candidate and is deferred.
- [x] **Android audit build.** `build-quiet.sh` passed 18 tests and clippy,
      the patch suite re-applied 89 targets with 0 failures, and
      `discord-alpha-357.5-audit-unsigned.apk` was built with the new sink
      (`dbe11aaf…`). The phone remains on the phone-signed 357.5.0-2 build;
      installing the audit build needs the `CN=sleepy` key and a device pass.

- [x] **Disk writer identified and filtered.** The constant writes are
      Discord's own voice/video diagnostics. During a call the H.265 Vulkan
      decoder logs two reference-list warnings for every frame
      (`cros_codecs`: 17,994 lines and 3.1 MB of a 3.6 MB journal sample in
      two minutes, and about 116,000 lines in the 10 MB
      `discord-desktop`/`libdiscord` log rotations in 12 minutes), plus large
      `libdiscord_voice` dumps and the per-frame video/frame/Go Live/DAVE/
      jitter lines. Package 35 adds `cros_codecs`
      and `libdiscord_voice` to the launcher's `RUST_LOG` filter; the loader's
      `quiet.log` is only 441 KB. The 37 MB `cache.sqlite` and its WAL are the
      message cache and stay. Verified after the 14:26 restart: the first
      30 s of journal held 303 lines and 27 KB with zero `cros_codecs`,
      `video_jitter`, `golive_diag` or `libdiscord_voice` lines, and the
      10 MB log rotations stopped.
- [x] **Camera artifact cause found.** The H.264 streams decode through
      OpenH264 at 720p/896x504 with 0 lost packets and 0 decode errors; the
      H.265 streams decode through `vulkan-video`. The H.265 sender's
      keyframes sometimes arrive without VPS/SPS/PPS: the 2233 jitter refuses
      them (`H.265 keyframe refused`, `Generic frame has no GoP`), the
      receiver requests a keyframe after 200 ms and recovers, and the camera
      freezes for about 0.3–1 s. The same sender's stream also trips
      per-frame H.265 spec warnings about its reference picture lists. The
      2334 media engine has the same refusal and no H.265 parameter-set
      tracker, so an upgrade would not fix it, and there is no client-side
      H.265 receive switch. The 38 s call-join burst at 14:11:58–14:12:36 was
      the two H.265 tiles painting at ~1 fps (`main_draw_ms` about 530 ms);
      the H.264 streams never stalled. Package 35 silences the per-frame
      decoder logging; decoding is unchanged. See
      [`reference/DESKTOP_CAMERA_2026-11-28.md`](discord/reference/DESKTOP_CAMERA_2026-11-28.md).
- [x] **In-call memory measurement at 14:18.** With the package 33 loader in
      call mode: RSS 452,396 kB, PSS 414,439 kB, anon 209,348 kB, swap 57,672
      kB; the last three pageout passes swapped 27,480, 49,436 and 19,504 kB
      from two mappings with 0 failures. VRAM was 1,106,833,408 bytes total,
      with Discord at 213 MiB. Package 35 keeps the heap pageout and silences
      the decoder log flood; clean file/library/rodata/text trims stay
      skipped during calls. No safe per-client VRAM lever was found.
- [x] **Post-restart call audit at 14:33.** The package 35 launcher and
      package 34 loader rejoined the call. The first call-mode pageout swapped
      44,824 kB from two mappings with 0 failures; RSS 610,192 kB, PSS
      516,229 kB, anon 162,148 kB, swap 27,400 kB (anon 186 → 162 MB). The
      journal is 522 lines/83 KB since 14:26 with zero `cros_codecs`,
      `video_jitter`, `golive_diag`, `libdiscord_voice`, `media_engine` or
      `dave` lines, and the app logs stopped growing at 14:26:09. Discord
      holds 140 MiB VRAM: GPUI atlases (32/16/8 MB), four 7.5 MB window
      surfaces and two 10.5 MB render targets; video decode is a small slice.
      RSS is dominated by the file-backed 443 MB binary (208 MB PSS), the
      83 MB heap, 79 MB unnamed anon, the 35 MB SQLite cache and 26 MB CJK
      fonts; children are the 80 MB crash reporter (15 MB anon) and ~58 MB of
      OpenH264 helpers. The built-in Performance mode lives in the DevTools
      Performance tab (Ctrl+Alt+I, Ctrl+Shift+I or F12) with Small image
      caches, Freeze animated images, Hide profile cosmetics, Plain display
      names, Skip blur effects, Calm loops and No prefetch, plus before/after
      memory and CPU snapshots.
- [x] **Claude review bundles built.** Five self-contained zips with prompts
      are in `~/Desktop/sleepy-claude-review/`: memory, disk writing, VRAM,
      hooks/plugins and verification, plus `PROMPTS.md`, per-topic prompt
      files and a README. They contain only source, patch scripts, docs and
      aggregate measurements; binaries, APKs, app data, logs, crash dumps and
      secrets are excluded. SHA-256: 01 `a19d5c2a...`, 02 `142c2214...`, 03
      `9bfde00e...`, 04 `6ea16e43...`, 05 `9f52080a...`. The disk bundle
      states the `cros_codecs` fix is already verified and asks for an audit
      and a remaining-writer search.
- [x] **Performance mode enabled in the launcher.** Package 36 writes
      `desktop.performance` (all six options: small image caches, freeze
      animated images, plain display names, flat effects, calm loops, no
      prefetch) on the first start that has no value, with a backup; the
      setting applies at the next launch, not live. The launcher also keeps
      `video_jitter` at warn so camera freezes stay visible, and prunes the
      crash queue to the newest two on every start when no instance runs.
      Package-36 hash `b70df635...`; loader unchanged `6e3f1376...`. The
      running client keeps package 35 until it restarts.
- [x] **Disk review answered at 14:46, corrected at 15:12.** The journal
      sink suppressed `cros_codecs`, but the per-app file sink did not: once
      the media engine flushed, `libdiscord.log` gained 23,959 lines in
      5.5 minutes (mostly `cros_codecs` H.265 DEBUG) and rotated at 10 MB.
      The remaining writers are the message cache (WAL 1.5 → 6.8 MB;
      18.6 MB `write_bytes` in 60 s during checkpointing) and that file log.
      There was no disk swap (`pswpout`/`zswpwb` 0; zswap absorbed 1,796
      more pages). The 16 crash envelopes are stable since 2026-11-27 and
      prune to two on the next start. Package 38 redirects opens under
      `discord-phoenix/logs/` to `/dev/null`; the journal keeps errors and
      jitter.
- [x] **Restart check at 15:12.** Performance mode applied (all six), crash
      queue 2 files/6.9 MB, analytics purge ran (the app re-adds one local
      row), new loader/launcher active, `RUST_LOG` error with jitter warn.
      The first call-mode pageout swapped 46,088 kB with 0 failures; RSS
      568,872 kB, PSS 460,335 kB, anon 140,520 kB, swap 30,968 kB. VRAM was
      218 MiB at 15:12 and 257.3 MiB in GEM at 15:13: a new 35.12 MB 1080p
      H.265 DPB plus two 10.5 MB SD H.265 DPBs, two 32 MB atlases and four
      7.5 MB swapchain surfaces. The broken 1080p H.265 stream produced 102
      no-GoP warnings; closing that camera drops about 35 MB and the warning
      flood. Package 38's loader redirects the per-app log files; the
      running client keeps the old loader until its next launch.
- [x] **Telemetry, reporting and logging swept.** Desktop package 37 patches
      the embedded errmon endpoint (`phoenix-errmon.vibeyard.tools`) to an
      unresolvable host in the package and the installed `/opt` binary,
      blocks `vibeyard.tools` on every request, purges the analytics table and
      two tracking hashes every start, defaults `RUST_LOG` to error with
      `video_jitter=warn`, and disables the `/science` badge allowlist.
      Android's telemetry audit reports seven call
      sites, all the Sentry RN bridge; the crash-reporting and telemetry
      patches blank the DSNs, remove the native crash libraries and stub
      analytics, and the external-reports host is blocklisted and patched.
      `notify.sh` is manual only. See
      [`reference/TELEMETRY_2026-11-28.md`](discord/reference/TELEMETRY_2026-11-28.md).
- [x] **Android camera path restored.** The cameras recovered after the
      transient black/error-2012 state. The final 357.5 build now skips the
      legacy media-scope, EGL-stats and camera-stats edits
      (`DISCORD_LEGACY_CALL_FIXES` off) and uses the stock video path; the
      phone-signed 357.5.0-2 APK is installed. Confirm with a camera call.
- [x] **Desktop crash-handler test.** Killing the 80,664 kB crash-handler
      child freed 15,372 kB anonymous, but the client respawned it within two
      minutes. Not a persistent saving without an app patch.
- [x] **Sunbird re-check at 13:40.** The tip moved from `24f4b9d` to
      `a02d2be` (8 commits: `0.4.0`, message-logger #205 merged,
      `phoenix.platform`, runtime-desktop redraws and macOS submenus, a mobile
      update retry). The sigs changes are menu/platform plumbing only; nothing
      touches `crates/sleepy-quiet` or the locators the 2233 loader uses.
      No new open PRs; #211 and #212 remain. See
      [`reference/SUNBIRD_2026-11-28.md`](discord/reference/SUNBIRD_2026-11-28.md).
- [x] **Phone 357.5 installed.** `install-phone.sh` signed the APK on the
      phone with `CN=sleepy` and installed the final 357.5.0-2 build at 14:10.
      The phone reports
      `versionCode=357205`; the native logs show 89 gateway events hooked,
      2 message slots filtered, system font active, Google Sans loaded and
      promo paths blocked.
- [x] **Desktop call-aware pageout.** Package 33 detects `pw-capture`,
      `pw-render` and `video-*` threads. During a call it uses a 4 s
      soft-dirty window and a 300 s cooldown (idle stays 2 s/900 s); the user
      copy is installed atomically. Live call at 12:43: RSS 391,080 kB, PSS
      351,939 kB, anon 164,840 kB, swap 54,948 kB, VRAM 1.12 GB; the package
      32 loader swapped 8.5–28.1 MB per pass with no failures. The 12:57 pass
      swapped another 10,440 kB with 0 failures; at 12:58 anon was 163,492 kB
      and the capture/playback streams were still active. The running client
      keeps package 32 until the next launch.
- [x] **Sunbird re-check at 12:40.** The tip moved from `40f98f5` to
      `24f4b9d` (25 commits). The work is runtime-desktop, themes, the sigs
      index, plugins and arm64/macOS/Windows support; it does not touch
      `crates/sleepy-quiet` or the locators the 2233 loader uses. PRs #74,
      #75, #126 and #127 merged; #211 (Linux arm64) and #212 (Windows async
      message hooks) opened; #210 and #165 updated. #74 is the only
      privacy-relevant candidate; a native port would be a new HTTP body
      rewrite, not a direct port. See
      [`reference/SUNBIRD_2026-11-28.md`](discord/reference/SUNBIRD_2026-11-28.md).
- [x] **Android 357.5 bump built.** Discord 357.5 Alpha (357205) is decoded,
      patched (91 applied, 0 failed; legacy call fixes off) and built. The four split hashes match
      Sunbird's `web/discord.json`. It is signed on the phone with `CN=sleepy`
      and installed; the phone reports `versionCode=357205`. The unsigned,
      build-signed and phone-signed APKs are in `dist/`. See
      [`reference/PHOENIX_3575.md`](discord/reference/PHOENIX_3575.md).
- [x] **Sunbird review for 2026-11-28.** The tip moved from `4b7feb7` to
      `40f98f5`; the thirteen commits are runtime/theme/sigs-index work and the
      new PRs are plugin/mobile/arm64 work. Nothing is native-portable to the
      2233 loader. See
      [`reference/SUNBIRD_2026-11-28.md`](discord/reference/SUNBIRD_2026-11-28.md).
- [x] **Newer desktop build found.** Phoenix `0.1.0.2334` is public and its
      AppImage checksum matches the Sunbird page. Six locators miss on 2334,
      so the shipping loader stays on 2233. See
      [`reference/DESKTOP_PHOENIX_2026-11-28.md`](discord/reference/DESKTOP_PHOENIX_2026-11-28.md).
- [x] **Desktop memory pass shipped.** Package 32 pages the main heap per page
      after clearing the soft-dirty bits. The first automatic pass requested
      50,756 kB and swapped 49,784 kB from two mappings with 0 failures.
      Anonymous memory fell 116,292 → 70,140 kB immediately, then refaulted to
      about 88,808 kB over six minutes (about 26 MiB below the start), with
      the zswap pool at 10.7 MiB. About 18 MiB of the drop refaulted, so the
      sustained physical saving is roughly 16 MiB; PSS was down about 18 MiB
      at the plateau. The 10:52 repeat pass then swapped another 40,792 kB
      with 0 failures; anonymous read 78,924 kB at 10:53, so the state
      oscillates as pages refault. VRAM stayed at 123 MiB for Discord. One
      restart at 10:32:48 with no call active. See
      `discord/reference/DESKTOP_MEMORY_2026-11-28.md`.
- [x] **Overnight report delivered.** The HTML report is at
      `discord/reference/OVERNIGHT_2026-11-27.html`; the Discord webhook
      accepted it as an attachment at 00:02. Claude Artifact publishing was
      unavailable because this session uses an API key, so the HTML was
      attached rather than linked.
- [x] **Sunbird watch closed at 00:01.** Final tip `4b7feb7`; six runtime
      commits plus an EUPL license after `ce1388f`; new PRs #168–#176 are
      theme/docs/runtime. No native-applicable work.
- [x] **Trim pass optimized.** Package 31 reads `/proc/self/smaps` once per
      cycle instead of up to four times, reuses it for the file, library,
      rodata and text filters, and starts a block at every four-character
      permission field. The `---p` guard after an arena used to overwrite the
      arena's counters; the parser fix restores the 29.7 MB candidate. Pageout
      clears `/proc/self/clear_refs`, waits two seconds, logs actual swap
      delta, and remembers a range only after success. The user copy is
      installed; the live client restarted on the earlier package 31 at
      22:30:34. The fixed loader takes effect on the next launch.
- [x] **Sunbird PR #166 reviewed.** Its Spotify tweaks need the JavaScript
      runtime; its locator speedups need the new `crates/sigs` index, which
      this minimal fork does not carry. No native equivalent is included.
- [ ] Observe `pageout: swapped` on the next launch. The first live 31 pass
      logged `pageout: enabled` but found no candidate because the parser
      ignored the `---p` guard and its zeros overwrote the 47 MB arena. A
      faithful scratch harness confirms the fix selects 32,764 kB, swaps
      32,636 kB, keeps the pattern intact and leaves `PAGED_OUT` unchanged on
      a failed call. The live process still has the earlier 31 mapping. This
      host uses zswap, so expect about 10–15 MB sustained after the active
      arena pages refault, not the full 29.8 MB.
- [x] **Desktop memory at the call:** the running loader measured 406–416 MiB
      RSS in the call (184 MiB anonymous, 230 MiB file-backed). The glibc heap
      is 123 MiB with 112 MiB in use, so `malloc_trim` cannot lower it further.
      Package 30 adds `MADV_PAGEOUT` for one cold non-heap arena every five
      minutes; the main `[heap]` stays resident unless `SLEEPY_PAGEOUT_HEAP=1`.
      The user copy is installed atomically; the live process keeps the old
      mapping until the next launch.
- [x] **Sunbird pass:** the tip advanced from `ce1388f` to `4b7feb7` with
      six JavaScript-runtime commits and an EUPL license; none touches the
      native loader. Ported PR #164 (Pending tab friend-request tally) and
      verified `relationship counts` at `0x18ab37c0` (entry/17). PR #159's
      locator pattern is absent from the 2233 binary, so it is not included.
- [x] **Client restart:** systemd started a new client at 22:30:34 after the
      previous process quit; it ran the earlier package 31. The diagnostics
      build is installed for the next launch.
- [x] Install the latest 357.4 build on the phone with Sleepy signing
      (`discord-alpha-357.4-patched-phone-signed.apk`, SHA-256
      `0c86098cee762c8144d7ce8f079c91458efda510a88f6981b9bda28a4e310a7c`,
      installed 21:56).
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
- [x] **Android APK installed with the new switches.** The phone runs the
      21:56 build; the new server-tag, profile-decoration, silent-typing and
      friend-toast switches are present.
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
      `com.discord` on 2026-11-27 21:56 without uninstalling. The app is signed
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
      completed the 21:56 install.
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
      the DM list and profile render after the 21:56 install.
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
- [x] The new Android APK with the server-tag/profile-decoration/
      silent-typing/friend-toast switches is installed (21:56).
- [ ] The Android Sleepy settings entry replaces Phoenix's Early Access page;
      that page is not reachable separately in this minimal build.
- [ ] `tools/build-quiet.sh` now needs `javac` and an Android SDK platform
      `android.jar` to rebuild the helper dex (`phx.Sleepy`). `ANDROID_JAR` or
      `ANDROID_SDK` overrides the search.
- [ ] `verify-stubs.py` does not pass on the 357.5 tree (27/392). The table's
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
| `discord/dist/discord-alpha-357.5-patched-unsigned.apk` | `7f0960d095188bc6aa26c2e97b02c4ccbd1de51774921872213fc77e4b0271c9` |
| `discord/dist/discord-alpha-357.5-patched-aligned-signed.apk` | `ed5f0a25333f3069867789768b1db0d288ea3d0b31aca1f428e65351af00dea9` |
| `discord/dist/discord-alpha-357.5-patched-phone-signed.apk` (installed 14:10) | `ba6877bf22c1ffdf4f6e3832b9d81bfbd8732d5188e5e7d41f73144dbfeb834e` |
| `discord/build/desktop-2334/discord-desktop-2334.AppImage` (Phoenix 0.1.0.2334) | `8c4cb5773e34e8d5c5116d8e821ccc51e6c1978636704f2143600636142b059c` |
| `discord/desktop/arch/discord-phoenix-0.1.0.2233-38-x86_64.pkg.tar.zst` | `aa2be9f7e50e5fc989ee9a3de3c268ba2b3d77b01fdcc2645884bb97555225c9` |
| `discord/desktop/native/libphoenix.so` (pkgrel 38) | `42683d64ecc74282cb96aa322734e325b347c29553d0ba243367fec4d7686793` |
| `discord/desktop/arch/discord-phoenix-0.1.0.2233-37-x86_64.pkg.tar.zst` | `9799f85123571638717fb2c63c704fbc3df3a80a9043e4d87bf9d4ffeedb889c` |
| `discord/desktop/native/libphoenix.so` (pkgrel 37) | `10302ec992ba7938a7a30c7277a73092912fb177ffe78af9d4ca24c91fbf3514` |
| `discord/desktop/arch/discord-phoenix-0.1.0.2233-36-x86_64.pkg.tar.zst` | `b70df6350e2aec4f449fdf7ffc68955b208380d67602d719ba501129728e2205` |
| `discord/desktop/arch/discord-phoenix-0.1.0.2233-35-x86_64.pkg.tar.zst` | `b3dff4d06081d983b286fd1fb55c361b41a1dacc4adec291197429b816457b30` |
| `discord/desktop/arch/discord-phoenix-0.1.0.2233-34-x86_64.pkg.tar.zst` | `2c2bbef21df834af0a41a52439dd05539aa2fdf8e9611bf23da092f347766f59` |
| `discord/desktop/native/libphoenix.so` (pkgrel 34–36) | `6e3f1376287485fcf14ee57a9642921914bf573b386a1cf95399913c526fdfd3` |
| `discord/desktop/arch/discord-phoenix-0.1.0.2233-33-x86_64.pkg.tar.zst` | `049a94373bbbce49dbc44626a4a573fd13ede6587a5d17fd8d97d3ab6aa29bad` |
| `discord/desktop/native/libphoenix.so` (pkgrel 33) | `04d5c866e34515ac7c0c5dd0ce5c8d6113f88a7e50b50e71c1bc71c6cf8f1279` |
| `discord/desktop/arch/discord-phoenix-0.1.0.2233-32-x86_64.pkg.tar.zst` | `7401a01fc47f9bf01909bb249668a4372dde394fb387d4e9ee45081aeee24441` |
| `discord/desktop/native/libphoenix.so` (pkgrel 32) | `4eba1ff7d4af4b6913b07c76b281134b6a46924132794ca98f5284c3d01a794f` |
| `discord/desktop/arch/discord-phoenix-0.1.0.2233-31-x86_64.pkg.tar.zst` | `fa0b81c3fbf55e13b7223af1498773f075b75b014197fba6749704fe90ce5293` |
| `discord/dist/discord-alpha-357.4-patched-phone-signed.apk` (installed 2026-11-27 21:56) | `0c86098cee762c8144d7ce8f079c91458efda510a88f6981b9bda28a4e310a7c` |
| `discord/desktop/layer/libsleepy_hide.so` | `0cc723d38e62b23d1865b6921dc1376a3ca79718dc82b00b157441599b3df2c3` |
| `discord/dist/discord-alpha-357.4-patched-aligned-signed.apk` | `d6ca401a7f017c41faf44201b21e15ce03da699558f48c64f69bf7da8c9794b3` |
| `discord/dist/discord-alpha-357.4-patched-unsigned.apk` | `1a9cf8be11ed370e0723ea90ff93c03936675937409f72324b5960f0e7bb3135` |
| `discord/patches/native/libplg-arm64.so` (unconfigured template) | `a3d10ba6850c3b9e4ed6a246043c50f7d4e311b69f7175bcd236e5e4ecb0441b` |
| Phoenix 2233 AppImage | `73808ee53da2ef0dc984571840bec0ed3311fa9e2ef1236ca01c5cd82f559abe` |

- `cargo test -p quiet`: 18 passed; `cargo clippy -p quiet --no-deps -- -D warnings` clean.
- On the phone: the 21:56 build logs `89 gateway events hooked; 2 message
  slots filtered`, `quiet: system font active` and `quiet: Google Sans
  loaded`. The Sleepy activity shows **Hide server tags**, **Hide profile
  decorations**, **Silent typing** and **Use Google Sans**; the home dump has
  no Quests/Shop/Nitro/Wishlist buttons and the Settings overview has no promo
  rows.
- Desktop: the live package 31 process (started 22:30:34) logs `system font:
  Google Sans Flex`, `relationships: 281 store entries` and `pageout: enabled
  every 300s`. The Not Staff tag is gone with the staff flag off, and the
  server-tag/profile-decoration/notification switches are present.
- `cargo test -p sleepy-quiet`: 26 passed; `cargo clippy -p sleepy-quiet --all-targets -- -D warnings` clean. `sigscan check` reports every locator `ok`, and `desktop-refresh.sh` built and verified package 34. The `call_thread_names_are_recognised` test covers the audio and video thread names.
- `cargo clippy --release -p phoenix-sigs -p sigscan -- -D warnings` clean;
  `sigscan check` on desktop 2233 reports every remaining locator `ok`,
  including `pending counts` (badge entry/17, request count slot/1,
  Home entry/14, Home badge entry/14), `relationship counts` (`0x18ab37c0`,
  entry/17) and `va scaler` (`[eb]` at `0x12d115f8`).
- Desktop in-call measurement on package 29: 406–416 MiB RSS / 382 MiB PSS,
  with 184 MiB anonymous and 230 MiB file-backed. `malloc_trim` sees a 123 MiB
  arena with 112 MiB in use and 9 MiB free, so the remaining anonymous memory
  is live. Package 30 after the 22:22 start measured 382–431 MiB RSS (176–187
  MiB anonymous, 192–250 MiB file-backed; 99–104 MiB heap in use). A text trim
  moved RSS 394 → 308 → 376 MiB in eight seconds, so it is transient; package
  31 reads smaps once per cycle and clears referenced bits so pageout can see
  recent cold pages.
- `verify-stubs.py` on the 357.5 APK reports 27/392 core targets and 5/5
  optional targets, with 365 name mismatches from the Hermes bundle rename.
  The native filters do not use the stub table; this is the same remap gap the
  357.4 tree had (15/392), not a regression.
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
- 357.5 APK: `versionCode=357205`, `versionName=357.5 - Alpha`, arm64-v8a
  only. The three host code sites and five string sites verify byte for byte;
  `PHXPLUG-CONFIG2` is version 2 with build ID
  `6093385856c5d3847fa54d77509d38d61291d840` and anchor `0x687B9D8`;
  `classes4.dex` holds `SleepySettingsActivity`. The patch suite reports
  91 applied, 378 skipped, 0 failed; the legacy media-scope, EGL-stats and
  camera-stats edits are skipped.
- 357.5 on the phone: installed the final 357.5.0-2 build at 14:10 with the
  `CN=sleepy` certificate;
  `versionCode=357205`. `adb logcat -s PhoenixJS` shows `89 gateway events
  hooked`, `2 message slots filtered`, `native UI, host-call and gateway
  filters installed`, `system font active`, `Google Sans loaded`, and
  `/collectibles`/`/promotions` blocked.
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

- Desktop client: the current Phoenix build, installed at `~/.local` as
  `discord-phoenix`, with loader `6f29882d...` and seed `fcebe4ff...` in
  `~/.local/lib/discord-phoenix`. The 2233 package was removed; the old data
  directory is kept as `discord-phoenix-2233`. Logs, app output, voice logs,
  crash files and `perf-run.json` go to `/dev/null`. Checked section branches
  remove the Server Boosts header and row; exact TextBlock labels remain.
  The deprecated duplicate extracted binary was deleted.
- Android APK: `discord/dist/discord-alpha-357.6-patched-unsigned.apk`
  (`0b60f99e...`) for phone signing and the aligned-signed copy
  `discord/dist/discord-alpha-357.6-patched-aligned-signed.apk`
  (`a93636cd...`, `versionCode=357206`), and the installed phone-signed copy
  (`c4656061...`, installed 15:45 over `com.discord`).
- Reports: `discord/reference/PHOENIX_3575.md`,
  `discord/reference/SUNBIRD_2026-11-28.md`,
  `discord/reference/DESKTOP_PHOENIX_2026-11-28.md`,
  `discord/reference/DESKTOP_MEMORY_2026-11-28.md`,
  `discord/reference/DESKTOP_CAMERA_2026-11-28.md`,
  `discord/reference/NATIVE_REWRITE_2026-11-26.html`,
  `discord/reference/SESSION_2026-11-27.html`,
  `discord/reference/SUNBIRD_2026-11-27.md`,
  `discord/reference/DESKTOP_MEMORY_2026-11-27.md`,
  `discord/reference/NOTIFICATIONS_2026-11-28.md`,
  `discord/reference/ANDROID_UI_STABILITY_2026-11-28.md`,
  `discord/reference/ANDROID_BUILD_CACHE_2026-11-28.md`,
  `discord/reference/OVERNIGHT_2026-11-27.html` and
  `discord/reference/GOOGLE_STYLE.md`.
- Loader source: `discord/desktop/native/sleepy-quiet-src/` plus
  `discord/desktop/native/sunbird-quiet.patch` for the sigs, hook and module
  changes.
- Layer source: `discord/desktop/layer-src/`.
