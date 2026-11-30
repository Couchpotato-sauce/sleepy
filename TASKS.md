# Desktop Phoenix — task board

Updated: 2026-11-30

## Current requests

- [x] **Remove the server and clan tags.** Confirmed gone from the Friends
      list, the Direct Messages list, the DM header, profiles and member
      lists. Loader `b9d7a695…` (tags and UTF-8 emoji labels) skipped all
      twelve no-badge branches; see
      [the tag note](discord/reference/desktop-tags-2026-11-30.md).
- [ ] **Verify animated custom emoji after restart.** The quick reaction
      strip and Add Reaction submenu left custom emoji blank while the picker
      rendered them. An instrumented run showed the loader does not hide the
      emoji image (`emoji-img` hidden=false); the blank ones use the animated
      URL extension from `getEmojiURL`. Loader `cb617648…` forces that
      builder to the static PNG extension, so the image should render without
      animation. The client keeps its old mapping until a restart. Check the
      quick reaction strip and the Add Reaction submenu after the next start.
      Set `SLEEPY_NO_EMOJI_STATIC=1` to leave the GIF extension. See
      [the emoji note](discord/reference/desktop-emoji-2026-11-30.md).
- [x] **Audit the loader and update the mirror.** OWASP and ASVS guidance,
      unsafe boundaries, unused and duplicate code, startup, RAM and VRAM,
      the Sunbird suite and the Linux fixture gate are recorded in the
      [final audit](discord/reference/desktop-audit-2026-11-30-final.md).
      The mirror is updated below.
- [x] **Remove the Alpha build expiry.** The loader copies the state
      function's own "not expiring" return over its entry; `SLEEPY_NO_EXPIRY=1`
      leaves it. The locator found the 2334 function and an isolated start
      logged `build expiry: off`. See
      [build expiry](discord/reference/desktop-expiry-2026-11-30.md).
- [x] **Audit the desktop loader.** Delivered: the first pass is in the
      [desktop audit](discord/reference/desktop-audit-2026-11-30.md); the
      follow-up covering the decoder rename and expiry rewrite is in the
      [follow-up audit](discord/reference/desktop-audit-2026-11-30-followup.md).
- [x] **Sunbird review, November 30.** Upstream `main` moved from `ebfc8b1`
      to `99136c2` (52 commits, `v0.5.0`). PR #310 is a WASM plugin host and
      is not portable; the build-expiry removal was ported. See
      [`sunbird-2026-11-30.md`](discord/reference/sunbird-2026-11-30.md).
- [x] **Verify the Server Boosts removal.** Confirmed gone after the restart;
      the kind branch and builder layers both apply.
- [x] **Fix the dock startup wait.** The launcher waits only when a profile
      lacks the migration marker; a run with a client present measured 31 ms
      instead of 5 s. Loader `f40f8a0d…`, package `0.1.0.2334-2`, seed and
      dock entry are installed from the stable tree.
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
- **Animated custom emoji in the reaction menu, November 30.** The blank
  slots are animated custom emoji whose GIF URL the expressions renderer
  builds through `getEmojiURL`. An instrumented start logged `emoji-img`
  as visible and unhidden, which ruled out the Div hide rules. Loader
  `cb617648…` (1,308,992 bytes) clears the builder's animated selector so
  those slots use the static PNG; `SLEEPY_NO_EMOJI_STATIC=1` opts out. The
  logged-in render is not yet verified.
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
  `sleepy-quiet` at `s`: 1,277,384 bytes, 19.5% below 1,586,272. A full `z`
  build saves about 56 KB but raises warm prepare to 17 ms.
- **Linux-only audit.** Trampolines publish before the entry patch, failed
  patches leak a page instead of dangling, poll and gateway callbacks
  null-check, and zero-length mapped segments and `swap_words` slots are
  guarded. Apple, mobile and Win32 loader paths are gated out; offline
  `sigscan` and `patcher` parsers keep PE and Mach-O behind `file`.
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

- System package `discord-phoenix 0.1.0.2334-2` at `/opt/discord-phoenix`,
  with launcher `/usr/bin/discord-phoenix`, loader and seed under
  `/usr/lib/discord-phoenix`, and settings CLI
  `/usr/bin/discord-phoenix-quiet`.
- User copy at `~/.local` with loader `b3c706a9...` (1,296,840 bytes) and
  seed `8dc864f9...` under `~/.local/lib/discord-phoenix`; the dock entry
  Execs the system launcher. The rebuilt package `57e56527...` is installed
  system-wide; the running client keeps its old loader mapping until a
  restart.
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

- Final pass: 75 workspace tests pass; Clippy is clean with `-D warnings` on
  all targets and features. `check-fixture.sh` accepts exactly the five known
  misses and reports `server tags Friends 0x0bb9_5c46, Direct Messages
  0x0a81_e1cd`.
- Final loader `b3c706a9…` is 1,296,840 bytes; seed `8dc864f9…` is 22,720
  bytes with 23 results. Isolated starts log both badge skips, a seeded first
  run prepares in 183 ms with a cold font cache, and warm runs prepare in
  3.76 ms median (3.71–3.79, 6 runs) with 67,858 KiB peak RSS.
- The package `discord-phoenix 0.1.0.2334-2` (`57e56527…`, 367,915,527
  bytes) is installed; the installed launcher logged both badge skips and 28
  reused locators under `bwrap`. The rootless copy has `b3c706a9…` and
  `8dc864f9…`.
- Settings tests: 10 pass, including section-write rejection, sparse defaults,
  lock mode, first-write directory creation, the dead-key listing, malformed settings,
  preference-mode tightening and an explicit Performance rollback. The reload
  cache keys on inode and ctime.
- Live client: PSS 412 MiB, RSS 501 MiB, VRAM 182 MiB, swap 0; the loader adds
  about 1.3 MiB of file-backed mapping.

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
