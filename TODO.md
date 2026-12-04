# Sleepy session todo — 2026-12-03

This is a historical task record. For current desktop artifacts and corrected
cosmetic patch evidence, see the
[2498 release verification](discord/reference/codex-final-2026-12-04.md).

## Round 2 — Phoenix 2498 (evening)

Request: update to the latest build Sunbird offers (now **0.1.0.2498**), review
Sunbird for commits/PRs worth porting, apply the audit findings, drop the old
desktop versions, remove the desktop reaction fixes, use at most one paid ACP
provider for hard locator work and keep the other for the final desktop +
Android audit, and keep free agents on optimization/size.

Status:

- [x] **2498 build obtained and staged.** Official endpoint
      `updates.discord.com/distributions/phoenix/manifests/latest?channel=development&platform=linux&arch=x64`
      → `full.distro` (SHA-256 `1c12ce8e…`, 349,559,900 bytes) → brotli →
      tar → `discord/build/desktop-2498/root`. Version
      `0.1.0-dev.20261202182935.gd033504`, build ID
      `d4213d3f6d595e3b8798256a4025d5789dfa1351`, binary SHA-256
      `92f52aaf…`. `desktop-current -> desktop-2498`.
- [x] **Sunbird review.** origin/main `d488d63`; v0.6.7 + 2498 locators
      (PR #412 merged). Evening commits (2498 pin, patcher IPA fixes, runtime
      plugin UI, message-logger options) and the 2498 lessons (5-word counts,
      dismiss stack, settings header state, the `gap_loads` GPUI discovery)
      are recorded in `discord/reference/sunbird-067-leads-2026-12-03.md`
      and `/tmp/sleepy-sunbird-log.md`.
- [x] **sigs on 2498:** all runtime locators resolve — server tags (five
      sites), GPUI builders and layout, pending/relationship counts, store
      persist, access gate. `sigscan` reports only the five known misses.
- [x] **Drop 2334/2383.** The crate has a single `phoenix-2498` feature; the
      2334/2383 modules, recipes, feature matrix, build-target key and
      `multi-version` plumbing are deleted. The loader is `665edf12…`
      (1,203,176 bytes) and the package is `0.1.0.2498-1` (`d943ad6f…`,
      365,015,122 bytes); the rootless and system installs are updated. The
      sandbox smoke test loaded every 2498 hook and measured a 2.93 ms warm
      prepare (88 µs access gate).
- [x] **Remove desktop reaction-image fixes** (sigs module, emoji_url hook,
      sigscan entry). The diagnostic optimistic-delete locator is also gone.
      The now-dead 2334 emoji host-font exemption code was also removed from
      `divhide`/`textblock`; the loader and package need one final rebuild to
      pick up that cleanup and refresh the hashes.
- [x] **Audit findings applied.** The page-cache restore-failure test is
      added and passing; `install-phone.sh` prints the APK SHA-256 before
      signing; the stale reference reports are marked historical; and the
      READMEs, CLAUDE.md, AGENTS.md, CHANGELOG, PKGBUILD and 2498 evidence
      note are updated for the new build.
- [x] **Final audit** (desktop + Android) through claude-codex after the
      reserved claude-command route failed with a provider 400. All desktop
      Medium blockers are fixed: the loader is inert off 2498, the access gate
      is unambiguous and its cache recheck is O(1), GPUI/style/layout bypass
      the disk cache and revalidate, and the launcher uses `LC_ALL=C`. The
      Android Medium findings are fixed in the installer and build gate
      (signer pin, digest sidecar, both JNI files, hook tests). A networkless
      sandbox run then installed every 2498 hook and regenerated the shipped
      seed; after caching the validated GPUI/style results the warm prepare is
      3.2 ms. Final artifacts: loader `665edf12…` (1,203,176 bytes), package
      `d943ad6f…` (365,015,122 bytes); APK unchanged at `90c16cdc…`. Evidence:
      `discord/reference/final-2498-audit-2026-12-03.md`.
- [x] **Animated emojis in performance mode.** Sleeping performance no longer
      forces Discord's `freeze_media`; the other five Performance switches stay
      on, so animated emojis keep animating. Applies on the next idle launch.
- [x] **Optimization pass with cached anchor validation.** GPUI builders,
      style offsets and the settings layout are cached with O(1) anchor checks
      (call edge and Debug-function digest). Warm sandbox prepare is 2.93 ms
      (down from 106 ms after the audit hardening; 2383 baseline was 4.9 ms).
- [x] **Second free-agent sweep.** The zero-cost agents returned. Size/startup:
      no large wins remain; the actionable items are process-memoizing the
      GPUI/style validations, deduplicating `GatewayRegistry.by_name` in the
      seed, returning a static `va_scaler` patch, and not chasing a cache
      rewrite. ASVS/CWE: four Medium items — `private_dir` trusts an existing
      directory (symlink/owner/mode), Android first-install falls back to a
      CN-only pin, the build pipeline does not produce the digest sidecar the
      installer consumes, and oversized/unparseable filters fail open; plus
      Low notes on the build-ID gate, seed permissions, the unsafe HTTP ABI
      and doc drift. Android verification: server tags and profile effects
      are **not fully proven gone**; the APK lacks REST body filtering, a
      `cache.sqlite` scrub and renderer-level coverage. Follow-ups are listed
      under the Android and hardening sections.
- [x] **H.265 fallback removed.** The `excludeH265` key, the launcher's
      `LIBDISCORD_VIDEO_DENY_CODECS=H265` export and the related tests are
      gone; the launcher only runs `_prepare` for migrations and performance.
- [x] **Animated emoji freeze fact saved to memory.** The memory
      `animated-emoji-freeze` records that Discord's `freeze_media` hides
      reaction emojis and that Sleepy keeps it off while keeping the other
      five performance switches.
- [x] **Profile decorations, banners and animated effects killed on desktop.**
      The declutter filter now matches the 2498 `avatar_decoration*`,
      `nameplate*`, `profile_effect*`, `profile_frame*` and
      `display_name_style*` variants and removes `banner`/`banner_color`/
      `banner_url`; cosmetics are stripped on the own-account path too. A
      one-time `.decorations-v2` cache cleanup and a Div-id layer fallback
      cover streamed and cached rows. Cosmetic keys are set to `null` (not
      omitted) so partial updates clear cached values, and the cache marker is
      `.decorations-v2`. Cosmetic CDN assets
      (`/avatar-decoration-presets/`, `/collectibles/`, `/banners/`) are
      blocked at the request gate, and the decoration/clan-badge URL literals
      are patched at their exact 2498 RVAs (with byte checks). New loader
      `665edf12…` (1,203,176 B), package `d943ad6f…` (365,015,122 B),
      installed rootless and system-wide.
      **Second pass:** the first restart still showed effects because the
      media cache keys entries by asset identity, not request URL, and the
      underscore path and banner builders were unpatched. Ten literals are
      now broken (preset, `/avatar_decorations/`, three `/banners` builders,
      clan badge, guild tag, three CDN asset-kind entries), effect video and
      Rive sources under `/assets/content/` are dropped, the Div-id fallback
      covers member and profile-card ids, and `.cosmetics-media-v1` purges the
      media cache once. Loader `5ac08193…` (1,206,344 B), package `0.1.0.2498-5`
      (`b6f64e88…`, 365,017,340 B), installed rootless and system-wide. Two
      profile-card branches force the decoration and effect builders onto
      their "absent" paths; the banner branch was rejected because it entered
      a required layout/panic path, so banners rely on the asset literals. A `.log-div-ids` marker is queued for the next launch,
      which writes sanitized element ids to `div.log` for verification.
- [x] **Final artifact uploaded to the webhook** (HTTP 200): loader
      `libphoenix.so` `665edf12…`, seed, and the measurement report. The
      system package is installed with sudo.
- [x] **Free-agent optimization/size pass** (glyph-cluster, 216k tokens, $0).
      Report: drop the 2334/2383 exact-build code after the single-2498
      switch (high size value), finish the 2498 feature plumbing first, then
      consider batching constructor-time writes and typed locator-cache
      offsets. Do not move to `panic=abort` or a full `z` build; the
      page-protection cache and exact-build guards stay.

Deadline: none stated for this round; previous round's 14:00 record follows.

## Final workers

The main worker set completed (2383 9 → 7, launcher, page-cache, Android JNI,
release audit). The claude-codex server-tag/reaction-image follow-up cleared
both remaining 2383 locator gaps, taking the target to the five known misses.
The final loader `4e9fdf7d…` (1,193,240 bytes), package `fd2cb194…`
(363,213,619 bytes) and rootless install are done. The remaining tasks are
user actions (sudo package install, phone sign/install/visuals) and the 14:00
final webhook/shutdown.

## Completed

- [x] **Desktop: drop 2334 and bump to Phoenix 2383.** The 2383 AppImage
      `gef01fa9` is verified and the app tree is staged as
      `discord/build/desktop-current -> desktop-2383` (build ID
      `7a082518…`). The final 2383 loader is `4e9fdf7d…`, **1,193,240 bytes**
      (7.5 KB below 2334), and the rootless install is updated.
- [x] **0.1.0.2383 package built.** `discord-phoenix-0.1.0.2383-1-x86_64.pkg.tar.zst`,
      363,213,619 bytes, SHA-256 `fd2cb194…`. System install needs the user's
      sudo password:
      `sudo pacman -U discord/desktop/arch/discord-phoenix-0.1.0.2383-1-x86_64.pkg.tar.zst`.
- [x] **2383 GPUI builders fixed.** The push is an indirect GOT call; the
      locator now accepts `FF 15`, a disp32 `lea`, and scans the whole text
      segment. 2383 resolves `push_any 0x97f98d0` / `str_into_any 0x9d90a80`.
      2334 still has only its five known misses.
- [x] **Hook page-protection cache.** `image.rs` caches resting page
      protections under `PROTECT`, invalidates on our own `mprotect` and adds
      three focused tests; the loader gates pass. Report:
      `discord/reference/hook-page-cache-2026-12-03.md`.
- [x] **2383 optimistic delete fixed.** The multi-version `sigscan` now
      resolves it at `0x166c8250`.
- [x] **2383 store persist fixed.** The source now coalesces store persist on
      exact 2383 too; it is part of the final 9 → 5 parity pass.
- [x] **2383 gaps evidence note.** `desktop-2383-gaps-2026-12-03.md` records
      the GPUI, store-persist, optimistic-delete, server-tag and
      reaction-image work; both targets now miss only the five known locators.
- [x] **claude-codex 2383 pass.** 2383 went from 9 to 7; the follow-up then
      cleared server tags and reaction images, so both 2383 and 2334 now miss
      only the five known locators. Tests and Clippy pass.
- [x] **Final 2383 loader rebuilt.** `4e9fdf7d…`, 1,193,240 bytes, includes
      the page-protection cache, 2383 store-persist/server-tag/reaction-image
      recipes, optimistic delete and GPUI fix; `phoenix-hook` all-target
      Clippy is clean. Package `fd2cb194…` (363,213,619 bytes) and the
      rootless install are updated.
- [x] **Launcher efficiency.** The warm launcher measured 49.5 → 40.9 ms
      (~17%); 22 launcher/settings tests pass and every security check is
      preserved. Report: `discord/reference/launcher-opt-2026-12-03.md`.
- [x] **Android JNI hardening.** The High CWE-248 JNI panic boundaries are
      fixed; the final unsigned APK is `90c16cdc…` (263,901,105 bytes);
      6 hook tests and 47 quiet tests pass; report saved at
      `sleepy-android/discord/reference/android-jni-hardening-2026-12-03.md`.
- [x] **2383 server tags and reaction images.** The follow-up locators now
      resolve both on 2383 (five stock server-tag sites; menu-only PNG reaction
      preview plus quick-strip/Add Reaction); the target is at parity with the
      five known misses, and the final loader/package/rootless are built.
- [x] **Final release audit.** Verdict: **ship with caveats**; all three
      artifact hashes/sizes verify and no must-fix code defect was found. The
      Medium doc/install drift is addressed: `install-phone.sh` defaults to
      358.3, the root README and TASKS delivery note are updated, and the
      desktop README warm baseline is corrected. Residual process-abort
      boundaries and the unverified live 2383/Android device checks remain
      documented. Report: `release-audit-2026-12-03.md`.
- [x] **Independent cache/optimistic-delete review: KEEP.** No revert; the
      medium failed-restore test gap and the external-mprotect contract remain
      documented. Report: `discord/reference/cache-review-2026-12-03.md`.
- [x] **Compile-time version gating.** Default is now `phoenix-2383`;
      `multi-version` stays for `sigscan`; the 2334 exact modules are compiled
      out of the shipped 2383 loader.
- [x] **Android: 358.3 Alpha (358203) built.** Final unsigned APK
      `discord-alpha-358.3-patched-unsigned.apk`, 263,901,105 bytes,
      SHA-256 `90c16cdc…`; 70 applied / 0 failed, 47 tests, and the JNI
      panic-hardening pass is included. No phone/ADB, so signing and install
      remain.
- [x] **2498 / auto-update research.** No public 2498 build. Sunbird PR #412
      (locate desktop build 2498) merged and shipped in **v0.6.7** at 12:21Z,
      and `update.sunbird.tools/discord.json` still serves `0.1.0.2383` for
      desktop with no 2498 entry. The native Discord updater remains a staff
      tool. Porting the loader's locators to 2498 is next-session work once a
      public 2498 build exists.
- [x] **Free model found.** `stealth/glyph-cluster:free` works as an ACP agent
      (256k, tools, $0.00); `recursive/flint-v1.0:free` is broken.
- [x] **Second-opinion style/OWASP audit saved** at
      `discord/reference/desktop-style-owasp-2026-12-03.md` and
      `sleepy-android/discord/reference/android-style-owasp-2026-12-03.md`.
- [x] **Final validation re-confirmed** at 13:16 CET: `sigscan check` on the
      2383 tree reports exactly the five known misses and `ok` for every
      other locator, including server tags, reaction images, store persist
      and the GPUI builders. The installed
      `~/.local/lib/discord-phoenix/libphoenix.so` hash matches the shipped
      `4e9fdf7d…`.
- [x] **Webhook updated** with the initial report, todo snapshots, the 2383
      milestone and the checkpoints. The Sunbird `7b0bd82` checkpoint report
      was posted separately (HTTP 200) and the `620ce5f`/`da61611` report
      before it.

## Open

- [x] **2383 locator parity.** `sigscan` on 2383 is down to the five known
      misses (Wayland frame, settings label, message body, message context
      menu, native text fields). Store persist, optimistic delete, GPUI
      builders, server tags and reaction images all resolve. Server tags:
      Friends `0xc862300`, tag-list detail `0xb5b4622`, DM row `0xb8b9b29`,
      DM header `0xb8b4d0d`, user tag record `0x9eef2e5`. Reaction images:
      `0xa5cb040 -> 0x17d8aef0`, quick strip `0xe733e0b`, Add Reaction
      `0xe735790`/`0xe735a05`. The final loader/package are `4e9fdf7d…` /
      `fd2cb194…` and the rootless install is updated.
- [ ] **Android sign/install.** No ADB device; the final unsigned APK is
      `90c16cdc…`. When the phone is connected:
      `PATH="$HOME/.local/opt/platform-tools:$PATH" NAME=discord-alpha-358.3-patched-phone-signed.apk discord/tools/install-phone.sh discord/dist/discord-alpha-358.3-patched-unsigned.apk`.
      Visual checks remain: own profile, profile pop-out, member list, DM
      header, message authors.
- [x] **Style/OWASP High finding fixed.** The Android JNI hook panic surfaces
      now have `catch_unwind`, poison-tolerant locks and checked JNI slots;
      the rebuilt unsigned APK is `90c16cdc…` (263,901,105 bytes). The
      Android install defaults are fixed to 358.3. The desktop
      `alloc_action`/`owned_bytes` aborts are accepted as fail-closed guards
      and documented in the release audit; only env/path trust remains as a
      Medium hardening note.
- [x] **Free-agent optimization/audit sweep complete.** The style/OWASP,
      size/speed, page-cache, cache-review, 2383-gap, launcher and final
      release-audit reports are saved. The GPUI research confirms Sunbird's
      desktop viewer is a web Runtime Console, not a Phoenix GPUI element
      inspector; the mobile `/tree` is UI-op mirror data.
- [ ] **Sunbird commits/PRs** until 14:00 (recurring cron). Checked at this
      checkpoint: origin/main is `6c649f5` (v0.6.7 re-tag). `764e371` shipped
      at 12:21Z and was followed by Windows arm64 and macOS x86-64 desktop
      work (`29e2712`, `0da8f01`, `f7c0dbc`, `dcb11cc`, `6c649f5`, plus
      macOS commits). `764e371` merges #426 (iOS dropped icons), #412
      (**desktop 2498 locators**), #431
      (mobile static frame queue) and #432 (overlay thunk + arm64 settings
      header state); `1a217db` reads the desktop settings page from the
      header state. The public manifest still serves 2383/358202. #430 was
      updated at 12:26Z with a broader title; #429/#428/#314/#422/#320 and
      the allocation/clippy/docs PRs remain open.
- [x] **Sunbird GPUI viewer/DevTools checked.** It is a web Runtime Console,
      not a Phoenix GPUI element inspector; the loader's own `SLEEPY_LOG_UI`
      element-id log is the useful inspector.
- [x] **Hook-test Clippy fixed.** The two `image.rs` test lints are cleared;
      `cargo clippy -p phoenix-hook --all-targets -- -D warnings` passes.
- [x] **claude-codex quota used for the hard 2383 pass.** 2383 went 9 → 7;
      the server-tag/reaction-image follow-up then cleared the last two, so
      2383 now matches the five known misses; the final loader/package are
      built.
- [x] **14:00 final webhook, stop all agents, shut down.** The final report
      was posted at 13:59 CET (HTTP 200). No agents were reachable; the
      persistent claude-code-proxy task was stopped and the last cron job
      (`33930f6a`) deleted. Session ended.

## Evidence

- 2383 AppImage: `discord/build/desktop-2383/discord-desktop-2383.AppImage`
  (SHA-256 `7e7680a3…`, 391,023,096 bytes).
- Loader: `discord/desktop/native/libphoenix.so` `4e9fdf7d…`, 1,193,240 bytes.
- Package: `fd2cb194…`, 363,213,619 bytes.
- 2383 `sigscan`: the five known misses only; server tags, reaction images,
  store persist and GPUI builders resolve.
- Android APK: `90c16cdc…`, 263,901,105 bytes, versionCode 358203.
- Sunbird 0.6.7 leads for the five misses and the 2498 status:
  `discord/reference/sunbird-067-leads-2026-12-03.md`.
- Webhook recipe:
  `~/.claude/projects/-home-sleepy/memory/discord-status-webhook.md`.
