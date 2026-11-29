# Changelog

All notable changes to this build are recorded here.

This file follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and
the [Google developer documentation style guide](https://developers.google.com/style).
Versions are listed newest first. Each version is a signed, installable APK in
`dist/`.

Write entries for the reader, not for the author:

- One line per change. State what changed, not how it was found.
- Put the user-visible effect first. Keep implementation detail in
  `reference/`, and link to it.
- Use `Added`, `Changed`, `Deprecated`, `Removed`, `Fixed`, and `Security`.
  Omit a heading when it has no entries.

## [Unreleased]

### Changed

- **Desktop logs go to `/dev/null`.** The loader creates no log file and formats no record, and sends app log files, voice logs, crash reports and `perf-run.json` to the same place. Set `SLEEPY_LOG_PATH` to a file when debugging.
- **The desktop client runs Phoenix 0.1.0.2334.** The 2233 package and launcher are removed; `discord-phoenix` starts the extracted tree with its own disk-backed login and store. The version literal is kept in one place for the next bump.
- **The Server Boosts section is removed on the current build.** The loader forces the section builder's own no-header and empty-row branches, so the header and row do not draw; the boost goal and exact labels stay hidden.
- **The desktop loader is smaller.** Dependencies build for size and the loader crate at `opt-level = "s"`; the stripped loader is 1.30 MB, 18% smaller, and warm startup stays at 3–4 ms.
- **Desktop startup skips the font lookup after the first start.** The loader caches the system family with a fontconfig stamp and refreshes it when fonts change.
- **The launcher turns on the Performance settings once.** The six switches keep caches and effects small.
- You get faster desktop startup and lower peak memory use on repeat launches. See the [startup benchmark](reference/DESKTOP_PERFORMANCE_2026-11-29.md#repeat-launch-benchmark).
- **The first desktop start after an install is fast.** The launcher ships a validated locator seed, so a clean start took about 7 ms instead of a full scan. See the [startup benchmark](reference/DESKTOP_PERFORMANCE_2026-11-29.md#package-76--devnull-logging-and-2334).

- **The APK is rebased on Discord 357.6 Alpha (357206).** The native sink
  targets the new host build (`14c6c56e…`) and registry anchor; the telemetry,
  blocklist and keychain patches are re-derived for the new dex and host
  library.
- **The Sleepy settings activity has no launcher icon.** It stays reachable
  from Discord's Settings row.
- **The Android build reuses unchanged outputs.** An unchanged tree reuses the
  built and signed APK; a sink-only change replaces `libplg.so` inside the
  existing APK instead of running apktool again. A full rebuild is 26 s, an
  unchanged one 1 s, and a sink-only one 3 s.

### Fixed

- You can hide the desktop composer's gift button on the next launch when you turn on **Composer gift button**.
- **Android scrolling no longer freezes the interface or aborts the app.**
  The UI lock is reentrant, so a nested UI batch cannot deadlock the thread
  against itself, and a native filter failure forwards the frame instead of
  aborting the process. The hidden-node set is capped at 8192 ids.
- **Android video no longer crashes the app with a black screen.**
  `DISCORD_BLANK_VIDEO_VIEWS` (on by default) replaces the video TextureView
  with a plain view, which avoids the Android 17 DP11 HWUI layer-release abort.
  Audio calls, chat and the rest of the client are unaffected; video tiles
  render blank until the ROM or Discord fixes the layer release.
- **Profile decorations and server tags are hidden on Android member lists and
  profiles.** The gateway filter strips the cosmetic fields from READY, guild,
  member-list, presence, voice, relationship and channel events, not only
  messages.
- **The joined voice channel stays in place on desktop.** The loader sets the
  per-guild `channel_hoisting` flag off in READY and the settings update.
- **Server boosts no longer appear in the Android channel list.** The native
  sink matches `channel-list-boost-goal`, `boost-goal`, `boost-row`,
  `boost-banner`, `boost-progress` and `guild-boost`; the Shop and Boost
  Settings rows stay hidden and a channel named `Shop` or `Boost` still
  renders. Guild payloads also report boosted servers as unboosted: the
  premium tier, count and progress bar are zeroed and the boost features are
  removed, so the boost goal has no data to draw.
- **Server Subscriptions is hidden on Android.** The native sink matches the
  `guild.action:role_subscriptions` row (the actual id the client renders),
  the `guild-role-subscriptions*`, `server-subscriptions*`,
  `role-subscriptions*` and `premium_guild_subscriptions*` ids, and the
  `Server Subscriptions` label form, and guild payloads drop the
  `ROLE_SUBSCRIPTIONS_*`, `GUILD_PRODUCTS`, `GUILD_SHOP`, `SERVER_SHOP`,
  `CREATOR_STORE_PAGE` and creator-monetization features, so the entries next
  to Browse Channels are not advertised.
- **The channel-list Server Shop is hidden.** The native sink also matches
  `game-shop-row`, `game-shop-` and the channel-list Shop and Store ids.
- **The Android host filter covers the full tracker list.** The native sink
  and OkHttp interceptor now also block Google Tag Manager, DoubleClick,
  Crashlytics, PayPal conversion and the other analytics hosts.
- **The Android promo matcher follows the Nitro pattern.** `nitro`,
  `premium`, `upsell` and `upgrade` prefixes cover the same default ids as
  the Sunbird plugin.
- **The channel list and other views no longer race UIManager.** Direct
  applyOps batches take the same lock as the invoke path, collapsed promo
  rows stay collapsed across partial updates, and hidden nodes no longer get
  an opacity layer.
- **Video tiles keep Discord's direct renderer.** Forcing the stock
  TextureView path (`DISCORD_STOCK_VIDEO_SURFACE`) wedged the renderer during
  a call: every frame waited out a 4 s `dequeueBuffer` timeout and the app
  raised an input-dispatch ANR. The option is off by default.
- **The Android APK is staged unsigned.** Sign
  `discord-alpha-357.6-patched-unsigned.apk` (`0b60f99e…`) with Sleepy Signer
  before installing it over `com.discord`.

### Removed

- **Desktop reclaim is left to Linux.** The loader no longer forces swap or discards live file mappings, so you avoid periodic refaults from Sleepy's reclaim passes. See the [desktop memory and safety audit](reference/DESKTOP_SAFETY_2026-11-29.md).
- **Windows and macOS host paths are gone from the desktop loader.** The loader is Linux x86_64 only; the Android shadowhook and the offline `sigscan` and `patcher` parsers stay.
- **The unsafe desktop composer id hooks are gone.** The gift switch still works, and ids that arrive through the borrowed `Div::id` hook keep the composer prefixes; only the hook that misread its argument type was removed.
- You get Phoenix's stock hover reaction preview again; the old redirect did not affect the right-click menu. See the [quick-reaction investigation](reference/QUICK_REACTION_2026-11-28.md).
- **Sleepy's in-app message toasts are gone.** Android uses Discord's own
  notifications and notification channel sounds. The Message notifications
  and Friend server notifications switches are removed from Sleepy settings.

### Security

- **Android host calls that the native filter blocks are no longer sent.**
  A dropped `GuestHost.invoke` returns the failed-call result instead of
  reaching the Java module, and the Java interceptor lists the same paths.
- **A search for `track`, `trial` or a tracker host is not dropped.** The
  interceptor matches host rules on the authority and path rules on the
  pathname; the desktop filters do the same.
- **Oversized gateway payloads and response bodies are forwarded unparsed.**
  The Android bridge caps a payload at 16 MiB, and the desktop response path
  checks the cap before it copies anything.

## [Desktop 0.1.0.2233-70] - 2026-11-28

### Fixed

- **A stale locator cache no longer turns off the promo and font hooks.**
  The benchmark keeps its file-image results in a separate cache, the loader
  rejects a file-image cache, and a cached value that fails validation is
  located again instead of disabling that feature for the session.

## [Desktop 0.1.0.2233-69] - 2026-11-28

### Removed

- **Sleepy's custom message toasts are gone.** Notifications use Discord's
  own notification settings and sounds. The **Message notifications** and
  **Friend server notifications** rows are removed.
- **The loader no longer reads relationships or channel types at startup.**
  Those caches existed only for the removed toasts.

## [Desktop 0.1.0.2233-68] - 2026-11-28

### Fixed

- **The Sleepy settings label and the scrollbar fix survive startup.** The
  clean-page pass leaves every page the loader patched, so the rodata pass no
  longer reverts them.
- **Short and inline element ids are read correctly.** The composer and
  `TextBlock` hooks decode the inline, static and heap `SharedString` forms.
- **A settings label is allocated with the layout its drop frees.** Lengths
  that are not a multiple of 8 no longer break the allocator contract.
- **An unprovable response layout skips the response hook.** Requests are
  still filtered; the result buffer is never read with guessed offsets.
- **A corrupted locator cache cannot write arbitrary bytes.** The va-scaler
  patch, staff offsets, access gate, HTTP offsets and gateway registry are
  checked before use.
- **The user log and config never follow an untrusted symlink or fall back to
  `/tmp`.** The launcher passes the tmpfs log path directly; the loader opens
  it with `O_NOFOLLOW`, and missing home variables use the runtime directory.

### Changed

- **Warm starts deserialize cached locators without a deep clone.**
- **Plain messages allocate less.** Messages without a link or promo marker
  skip URL cleanup and the recursive declutter walk.
- **The gateway detour checks UTF-8 only for events a filter reads.** The
  pending queue is one atomic load when empty.
- **The filter store is seeded with one `sqlite3` query.**
- **The channel-type cache holds only direct messages.**
- **Unused loader code and dead patch helpers are removed.** See
  [the audit notes](reference/AUDIT_2026-11-28_PASS2.md).

## [Desktop 0.1.0.2233-66] - 2026-11-28

### Changed

- **Server Boosts and the boost goal no longer appear in the channel list.**
  The gateway reports the guild's boost state as off, the boosts row is
  collapsed, and the goal row takes the same no-goal branch an unboosted
  server uses.
- **The loader reuses locator and scan results across starts.** A warm start
  skips the full-image locates and scans. `SLEEPY_PROFILE=1` logs each
  prepare stage and the RSS delta. See
  [the cache notes](reference/DESKTOP_LOCATOR_CACHE_2026-11-28.md).

### Fixed

- **The Server Boosts row hides on launch.** The row's inline hook now
  displaces a 14-byte prologue; the earlier 8-byte hook was refused by the
  absolute jump.

## [Desktop 0.1.0.2233-57] - 2026-11-28

### Changed

- **The Server Shop next to Browse Channels is hidden.** The gateway removes
  `GUILD_PRODUCTS`, `CREATOR_STORE_PAGE` and the subscription shop features
  from `GUILD_CREATE`, `GUILD_UPDATE` and `READY` payloads when Server shop
  is on, so the row has no feature to render.
- **Server boosts leave the channel list.** The `serverBoost` switch also
  removes `TIERLESS_BOOSTING`, `TIERLESS_BOOSTING_SYSTEM_MESSAGE`,
  `GUILD_BOOSTING` and `GUILD_BOOSTS`. A channel named `Shop` or `Boost`
  still renders.
- **The desktop upsell matcher follows the full Nitro pattern.** `nitro`,
  `premium`, `upsell` and `upgrade` prefixes cover the remaining default
  Nitro/upgrade ids.
- **The desktop blocklist matches the Android and original Sleepy lists.**
  The host filter adds the remaining analytics, crash, survey and payment
  hosts; the API filter adds Spotify tokens, activity statistics, surveys,
  game shop, wishlist, perks, rewards and the missing checkout paths.
- **Only the telemetry vendor hosts are blocked.** The broad
  `vibeyard.tools` rule is narrowed to the errmon and external-reports hosts,
  so login and update hosts stay reachable.
- **The external-reports host is removed from the package binary.** The
  package build points it at an unresolvable host alongside the Sentry and
  errmon endpoints.
- **Queued Sentry envelopes are cleared on every start.** The crash queue is
  telemetry even with the DSN dead, and the crash handler is blocked.
- **Badge science events are off by default.** `allowBadgeTracking` defaults
  to off in the loader; turn it on only if you want game badge progress.
- **The package is `discord-phoenix 0.1.0.2233-57`.** The user copy is
  installed and the restarted client runs loader `dbe5c1a2…`.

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

## [Desktop 0.1.0.2233-50] - 2026-11-28

### Fixed

- **The channel-list Server Shop is hidden.** The row next to Browse Channels
  is a dynamic `game-shop-row`; the `SharedString` `Div::id` hook now applies
  the same promo, shop and boost matchers as the borrowed-id hook.
- **The package is `discord-phoenix 0.1.0.2233-50`.** The user copy is
  installed and the client restarted on it.

## [Desktop 0.1.0.2233-49] - 2026-11-28

### Fixed

- **Channel-list Shop ids are covered.** `channel-list-shop` and
  `channel-list-store` are explicit matches.
- **The package is `discord-phoenix 0.1.0.2233-49`.** The user copy was
  replaced by package 50.

## [Desktop 0.1.0.2233-48] - 2026-11-28

### Fixed

- **Unknown shop and boost surfaces are caught too.** The filter also matches
  underscore ids and any non-channel/non-user id containing `shop` or `boost`,
  so the Chillzone Server Shop no longer needs an exact id. A channel named
  `Shop` or `Boosters` still renders.
- **The package is `discord-phoenix 0.1.0.2233-48`.** The user copy is
  installed and the client restarted on it.

## [Desktop 0.1.0.2233-47] - 2026-11-28

### Changed

- **The Server Shop and channel-list boost rows are hidden.** The filters
  cover `channel-list-boost-goal`, the `boost-goal`/`boost-row` families, the
  exact `Shop`/`Store`/`Boost`/`Boosts` Settings rows and the broader
  `shop-`/`store-` families. A channel named `Shop` or `Boost` still renders.
- **The package is `discord-phoenix 0.1.0.2233-47`.** The user copy is
  installed and the client restarted on it.

## [Desktop 0.1.0.2233-46] - 2026-11-28

### Changed

- **The crash-handler child no longer starts.** The loader blocks only the
  exact `Discord Phoenix Crash Handler` spawn; every media and tool child
  still starts.
- **The hoisting experiment uses its control bucket.** The launcher writes
  `0` instead of `-1`; if the channel still moves, the experiment is not the
  cause.
- **The package is `discord-phoenix 0.1.0.2233-46`.** The user copy is
  installed and the 17:54 restart runs it; the crash-handler child is gone.

## [Desktop 0.1.0.2233-45] - 2026-11-28

### Changed

- **The diagnostic switches are gone.** The launcher no longer sets the
  ignored `CRASH_REPORTS` value, and the loader no longer has the div-id
  logging option. The app-native crash-handler process remains.
- **The package is `discord-phoenix 0.1.0.2233-45`.** The clean launcher is
  installed; the loader install waits for the call to end.

## [Desktop 0.1.0.2233-44] - 2026-11-28

### Changed

- **Menu scrollbars no longer depend on hover.** The loader drops the
  stylesheet's hidden visibility declaration instead of changing it to
  `unset`, so the default scrollbar remains visible; the fallback color stays
  `auto`.
- **The package is `discord-phoenix 0.1.0.2233-44`.** The user copy is
  installed; the running client keeps its old loader until the next start.

## [Desktop 0.1.0.2233-43] - 2026-11-28

### Changed

- **Joining a call leaves the voice channel in place.** The launcher pins the
  `2025-12_voice_channel_hoisting` experiment to Not Eligible before the app
  starts and merges the value with any existing experiment overrides. See
  [`reference/DESKTOP_HOISTING_2026-11-28.md`](reference/DESKTOP_HOISTING_2026-11-28.md).
- **The package is `discord-phoenix 0.1.0.2233-43`.** The user copy is
  installed; the running client keeps its old launcher until the next start.

### Security

- **Settings and login files are owner-only.** The launcher sets `umask 077`
  and fixes `device_prefs.json`, its backup and the login files to `0600`.

## [Desktop 0.1.0.2233-42] - 2026-11-28

### Changed

- **Context-menu scrollbars stay visible.** The loader rewrites the
  mana-html stylesheet's hover-gated `visibility` and transparent fallback to
  a visible default, so the scrollbar no longer hides and shows while the menu
  is open. Set `SLEEPY_NO_SCROLLBAR_PATCH=1` to keep the stock rules.
- **Writable app data moves to tmpfs.** The SQLite store, loader log, crash
  queue and `perf-run.json` are migrated once to `/dev/shm/discord-phoenix-$UID`
  and symlinked, so the message-cache WAL and checkpoints no longer write to
  the disk. The cache is rebuilt after a reboot; the login and device prefs
  stay on disk.
- **The trims stay.** Pageout and the idle clean passes are unchanged; the
  call-mode text/store passes remain opt-in, and the tmpfs store is the new
  target for the store pass.
- **The package is `discord-phoenix 0.1.0.2233-42`.** The user copy is
  installed; the running client keeps its old loader until the next launch.

## [Desktop 0.1.0.2233-41] - 2026-11-28

### Changed

- **The call-mode clean passes are opt-in again.** A live sample dropped
  257 MB of binary text but only about 10 MB stayed reclaimed after ten
  seconds, and the message-cache mapping oscillated by about 8 MB; the churn
  can stutter menus. Set `SLEEPY_TRIM_TEXT_DURING_CALLS=1` or
  `SLEEPY_TRIM_STORE_DURING_CALLS=1` to restore a pass, or
  `SLEEPY_TRIM_DURING_CALLS=1` for all of them.
- **The package is `discord-phoenix 0.1.0.2233-41`.** The user copy is
  installed; the running client keeps its old loader until the next launch.

## [Desktop 0.1.0.2233-40] - 2026-11-28

### Changed

- **The loader returns the message-cache pages during a call.** The database
  mapping is page-cache resident, so the refault costs no disk I/O; set
  `SLEEPY_NO_CALL_STORE_TRIM=1` to skip it.
- **Oversized payloads are no longer parsed.** HTTP responses and gateway
  events over 16 MiB, and message posts over 8 MiB, pass through untouched.
- **An opt-in H.265 receive switch can stop the camera keyframe stalls.**
  Set `excludeH265` to true and restart; this makes senders negotiate H.264
  and costs quality and bandwidth. It is off by default.
- **The loader no longer carries the unused libcurl fetch module.** This
  removes a dead `dlopen` path and a little code.

### Security

- **Local analytics writes are blocked.** The launcher deletes the analytics
  rows and the two tracking hashes on every start and installs SQLite
  triggers that ignore new ones.
- **The errmon client credential is scrubbed at package build.** The
  credential next to the dead endpoint is replaced with same-length filler.
- **Settings and logs are owner-only.** `quiet.json` and `quiet.log` are
  `0600`, and the launcher tightens an existing file at start.

### Fixed

- **The package is `discord-phoenix 0.1.0.2233-40`.** The user copy is
  installed; the running client keeps its old loader until the next launch.
  The `/opt` tree is only updated by reinstalling the package.

## [Desktop 0.1.0.2233-39] - 2026-11-28

### Changed

- **The loader returns the client binary's clean pages during a call.** The
  executable and read-only pages of the running binary are dropped every two
  minutes; the page cache keeps the file pages, so a refault does not touch
  the disk. Fonts, the message cache and the graphics libraries stay. Set
  `SLEEPY_NO_CALL_TEXT_TRIM=1` to skip the pass.
- **The loader no longer writes account and author ids to its log.** The
  toast and account lines moved to debug and carry no ids.

### Fixed

- **A badge hook tolerates a missing id.** The pending-count detour checks the
  pointer before reading the id, so a null id is passed through unchanged.
- **The package is `discord-phoenix 0.1.0.2233-39`.** The user copy is
  installed; the running client keeps its old loader until the next launch.

## [Desktop 0.1.0.2233-38] - 2026-11-28

### Changed

- **The loader discards the per-app log files.** Opens under
  `discord-phoenix/logs/` are redirected to `/dev/null`, so the media
  engine's debug `libdiscord.log` and `discord-desktop.log` cannot fill the
  disk; the journal keeps errors and the voice-jitter warnings.
- **The package is `discord-phoenix 0.1.0.2233-38`.** The user copy is
  installed; the loader is `42683d64…` and the running client keeps its old
  loader until the next launch.

## [Desktop 0.1.0.2233-37] - 2026-11-28

### Changed

- **The errmon error-telemetry endpoint is disabled.** The binary patch points
  `phoenix-errmon.vibeyard.tools` at an unresolvable host and NoTrack drops
  every `vibeyard.tools` URL.
- **The local analytics queue is purged on every start.** The analytics table
  and the two tracking hashes are removed when no instance is running.
- **Badge tracking is off.** `notrack.allowBadgeTracking` is false, so every
  `/science` event is cleared before the request is replaced; turn it back on
  for game badge progress.
- **App logging is errors only, plus voice jitter.** The launcher's
  `RUST_LOG` default is `error` with `video_jitter=warn`; the decoder, video,
  DAVE and voice spam stay off.
- **The package is `discord-phoenix 0.1.0.2233-37`.** The user copy is
  installed; the loader is `10302ec9…` and the running client keeps its old
  loader until the next launch.

## [Desktop 0.1.0.2233-36] - 2026-11-28

### Changed

- **The launcher enables the built-in Performance mode on first start.** It
  sets small image caches, freeze animated images, plain display names, flat
  effects, calm loops and no prefetch; change them in DevTools or remove
  `desktop.performance` to opt out.
- **Old crash envelopes are pruned on every start.** The newest two stay; the
  queue held 64 MB of pre-patch process-memory dumps.
- **Voice-jitter warnings stay at warn.** Camera keyframe freezes remain
  visible in the journal; they are a few lines per call.
- **The package is `discord-phoenix 0.1.0.2233-36`.** The user copy is
  installed; the running client keeps package 35 until its next launch.

## [Desktop 0.1.0.2233-35] - 2026-11-28

### Changed

- **The H.265 decoder's per-frame warnings are filtered.** The launcher also
  silences the `cros_codecs` reference-list warnings and the large
  `libdiscord_voice` diagnostics; during a call the first wrote about 3 MB to
  the journal every two minutes. Override `RUST_LOG` to debug with the full
  output.
- **The package is `discord-phoenix 0.1.0.2233-35`.** The user copy is
  installed; the running client keeps its old launcher until the next launch.

## [Desktop 0.1.0.2233-34] - 2026-11-28

### Changed

- **Discord's verbose voice/video diagnostics are filtered.** The launcher sets
  `RUST_LOG` to keep warnings and errors but silence the per-frame video,
  frame, Go Live, DAVE and jitter logs that filled the per-app log files and
  the journal.
- **The loader log is quieter.** Per-request `/users/@me` paths and per-pass
  trim counters moved to the debug level; the on-disk log no longer records
  user or channel ids.
- **Clean code, font and cache pages are not dropped during calls.** The trim
  thread skips the file, library, rodata and text passes while a call is
  active, so the video and UI threads do not fault on dropped pages; the heap
  pageout continues. `SLEEPY_TRIM_DURING_CALLS=1` restores the old behavior.
- **The package is `discord-phoenix 0.1.0.2233-34`.** The user copy is
  installed; the running client keeps package 33 until its next launch.

## [Desktop 0.1.0.2233-33] - 2026-11-28

### Changed

- **The pageout pass adapts while a call is active.** It detects Phoenix's
  audio and video threads; during a call it uses a four-second soft-dirty
  window and a 300 s cooldown, so cold heap pages are returned more often
  while voice and video buffers stay resident.
- **Idle behavior is unchanged.** Outside a call the pass still waits two
  seconds and cools a mapping for 900 s;
  `SLEEPY_PAGEOUT_CALL_COOLDOWN_SECONDS` and
  `SLEEPY_PAGEOUT_CALL_WINDOW_MS` override the call defaults.
- **The package is `discord-phoenix 0.1.0.2233-33`.** The user copy is
  installed atomically; a running client keeps package 32 until its next
  launch.

## [Desktop 0.1.0.2233-32] - 2026-11-28

### Changed

- **The trim pass pages the main heap one page at a time.** It clears the
  soft-dirty bits, waits two seconds and skips every page written in that
  window, so voice and animation buffers stay resident.
- **A paged mapping cools down for 15 minutes.**
  `SLEEPY_PAGEOUT_COOLDOWN_SECONDS` changes the delay; `SLEEPY_NO_PAGEOUT`
  still disables the pass.
- **The launcher includes the main heap.** `SLEEPY_PAGEOUT_HEAP=1` is set in
  `discord-phoenix.sh`; remove it to keep the arena-only behavior.
- **Anonymous memory falls by about 46 MiB on the first pass, then settles
  about 26 MiB lower.** About 18 MiB refaults over the next six minutes; the
  zswap pool holds about 11 MiB, so the sustained physical saving is roughly
  16 MiB and PSS is about 18 MiB lower. A repeat pass at 10:52 swapped
  another 40.8 MB with 0 failures, so the heap stays lower as pages refault.
  VRAM is unchanged at 123 MiB for Discord.
- **The client restarted once at 10:32:48 with no call active.** The running
  process and the menu entry use the new user copy.
- **The package is `discord-phoenix 0.1.0.2233-32`.** The system package
  remains 29; the user copy is what runs.

See [`reference/DESKTOP_MEMORY_2026-11-28.md`](reference/DESKTOP_MEMORY_2026-11-28.md)
for the measurements.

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

See [`reference/PHOENIX_3575.md`](reference/PHOENIX_3575.md) for the offsets
and verification.

## [Desktop 0.1.0.2233-31] - 2026-11-27

### Changed

- **The trim pass reads `/proc/self/smaps` once per cycle.** The file,
  library, rodata and text filters reuse one snapshot instead of walking the
  page tables up to four times.
- **Pageout no longer misses guarded arenas.** Every four-character
  permission field starts a mapping, including the `---p` guard after an
  arena; previously the guard's zero counters overwrote the arena and the pass
  selected nothing.
- **Pageout judges recent activity.** Before each pass, the loader clears the
  kernel's referenced bits and waits two seconds, so a page touched once at
  startup no longer keeps an otherwise cold mapping resident.
- **Pageout reports what it did.** The log records the actual swap delta,
  requested bytes, candidate count and `madvise` failures; a failed range is
  retried instead of being remembered as paged.
- **The package is `discord-phoenix 0.1.0.2233-31`.**

## [Desktop 0.1.0.2233-30] - 2026-11-27

### Added

- **Cold allocator pages move to swap.** The trim thread pages out one cold
  non-heap arena every five minutes; `SLEEPY_PAGEOUT_HEAP=1` includes the main
  heap, and `SLEEPY_NO_PAGEOUT=1` disables the pass.
- **The Friends page Pending tab can clear its count.** The relationship tally
  is hooked, so **Hide friend requests** also hides the count on the Pending
  tab while the tab stays visible.

### Changed

- **The package is `discord-phoenix 0.1.0.2233-30`.**

## [Desktop 0.1.0.2233-29] - 2026-11-27

### Added

- **Server tags and profile decorations have switches.** The Sleepy tab can
  hide server/clan tags, avatar decorations, nameplates, effects and frames.
- **Friend notifications are seeded from Discord's store.** The loader reads
  the local relationship and self records once at startup, so friend-server
  toasts and own-message suppression work before READY reaches the hook.
- **Message notification switches.** The tab exposes direct and friend-server
  notification toggles.

### Fixed

- **Friend messages are no longer suppressed as own messages.** Only a known
  self author with a nonce is dropped.
- **The Not Staff tag is off by default.** It comes from Discord's staff flag;
  enabling **Experiments page** draws it again.
- **The package is `discord-phoenix 0.1.0.2233-29`.**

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

## [Desktop 0.1.0.2233-23] - 2026-11-27

### Added

- **The Not Staff tag is hidden.** The loader removes the
  `dm-header-staff-tag`/`staff-tag` divs and matches `@Not Staff` in the
  TextBlock hook.
- **The promo buttons are covered again.** Wishlist, Nitro, quest and shop
  nav/tab ids and the widened marketing families leave layout.

### Fixed

- **Friend-server notifications work.** Relationship and channel responses
  are matched without their query string, so the friend set is populated and
  friend messages can toast.
- **The unsafe surface is smaller.** The unused session/header capture and its
  raw `HeaderMap` reads are gone; the settings callback vtable and
  `SharedString` allocation now match Rust’s drop layout; gateway slots are
  verified before they are swapped.

### Changed

- **The packaged source and reproduction patch are current.**
- **The package is `discord-phoenix 0.1.0.2233-23`.**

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

## [Desktop 0.1.0.2233-20] - 2026-11-27

### Added

- **System font.** The loader writes the desktop's default family into every
  hooked GPUI text style. `fc-match` picks the family, `SLEEPY_SYSTEM_FONT`
  overrides it, and the Sleepy tab has a switch.
- **More promos and upsells leave layout.** Nitro homes, premium and trial
  cards, gift promos, profile CTAs, storefronts, and Orb and wishlist families
  join the existing row and boost/shop hides.
- **Promotion responses are emptied further.** Trial, outbound-promotion and
  virtual-currency paths and fields join the existing promo filters.

### Changed

- **Server boosts and the Guild Shop have their own switches.** Turning either
  off restores that family without touching the other promos.
- **The render hooks no longer take the config lock per element.** A watcher
  publishes the hot flags once a second, and declutter walks each object once.
- **The package is `discord-phoenix 0.1.0.2233-20`.**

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

## [Desktop 0.1.0.2233-18] - 2026-11-27

### Added

- **Hide pending request counts.** The native loader hooks the DM badges, the
  Friends-row count and the Home badge, so friend and message request counts
  stay hidden while the requests remain listed. Two switches are in the Sleepy
  tab.
- **Server boosts and the Guild Shop are hidden.** The boost tab, boost rows
  and marketing page, and the shop tab, hero, product rows and checkout leave
  layout. Two switches are in the Sleepy tab.
- **Clip pipeline fix.** The loader skips the `vapostproc` lookup that freezes
  clips on Mesa radeonsi.

### Changed

- **The gateway hot path allocates less.** Presence, voice-state and
  member-list payloads without a cosmetic field skip JSON parsing, and a
  message no longer gets cloned three times before it is stored.
- **The trim cycle is split.** Heap and file mappings are returned every
  minute and the client's text every two minutes; `SLEEPY_HEAP_TRIM_SECONDS`
  and `SLEEPY_TEXT_TRIM_SECONDS` tune both, and the `SLEEPY_NO_*_TRIM`
  switches disable the heap, file, text and graphics-library passes
  separately. Large graphics libraries and the game-detection cache join the
  clean-page pass.

### Fixed

- **Locators no longer accept calls into the middle of a function.** This is
  upstream 8f71296; it keeps the GPUI settings locator on build 2233.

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

## [Desktop 0.1.0.2233-17] - 2026-11-27

### Added

- **Gift button removed from the DM composer.** The native loader rewrites the
  button's branch at launch. Set `declutter.composerButtons` to `false` to
  restore it; the setting is read at launch.

### Changed

- **Desktop idle memory is lower.** The loader drops clean message-cache and
  font page mappings on each trim, the launcher fixes malloc's mmap and trim
  thresholds, and unhandled gateway events skip JSON parsing. Signed-in PSS
  after a trim is about 300 MiB, down from 443 MiB.
- **The desktop trim cycle runs every two minutes** instead of five, so pages
  faulted in by rendering are returned sooner.
- **Channel GET responses pass through the declutter filters,** so cached
  recipient cosmetics are stripped like the gateway payloads.
- **The desktop package is `discord-phoenix 0.1.0.2233-17`.**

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
- **Desktop GPUI row removal.** The loader sets `display: none` on the DM
  Nitro, Shop, Quests and Family Center row Divs, so the rows leave GPUI
  layout with no blank space. A scoped native Vulkan paint layer is packaged as
  an optional fallback and is off by default.
- **Native Sleepy settings tab.** User Settings page 24 opens a native page of
  Mana switches; each switch writes its key to `quiet.json` and the filters
  reload it. The separate staff flag control is removed; an Experiments switch sets the
  flag only for Discord's Experiments page. The declutter filters strip staff
  badge data; while Experiments is on, Discord still draws a NOT STAFF pill on
  DM recipients. No webview or JavaScript runtime is added.
- **Phone-signed 357.4 install.** The local Sleepy 3.15.9 build keeps
  `SignActivity`; it signed the APK with the phone key and installed over
  `com.discord` without uninstalling.
- **Native desktop hooks.** The desktop package uses the no-QuickJS loader,
  drops promo and telemetry endpoints at the transport, and pages scanned
  binary pages back out after hook discovery.
- **Desktop login file store.** The launcher passes Discord's `--secrets file`
  flag, so the token is saved in a 0600 `secrets.json` instead of being kept in
  memory when the secret service does not answer.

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
  quality bypass remains, keeping the desktop loader slim.
- **NoReplyMention, NoProfileThemes and DeArrow.** These are disabled in the
  supplied backup, so their filters, settings and JS files are gone.
- **QuickJS from the Android APK.** There is no `libplg.js.so`, no bundled JS
  plugin bundle and no JavaScript plugin pages. Quiet Phoenix's promo hiding and
  endpoint blocking are native; its message-level JS plugins are not included.
- **QuickJS from the desktop package.** The 11 JS plugins are native.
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
- **Desktop login no longer falls back to memory-only secrets.** The secrets
  file store survives restarts without gnome-keyring or kwallet.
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

- **Desktop Phoenix gets Declutter, NoTrack and the rest of the enabled
  Equicord set.** `discord-phoenix 0.1.0.2208-2` adds Declutter, NoTrack,
  silenced-user filtering, sticker blocking, message toasts and voice-join
  messages to ClearURLs, FakeNitro, SilentTyping, the embed fixer and the
  profile-cosmetic filter. See
  [`reference/EQUICORD_PORT_2026-11-26.md`](reference/EQUICORD_PORT_2026-11-26.md).
- **Desktop NoTrack filters the science, analytics, metrics, track and
  telemetry paths and keeps the badge and broadcaster-stream events.** The
  package also points the embedded Sentry DSN at an unresolvable host, removes
  the standalone crash handler, and clears queued Sentry envelopes and local
  analytics rows once per package version.
- **Desktop Declutter strips the data behind decorations, clan tags, boosts,
  quests, Orbs and promotions.** It cannot hide buttons and rows that exist
  only in the native view tree, because the 2208 desktop runtime does not
  expose UI hiding to plugins. The Nitro, Shop and Quests rows in the DM
  sidebar remain; hiding them needs a runtime hook.

### Changed

- **The desktop package ships 11 plugins, down from 18.** The ten plugins
  disabled in Phoenix Desktop settings are removed. The launcher deletes the
  old seeded files from the per-user plugin directory on first start.
- **Phoenix Toolkit is 1.1.0 and the phone build removes the Equicord-plugin
  mirrors that were disabled in the backup.** Spoiler mode, social embed fixes
  and dashless channel names remain.
- **The rebuilt APK is ready for on-device signing.**
  `dist/discord-alpha-357.3-patched-aligned-signed.apk` is the aligned input
  for Sleepy Signer; the unsigned copy is also in `dist/`. The previous
  `phone-signed` APK is archived as
  `dist/archive/discord-alpha-357.3-patched-phone-signed-2.1.0-superseded.apk`.

### Removed

- **Desktop plugins removed:** global-badges, message-latency, message-logger,
  reviewdb, spoiler-mode, taptap, text-replace, toolkit-desktop, translate and
  view-raw.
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
  voice-join messages. See
  [`reference/EQUICORD_PORT_2026-11-26.md`](reference/EQUICORD_PORT_2026-11-26.md).
- **Phoenix Toolkit 1.0.0 adds the portable Valenced, Revenge and desktop plugin-set
  features.** It covers PronounDB pronouns, read-only ReviewDB ratings,
  community badges, deleted-message logging with edit history, spoiler mode, text replacement,
  social embed fixes, DeArrow titles, translation, raw-message view, dashless
  channel names, blocked-message hiding and send-latency timing.
- **Quiet Phoenix hides extra composer and call buttons.** One switch removes
  the Gift and Apps buttons, a separate switch (off by default) removes the
  voice-message button, and another removes the start-call and video-call
  buttons.
- **FakeNitro reports Nitro tier 2 to this device.** Phoenix offers the Nitro
  client controls; Discord can still reject the entitlement.
- **The phone-signed build updates the existing app in place.** Sleepy's
  on-device AndroidKeyStore key signs it, so `com.discord` keeps its app data.
- **The desktop build is a pacman package.** `discord-phoenix` installs the
  client, the desktop runtime and 18 plugins; no AppImage is kept. It is pinned
  to build 2208 because the newest public build, 2233, crashes in the desktop
  runtime. See
  [`reference/DESKTOP_PHOENIX_2026-11-26.md`](reference/DESKTOP_PHOENIX_2026-11-26.md).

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
  these; updates between our builds install in place.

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
  [`reference/EXPERIMENTS_3541.md`](reference/EXPERIMENTS_3541.md).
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
  [`reference/TELEMETRY_3541.md`](reference/TELEMETRY_3541.md).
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
  [`reference/WISHLIST_3495.md`](reference/WISHLIST_3495.md).
- **The wishlist suggestions grid was matched to the wrong function** — a data
  hook rather than the grid itself. Stubbing it would have handed its callers
  `null` where they expect a subscription result.
- **Turning the camera on could drop the call.** The media engine was still
  built on a job that cancels all 64 of its methods the first time any one of
  them fails, so a camera that failed to start left the call unable to recover.
  The fix for this stopped applying during the 349.5 update and reported a skip
  instead of failing. See
  [`reference/MEDIA_SCOPE_REGRESSION.md`](reference/MEDIA_SCOPE_REGRESSION.md).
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

- `tools/remap_hermes.py`, `tools/verify-stubs.py`, `tools/telemetry-audit.py`,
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
  launch. Recorded in `reference/HBC_BODY_EDIT_HAZARD.md`.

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
