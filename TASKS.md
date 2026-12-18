# Desktop Phoenix — task board

Updated: 2026-12-18

## Current requests

- [x] **Improve the desktop and Android test harness for version bumps.**
      The desktop `discord/desktop/source/check-upgrade.sh` now runs every gate: fixture, all 125 unit
      tests, all 134 file-bench tests including the new boost-header real-ELF check, strict Clippy,
      `cargo audit --no-fetch`, 14 launcher tests, 20 settings tests and the new
      `discord/desktop/tests/test_harness.py` coverage check. `check-fixture.sh` requires every
      resolved locator on the current target. The Android `discord/tools/check-all.sh` runs the
      147 quiet + 6 hook tests and Clippy in check-only mode, `check-upgrade.sh` and the new
      `test_patch_suite.py`, which maps all 12 manifest patches, 9 patch scripts, 11 `quiet.json`
      flags and 11 filter features to checks and reports every failure in one pass. All gates
      pass; no loader or APK artifacts changed.

- [x] **Bump desktop to Phoenix 2.0.101984, fix Android junk filters, and push both branches.**
      Ported the desktop target to `2.0.101984` (`0.1.0-dev.20261218090625.g9ff82b1`, Build ID
      `2f27bd7b235400878599857b2c03cef9f2f88177`, binary `c3e0979d…`, 462,960,816 bytes): updated
      `target.conf`, GPUI builder addresses and TextBlock GOT slot, channel fix, menu scroll, server
      menu predicate/builder/drop sites, boost header/goal/badge, profile dividers, profile divider
      component, store-persist immediates and all twelve server-tag branches; bumped
      `locs::VERSION` to 35 and regenerated the 19-entry seed. Loader `7782f267…` (884,712 bytes),
      seed `1555eda0…` (31,604 bytes, key
      `35:desktop:66e88c38f9c81158:462960816:15064391166675235997`), package
      `0.1.0.101984-1` (`2a25fa38…`, 382,925,716 bytes) installed in `~/.local` and via pacman.
      Validation: `build.sh`, `check-fixture.sh` (five known misses), `check-upgrade.sh`, 125 unit
      + 1 ignored, 133 file-bench + 1 ignored, 14 hook/sigs, 14 launcher and 20 quietctl tests,
      strict Clippy and `cargo audit --no-fetch` pass; warm seeded prepare 3.38 ms, cold prepare
      1.08 s. Android: fixed false call-surface detection on 360.5 (`activity-panel`, array-valued
      Motion portal props, generic `voice-dock`) that disabled UI declutter; 146 quiet + 6 hook
      tests pass; final unsigned APK `4abb3117…` (238,004,407 bytes) staged; phone install remains
      pending until ADB reconnects.

- [x] **Use generic desktop and Android targets, drop older versions, and audit desktop with Gemini 4 Neon XHigh.**
      Desktop target metadata now lives in `discord/desktop/target.conf`; the extracted tree is
      `discord/build/desktop`, the Cargo feature is `desktop`, the tag recipe is
      `tag_badges/linux.rs`, and the seed key is
      `35:desktop:66e88c38f9c81158:462960816:15064391166675235997`. The old `desktop-101729-dl`
      archive was removed; the mapped `desktop-101729` tree stays only until the running client
      stops. After the separate ASVS 5.0, CWE, Google style and size audit and fixes: loader
      `7782f267…` (884,712 bytes), seed `1555eda0…` (31,604 bytes, 19 entries), package
      `0.1.0.101984-1` (`2a25fa38…`, 382,925,716 bytes). Validation: `build.sh`, `check-fixture.sh`
      (five known misses), `check-upgrade.sh`, 125 unit + 1 ignored, 133 file-bench + 1 ignored,
      14 hook/sigs, 20 quietctl and 14 launcher tests, strict Clippy and `cargo audit --no-fetch`;
      warm seeded prepare 3.4–3.7 ms, cold prepare 1.08 s. See the
      [desktop audit](discord/reference/desktop-audit-2026-12-18.md) and
      [target note](discord/reference/desktop-target-2026-12-18.md). The Android side is in the
      `sleepy-android` worktree: generic `build/android` and `manifest.json` target, audit fixes,
      and no-debug decode; see its task board and audit note.
- [x] **Update desktop to Phoenix 2.0.101978 and port every patch, plugin and locator.**
      Downloaded the canary `full.distro` (353,693,890 bytes, SHA-256 `5e903a38…`), extracted
      `discord/build/desktop-101978/root/usr/bin/discord-phoenix` (462,900,016 bytes, binary
      SHA-256 `4c93f09e…`, Build ID `34df4e4300f0bdf920c90308a1583947f4b4927b`, version
      `0.1.0-dev.20261218045813.gc640064`) and pointed `desktop-current` at it. Ported the build
      ID, GPUI builder/style recipes, all twelve `tag_badges/linux_101978.rs` branches,
      `channel_fix.rs`, `mute_scroll.rs`, `boost_badge.rs`, `boost_goal.rs`, `boost_header.rs`,
      `server_menu.rs`, `profile_dividers.rs`, profile divider component, store-persist sites,
      TextBlock label slot (`0x1b58_6cd0`), settings page label/visibility hooks and `build.sh`
      feature/check-fixture to 101978; bumped `locs::VERSION` to 34 and regenerated the 19-entry
      seed (`6b050afe…`, 31,602 bytes, key
      `34:multi:a8adc757d6efd950:462900016:12175340058489710947`). Loader `86fccd57…` (912,000
      bytes) and package `0.1.0.101978-1` (`db51ffa3…`, 382,957,239 bytes) are built; the rootless
      `~/.local` install is refreshed. Validation: `build.sh`, `check-fixture.sh` (five known
      misses), `check-upgrade.sh`, 122 unit + 1 ignored, 130 file-bench + 1 ignored, 14 hook/sigs,
      14 launcher + 19 quietctl tests, strict Clippy and `cargo audit` pass; warm seeded prepare
      reused 19 locators in 9.88 ms, cold prepare 2.64 s. Upstream commits reviewed and recorded in
      the [upstream note](discord/reference/desktop-upstream-2026-12-18.md); the Android 360205
      port, notification fix, build-expiry/sink ports and black-screen investigation live in the
      `sleepy-android` worktree. See the [101978 port note](discord/reference/desktop-target-2026-12-18.md).

- [ ] **Restart outside a voice call to load the 101984 loader and check live.**
      The running client (pid 2578, started 09:43) still maps `desktop-101729`; that tree stays
      until the restart. The Arch package `0.1.0.101984-1` is installed with
      `sudo pacman -U discord-phoenix-0.1.0.101984-1-x86_64.pkg.tar.zst`
      (`pacman -Q discord-phoenix` reports `discord-phoenix 0.1.0.101984-1`), and
      `/usr/lib/discord-phoenix/{libphoenix.so,quiet-locators.json}` match the final loader/seed.
      On restart verify logs (`locators: 19 reused`, hooks installed,
      twelve server-tag skips), the server menu (no Server Boost/Server Tag), profile dividers,
      boost badge gap, voice rows and Mute context menu. Never restart during a voice call.

- [x] **Restart outside a voice call to load the 101729 loader and check the server header/menu.** (Superseded by the 101978 port above; those live checks were not run on 101729.)
      The client was left running on the old 101605 mapping. On the next restart confirm:
      the server dropdown has no **Server Boost** or **Server Tag**, hovering the server name
      shows no Nitro/Boost icon and no blank space left of it, clicking **Mute** in a call
      context menu does not scroll, and your account popups still draw without divider lines.
      Loader `9f00d804…` (912,000 bytes), seed `6a5d70c4…` (31,825 bytes, 19 entries, key
      `33:multi:76cdbc58a700e2f1:452949344:11823775812359355963`), package
      `0.1.0.101729-5` (`ed9c36c2…`, 378,359,470 bytes). Rootless install refreshed and the system package is installed (`pacman -Q discord-phoenix` reports `discord-phoenix 0.1.0.101729-5`; `/usr/lib/discord-phoenix/libphoenix.so` matches `9f00d804…`). `build.sh`, `check-fixture.sh`, `check-upgrade.sh`, 122 unit tests (1 ignored), focused file-bench tests, 129 full file-bench tests (1 ignored) and 14 launcher tests pass. Installed system-package sandbox runs prepared in 2.93–3.05 ms warm; the final loader prepared in 2.84 ms warm and 0.987 s cold. The guild rail tooltip badge patch added a third `boost_badge` site at `0xc735e08`; the rebuilt loader `9f00d804…` (912,000 bytes) and package `0.1.0.101729-5` (`ed9c36c2…`, 378,359,470 bytes) are installed atomically and wait for a restart. Muse Wonder 1.0's final pass found the renderer's no-target path still called the frame-state scroll-target setter at `0x147715ad`; `mute_scroll.rs` adds `NO_TARGET_SKIP` at `0x1477157a` (`eb 20` -> `eb 37`), skipping the setter on no-target re-renders (tag >= `0xfe`) while keeping the valid keyboard-target path. `SLEEPY_NO_MUTE_SCROLL_FIX=1` opts out; live verification of the checkbox jitter waits for the restart. See the [101729 note](discord/reference/desktop-101729-2026-12-15.md) and [loader size note](discord/reference/desktop-loader-size-2026-12-15.md).

- [x] **Remove the sidebar Nitro badge gap and stop call context menu scrolling.**
      Muse Wonder 1.0 found the real sidebar badge component at `0x0da8db12` and the
      ContextMenuView host anchor attach at `0x14532e7e`; `boost_badge.rs` now forces
      the sidebar badge to its `None` arm (`xor esi, esi; nop`) alongside the Favorites
      arm, removing the icon, wrapper, tooltip and gap, and `mute_scroll.rs` redirects
      the host attach block to its skip arm with the existing gate and pointer-write
      clears. A later Muse pass added the renderer's no-target setter skip
      (`0x1477157a`, `eb 20` -> `eb 37`). Both recipes verify exact bytes, anchors,
      pointers and FDE bounds, with replacement-arm tests. Loader `9f00d804…` (912,000 bytes), package
      `0.1.0.101729-5` (`ed9c36c2…`, 378,359,470 bytes) built and installed in `~/.local`
      and `/usr`. See the [101729 note](discord/reference/desktop-101729-2026-12-15.md).

- [x] **Shrink and speed up the desktop loader, review upstream, and clean up dead code.**
      Build profile now uses nightly `build-std` (`std,panic_unwind`,
      `panic-unwind`), lld RELR (`-z pack-relative-relocs`, glibc 2.36+) and
      `opt-level = "z"` for all crates, with a stable fallback when nightly
      `rust-src` is absent or `SLEEPY_STABLE_BUILD=1`. GPT-6.3-Astra removed
      linear scans and duplicate private-file writers and added bucketed
      packed tables, lazy URL rewriting, incremental `/proc/self/maps` reads
      and regression tests. The loader fell from 1,223,840 to 912,112 bytes
      (-25.5%); Huffman coding was evaluated and rejected (at most ~42 KB on
      `.rodata` with per-call or startup decode cost). Package
      `0.1.0.101729-2` was built and the rootless install refreshed; old
      package `-1` removed. Upstream review through December 15 recorded in
      [upstream note](discord/reference/desktop-upstream-2026-12-15.md); the
      launcher exports `DISCORD_DESKTOP_CRASH_REPORTS=0`. Details in the
      [loader size note](discord/reference/desktop-loader-size-2026-12-15.md).

- [x] **Update desktop to Phoenix 2.0.101729, remove Server Tag and the nitro badge gap, and apply audit fixes.**
      Ported all exact-build recipes to 101729 (binary 452,949,344 bytes, build ID `110c76b0…`,
      version `0.1.0-dev.20261215081431.g5c44574`), bumped `locs::VERSION` to 33, regenerated
      the 19-entry seed, removed the 101605 tree/download/package and updated the rootless
      install. New `server_menu.rs` strips both Server Boost and Server Tag variants with
      orphaned-separator cleanup and payload drop; new `boost_badge.rs` skips the header
      boost/Nitro badge and its slot; `mute_scroll.rs` now clears pointer activation and
      pointer hover/selection writes of the reveal flag. Applied low-risk audit fixes:
      geometric stream reserve, Firebase hosts and HTTP regression tests, relative crash/perf
      redirects, plus `check-upgrade.sh`. Muse Wonder 1.0 telemetry audit recorded in
      [telemetry audit](discord/reference/telemetry-audit-2026-12-15.md) with residual
      non-Transport exporters documented. Android 360201 port is in the separate
      `sleepy-android` repository with its own task board.

- [x] **Confirm the declutter, reply-tag and divider follow-up on a future launch.**
- [x] **Fix the remaining declutter, server menu, Boost Goal, reply-tag and account-divider lines.**
      The server dropdown **Server Boost** item is removed in the 101605 menu
      list builder `0x10c8a078` (variant `premium-subscribe` and orphaned
      separators), with the `0x10466136` predicate hook kept as a backstop;
      the renderer's `0x1046616a` workspace check never calls the predicate on
      stock desktop. **Boost Goal** is suppressed at the shared selector
      `0x15ae6db0`, which returns `None` for the sidebar card, hosted row and
      popover. The account popup card rules come from the account menu
      `FlatMap::next` at `0xb9bf3b1`; the hook resets its `+0xd0` count to take
      the client's no-divider path. The tag recipe now has 12 byte-checked
      branches: the reply preview branch is `0x112ef1ee` (the old `0x112ef58a`
      was `interaction_command_name`), plus `0x196811d0` (reply tag resolve),
      `0x112f6ce9` and `0x11440e8a` (native message tags). The earlier promo,
      upsell and popup rules remain. `build.sh`, strict Clippy, `cargo audit`,
      `check-fixture.sh` and the focused file-bench tests pass;
      loader `e39cf6b0…` (1,221,496 bytes), seed `ecf22339…` (31,947 bytes,
      19 entries), package `0.1.0.101605-1` (`62f4a094…`, 377,219,112 bytes)
      installed in `~/.local` and `/usr`. See the [declutter and menu note](discord/reference/desktop-declutter-menu-101605-2026-12-14.md).

- [x] **Stabilize your stacked voice rows on 101605.** Use the voice
      adapter's inactive paths at `0xe9d9133` and `0xe9d9eb3` and the
      immediate visibility path at `0xdab0a37`. Restore the shared scrollbar
      and list callbacks. The offline replay verified full participant height.
- [x] **Keep your menu in place when you click Mute.** The first check-item
      gate fixed the sidebar-only replay but left live **Mute**/**Unmute**
      scrolling. The follow-up replaces only the 28-byte flag test at
      `0x14757b48..0x14757b64`: keyboard mode and hover without a held press
      still reveal, while the view-only flag and a held press take Phoenix's
      stock no-target arm. The offline replay covers all 1,440 flag, tag,
      kind, checked and index combinations per gate.
- [ ] **Confirm the Mute/Unmute follow-up on a future launch.** The
      stacked-voice jitter fix is confirmed gone live. Toggle **Mute** and
      **Unmute** in a scrolled profile menu and check the scroll position,
      keyboard navigation and hover. The repository loader is `e39cf6b0…`
      (1,221,496 bytes); the rootless install under `~/.local` and the system
      package under `/usr` carry it, and package `0.1.0.101605-1`
      (`62f4a094…`, 377,219,112 bytes) is rebuilt. An isolated
      temporary-profile start confirmed both hooks install; a live launch with
      the follow-up is still pending. See the
      [voice UI checks](discord/reference/desktop-voice-ui-101605-2026-12-14.md).

- [x] **Update desktop to Phoenix 2.0.101605 and review upstream.**
      The live canary manifest serves `2.0.101605` (349,038,330 bytes,
      SHA-256 `c7dc5dcf…`); the binary is 452,569,872 bytes (SHA-256
      `65bd4a54…`, build ID `6a356f29…`, version
      `0.1.0-dev.20261214063354.g5ce1ff3`). The loader accepts 101605 only;
      the gate evaluator is at `0xffdb67a` with four `[state+0x158] == 3`
      checks, the settings section moved to `0xaa8ac1f` (page `+0x3d0`),
      the visibility immediate to `0x137928bc`, and the GPUI builders and
      label helper to the verified 101605 recipe. The initial port seed key was
      `32:multi:b86ed2cd10953b1f:452569872:13299331460953377833` (`7528bf3c…`,
      31,947 bytes, 19 entries), initial port loader `efd9dda7…` (1,200,152 bytes), package
      `0.1.0.101605-1` (`1674608f…`, 377,213,365 bytes). `build.sh`, `cargo
      audit`, `check-fixture.sh` (five known misses) and `sigscan check`
      pass; sandbox cold prepare 1.40 s, warm 8.6 ms with 19 reused. Rootless
      install updated; system package built, `sudo pacman -U` pending a
      password. The 101441/101368 trees are removed. Reviewed the upstream
      repos through December 14; no portable change beyond what is already
      covered. See the [101605 note](discord/reference/desktop-101605-2026-12-14.md)
      and [upstream note](discord/reference/desktop-upstream-2026-12-14.md).
      Muse Ember 1.1 and the glyph-cluster free audit found stale Unreleased
      changelog claims, stale source/skill comments and an unconsumed
      `.log-app-stderr` launcher marker; all were fixed and package
      `0.1.0.101605-1` (`1674608f…`, 377,213,365 bytes) was rebuilt.
      The later voice-row and menu fixes rebuilt the loader to `fdb79bd8…`
      (1,201,072 bytes) and package `0.1.0.101605-1` (`3f441c01…`,
      377,211,451 bytes); the rootless install carries them, and the system
      package install still needs `sudo pacman -U`. The later Sunbird Gerrit
      check of #2750 and #2543 found nothing to port; see the upstream note.

- [x] **Review the upstream Phoenix mods and port what applies.**
      Checked astral-app/astral, sunbird-tools/sunbird,
      ProtonDev-sys/protonncord-phoenix, phencord, vibecord,
      phoenix-tracker, DiscordPhoenixPatcher and gpui-pre-windows on
      2026-12-12, excluding the Windows GPUI material. Ported astral #1073's
      inline access-gate fallback to the Android gate patcher
      (`discord/patches/libapp-gate.mjs` in `sleepy-android`): it finds the
      experiment-string `ADRP+ADD`, the `B.EQ`, the `mov w8,#2` grant and its
      store, and NOPs the single branch, failing closed on zero or multiple
      matches. A scan finds one real branch at `0x217b86c` in both stock and
      patched 359209 `libapp.so`. vibecord `e83fb3f`'s one-pass lea index is
      already the `RefIndex` in `crates/sigs/src/desktop.rs` (memchr build,
      target-sorted refs, `partition_point` lookup, release after locators),
      so no change was needed. Sunbird #644 stays a documented locator
      pattern: Sleepy has no avatar/media viewer and the desktop target is
      Linux only. See the [upstream note](discord/reference/desktop-upstream-2026-12-12.md).

- [ ] **Profile the high RAM and VRAM use and check the Wumpus-Central
      datamining tree.**
      Muse Wonder, two Muse Ember 1.1 agents and the Command Code free
      models (glyph-cluster, crux-alpha, subq-savant and beam-contributor)
      are measuring `/proc/34617` and mining the newer-build JSON maps in
      `/tmp/wumpus-datamine/repo`. The first live snapshot is RSS 742,032
      KiB, PSS 601,281 KiB, anonymous 263,692 KiB, private-clean 315,368
      KiB and per-process VRAM 345,056 KiB on a 30 GiB / 17 GB VRAM host.
      Wonder's pass found no loader leak: loader steady cost is ≤ 8 MiB, the
      SQLite cache uplift ≤ 6 MiB and the stream buffer transient. VRAM
      sawtoothed 342,692 → 241,828 KiB with video-thread churn, RAM stayed
      flat-to-falling and swap stayed 0. The RAM floor is touched code
      (~250 MiB binary PSS plus the 32 MiB `cache.sqlite` mapping) and
      242 MiB heap/anon; the 359 MiB media cache is unmapped disk. Next is
      an idle vs voice vs video baseline and the binary's own
      `perf::mem`/`perf::image`/`media::decode` counters after the call,
      before any video-cap or image-budget patch. Both Ember passes,
      glyph-cluster, beam-contributor, subq-savant and crux-alpha agree;
      crux adds the upstream `memory_release`, `hidden_purge` and
      `ops::memory` targets as measurement names and rejects
      `desktop-oop-media` because it needs a second process. The measured
      client was PID 34617 (in a call); only `/proc` was read. See the
      [memory note](discord/reference/desktop-memory-2026-12-12.md).

- [ ] **Finish the Voice settings blanks and right-click crash checks.**
      The Voice blanks came from the `voiceSummary` hide rule matching the
      seven `voice-category-anchor-0`..`-6` settings wrappers, not the nine
      user-named ids; the loader now leaves those wrappers visible and keeps
      hiding `voice-summary` rows and longer channel anchors. The current
      sidebar work is tracked separately above. Right-clicking a
      user during a call exited with status 1: the floating-host menu's
      `xdg_popup` was offered as a portal parent through
      `zxdg_exporter_v2.export_toplevel`, and COSMIC rejects a non-toplevel
      role, dropping the Wayland connection. The launcher now passes
      `--in-window-popups`, so menus draw in the main window; the next
      launch tests it. Clips was correlation, not the exporter. The first
      restart on the new loader (15:05:38) exited
      status 1 four seconds after rejoining voice with a COSMIC
      `zxdg_exporter_v2` surface error and a wrong-device dmabuf import;
      the 15:06:15 relaunch is stable, so that exit looks compositor-side.
      The Muse/Command Code swarm found no loader memory leak; see the
      memory note. A one-shot sanitized Div-id log and a local app-stderr
      backtrace are armed for the next launch; the running client is in a
      call and is left untouched.

- [x] **Fix the Sleepy settings crash, blank voice labels and channel-list
      jitter.**
      The 101441 two-string label helper is the forms builder at `0xa50180e`
      (446 bytes), tied to the stock ActionRow GOT edge at `0x19d90a38`; the
      old `0xa4a073c` address is a title-plus-child-`Div` helper in
      `custom_theme_editor.rs`, and passing a subtitle `SharedString` there
      installed a `0x18` tag as a Div child and crashed the arena. The page
      label is now an 11-byte padded `Sleepy`, so the shared length store
      stays valid and the Voice settings labels paint. The channel list
      takes twenty-one writes at their 101441 sites: the `+0xcb` marker, the
      call after the `channel-list-scroll` id, the
      `channel-list-layout-until` frame request, the retained-list height
      frame request at `0xd68da6a`, the placeholder pulse call at
      `0xd687bf4`, the unread after-layout frame request at `0xd63c51f`, the
      placeholder row spec at `0xd687ef7`, the second-reveal request at
      `0xd69aa93`, the live-list active check at `0xd68f1ec`, the
      voice-waveform active check at `0xd68c423`, the placeholder active
      flags at `0xd687e7b` and `0xd6882df`, eight scrollbar spring requests
      in `0x1150c39a..0x1150df59`, and the scrollbar snap gate at
      `0x1150d7a8` (`SLEEPY_NO_CHANNEL_FIX=1` opts out). The font swap also leaves
      heap-backed `SharedString` families untouched so it cannot leak the
      host Arc. The second reveal at
      `0xd69aa12` stays stock because its forced null path skipped the
      unread-overlay cache update and sustained idle redraws. The
      `voice-category-anchor-0`..`-6` settings wrappers are no longer hidden
      by `voiceSummary`. Loader `b4c0f4f1…` (1,202,672
      bytes), seed `87dc12c5…` (32,453 bytes, 19 entries, key
      `31:multi:bb6f5b7e…`) and package `0.1.0.101441-1` (`576c4566…`) are
      installed under `~/.local` and `/usr`. Restart outside a voice call to
      apply; the live settings, label and jitter checks are pending.

- [x] **Widen the upstream declutter and anti-telemetry coverage.**
      Added the `dc-telemetry` and Dads hosts, the Discord-hosted
      `/error-reporting-proxy`, nested shop/monetisation routes, and
      case-insensitive tracker keys. The real voice-message composer id and
      boost progress bars are hidden by their existing switches. The
      Android side gained the errmon, contact-sync and debug-log rules. See
      the [audit note](discord/reference/desktop-101441-audits-2026-12-11.md).

- [x] **Port the desktop loader to Phoenix 2.0.101441 and drop 101368.**
      The canary manifest serves `2.0.101441` (343,620,264 bytes, SHA-256
      `35f2d0fe…`); the binary is 437,555,808 bytes (SHA-256 `9e0aa062…`,
      build ID `274a0a7a…`). The access gate moves to `0xff104a4`; the
      settings body renderer to `0xa4fe711` with the active page at `+0x614`;
      the GPUI builders are a verified exact-address recipe and the label
      helper is tied to its stock ActionRow GOT edge; the nine tag branches,
      store-persist sites and boost-header branch are re-derived. The
      channel-list patches were first removed at the owner's request; the
      later jitter request re-applied them at their 101441 sites. Loader
      `b4c0f4f1…` (1,202,672 bytes), seed `87dc12c5…` (32,453 bytes, 19
      entries) and package `0.1.0.101441-1` (`576c4566…`) are installed in
      both prefixes. See the
      [101441 note](discord/reference/desktop-101441-2026-12-11.md).
- [x] **Run the final 101441 audits.**
      OWASP ASVS, CWE, the Google developer style checks, dead-code removal,
      `cargo audit`, unsafe review and Kimi 3.1 Pro/claude-codex second
      opinions ran. The fixes are the bounded HTTP/stream readers, the
      canceled-stream drop, canonical pointer checks, sigscan-only locator
      gating, the disabled-marker cleanup and the Android split/atomic-write
      hardening. Accepted boundaries and rejected suggestions are in the
      [audit note](discord/reference/desktop-101441-audits-2026-12-11.md).
- [x] **Review the upstream projects for transferable ideas.**
      Sunbird's fetched upstream, `re-discord-phoenix-rust`, `astral`,
      `phencord`, `phoenix-tracker`, `discord-phoenix-lite` and
      `protonncord-phoenix` were checked. The settings label length bug and
      the `guild_tag_raster`/forum/app-tag id split were the useful findings;
      no plugin was ported. The remaining `*-tag-*` ids belong to forum,
      app-command, 2FA and settings surfaces, not server tags.

- [x] **Clean up the Canary channel list and profile chrome.**
      The channel-list `+0xcb` marker (`0xd55a3da`), `channel-list-scroll`
      seek (`0xd612e30`), second reveal (`0xd6142dc`) and layout animation
      (`0xd607f98`) take guarded patches; the 101081 producer admissions have no 101368 equivalent.
      The Guild Powerups header takes the renderer's no-header branch, `bp-`
      and the full NamedInteger classifier cover the powerups buttons, and
      `profile-checkpoint-` plus `profile-*-divider` hide the profile promo
      and dividers. See the [UI note](discord/reference/desktop-ui-2026-12-10.md).
- [x] **Hide reply-preview server tags and re-clean old caches.**
      The reply bar's own tag component gate at `0x10d2bada` is now the ninth
      no-badge surface; the message-list gates do not run for it. The tag
      migration marker is `.server-tags-v4` and the decoration marker
      `.decorations-v3`, so the next launch re-cleans cached user, message and
      guild rows. See the [UI note](discord/reference/desktop-ui-2026-12-10.md).
- [x] **Drop every older desktop and Android build.**
      Desktop accepts 101441 only; the 101081 and 101368 recipes, feature
      gates, fixtures and trees are removed. Android accepts 359209 only; the
      358207/359204/359207 trees, archived APKs, older tracker downloads and
      `reference/legacy` are removed.
- [x] **Cut more desktop memory.**
      The SQLite cache defaults to 8,192 KiB, large gateway/HTTP payloads trim
      once a minute, HTTP bodies are marker-prefiltered before JSON parsing,
      and streamed collection caps at 16 MiB. The [memory note](discord/reference/desktop-memory-2026-12-10.md)
      has the live breakdown and the remaining 124 MB heap/59.9 MB anon limit.
- [x] **Optimize the desktop launcher fast path.**
      A current prepare stamp now skips the client scan, `/proc` walk and
      cleanup, and the path checks are batched into one `stat` per group. The
      fixture warm path is 6.6–7.0 ms against 15.5–16.5 ms before (about
      2.4x); 14 launcher tests pass. The compiled-stub floor and the 200x
      arithmetic are in the [launcher note](discord/reference/desktop-launcher-opt-2026-12-10.md).
- [x] **Bump to Phoenix Canary 2.0.101368 and open its access gate.**
      The canary manifest serves `2.0.101368` (343,529,455 bytes, SHA-256
      `f8fc81cd…`); the binary is 436,114,448 bytes (SHA-256 `b704c760…`). The
      loader accepts only 101368: the gate evaluator at
      `0xf72b3f4` is reached from four `[state+0x118] == 3` checks, and the
      runtime copies its own `mov al,2; ret` over the entry. The Div-id,
      ElementId, gateway, expiry, font, stream, media and message-row hooks
      install, including the HTTP transport and host allocator after the
      `rep movsq` header move and the guarded allocator shims, the
      store-persist debounce/cache, the pending and relationship counts, and
      the page-25 settings tab (visibility, section ABI and GPUI `Switch`).
      The staff-label and composer-gift recipes stay stock; the eight
      server-tag no-badge branches and the streamed response-body filter are
      ported. The staged tree is `discord/build/desktop-101368/root`; loader
      `48ad3157…` (1,211,376 bytes), seed `de389f9b…` (32,808 bytes, 19
      entries) and package `0.1.0.101368-8` (`7e100833…`) are built, and both
      the rootless and system installs are updated. See the
      [101368 note](discord/reference/desktop-101368-2026-12-10.md).
- [x] **Hide server tags in reply previews.**
      The 101368 recipe now forces the message badge and preview-tag gates to
      the host's untagged paths (both run before an owned tag clone), and the
      reply builder's `reply-badge` element is a server-tag id. The rule
      covers the `&str`, `ElementId` and `NamedInteger` id forms, and the new
      streamed-body wrapper filters fetched message and profile JSON too.
- [x] **Lower desktop memory and account for VRAM.**
      The running client uses 708,612 kB RSS / 586,441 kB PSS: 154.5 MB app
      binary, 124.0 MB heap, 86.2 MB shared libraries, 59.9 MB one anonymous
      mapping and 35.6 MB app data. Its DRM context holds 133,540 KiB VRAM
      and 2,064 KiB GTT of the card's 1,293 / 16,304 MiB. The loader trims
      once after `READY` and then every `SLEEPY_TRIM_SECS` (default 600,
      `0` disables); `SLEEPY_SQLITE_CACHE_KIB=8192` halves the page cache.
      The [memory note](discord/reference/desktop-memory-2026-12-10.md) has
      the breakdown and rejected ideas.
- [x] **Shrink and speed the loader.**
      `build.sh` now links with lld `--icf=all`, folding about 7.4 KB, and
      the new message APIs add little: the loader is 1,211,376 bytes with a
      2.99–3.62 ms seeded prepare. An `opt-level = "z"` variant saved a
      further 57.7 KB but was left at `"s"` to keep the hot hooks fast.

- [ ] **Fix the live VC pin, jitter, tag and font gaps.**
      The owner confirmed the channel-list jitter is gone after the emitter
      marker and reveal patches; the top-of-category move was the category
      follow setting, so no pin code is needed. The message tag path now
      forces the untagged branch and the later `gp-preview-tag` gate, hides
      the shared `ElementId::Name` `gp-guild-badge`, hooks the `NamedInteger`
      tuple ids, and decodes inline, heap and static `ElementId` names so
      generated `server-tag-…` ids meet the hide rules. The current loader
      `48ad3157…`, seed `de389f9b…` (19 entries) and package `0.1.0.101368-8`
      carry the fix; the message-pill check is pending the next restart
      outside a voice call. Hiding participants remains off the table. `resolve_font`
      receives only `gg sans` on the live client; the remaining font-looking
      text is still under review.
- [x] **Remove the retired Windows paths from the loader.**
      The Win64 argument, prologue and pattern variants, the PE `.pdata`
      lookup and the duplicated FNV-1a hash are removed; every System V
      locator result is unchanged and `sigscan check` still reports only the
      five known misses. The rebuilt loader is 4,256 bytes smaller
      (1,203,056 bytes, `eea0693b…`); the seed was regenerated
      (`35590fc9…`, 19 entries) and package `0.1.0.101081-9`
      (`49425c56…`) is installed under `/usr` and `~/.local`. See the
      [cleanup note](discord/reference/desktop-win64-cleanup-2026-12-09.md).
- [x] **Stop the voice-row hoist and the VC-list jitter.**
      The channel-list producer appends every channel to the ordinary vector,
      then appends active/joined channels again to a hoisted vector. The
      loader now skips all three hoisted admissions (`0x1588_85a1`,
      `0x1588_85b6`, `0x1588_85ff`), so joining a VC no longer moves its row
      and other members joining or leaving no longer repartition the list.
      Loader `eea0693b…` (1,203,056 bytes) and package `0.1.0.101081-9`
      (`49425c56…`) carry it; live check after the next restart. See the
      [jitter review](discord/reference/desktop-vc-jitter-2026-12-09.md).
- [x] **Clean both branch trees and fix the system-font embed layout.**
      Removed the iOS/Android locators, the PE/Mach-O/ARM/APS2 parsers, the
      Android-only notes and the stale TODO. The system font now swaps
      `gg sans` and `ABC Ginto` families at `TextSystem::resolve_font`, before
      GPUI's caches, so embed runs share one family; `gg sans mono` stays
      stock. Loader `eea0693b…` (1,203,056 bytes), seed `35590fc9…` (17
      entries) and package `0.1.0.101081-9` (`49425c56…`) are built and
      installed. The two `--help` aborts are a Mesa VAAPI exit race, not a
      loader crash. See the [branch audit](discord/reference/desktop-branch-audit-2026-12-09.md),
      [embed font note](discord/reference/desktop-embed-font-2026-12-09.md)
      and [crash note](discord/reference/desktop-crash-2026-12-09.md).
- [x] **Review Sunbird and Gerrit for 101081 changes worth porting.**
      Fetched Sunbird `14bc5ea` (v0.8.0) and read the open and merged changes
      on `review.sunbird.tools` through Quad9 DoH. The ElementId twin-hook,
      targeted-redraw and one-byte covered-gate lessons were used or recorded;
      the emoji-check and message-context-menu locators remain candidates. See
      the [review note](discord/reference/sunbird-gerrit-2026-12-09.md).
- [x] **Update the desktop stack to Phoenix 2.0.101081.**
      Build ID `1bbb78e7…`; the 101081 store-persist and five server-tag
      recipes were re-derived, the relationship tally matches the new shape,
      and the gateway registry prefers the full domain table. `sigscan` reports
      the five known misses. Loader `433f4076…` (1,198,896 bytes), seed
      `421065fa…` (22,740 bytes, key `23:101081:…`), package
      `0.1.0.101081-2` (`c9413da6…`, 362,454,962 bytes), system-installed. See
      the [port note](discord/reference/desktop-101081-port-2026-12-09.md).
- [x] **Hide the server boosts and other ElementId rows again.**
      101081 has two `Div::id(ElementId)` monomorphizations; the loader now
      hooks both, so the Guild Powerups/Server Boosts card and the other
      ElementId surfaces take the hide rules again.
- [x] **Mitigate the voice-channel list jitter and stop the joined-channel pin.**
      `declutter.voiceSummary` hides the channel row's `voice-summary` element
      and the `voice-category-anchor` ids. The loader also NOPs the
      channel-list producer's joined-channel forced-include at `0x1588_85ff`.
      Both are measured hypotheses, not traced binary patches; set the key off
      or `SLEEPY_NO_CHANNEL_SCROLL=1` to restore the stock behaviour. See the
      [jitter review](discord/reference/desktop-vc-jitter-2026-12-09.md).
- [x] **Keep embed fonts with the system font on.**
      Removed the style-default family hook to match Sunbird; the `Div` and
      `TextBlock` hooks still apply the system font. The loader is 2,448 bytes
      smaller (`433f4076…`, 1,198,896 bytes). Live embed and link-title checks
      remain.
- [x] **Run the desktop security and performance audits.**
      `cargo audit` is clean after updating `serde_json` to 1.0.157 and
      `serde` to 1.0.230. Cached misses are reused, cutting warm prepare from
      23–26 ms to 2.98–3.35 ms. See the
      [security audit](discord/reference/desktop-security-audit-2026-12-09.md)
      and [performance audit](discord/reference/desktop-perf-audit-2026-12-09.md).
- [x] **Apply the Muse security and performance audits.**
      Muse Wonder (max effort) applied panic boundaries to the gateway and
      HTTP detours, a three-hit fail-closed rule for the Div hook and the W^X
      patch window. The sigscan-gating idea measured 128 bytes larger and was
      reverted. See the
      [Muse audit](discord/reference/desktop-muse-audit-2026-12-09.md).
- [x] **Audit string tables for size and repeated matching.**
      The loader's exact duplicate literals are negligible and the prefix
      tables already use packed blobs; the image is code-size bound, so no
      string rewrite ships. See the
      [string audit](discord/reference/desktop-string-size-audit-2026-12-09.md).
- [x] **Keep the reference tree navigable.**
      Added `discord/reference/README.md` with the current port, audit, jitter
      and upstream notes; older dated notes stay in place as evidence. The
      top-level README now has a layout table. No tracked build path moved.
- [ ] **Verify the desktop loader on the live client.**
      The running client still maps the 101081 loader; the installed copy is
      `48ad3157…` with seed `de389f9b…`, and the next launch runs the Canary
      tree. Restart only after any active voice call ends, then check server
      tags and reply pills, the Sleepy tab on page 25, pending counts, server
      boosts, HTTP request/response filtering, store write frequency, the
      VC-list jitter, the joined-row position and embed fonts. The five
      known-stock sites stay stock; the server-tag branches and channel-list
      routes are ported.
- [x] **Stage Phoenix 2.0.100825 and open its gate.**
      Full tree installed at `discord/build/desktop-current ->
      desktop-100825` (build `d63169ef…`). Loader `82df11af…` opens the access
      gate, disables build expiry and runs the ported feature hooks. A
      no-loader launcher remains at `~/.local/bin/discord-phoenix-stock` for
      the raw comparison.
- [x] **Resolve the 12 missing 100825 locators with Hydrogen xhigh.**
      The merged port resolves 11 of the 12; only `emoji check` is infeasible
      because 100825 inlines the leaf. `sigscan check` is 22 ok and 5 misses on
      both builds (the four older misses plus `emoji check`). The full loader
      `82df11af…` installs the gateway, HTTP, tags, persist, counts, settings,
      GPUI, text-block and div-row hooks. Cosmetic asset sites and the
      ElementId Div variant stay stock. See the
      [port note](discord/reference/desktop-100825-port-2026-12-06.md).
- [x] **Retire the 100825 voice-channel hoist task.** Removed with 100825 support; the 101368 channel-list routes are handled by `channel_scroll.rs`.
      Unresolved. The Active Now flag (`hideActiveNow`,
      `ACTIVE_CHANNELS_REMOVED`) is live and reaches the client store, but
      both symptoms still reproduce on loader `b9deb55e…` (1,197,472 bytes).
      The gateway `channel_hoisting` and experiment filters logged nothing on
      100825. The partition at `0x1591229c` only filters descriptors and cannot
      promote a row; a candidate one-byte patch was proven ineffective and
      removed, and the clean loader no longer carries it. AGY and codex both
      hit quota before a verified promotion or scroll writer was found, so no
      patch ships. The evidence is in the
      [sidebar note](discord/reference/desktop-sidebar-hoist-2026-12-06.md) and
      [scrolling note](discord/reference/desktop-scrolling-2026-12-06.md).
- [x] **Check the remaining model routes.**
      `claude-command` lists Claude Opus 5.5 and Fable 5.2 on `/messages`,
      but every request (Sonnet, Opus, Fable) fails with a 400
      `messages.1.role` discriminator error, and bare mode falls back to an
      unsupported `deepseek-v4-flash`; the credits do not help until that
      request shape is fixed. Codex returns in about two hours. Free Tinsel and
      Flint agents remain usable.
- [x] **Run the final desktop and Android audit.**
      Two free read-only agents covered the loader and the 359207 rebase for
      dead code, OWASP ASVS/CWE, FFI panics, file modes, TOCTOU and Google
      style. Applied: the HTTP detour's missing-install panic boundary,
      `O_CLOEXEC` on log/settings files, atomic Android smali/manifest writes,
      removal of the blocklist skip switch, an exclusive gate temp file,
      manifest permission verification and the serde advisory update. The
      accepted risks and gates are in the
      [audit note](discord/reference/desktop-101368-audit-2026-12-10.md).
- [x] **Run Tinsel and Flint audits on desktop.**
      Desktop Tinsel returned five findings; the duplicate helper and missing
      doc comment are fixed, the hot-path matcher stays measure-first, and the
      argv/length warnings were verified safe. See the
      [desktop audit](discord/reference/desktop-audits-2026-12-06.md) note.
- [x] **Push the desktop branch.**
      `desktop` (`ab0d62b`) is on the fork remote; the available PATs
      authenticate as the fork owner and are denied on the second mirror
      (403), which needs a token for that account.
- [x] **Run free Tinsel Alpha audits for memory, performance and start speed.**
      Tinsel Alpha stopped after a progress trace; the Flint 1.1 free retry
      returned a report and claude-codex verified the low-risk items. The HTTP
      allocation-free host check, launcher `cksum` merge and dead Home-count
      cleanup are implemented; the current loader `b9deb55e…` (1,197,472
      bytes) also carries the sidebar fixes and the default-off channel sort,
      and needs a restart. The rest are measure-first. See the
      [performance note](discord/reference/desktop-perf-audit-2026-12-06.md).
- [x] **Run a free security audit of the desktop loader and install path.**
      The December 2 findings are fixed; no high issue was found. Same-user
      cache trust, parser fuzzing and a fresh `cargo audit` remain. See the
      [security note](discord/reference/desktop-security-audit-2026-12-06.md).
- [x] **Run a free audit of desktop scrolling problems.**
      Flint's retry ranks the default hide/font mutations first, then the
      channel sort and store flush; no measured loader regression. Toggle the
      quiet.json keys or `SLEEPY_NO_STORE_COALESCE=1` and capture an A/B trace
      before changing code. See the
      [scrolling note](discord/reference/desktop-scrolling-2026-12-06.md).
- [x] **Stop the channel list from jumping to the bottom.**
      Turning off the loader's gateway channel-array sort stopped the jump, so
      the sort was the cause. `sortGuildChannels` now defaults off; loader
      `b9deb55e…` (1,197,472 bytes) is installed and needs a restart. See the
      [scrolling note](discord/reference/desktop-scrolling-2026-12-06.md).
- [x] **Check the development Linux manifest for a newer Phoenix build.**
      The development channel serves `0.1.0-dev.20261206022811.g66c2368`
      (build `d63169ef…`, 414,224,112 bytes). The loader is gated to
      2498/`d4213d3f…`, so the tree is staged at
      `discord/build/desktop-100825-dl/` and not installed. See the
      [manifest note](discord/reference/desktop-manifest-2026-12-06.md).
- [ ] **Port the desktop loader to the December 6 build (`d63169ef…`).**
      `sigscan` resolves 11 locators and misses 16, including the HTTP
      transport/responses, host allocator, server tags, store persist and
      count builders. See the [port assessment](discord/reference/desktop-100825-port-2026-12-06.md).
- [x] **Remove older desktop build targets.**
      Only `phoenix-2498` remains; the runtime refuses another build ID and
      the 2334/2383 recipes are gone.
- [x] **Match the voice-hoisting experiment's numeric hash and add the sort gate.**
      The guild-experiment wire shape uses Murmur3 hash `2268936098` in tuple
      slot 0; the matcher accepts it and the gateway logs whether it rewrites
      channel order, forces `channel_hoisting` off or strips the experiment.
      The live test showed the sort caused the bottom jump, so
      `sortGuildChannels` now defaults off. Loader `b9deb55e…` (1,197,472
      bytes) is installed; restart to map it. See the
      [sidebar note](discord/reference/desktop-sidebar-hoist-2026-12-06.md).
- [ ] **Stop the native voice-channel pin.**
      The loader's `channel_hoisting` override and experiment strip are active,
      and the experiment is ruled out as the cause. The native active-now path
      can contain a channel's only row, so a `Div::id` hide or branch flip is
      unsafe without a trace. The live test with the sort off confirmed the pin
      is not the sort or the experiment; the 2498 store also has no
      `channel_hoisting` key. Codex found no verified safe patch for 2498:
      `+0x48` alone is ORed with the candidate count, and Active Now emits
      after the ordinary ranges. The exact gated trace points and pass/fail are
      in the [sidebar note](discord/reference/desktop-sidebar-hoist-2026-12-06.md);
      capture that trace before any patch.
- [x] **Stop the channel list from jumping when you join voice (superseded).**
      The gateway `channel_hoisting` override and the experiment strip did not
      stop the 2498 hoist; the store carries no such key and the native
      active-now path remains. The live check is now the open pin task above.
      See the [hoisting note](discord/reference/desktop-voice-hoisting-2026-12-05.md).
- [x] **Pack the loader's string lists.** Prefix, path, host, marker and Orb
      key lists now ship as newline-delimited blobs instead of 16-byte slice
      headers, and decoration prefixes already covered by the contains checks
      were removed. The loader fell from 1,212,576 to **1,196,768 bytes**
      (`38b384be…`, -15,808 bytes) with the same tests and `sigscan` misses.
      The seed key is unchanged. See the
      [AVX-512 and size note](discord/reference/desktop-avx512-2026-12-04.md).
- [x] **Use AVX-512 and drop loader dependencies.** The gateway declutter
      prefilter uses a runtime-dispatched AVX-512 VBMI table with a scalar
      fallback; the second-byte filter cuts a realistic presence payload from
      9.1 s to 2.1 s per 400 MB, and the AVX path is 36× faster on no-marker
      data. `flub`/`flub-derive` are gone from the loader graph by hand-written
      `Display`/`Error` impls; `flub` is optional for the sigscan-only file
      parser. The five known locator misses were reviewed and are not worth
      locating for this work. See the
      [AVX-512 note](discord/reference/desktop-avx512-2026-12-04.md).
- [x] **Explain the desktop memory spike.** The first start after the embed
      font fix cold-scanned the 467 MB binary for the new
      `scan:font-style-default` key because the seed had no entry for it.
      That faulted about 400 MB of binary pages into RSS (627 MB total). A
      warm-cache restart measured 395 MB RSS / 362 MB PSS with the same
      loader, and VRAM stayed at 70 MB. The seed now ships the 17-entry cache
      (22,147 bytes, `7045b45b…`). A second cold scan happened when the
      `flub` removal changed `phoenix_sigs::SOURCE` and invalidated the old
      seed key; the seed was regenerated with the new key and a fresh start
      reuses all 19 entries. See the
      [memory note](discord/reference/desktop-memory-2026-12-04.md).
- [x] **Hide Orb surfaces everywhere on the desktop.** `declutter.orbs` now
      drives its own `Div` flag, and the matcher covers `orb-`, `orb_`,
      `orbs-`, `orbs_`, `balance-orb`, `balance_orb`, `xgp-orb`, `nitro-orb`,
      `pdp-orb`, and virtual-currency ids. Orb gateway/account keys and the
      `/orb-void`, `/orb-wallet` request paths are stripped or dropped too.
      Loader `38b384be…` (1,196,768 bytes) is installed; the running client maps its previous loader until the next restart; visual
      verification is pending. See the
      [Orb note](discord/reference/desktop-orbs-2026-12-04.md).
- [x] **Hide profile and account badges.** The profile-decoration switch now
      covers `profile-badge`, `profile_badge`, `profile-card-badge`,
      `profile-embed-badge`, `username-badges`, `acct-badge`, `account-badge`
      and the account pop-out badge prompt. The account menu's Edit Profile
      row is hidden too. Generic unread and notification badges stay visible.
      Loader `38b384be…` is installed; visual check is pending. The
      account-menu separators remain: the parent-gated `Div::child` hook
      never matched because the menu applies its ids after its children are
      built, and the global 1 px replacement black-screened the client, so
      both were removed. See the
      [badge note](discord/reference/desktop-profile-badges-2026-12-04.md).
- [x] **Check Sunbird PR 485.** It is an open Sunbird-only `no-telemetry`
      plugin, not loadable by Sleepy. Its route table assumes `/metrics` and
      `/applications/detectable`, while this 2498 tree uses `/metrics/v2` and
      `/applications/non-games/detectable` (plus `/games/detectable`), and its
      exact-path check would miss those subpaths. Sleepy already blocks
      `/science`, `/analytics`, `/metrics`, `/track`, and `/telemetry` by
      prefix and keeps the badge policy; no code was ported. See the
      [PR review](discord/reference/sunbird-pr-485-2026-12-04.md).
- [x] **Fix the embed title layout with the system font.** The title runs were
      measured with the host family and drawn with the desktop family because
      the font write landed after the text style copy. The loader now writes
      the family into `StyleRefinement::default` before that copy, keeping the
      `Div`/`TextBlock` writes as fallbacks. The fix shipped in `d0e82a40…`
      (1,204,752 bytes) and is included in the installed `38b384be…` loader;
      the live visual check is pending. See the
      [embed font note](discord/reference/desktop-embed-font-2026-12-04.md).
- [x] **Run the loader performance, memory and VRAM audit.** `claude-codex`
      hit the Codex weekly 429, so a fresh read-only subagent ran the same
      review. The loader is near its practical floor; the biggest safe win is
      skipping `quietctl.py _prepare` when a client is running (~18.8 ms), then
      launcher forks and per-event allocations. No loader or client changes
      were made. See the
      [audit](discord/reference/desktop-perf-audit-2026-12-04.md).
- [x] **Implement the loader audit's safe wins.** The launcher skips
      `_prepare` while a client runs and reuses an idle prepare stamp; cosmetic
      writes are batched; gateway bytes, URL work, channel keys, log path
      checks and `Div::id` are tightened. The loader is 1,201,880 bytes
      (`fe7cf2fe…`) and package `0.1.0.2498-7` (`a8743b31…`) is built but not
      installed. See the
      [audit and measurements](discord/reference/desktop-perf-audit-2026-12-04.md).
- [ ] **Decide on the remaining audit items.** Seed `by_name` dedupe, warm
      tally digest, Home-count dead code, cosmetic patch batching, locator
      cache schema, HTTP micro-allocations and the SQLite cache-size
      measurement are deferred; each needs measurement or a cache-format bump.
- [x] **Check Sunbird and Command Code after the 2498 update.** Sunbird
      `main` is `6726c2d` (v0.6.8); no new commit or PR closes the five known
      locator misses. Command Code's only Stealth model is
      `stealth/glyph-cluster:free`. See the
      [Sunbird check](discord/reference/sunbird-2026-12-04.md).

- [x] **Verify the Phoenix 2498 release.** Remove the banner jump into the
      tab-slot panic path, move the effect jump to its own absent path, honor
      startup opt-outs, and skip redirected media-cache directories. Stage
      `0.1.0.2498-5` without installing it. See the
      [2498 release verification](discord/reference/codex-final-2026-12-04.md).

- [x] **Retire the 2498 profile-cosmetic task.** Removed with 2498 support. Trace the live effect
      and the remaining decorations and banners. Verify a build-pinned patch
      offline without changing either installed loader or the running client.
- [x] **Kill profile decorations, banners and effects on 2498 (second pass).**
      Ten asset literals are broken at checked RVAs: the preset path, the
      underscore media-proxy path, the clan and guild tag badges, three
      `/banners` builders and the CDN asset-kind entries. Effect video and
      Rive sources under `/assets/content/` are dropped, the Div-id fallback
      covers member and profile-card ids, and the media cache is purged once
      under `.cosmetics-media-v1` because its entries are keyed by asset
      identity, not URL. Package `0.1.0.2498-4` and that round's loader
      (`03aa1d65…`, 1,205,304 bytes) are superseded by `-5`. The final
      review corrects two of the proposed profile-card branches. The live
      visual check is still open.
      See `discord/reference/desktop-2498-2026-12-03.md`.
- [x] **Bump the desktop loader to Phoenix 2498 and drop 2383/2334.** The
      official development build is staged at `desktop-current ->
      desktop-2498` (`0.1.0-dev.20261202182935.gd033504`, build ID
      `d4213d3f…`, binary `92f52aaf…`, package `1c12ce8e…`). The loader is
      `665edf12…` (1,203,176 bytes) and the package is `0.1.0.2498-1`
      (`d943ad6f…`, 365,015,122 bytes); both the rootless and system installs
      are updated.
      Server tags, store persist, the access gate, the GPUI builders and the
      counts resolve; `sigscan` reports only the five known misses. The
      2334/2383 recipes and features are gone.
- [x] **Remove the desktop reaction-image fixes.** The sigs recipe, the
      emoji_url hook and the `sigscan` report entry are deleted; nothing is
      ported to 2498.
- [x] **Apply the final audit's remaining findings in the 2498 bump.**
      The READMEs, CLAUDE.md, AGENTS.md, PKGBUILD, CHANGELOG and references
      are updated for 2498, the stale reports are marked historical, and the
      page-cache restore-failure test is added and passing. The accepted
      `alloc_action`/`owned_bytes` fail-closed aborts stay documented.
- [x] **Final desktop audit.** Ran through claude-codex after the reserved
      claude-command route failed with a provider 400. The desktop release
      blockers (build pin, gate ambiguity, cache revalidation, locale) are
      fixed. See `discord/reference/final-2498-audit-2026-12-03.md`.

- [x] **Bump the desktop loader to Phoenix 2383 and drop 2334.** The 2383
      AppImage `gef01fa9` is staged (`desktop-current -> desktop-2383`, build
      ID `7a082518…`); the loader is `4e9fdf7d…` (1,193,240 bytes) and the
      package is `0.1.0.2383-1` (`fd2cb194…`, 363,213,619 bytes). The
      rootless install is updated; the system install waits for sudo. The
      gating framework defaults to 2383 and keeps `multi-version` for
      `sigscan`. The 2383 GPUI builders resolve; server tags, store persist,
      reaction images and optimistic delete still miss. See the
      [2383 gaps note](discord/reference/desktop-2383-gaps-2026-12-03.md).
- [x] **Find a desktop update to 2498 or make the updater work.** Resolved:
      the public development manifest
      `https://updates.discord.com/distributions/phoenix/manifests/latest?channel=development&platform=linux&arch=x64`
      serves the 2498 package as a brotli-compressed tar. The build is
      staged and verified; the loader re-derivation is the open item above.
      Evidence: `discord/reference/sunbird-067-leads-2026-12-03.md`.
- [ ] **Shrink the launcher and hooks and re-audit with a wider scope.** Gate
      version-specific patches and locators at compile time, apply Sunbird's
      loader lessons without copying its source, and audit unsafe, duplicate
      and unused code plus the earlier security, size and documentation
      checks. Evidence goes in
      `discord/reference/desktop-audit-2026-12-03.md`.
- [x] **Reduce the constant cache writes at the cause.** AGY traced the
  churn to Phoenix's 2-second persist debounce and 2,000 KiB SQLite cache.
  The loader now coalesces flushes to 120 seconds and uses a 16,384 KiB cache;
  a 120-second replay cut disk writes from 24.37 MB to 3.86 MB (-84.2%) and
  the final WAL from 8.36 MB to 3.85 MB. Clean shutdown still flushes;
  `SLEEPY_NO_STORE_COALESCE=1` opts out and `SLEEPY_STORE_PERSIST_SECS` sets
  the interval. The new loader `c646fefe…` (1,200,768 bytes) and seed
  `6052ece8…` (22,761 bytes, key `19:24094da8…`) are installed; the running
  client keeps the old mapping until a restart, so restart only when not in a
  call. See the [2383 note](discord/reference/desktop-2383-2026-12-02.md#store-persist-coalescing).
- [x] **Address the final audit findings.** The desktop security items are
  fixed in `c646fefe…`. The performance audits' applied items
  are linker GC/ICF and `memchr`; the unwind-strip proposal is rejected
  because the panic guard now needs unwinding, and the custom hasher,
  opt-level and nightly proposals are documented as not applied. The only
  open item is the phone install and visual check, which waits for ADB.
- [x] **Prepare the loader for Phoenix 2383.** The GPUI child push is found
  from the call that takes the parent's children field, and the string element
  is found through the sibling that pushes onto the same list. The 2334
  results are unchanged. See the [2383 note](discord/reference/desktop-2383-2026-12-02.md).
- [x] **Drop the emoji host-font exemption on newer builds.** The loader keeps
  the exemption on 2334 and applies the system font to emoji labels on 2383,
  so the next build can show whether the client fixed the glyphs.
- [x] **Fill the Performance switches.** The launcher now adds any missing key
  to an existing `desktop.performance` object, so all six switches stay on;
  a removed field stays removed.
- [x] **Verify Phoenix 2383 on a live client.** The public 2383 AppImage
      `gef01fa9` is now staged and the loader targets it; the exact patches
      and live visual check remain. The December 2 crawl follows.
      A DNS-over-HTTPS crawl of
  `dl.redeem.saarland`, `update.sunbird.tools`, the Sunbird site, the AUR and
  the Vendetta tracker found no 2383; the mirror manifest, both `discord.json`
  files and the site still list 2334. Sunbird's `90b3962` says desktop builds
  are kept by hand and new builds wait for an owner test. PR #378 is a
  plugin-only declutter UI change, not a build. The 2383 AppImage, its exact
  build tag/boost/heartbeat patches and a 2383 seed are pending; the GPUI
  builder and emoji paths are ready. See the
  [2383 note](discord/reference/desktop-2383-2026-12-02.md).
- [x] **Finish the broad AGY audit.** Claude Opus 5.5 reviewed the new
  locators and Gemini 4 Hydrogen audited the full workspace and launcher. The
  applied fixes are the 2334/2383 settings-section cache validator, the
  launcher's `-maxdepth 0` helper check, the seed copy's newer-cache guard,
  the `Div::new` 0x100-byte size check, the oversized-tracking-request drop,
  the anchored `track`/`science` matches and the font helper's `LD_PRELOAD`
  removal. Open items are the iced formatter size cut, UI-detour
  `catch_unwind`, the `alloc_or_oom` trust and the pre-existing ABI notes. See
  the [2383 note](discord/reference/desktop-2383-2026-12-02.md#broad-audit).
- [x] **Reaction emoji at rest (animation dropped).** The quick strip and
  **Add Reaction** keep the still PNG thumbnails that make animated custom
  emoji visible. Message reactions follow Discord's **Freeze animated images**
  setting; the animation hunt is closed. See the
  [reaction note](discord/reference/desktop-emoji-2026-12-01.md).
- [x] **Hide the Guild Powerups Boost Goal card.** The card uses the
  `Div::id(ElementId)` monomorphization, which the two `&str` hooks missed.
  The loader now hooks that entry and hides `boost-goal` and `guild-powerups`
  ids; its default `Boost Goal` literal is blanked as a fallback. Isolated
  start logs the hook and the blank; a live render check follows the restart.
- [x] **Audit the loader, launcher, unsafe code and OWASP paths.** Unused,
  duplicate, unsafe, OWASP, style, startup, size and memory checks are in the
  [December 1 audit](discord/reference/desktop-audit-2026-12-01.md). The audit
  fixed the new ElementId hook's image-descriptor lifetime.
- [x] **Review Sunbird and its latest build.** `main` is `1bd40df` (0.6.0);
  the site still serves the `gbd95647` 2334 AppImage, so no newer build
  exists. The new locator commits and PRs are in the
  [Sunbird review](discord/reference/sunbird-2026-12-01.md).
- [x] **Drop the reaction-emoji animation hunt.** The menu thumbnails stay
  still PNGs so animated custom emoji render; message reactions follow
  **Freeze animated images**. The loader no longer pairs the menu fix with an
  animation patch.
- [x] **Remove the remaining Server Boosts row on desktop.** The
  `GuildBoostGoal` selector now returns its own `None` path, so the sidebar
  row and the Guild Powerups card are never built; the card builder's
  `.flex()` otherwise resets the display after the ElementId hook. The row
  skip and label blank stay as fallbacks. The running client needs a restart
  to map the new loader.
- [x] **Stop the desktop storage heartbeat.** The settings store's heartbeat
  setter was marking `device_prefs.json` dirty every few seconds during a
  call. The loader forces that one change test to the unchanged branch, so
  the value stays in memory and real settings still save. See the
  [audit note](discord/reference/desktop-audit-2026-12-01.md#storage-heartbeat).
- [ ] **Verify voice channel hoisting.** Joining a custom voice channel should
      leave the ordinary list order unchanged. The gateway sorts guild
      `channels` by position; a server position change still controls order,
      so record whether the channel's position changes on join.
- [x] **Publish the desktop tree.** `public-desktop` was force-pushed to the
      mirror as `desktop`; the local branch records the pushed tree.
- [ ] **Verify the system font after the cache change.** A warm start should
      log `system font: <family>` without spawning `fc-match` after the first
      launch. The isolated start logged `system font: sans-serif`; the live
      check follows the restart.
- [ ] **Optional: central font experiment.** The enum-to-family selector at
      `base + 0x9ebe954` is a possible one-place family override, but a
      controlled startup did not call it on the login surface. Keep the
      per-element font writes unless a logged-in visual test proves full
      coverage.
- [x] **Further loader slimming.** Evaluated again on December 1: full `z`
      raises prepare to 17 ms; `panic = "abort"` saves 64 KB but defeats
      `catch_unwind`; seed-only would drop about 150 KB but breaks every
      Discord update until a new seed ships; lld ICF saves 8 KB. No safe cut
      remains without a separate locator helper.
- [x] **Drop the iced formatter from the loader.** The loader now formats the
  few instruction fields the locators parse with a small deterministic
  formatter in `crates/hook/src/x86.rs`; the `intel` feature and
  `IntelFormatter` are gone. The 2383 builder searches are `sigscan`-only.
  The loader is 133,152 bytes smaller at 1,195,848 bytes, and warm prepare is
  4.11–4.19 ms. See the
  [2383 note](discord/reference/desktop-2383-2026-12-02.md#optimization-pass).

## Delivered

- **Desktop security hardening, December 2.** The security audit's Medium/Low
  items are fixed: a null `alloc_or_oom` return aborts cleanly, the Div,
  TextBlock, count and settings detours catch panics, the offline parsers use
  checked shifts/additions, the style intervals are disjoint, cached empty
  scans are rejected, `read_str` rejects low pointers, the PayPal logger uses
  the path component, the font temp file is removed on rename failure, the
  settings lock rejects a symlinked parent, `quietctl` coerces from defaults,
  the launcher checks its app/loader/helper/seed directories and the 20-byte
  ELF header, and the log sink also covers `fopen`/`fopen64`; plain variadic
  `open`/`openat` remain uninterposed. The no-op REST parse and shared style
  lookup were not applied because their benefit is unproven or the coupling
  risk is real. The loader is
  `c646fefe…` (1,200,768 bytes); the seed is `6052ece8…`; the
  `0.1.0.2334-4` package is `0fa67cdb…` (367,942,195 bytes). Warm prepare is
  4.88 ms.

- **Final desktop audits, December 2.** `claude-codex` covered disk activity,
  memory/VRAM and unused code; AGY covered security/docs. The disk fix is
  applied and installed. The security audit found no high desktop issue, but
  lists `alloc_or_oom` null, UI-detour `catch_unwind`, offline parser shifts,
  launcher ownership checks and documentation drift as open. The raw report is
  [the security audit](discord/reference/desktop-security-audit-2026-12-02.md);
  the disk/memory/unused results are in the
  [audit note](discord/reference/desktop-audit-2026-12-02.md).

- **Skill refresh, December 2.** AGY Hydrogen rewrote the
  `desktop-equicord-update` skill with the final loader, seed and warm
  baselines, the 2383 locator notes, the five-miss gate, `cargo audit`, and a
  finish checklist. A second AGY audit returned PASS after fixing one malformed
  command placeholder.
- **Couchpotato publish, December 2.** The `desktop` branch and the mirror
  `desktop` branch are current. The shipped loader is `89f9e1fc…` (1,195,848
  bytes) and the seed is `086e843c…` (22,884 bytes, 26 results, key
  `18:77bd0482…`). The package is `df6a8256…` (367,939,213 bytes).
- **2383 readiness, emoji switch and Performance merge, December 2.** The
  GPUI locator finds the child push by its parent-field write and the string
  element through the sibling that pushes onto the same list, which covers
  build 2383's `memcpy`-first layout. On 2334 the builders still resolve to
  `div_new 0x1639b220`, `push_any 0x16288180` and `str_into_any 0x161d8330`.
  The emoji host-font exemption is now conditional on the 2334 build ID.
  `quietctl.py` fills missing Performance keys in an existing object. The
  settings section also falls back to build 2383's in-place page compare.
  Claude Opus 5.5 reviewed the new locator and its fixes are in: the 2383
  fallback is gated to 2334, the displacement is signed, the sibling choice is
  sorted, fake call sites are skipped, only a direct call is accepted as the
  push, and the search window is clamped. The broad Hydrogen audit then fixed
  the 2334/2383 settings-section cache validator, the launcher's helper
  directory check, the seed copy's newer-cache guard, the `Div::new` size
  check, the oversized-tracking-request drop, the anchored `track`/`science`
  matches and the font helper's preload. Loader `89f9e1fc…` is 1,195,848 bytes; seed `086e843c…` is 22,884 bytes
  with 26 results and key `18:77bd0482…`. Four warm starts after the font
  cache was primed prepared in 4.11–4.19 ms, against 4.12–5.27 ms for the
  previous loader in the same session. The rootless install and the rebuilt `0.1.0.2334-2`
  package carry the new files; the running client keeps its old mapping until
  it restarts. The 10 launcher and settings tests pass. See the
  [2383 note](discord/reference/desktop-2383-2026-12-02.md).
- **Optimization pass, December 2.** The iced-x86 Intel formatter and its
  string tables are replaced by a small deterministic formatter in
  `crates/hook/src/x86.rs`; the `intel` feature is removed and a no-format
  probe was 1,214,328 bytes. The 2383 `div_push_any`/`str_into_any` searches
  are `sigscan`-only, `filter_science` drops without parsing when badge
  tracking is off, `Pattern::matches_at` checks prologues without allocating,
  `seed_path` uses `dladdr`, the tag/boost/stylesheet patches batch their
  writes, and `may_have_declutter` scans once. The loader is 107,280 bytes
  (10.0%) smaller at 1,195,848 bytes, and the seed is 56 bytes smaller at
  22,884. Warm prepare is 4.11–4.19 ms against 4.12–5.27 ms for the previous
  loader under the same load. The loader makes no
  GPU allocation, so VRAM remains a renderer measurement.
- **Auto-update path check, December 2.** A copied 2334 AppImage was run with
  the live store and session, fake audio and video, minimized. It logged
  `updater on=true phoenix=true` and installed the AppImage desktop entry, but
  did not check for or download an update in 120 seconds, and its tray menu
  has no **Check for Updates…** item. The updater uses a signed tester
  manifest behind Cloudflare Access; the remaining trigger is the in-app
  **Check for Updates…** action or a longer schedule. The AppImage-written
  user desktop entry was removed; the packaged hidden entry remains. See the
  [2383 note](discord/reference/desktop-2383-2026-12-02.md#auto-update-path).
- **Loader audit, Boost Goal and storage heartbeat, December 1.** The loader
  hooks the `Div::id(ElementId)` monomorphization and hides the Guild Powerups
  `boost-goal` card; its default label is blanked as a fallback, and the
  sidebar's dedicated `boost-goal` row branch is skipped. The
  `GuildBoostGoal` selector now returns its own `None` path, so the row and
  the Guild Powerups card cannot be built at all. It also forces the settings
  store's heartbeat change test to the unchanged branch, so
  `device_prefs.json` is no longer rewritten every few seconds during a call;
  real settings still save. Current loader `9baa75fc…` is 1,320,920 bytes;
  seed `15617773…` is 23,000 bytes with 28 results and cache key `17:`. A warm
  isolated start reuses 33 locators in 4.93 ms and prepares in 5.14 ms. The
  [December 1 audit](discord/reference/desktop-audit-2026-12-01.md) records
  the full pass. The ElementId hook was also reviewed with AGY Claude Opus
  5.5; the image-descriptor lifetime issue was fixed during the pass.
- **Sunbird review, December 1.** `main` is `1bd40df` (0.6.0); the site still
  serves the `gbd95647` 2334 AppImage, so no newer build exists. New locator
  commits and PRs are in the
  [Sunbird review](discord/reference/sunbird-2026-12-01.md).
- **Newer-build check, December 1.** Sunbird `main` `1bd40df` (release 0.6.0)
  still lists Linux `0.1.0.2334`, and the mirror's `gbd95647` AppImage is
  unchanged at 395,839,992 bytes. No build newer than 2334 exists. See the
  [2334 note](discord/reference/desktop-phoenix-2026-11-28.md).
- **Reaction menu thumbnails, December 1.** PNG plus still mode cleared the
  blank menu icons. You confirmed that both menus stay fixed with the installed
  menu-only update. The offline fixture verifies that other shared-helper
  callers keep their stock image source and animation arguments. See the
  [reaction note](discord/reference/desktop-emoji-2026-12-01.md).
- **Size and lint review, November 30.** Removed the uncalled offline
  file-offset helpers and scoped the `sleepy-quiet` lint allowance to the 14
  style lints its ABI code trips. `opt-level = 3` was 123,448 bytes larger for
  a 0.27 ms A/B warm gain; `panic = "abort"` was 65,208 bytes smaller but loses
  `catch_unwind`. Neither ships. See the
  [final audit](discord/reference/desktop-audit-2026-11-30-final.md).
- **Stream-quality method check, November 30.** Sunbird `b581952` hooks the
  HD gate and the `perks` builder; this loader keeps the requirements-entry
  patch on the same function. Not ported because of the EUPL index and the
  missing logged-in test. Check whether HD options appear after a restart; if
  they do not, add the two hooks next.

- **Friends and DM tag badges, November 30.** The loader takes the client's
  own no-badge branch in the Friends row builder, the Direct Messages row
  builder, both shared tag-list builders, the clan tag list, detail and GPUI
  variants, both row tag components, the DM row's absent-tag path, the DM
  header tag and the shared user record's tag field. The locator checks the
  exact 2334 build ID, the compare bytes, the destination instruction and the
  mapping bounds for all twelve sites. The ineffective shared decoder rename
  is removed. Loader `b9d7a695…` is 1,305,528 bytes; the logged-in render is
  not yet verified.
- **Reaction emoji with the system font, November 30.** The `TextBlock` hook
  no longer writes the desktop family into a label that contains a color
  emoji, so the quick reaction strip keeps the host emoji font. The first
  build had no effect because the `SharedString` reader rejected non-ASCII
  text; it now accepts valid UTF-8 and still rejects binary payloads. See
  [the emoji note](discord/reference/desktop-emoji-2026-11-30.md).
- **Final loader audit, November 30.** 75 workspace tests, Clippy with
  `-D warnings`, the Linux fixture gate, 156 unsafe blocks with documented
  safety comments, no dead code or markers, and the new launcher, settings,
  lock, package-mode and installer fixes. The cached HTTP layout now rechecks
  the header map, response tag and allocator shape; the stream entry is
  bounded by its function; the settings lock is nonblocking and close-on-exec.
  The launcher now checks the data root, writes seeds atomically, accepts only
  a trusted helper and requires an absolute HOME. The package rejects unsafe
  symlinks, special files and capabilities, and the rootless installer checks
  the loader is 64-bit x86 ELF. The live client reports 412 MiB PSS and
  182 MiB VRAM; the loader adds about 1.3 MiB of file-backed mapping. See the
  [final audit](discord/reference/desktop-audit-2026-11-30-final.md).
- **Sunbird evening review, November 30.** `main` is `23fb3af`, one Android
  commit past `99136c2`; 48 open PRs. The Linux fixture lane can be skipped,
  so this tree runs `check-fixture.sh` instead. EUPL-1.2 upstream, MIT here;
  no source is copied. See
  [`sunbird-2026-11-30.md`](discord/reference/sunbird-2026-11-30.md).
- **Mirror update, November 30 evening.** The `desktop` branch was pushed to
  <https://github.com/Couchpotato-sauce/sleepy>; it carries the badge loader,
  the regenerated seed, the final audit and the launcher, settings, package
  and cached-transport fixes.
- **Mirror update, November 30.** The `desktop` branch at `686abcf` was
  pushed to <https://github.com/Couchpotato-sauce/sleepy>; it carries the
  loader source, native loader `db9477b7…`, seed `5b17cf46…` and the new
  reference docs.
- **Build expiry and streamed tags, November 30.** The loader copies the
  Alpha `build_expiry` state function's own "not expiring" return over its
  entry and renames the `primary_guild` and `guild_tag` decoder field names,
  so a restart should clear tags that the compressed `/users` streams kept.
  Loader `db9477b7…` is 1,304,216 bytes, seed `5b17cf46…` is 23,017 bytes,
  warm prepare is 3.80–4.58 ms (median 3.83), and an isolated start logged
  `build expiry: off` and `renamed 2 decoder field names`. The rootless
  install is updated. The package was rebuilt but needs a password for
  `pacman -U`; the logged-in tag render is not yet verified. The decoder
  rename is superseded by the row no-badge patch above; the expiry half stays.
- **System package, November 30.** `discord-phoenix 0.1.0.2334-2` is
  registered with pacman; the app tree is `/opt/discord-phoenix`, the loader
  and seed are `/usr/lib/discord-phoenix`, the launcher and settings CLI are
  `/usr/bin/discord-phoenix` and `/usr/bin/discord-phoenix-quiet`, and the
  package is
  `discord/desktop/arch/discord-phoenix-0.1.0.2334-2-x86_64.pkg.tar.zst`
  (351 MB, ignored by git). The package also ships a hidden
  `com.discord.libdiscord.desktop` entry so an existing dock favorite uses
  the launcher; the favorite now points at `discord-phoenix`. The running
  call kept the previous `/opt` tree; the loader and launcher were replaced
  atomically, and the package tree has the same content.
- **Dock startup, November 30.** The launcher waits for an exiting client
  only when a profile still needs the tag migration. A warm launcher run with
  a client present measured 31 ms versus 5 s when migration is pending.
  Loader `f40f8a0d…` is 1,277,384 bytes; 58 loader tests pass. The response
  filter also watches `/relationships` and `/private-channels`, and the
  gateway and response bounds are 64 MiB, but those changes did not stop the
  streamed user tags; the audit records the follow-up.
- **Tag follow-up, November 30.** The stable `f40f8a0d` loader is installed
  after the experimental encoding, stream-rename and field-table patches
  were reverted. The original cache was restored and both tag key variants
  cleared; the migration marker is set. Tags still return from the
  compressed `/users` streams, so the request stays open.

- **Desktop loader audit, November 30.** Removed the Android hook backend,
  the retired Sentry helper, unused GPUI locators, the unverified Experiments
  state write and dormant logging; tightened ELF, HTTP, gateway, settings and
  file boundaries; and documented the remaining host-ABI limits. The stripped
  loader is 1,277,384 bytes, 25,624 bytes (2%) below the previous build. See
  the [desktop audit](discord/reference/desktop-audit-2026-11-30.md).

- **Phoenix 2334 sidebar audit.** Verified the boost kind omission before
  layout and the missing-position default on channel updates. Voice ordering
  uses a channel-array sort. See the
  [sidebar audit](discord/reference/desktop-sidebar-audit-2026-11-29.md) and
  [full audit](discord/reference/desktop-full-audit-2026-11-29.md).

- **Self-contained loader source.** `discord/desktop/source/` contains the
  hook, sigs, loader and `sigscan` crates and reproduces the shipped loader
  hash with rustc 1.100. Build it with `discord/desktop/source/build.sh`.
- **Host allocator and HTTP response filters.** The allocator locator follows
  the ELF GOT shim to `0x970e711`/`0x97113f9`; a live probe allocated and
  wrote memory, and response bodies are now replaceable. Server and clan tags
  are stripped from fetched messages, profiles and member lists, plus the
  account's own `/users/@me` object. `GUILD_TAGS` features, unknown gateway
  events that update the store, tag Div IDs and the older cache are covered as
  well. See
  [the full audit](discord/reference/desktop-full-audit-2026-11-29.md).

- **Decoration and server-tag options.** The desktop settings page exposes
  them; the defaults strip avatar decorations, nameplates, effects, frames,
  and guild or clan tags. Tests cover the default and off paths.
- **Two separate branches.** `desktop` is this tree; `android` is the
  Android-only tree at `../sleepy-android`. `android-history` and the
  `android-357.6` tag keep the pre-split tree. The public mirror carries
  `desktop` and `android` branches.
- **Desktop-only repository.** The Android APK patch suite, native sink,
  build scripts, phone tools, Android reference notes and the Android skill
  are not part of the desktop tree.
- **Normalized names and style.** Reference documents use lowercase
  kebab-case, Python helpers use snake_case, and the desktop docs follow the
  project Google style rules.
- **Unsafe and OWASP audits.** Every unsafe block has a safety comment and
  the lint is enabled. The audits record host-layout checks, the gateway cap,
  private-file reads and the residual host-ABI risks.
- **Local-file hardening.** Environment paths must be absolute; config and
  cache reads reject symlinks, non-regular files, other owners and oversized
  files; temp files are process-unique with `O_EXCL`; the installer uses
  `umask 077` and owner-only seed and settings files.
- **Dead paint layer removed.** The optional Vulkan layer and the
  `visualHide` setting were not wired into the launcher. The GPUI row hook
  does the hiding; the layer source, binary and switch are gone.
- **Server Boosts section.** The header branch now takes the builder's own
  no-header path at `func + 0x374` with the six-byte `E9 15 01 00 00 90`.
  The previous five-byte jump plus `nop` landed one byte short and crashed at
  `0xffffffffffffff85`. The row branch patch stays.
- **Server Boosts labels.** Exact `Server Boosts`, `Boost Goal` and
  `Boost this server` labels are hidden by `TextBlock`; the section builder
  also takes its no-header and empty-row branches and the shared
  `Server Boosts` literal is blanked. The gateway filter normalizes live
  premium fields.
- **Anchor-based Server Boosts locator.** The label `lea`, no-header exit and
  empty-row exit are found from their own bytes, so the section hide no longer
  depends on fixed function offsets.
- **Server Boosts kind skip.** The sidebar kind-0x0a branch is unconditional,
  so the section is never added to the layout vector; the builder header, row
  and label patches stay.
- **Voice channel order.** The gateway sorts each guild snapshot's `channels`
  array by `position` with the channel id as a tiebreak, forces the per-guild
  `channel_hoisting` setting off in `READY`, `READY_SUPPLEMENTAL` and
  `USER_GUILD_SETTINGS_UPDATE`, and removes the
  `2025-12_voice_channel_hoisting` experiment assignment. See the
  [hoisting note](discord/reference/desktop-voice-hoisting-2026-12-05.md).
- **DM recipient updates keep decorations and tags off.** The gateway filter
  covers `CHANNEL_RECIPIENT_ADD` and `CHANNEL_RECIPIENT_REMOVE` on desktop.
- **Element-hiding review.** Sunbird, Phoenix forks, GPUI inspectors and the
  Valenced/Revenge plugin repositories were checked. The evidence is in
  [`discord/reference/desktop-element-hiding-2026-11-29.md`](discord/reference/desktop-element-hiding-2026-11-29.md).
- **Font cache.** The detected family is stored in
  `$XDG_CACHE_HOME/discord-phoenix/font-family` with a fontconfig stamp. Warm
  prepare is about 3.4 ms; a first start still runs `fc-match` once through an
  absolute path.
- **Smaller loader.** Dependencies build at `opt-level = "z"` and
  `sleepy-quiet` at `s`: 1,277,384 bytes, 19.5% below 1,586,272. A full `z`
  build saves about 56 KB but raises warm prepare to 17 ms.
- **Linux-only audit.** Trampolines publish before the entry patch, failed
  patches leak a page instead of dangling, poll and gateway callbacks
  null-check, and zero-length mapped segments and `swap_words` slots are
  guarded. The loader is Linux `x86_64` only; `sigscan` parses the Linux ELF.
- **Phoenix 0.1.0.2334.** The extracted tree is the only app tree. The 2233
  package and fallback are removed; the 2334 package installs the tree at
  `/opt/discord-phoenix`. The blank first right-click reaction issue is fixed
  by 2334.
- **Quiet logging.** App stdout/stderr, app log files, voice logs, crash
  files and `perf-run.json` go to `/dev/null` unless `SLEEPY_LOG_PATH` names
  a file.
- **Desktop seed and cache.** The install ships a locator seed; the first
  start copies it into the user cache and revalidates every hit.

## Delivery

> Historical 2334 block. The current 101368 loader and package are in the
> current-requests section; Android work lives on the separate `android`
> branch.

- System package `discord-phoenix 0.1.0.2334-4` at `/opt/discord-phoenix`,
  with launcher `/usr/bin/discord-phoenix`, loader and seed under
  `/usr/lib/discord-phoenix`, and settings CLI
  `/usr/bin/discord-phoenix-quiet`.
- User copy at `~/.local` with loader `c646fefe…` (1,200,768 bytes) and
  seed `6052ece8…` (22,761 bytes, 26 results, key `19:24094da8…`) under
  `~/.local/lib/discord-phoenix`; the dock entry Execs the system launcher.
  The package `0fa67cdb…` (367,942,195 bytes) is installed system-wide. The
  running client keeps its old `89f9e1fc…` loader mapping until a restart;
  do not restart during a call.
- Public mirror: <https://github.com/Couchpotato-sauce/sleepy>.
- Reports:
  [`discord/reference/desktop-2383-2026-12-02.md`](discord/reference/desktop-2383-2026-12-02.md),
  [`discord/reference/agy-review-2026-12-01.md`](discord/reference/agy-review-2026-12-01.md),
  [`discord/reference/desktop-audit-2026-12-01.md`](discord/reference/desktop-audit-2026-12-01.md),
  [`discord/reference/desktop-storage-2026-12-01.md`](discord/reference/desktop-storage-2026-12-01.md),
  [`discord/reference/sunbird-2026-12-01.md`](discord/reference/sunbird-2026-12-01.md),
  [`discord/reference/desktop-performance-2026-11-29.md`](discord/reference/desktop-performance-2026-11-29.md),
  [`discord/reference/desktop-safety-2026-11-29.md`](discord/reference/desktop-safety-2026-11-29.md),
  [`discord/reference/desktop-unsafe-2026-11-29.md`](discord/reference/desktop-unsafe-2026-11-29.md),
  [`discord/reference/desktop-owasp-2026-11-29.md`](discord/reference/desktop-owasp-2026-11-29.md),
  [`discord/reference/phoenix-2334-2026-11-29.md`](discord/reference/phoenix-2334-2026-11-29.md),
  [`discord/reference/desktop-tags-2026-11-29.md`](discord/reference/desktop-tags-2026-11-29.md),
  [`discord/reference/sunbird-2026-11-29.md`](discord/reference/sunbird-2026-11-29.md).

## Validation

- December 2 pass: `discord/desktop/source/build.sh` passes the workspace
  tests and Clippy with `-D warnings`; `sigscan check` reports the same five
  known misses and `ok` for every other locator. The GPUI builders still
  resolve to `div_new 0x1639b220`, `push_any 0x16288180` and
  `str_into_any 0x161d8330`, so the 2383 shape work does not change 2334.
  `cargo test -p sleepy-quiet` reports 61 passed; Clippy is clean. The store
  persist scan reports `ok` on 2334 and the loader and seed are
  `c646fefe…` (1,200,768 bytes) and `6052ece8…` (22,761 bytes, 26 results, key
  `19:24094da8…`). A warm sandbox start prepared in 4.88 ms, including the
  136 µs store persist scan; the previous loader prepared in 4.11–4.19 ms.
  The package `discord-phoenix 0.1.0.2334-4` (`0fa67cdb…`, 367,942,195 bytes)
  is installed system-wide and the rootless copy has the same loader and
  seed. The store persist replay cut disk writes from 24.37 MB to 3.86 MB in
  120 seconds. The running client still maps `89f9e1fc…`, so restart when not
  in a call. The 2383 AppImage is not on the public mirror yet; see the
  [2383 note](discord/reference/desktop-2383-2026-12-02.md).
- December 1 pass: 81 debug workspace tests (7 hook, 12 sigs, 62 quiet) and
  19 release hook/signature tests pass; Clippy is clean with `-D warnings`.
  `check-fixture.sh` accepts exactly the five known misses.
  `check-reaction-images.sh` passes the menu-only PNG route, all three
  animation arguments, the non-menu path and the stock opt-out.
- Loader `9baa75fc…` is 1,320,920 bytes; seed `15617773…` is 23,000 bytes
  with 28 results and cache key `17:`. A warm isolated start reuses all 33
  cached locators in 4.93 ms and prepares in 5.14 ms. A cold start found 28
  locators in 1.18 s and wrote the seed. The isolated start logs the ElementId
  hook, the Boost Goal label blank, the `boost-goal` row skip, the goal
  selector `None` path and the heartbeat setter skip.
- The package `discord-phoenix 0.1.0.2334-2` (`ca1b31eb…`) is installed; its
  loader and seed match `9baa75fc…` and `15617773…`. The rootless copy has the
  same files.
- Settings tests: 10 pass, including section-write rejection, sparse defaults,
  lock mode, first-write directory creation, the dead-key listing, malformed
  settings, preference-mode tightening and an explicit Performance rollback.
  The reload cache keys on inode and ctime.
- Live client: PSS 347,132 KiB, RSS 383,732 KiB, anonymous 106,960 KiB,
  file-backed 276,764 KiB, swap 0. The GPU reports 1,748 MiB used
  system-wide; the loader allocates no GPU memory.
- Launcher helper: 18.5 ms median; a warm launcher with a client present
  remains about 31 ms. Python `-S` and `-E` do not change the helper cost.
- The prior loader and package measurements remain below as history.

- `cargo test -p sleepy-quiet`: 59 passed.
- `cargo clippy -p sleepy-quiet --all-targets -- -D warnings`: clean.
- `cargo test --release -p phoenix-hook -p phoenix-sigs`: 6 and 9 passed.
- `cargo clippy --release -p phoenix-sigs -p sigscan -- -D warnings`: clean.
- `sigscan check`: all locators pass except the five known misses; the host
  allocator reports `alloc 0x970e711, dealloc 0x97113f9`.
- Isolated starts with the final loader: 5 locators reused and 24 found on
  the cold run; `build expiry: off` and `server tags: renamed 2 decoder field
  names`; no fatal signal; warm prepare 3.80–4.58 ms over 3 runs (median
  3.83; build expiry about 115 µs, tag fields about 160 µs).
- Build expiry and tag locators on the 2334 file image: state
  `0x1a1b5fe0`, tail `0x1a1b5fe6`; tag literals `0x291f56a` and `0x2a5e9fe`.
- System package: rebuilt as `discord-phoenix 0.1.0.2334-2`; its loader and
  seed match `db9477b7…` and `5b17cf46…`. `pacman -U` needs a password and
  was not run; the running client still maps the previous
  `/usr/lib/discord-phoenix/libphoenix.so`.
- Rootless install: `~/.local/lib/discord-phoenix` has loader `db9477b7…`
  and seed `5b17cf46…`.
- Cache migration: three synthetic tests cover batched TEXT/BLOB migration,
  the legacy off switch and a busy client, and nonblocking FIFO rejection.
  On a read-only copy of the live profile, 1,171 non-null `primary_guild`
  objects and 16 `GUILD_TAGS` features reached zero.
- Live cache migration: with no client running, the installed
  `discord-phoenix-quiet _prepare` wrote `.server-tags-v3` with mode `0600`
  and cleared the live `primary_guild` and `GUILD_TAGS` counts to zero;
  SQLite `quick_check` returned `ok`.
- Tag path tests: `/relationships` and `/private-channels` responses clear
  `primary_guild`, and the gateway and response bounds are 64 MiB.
- Launcher timing: 31 ms with the migration marker and another client
  present, versus 5.0 s when the marker is missing and the wait is needed.
- The previous loader repopulated 801 user and 73 message tag rows after the
  live migration.
- Tag follow-up: a fresh database and clean marker still produced 800+
  `primary_guild` user rows. The `/users` body is the stream variant; its
  chunks are compressed. Identity encoding patches, a key rename inside
  streamed chunks, and dropping every replaced gateway payload all left
  old-key rows. The experimental patches are reverted and the stable
  `f40f8a0d` loader is installed.
