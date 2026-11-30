# Desktop Phoenix — task board

Updated: 2026-11-30

## Current requests

- [x] **Fix the remaining server and clan tags and audit the desktop loader.**
      Delivered: tag clearing covers gateway updates, fetched bodies, tag
      elements and each profile cache; unused code, size, unsafe contracts,
      OWASP controls, documentation style and Sunbird changes are recorded in
      the [desktop audit](discord/reference/desktop-audit-2026-11-30.md). The
      logged-in tag check remains under the restart item.
- [x] **Verify the Server Boosts removal.** Confirmed gone after the restart;
      the kind branch and builder layers both apply.
- [ ] **Restart and verify server and clan tags.** Loader `29ce7dcf…` and
      seed `388a4e11…` are installed, but the running client still maps the
      earlier loader inode; a restart is required. The start should log
      `host allocator ready`. Gateway and HTTP payloads lose the tag fields,
      `GUILD_TAGS` features are removed, the tag Div elements are set to
      `display: none`, and unknown gateway events with tag or cosmetic fields
      are parsed and stripped. **Server tags** (`serverTags`, with legacy
      `clanTags` accepted) is on by default. The first launch also removes
      old tag fields and tag features from each profile's `cache.sqlite` and
      writes a `.server-tags-v3` marker in that profile's store directory;
      the migration is skipped when **Server tags** is off. Fully quit every
      running client before launching, or the launcher skips the migration
      while another `discord-phoenix` process is still exiting. The 09:23
      start loaded the new loader but skipped the migration for that reason.
- [x] **Sunbird and memory review.** Upstream tip `ebfc8b1` was checked. The
      parallel `find_in` change saves about 100 ms on a cold prepare but adds
      25,720 bytes and a constructor thread; it was measured and left out.
      No safe steady-state memory cut was found. See
      [`discord/reference/sunbird-2026-11-29.md`](discord/reference/sunbird-2026-11-29.md).
- [ ] **Verify voice channel hoisting.** Joining a custom voice channel should
      leave the ordinary list order unchanged. The gateway sorts guild
      `channels` by position; a server position change still controls order,
      so record whether the channel's position changes on join.
- [x] **Publish the desktop tree.** `public-desktop` was force-pushed to the
      mirror as `desktop`; the local branch records the pushed tree.
- [ ] **Verify the system font after the cache change.** A warm start should
      log `system font: <family>` without spawning `fc-match` after the first
      launch.
- [ ] **Optional: central font experiment.** The enum-to-family selector at
      `base + 0x9ebe954` is a possible one-place family override, but a
      controlled startup did not call it on the login surface. Keep the
      per-element font writes unless a logged-in visual test proves full
      coverage.
- [ ] **Further loader slimming.** Evaluated: full `z` raises prepare to
      17 ms; `panic = "abort"` saves 64 KB but defeats `catch_unwind`;
      seed-only would drop about 150 KB but breaks every Discord update until
      a new seed ships; lld ICF saves 8 KB. No safe cut remains without a
      separate locator helper.

## Delivered

- **Desktop loader audit, November 30.** Removed the Android hook backend,
  the retired Sentry helper, unused GPUI locators, the unverified Experiments
  state write and dormant logging; tightened ELF, HTTP, gateway, settings and
  file boundaries; and documented the remaining host-ABI limits. The stripped
  loader is 1,276,864 bytes, 26,144 bytes (2%) below the previous build. See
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
  array by `position` with the channel id as a tiebreak. The
  `2025-12_voice_channel_hoisting` experiment only styles the row and is not
  patched.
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
  `sleepy-quiet` at `s`: 1,276,864 bytes, 19.5% below 1,586,272. A full `z`
  build saves about 56 KB but raises warm prepare to 17 ms.
- **Linux-only audit.** Trampolines publish before the entry patch, failed
  patches leak a page instead of dangling, poll and gateway callbacks
  null-check, and zero-length mapped segments and `swap_words` slots are
  guarded. Apple, mobile and Win32 loader paths are gated out; offline
  `sigscan` and `patcher` parsers keep PE and Mach-O behind `file`.
- **Phoenix 0.1.0.2334.** The extracted tree is the only app tree. The 2233
  package and fallback are removed. The blank first right-click reaction
  issue is fixed by 2334.
- **Quiet logging.** App stdout/stderr, app log files, voice logs, crash
  files and `perf-run.json` go to `/dev/null` unless `SLEEPY_LOG_PATH` names
  a file.
- **Desktop seed and cache.** The install ships a locator seed; the first
  start copies it into the user cache and revalidates every hit.

## Delivery

- Installed at `~/.local` as `discord-phoenix` with loader
  `29ce7dcf...` (1,276,864 bytes) and seed `388a4e11...` under
  `~/.local/lib/discord-phoenix`.
- Public mirror: <https://github.com/Couchpotato-sauce/sleepy>.
- Reports:
  [`discord/reference/desktop-performance-2026-11-29.md`](discord/reference/desktop-performance-2026-11-29.md),
  [`discord/reference/desktop-safety-2026-11-29.md`](discord/reference/desktop-safety-2026-11-29.md),
  [`discord/reference/desktop-unsafe-2026-11-29.md`](discord/reference/desktop-unsafe-2026-11-29.md),
  [`discord/reference/desktop-owasp-2026-11-29.md`](discord/reference/desktop-owasp-2026-11-29.md),
  [`discord/reference/phoenix-2334-2026-11-29.md`](discord/reference/phoenix-2334-2026-11-29.md),
  [`discord/reference/desktop-tags-2026-11-29.md`](discord/reference/desktop-tags-2026-11-29.md),
  [`discord/reference/sunbird-2026-11-29.md`](discord/reference/sunbird-2026-11-29.md).

## Validation

- `cargo test -p sleepy-quiet`: 57 passed.
- `cargo clippy -p sleepy-quiet --all-targets -- -D warnings`: clean.
- `cargo test --release -p phoenix-hook -p phoenix-sigs`: 6 and 7 passed.
- `cargo clippy --release -p phoenix-sigs -p sigscan -- -D warnings`: clean.
- `sigscan check`: all locators pass except the five known misses; the host
  allocator reports `alloc 0x970e711, dealloc 0x97113f9`.
- Isolated starts: seed reused, warm prepare median 3.38 ms (3.18–3.75 ms)
  over 7 runs versus 3.63 ms for the previous loader, no fatal signal, both
  Server Boosts layers applied, `host allocator ready`, and exactly the five
  expected locator misses.
- Cache migration: three synthetic tests cover batched TEXT/BLOB migration,
  the legacy off switch and a busy client, and nonblocking FIFO rejection.
  On a read-only copy of the live profile, 1,171 non-null `primary_guild`
  objects and 16 `GUILD_TAGS` features reached zero.
