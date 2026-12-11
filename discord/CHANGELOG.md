# Changelog

This changelog follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the [Google developer documentation style guide](https://developers.google.com/style).

## [Unreleased]

### Changed

- Your desktop profile no longer draws its section divider lines: the loader takes the profile view's own empty-divider return, and the patch applies again with **Profile dividers** on the next launch.
- Your Sleepy settings page writes each switch action at the host's real `0x240` field inside the `0x258`-byte Switch, so the page can open and its toggles remain inside the value the host copies.
- Your Checkpoint 2026 hiding now covers hosted and CamelCase ids, the account checkpoint menu and its list item, and the hosted profile entrypoint, while `checkpointed` stays visible.
- Your desktop runs Phoenix 2.0.101441 (Canary) only: the tree is `desktop-current -> desktop-101441`, the loader is `ad380c67…` (1,196,384 bytes) with seed `fa9720ca…` (32,487 bytes, 19 entries), and package `0.1.0.101441-1` (`6d302538…`) is built. The access gate moves to `0xff104a4`, the settings page and GPUI builders take new recipes, and the nine tag branches, store-persist sites and boost header are re-derived. See the [101441 note](reference/desktop-101441-2026-12-11.md).
- Your channel list keeps its stock reveal and scroll routes: the loader no longer patches the channel-list marker, scroll seek, second reveal or layout animation, and `SLEEPY_NO_CHANNEL_SCROLL` is gone. The gateway still disables channel hoisting.
- Your Android client runs Discord 359.9 Alpha (359209): the OkHttp chain proceed is `y0`, the fourth stats registration is `jg/p`, and the libapp access evaluator is at `0x217b834`. The unsigned APK is 249,348,224 bytes (`fb4d9bc2…`); the 359.7 artifact is removed. See the Android note in that branch.
- Your cached user, message and guild rows lose old server tags and decorations once more: the tag migration marker is now `.server-tags-v4` and the decoration marker `.decorations-v3`, so the next launch re-cleans each profile cache before Discord starts.
- Your profile no longer shows the Checkpoint 2026 card or its leftover section dividers, the server dropdown no longer offers Server Boost, and the Nitro, Shop, Gift, Subscription and Family rows are hidden from Settings under the existing switches.
- Your desktop drops the Phoenix telemetry host `dc-telemetry`, the Dads beacons and nested shop/monetisation routes, and matching of tracking query keys now ignores case. The real voice-message composer id, the boost progress bars, `accent_color` and `premium_since` are hidden by their existing switches.
- Your loader releases a canceled streamed request's pending chunk and its end item through the host vtables, and the collector reserves exactly the incoming chunk so it cannot grow far past the 16 MiB cap.
- Your desktop re-cleans a profile cache after you turn **Server tags** or **Profile decorations** back on: a disabled filter clears its migration marker so the next idle start runs the cleanup again.
- Your Div, ElementId and SharedString readers reject pointers above the canonical user range before reading them, and the message-badge style write uses a checked offset.
- Your Android patcher trusts only the repository-pinned split sums, refuses symlinks in split trees, requires a pinned APK digest and writes patched files atomically.
- Your Android sink skips the per-batch deep clone when a UI batch ends unchanged.
- Your `TextBlock` staff label hooks on 101441 through the new 24-byte prologue; the composer gift button stays stock.
- Your Server Boosts section leaves no blank header: the sidebar takes the renderer's own no-header branch, `bp-` powerups ids and tuple-built boost rows use the full hide classifier, and `SLEEPY_NO_BOOST_HEADER=1` opts out.
- Your profile popout no longer shows the Checkpoint 2026 promo card or its section dividers: `profile-checkpoint-` ids are promo rows and `profile-live-divider`, `profile-voice-divider` and `profile-stream-divider` are hidden by the new **Profile dividers** switch (default on).
- Desktop and Android support only their current builds now. Desktop accepts Phoenix 2.0.101441 and removes the 101368 recipes and trees; Android accepts 359209 and removes the 359207 tree, archived APKs, older downloads and `reference/legacy`.
- Your desktop uses less memory: the SQLite cache defaults to 8 MiB, large filtered payloads trim free pages once a minute, HTTP bodies skip JSON parsing when they carry no filter markers, and streamed collection stops at 16 MiB. See the [memory note](reference/desktop-memory-2026-12-10.md).
- Your loader is `f1cf32cc…` (1,196,560 bytes) with seed `fa9720ca…`; package `0.1.0.101441-1` (`f39d7577…`) is built and the rootless install carries it.
- Your reply previews and message history no longer show server tags or leaked profile cosmetics: the 101368 tag recipe takes all eight host no-badge branches, and the HTTP detour now collects the streamed response body, runs the filters when the stream ends and returns one filtered chunk. Set `SLEEPY_NO_STREAM_FILTER=1` to leave streamed bodies untouched. See the [101368 note](reference/desktop-101368-2026-12-10.md).
- Your desktop uses less memory: the loader trims free arena pages once after `READY` and then at most every `SLEEPY_TRIM_SECS` seconds (default 600, `0` disables), and `SLEEPY_SQLITE_CACHE_KIB=8192` halves the SQLite page cache. See the [memory note](reference/desktop-memory-2026-12-10.md).
- Your loader is smaller without new behavior: `build.sh` links with lld `--icf=all` when available, folding about 7.4 KB. The 101441 loader is `f1cf32cc…` (1,196,560 bytes) with seed `fa9720ca…` (32,487 bytes, 19 entries); package `0.1.0.101441-1` (`f39d7577…`) is built.
- Your reply previews no longer show server tags: the message badge and preview-tag gates now take the host's untagged branches before any tag clone, and the reply-preview tag component gate (0x10d2bada), profile-card and command/thread tag ids are server-tag surfaces too, and the next launch re-cleans cached rows.
- Your warm launcher now checks the prepare stamp before scanning for a running client, so it skips `pgrep`, the `/proc` walk and the crash/voice-log cleanup; the path checks are batched into one `stat` per group. The fixture warm path fell from about 15.5–16.5 ms to 6.6–7.0 ms (about 2.4x), and 14 launcher tests pass. See the [launcher note](reference/desktop-launcher-opt-2026-12-10.md).
- You run Phoenix 2.0.101441 (Canary) only: the tree is `desktop-current -> desktop-101441`, the loader refuses any other build, and it opens the access gate at `0xff104a4`. The HTTP transport, host allocator, store persist, pending and relationship counts, page-25 settings tab and server-tag branches are ported. The loader is `f1cf32cc…` (1,196,560 bytes) with seed `fa9720ca…` (32,487 bytes, 19 entries); package `0.1.0.101441-1` (`f39d7577…`) is built. See the [101441 note](reference/desktop-101441-2026-12-11.md).
- Your reply previews no longer show server tags: the reply builder's `reply-badge` element is a server-tag id, so the pill is hidden with the other tag surfaces.
- Your loader finds the message-badge Div builder by its prologue and `out+0x188` copy, and it hooks all three `NamedInteger` id monomorphizations on 101368.
- Your loader reads the HTTP request's header map from the `rep movsq` copy and intersects the allocator shims' static sets, so request and response filters and the host allocator stay on for 101368.
- Your HTTP detour returns an empty future instead of panicking when its install invariant is missing, and the log and settings files open close-on-exec.
- Your channel list does not build the Active Now section: the loader sets `ACTIVE_CHANNELS_REMOVED` on guild channels, and `hideActiveNow` turns it off. The joined-channel hoist is handled separately below.
- The gateway channel-array sort is off by default; set `sortGuildChannels` to `true` only to test snapshot reorder handling.
- Your loader checks blocked hosts without a per-request lowercase copy; the HTTP gate compares case-insensitively and keeps the blocked lists static.
- The HTTP channel-list filter marks bare guild channel arrays for Active Now removal and preserves their other flag bits.
- The HTTP host check handles bracketed IPv6 host literals instead of splitting them at the first colon.
- Your loader checks gateway names and data, HTTP methods and bodies, Div ids and pending-count ids for null, low or overflowing pointers before reading them, and treats a failed check as an empty value instead of a fault.
- Your launcher computes the idle checksum stamps in one `cksum` call and falls back per file for missing or ambiguous inputs.
- The settings helper's checksum stamps open each file with `O_NOFOLLOW` and cap it at 1 MiB instead of following a swapped symlink.
- Your `quiet.json` command-line helper knows `sortGuildChannels` and `hideActiveNow`, matching the loader defaults.
- Your loader no longer carries the pre-2498 Home-count hook; the 2498 shared count already covers Home, and the offline locators stay for `sigscan`.
- The loader supports Phoenix 2.0.101368 only; the 101081, 2498 and 100825 recipes and trees are gone. Both `Div::id(ElementId)` monomorphizations are hooked, so the Guild Powerups/Server Boosts card and the other ElementId rows take the hide rules.
- The channel row's `voice-summary` element and the `voice-category-anchor` ids are hidden by `declutter.voiceSummary` (default on), so people joining and leaving a VC no longer resize the row or move the list. Set the key to `false` to restore both.
- Your voice channel list stays still on join and leave: the loader clears the 101368 channel-list `+0xcb` marker, the `channel-list-scroll` seek, the second reveal registration and the `channel-list-layout` animation. `SLEEPY_NO_CHANNEL_SCROLL=1` restores the stock routes.
- Server tags stay hidden on the new badge surfaces: the Div filter covers the `guild-badge`, `gp-guild-badge`, `guild-header-badge`, `guild-tag-badge`, `clan-badge`, `tag-pill`, `pinned-first-message-tag` and `fw-voice-user-tag` ids, and the ClanTag render takes Phoenix's own empty-element path.
- Your message tag pills no longer draw: the loader forces the message badge builder's untagged branch and the later `gp-preview-tag` gate to each host absent path, hooks the shared `ElementId::Name` div builder for the exact `gp-guild-badge` id, and hides the stack-built `NamedInteger` tuple ids from the DM and Friends builders. See the [server tags note](reference/desktop-server-tags-2026-12-09.md).
- Your Div hide rules see every `ElementId` name form now: inline names, heap names and static names all decode, so generated ids such as `server-tag-command-…` are matched instead of skipped.
- Your embeds share one font while the system font is on: the loader swaps `gg sans` and `ABC Ginto` families in `Font.family` on entry to `TextSystem::resolve_font`, before GPUI's caches, so every title run measures and paints with the desktop family. Code blocks keep `gg sans mono` and stay monospaced. See the [embed font note](reference/desktop-embed-font-2026-12-09.md).
- The loader no longer resolves `fc-match` through `PATH`; without an absolute fontconfig binary it uses the generic family.
- Your `quiet.json` must be owner-only: a group- or world-readable settings file is ignored and the defaults apply. The loader and settings helper still create it `0600`.
- Empty locator results are reused as recorded misses, cutting the warm prepare from 23–26 ms to 2.98–3.35 ms with the packaged seed.
- `serde_json` is 1.0.157 and `serde` is 1.0.230, clearing three RUSTSEC advisories and the yanked 1.0.229 family; `cargo audit` is clean.
- The unused `message json` locator and the stale exact cosmetic asset patch list are removed; profile decorations still hide through the HTTP, gateway and Div-id filters.
- Package `0.1.0.2498-7` shipped the 1,201,880-byte optimized loader (`fe7cf2fe…`); it is superseded by the current `0.1.0.101368-8`. See the [loader optimization note](reference/desktop-perf-audit-2026-12-04.md) for hashes and gates.
- The 101081 loader kept the embed font, Orb, profile-badge and voice-hoisting fixes, the AVX-512 prefilter, the HTTP host allocation fix, the launcher checksum merge, the dead Home-count cleanup, the numeric guild-experiment hash, the `sortGuildChannels` gate and the full 101081 port; it was `d9d1d005…` (1,209,760 bytes), with seed `31b13f4f…` (22,892 bytes, 18 entries). Package `0.1.0.101081-14` (`e610a772…`, 362,459,544 bytes) carried it.
- The gateway host call and HTTP poll fail closed when the host panics, more than two `Div::id` candidates leave the hooks stock, and code patches clear execute permission while writable.
- Your loader no longer carries the retired Windows calling-convention paths: the Win64 argument, prologue and pattern variants and the PE `.pdata` lookup are removed, the System V results are unchanged, and `sigscan check` still reports only the five known misses. See the [cleanup note](reference/desktop-win64-cleanup-2026-12-09.md).
- Your loader logs when it rewrites channel order, forces `channel_hoisting` off or strips the voice-hoisting experiment.
- The gateway declutter prefilter checks 64 bytes at a time with AVX-512 VBMI when the CPU supports it, and uses a second-byte filter before the marker loop; the scalar path remains for other CPUs. See the [AVX-512 note](reference/desktop-avx512-2026-12-04.md).
- The loader no longer builds `flub` or `flub-derive`; `phoenix-hook` and the gateway registry use hand-written `Display`/`Error` impls, and `flub` is optional for the sigscan-only file parser.
- The loader's string lists are packed into newline-delimited blobs, and the decoration prefixes that the existing contains checks already covered are removed. The loader is 15,808 bytes smaller than the `980c1047…` build.
- The 1 px divider child hook was removed after it left the client with a black screen; the account-menu separators remain.
- The launcher skips `quietctl.py _prepare` while a client is running and reuses a prepare stamp on idle launches; a changed helper, `quiet.json`, `device_prefs.json`, profile set or missing migration marker re-runs it.
- Gateway events are parsed once from bytes, the declutter prefilter table is built at compile time, URL cleaning lowercases the host once and skips percent-decoding keys without `%`, and guild channel sorting parses each id once.
- Cosmetic patch sites are verified first and written in one batch, so the nine-page set no longer re-reads `/proc/self/maps` for every site.
- The optimized loader prepares in 3.81 ms median in the seeded sandbox, and cosmetic asset patching fell from 922 µs to 165 µs.
- The idle prepare stamp records the helper checksum and each profile's cache state, and a malformed `quiet.json` no longer forces the helper on every launch.
- The file-open interposers use one `/discord-phoenix/` gate, and `Div::id` loads its flags once and skips the host style call when it has nothing to write.
- The 2498 GPUI builder locator finds `div_new` by scanning back from the Developer Mode anchor for a `Location` static, and accepts the `memcpy`-first child push and sibling string-element shape.
- The 2498 access gate resolves through the outlined disp32 compare, and the relationship tally uses five words instead of eight.
- The 2498 store-persist recipe moves the dirty debounce from 2 seconds to 120 seconds and the SQLite page cache from 2,000 KiB to 16,384 KiB.
- Your profile decorations, banners and animated effects are stripped on 2498, including the `_id`/`_sku_id` variants and your own profile; cached decoration fields are cleared once and decoration layers are hidden by id as a fallback.
- The stripped loader is 128 KB smaller than the 2383-pass build and prepares in about 4.9 ms: a built-in instruction formatter replaces the iced Intel formatter, the 2383 builder search compiles only into `sigscan`, and the hot filters allocate less.
- Your cache database is written less often: on Phoenix 2334 the loader coalesces store persist flushes from 2 seconds to 120 seconds and enlarges the SQLite page cache, which cut disk writes by 84% in a 120-second replay. Clean shutdown still flushes; `SLEEPY_NO_STORE_COALESCE=1` keeps the stock behavior and `SLEEPY_STORE_PERSIST_SECS` sets the interval.
- When you rebuild the loader for Linux Phoenix 2383, it can coalesce store writes using its [own checked debounce and cache recipe](reference/desktop-2383-gaps-2026-12-03.md).
- Science and tracking requests are dropped before their bodies are parsed when badge tracking is off.
- The loader accepts Phoenix 2383's GPUI child-push and string-element shapes while keeping the 2334 locator results; see the [2383 note](reference/desktop-2383-2026-12-02.md).
- The emoji host-font exemption applies only to Phoenix 2334. Newer builds draw emoji labels with the system font, so you can check whether the client fixed the glyphs.
- The launcher fills any missing Performance switches when your performance preference object already exists, so a partial object cannot leave one off.
- You can install the client as the `discord-phoenix` pacman package, with the app tree under `/opt` and the launcher in `/usr/bin`.
- You can build the native loader and `sigscan` from `discord/desktop/source/` with the pinned workspace.
- You run the extracted Phoenix 0.1.0.2498 tree with its own disk-backed login and store.
- The stripped loader is smaller, inspects only the main executable during startup, and drops the ineffective decoder-field rename; see the [desktop audit](reference/desktop-audit-2026-11-30-final.md).
- The loader hides ids through the `Div::id(ElementId)` path as well as the string variants.
- Your first launch after installation uses a packaged locator seed to avoid a full scan.
- You skip the font lookup on later launches until your font configuration changes.
- Your launcher re-enforces five Performance settings on idle launches when the `desktop.performance` object exists; deleting it opts out. It no longer turns on Discord's media freeze, so animated emojis keep animating while the other benefits stay on.

### Removed

- The desktop reaction-image fixes are removed; they may be unneeded and are not ported to 2498.
- The H.265 receive fallback and its `excludeH265` setting are removed; the launcher no longer exports a codec deny list.
- The 2334 and 2383 locator recipes are removed, including the 2334 boost/goal section patches, the 2334 prefs heartbeat hook and the diagnostic optimistic-delete locator.
- The dormant scrollbar patch is removed; Phoenix 0.1.0.2334 no longer contains the scrollbar rules it looked for, so every start scanned for nothing.
- The desktop tree no longer ships the retired Sentry patch helper, unused modal locators, or the uncalled offline file-offset helpers.
- The desktop tree no longer ships the iOS and Android locators, their PE, Mach-O and ARM parsers, the stale Android and TODO notes, or the desktop-only TODO file; `sigscan` reads the Linux ELF only.
- The optional Vulkan layer and its `visualHide` setting are removed; native row hooks still hide promotions.
- The unverified **Experiments page** toggle is removed; Discord keeps control of its staff state.
- The reaction-animation experiment is removed; message reactions follow **Freeze animated images**, and the menus keep their still thumbnails.

### Fixed

- **The first start after the loader update no longer keeps about 200 MB of the binary resident.** The new font locator was missing from the seed, so that start scanned the whole image and faulted its read-only and executable pages into RSS. The seed now carries the 17th entry (`2aa15212…`, 22,147 bytes); a warm restart measured 395 MB RSS / 362 MB PSS, with VRAM unchanged at 70 MB. See the [memory note](reference/desktop-memory-2026-12-04.md).
- **Orbs stay hidden across the client.** The Orbs switch now hides Orb Void, balance, wallet, account pop-out, profile badge and virtual-currency surfaces by id, and the gateway and request filters strip the matching data and routes. See the [Orb note](reference/desktop-orbs-2026-12-04.md).
- **Profile and account badges are hidden with profile decorations.** The profile badge row, card and embed badges, username badges, the account pop-out badge count and list item, the account menu's Edit Profile row no longer draws; unread and notification badges stay. See the [badge note](reference/desktop-profile-badges-2026-12-04.md).
- **Link embed titles keep their own line layout with the system font.** The family is now written into every default `StyleRefinement` before a text style copies it, so a wrapped title run is not measured with one family and painted with another. The fix landed in `d0e82a40…` and is part of the installed `48ad3157…` loader; the live visual check is pending. See the [embed font note](reference/desktop-embed-font-2026-12-04.md).
- Your animated emojis keep animating in performance mode: the launcher leaves Discord's media freeze off while the other five Performance switches stay on.
- Your profile-card decoration and effect patches honor **Profile decorations** at the next launch without skipping the bot app button or changing banner-tab layout.
- Your one-time media-cache purge skips symlinked directories and retries incomplete deletions before marking the purge complete.
- The 2498 settings page keeps its in-place page compare, so the Sleepy tab validator no longer disables the tab.
- `sigscan check` on 2498 reports only the five known misses: Wayland frame, settings label, message body, message context menu and native text fields.
- A tracker path written in uppercase or with an encoded letter, such as `/%54rack`, is matched like `/track`.
- A message whose links need no tracking cleanup is not copied or rewritten.
- `sigscan` prints a negative memory displacement as `[rbp-10h]` and treats `rep ret` and `ret imm16` as returns.
- The Sleepy settings tab accepts Phoenix 2383's in-place page compare, so the cache validator no longer disables the tab on that build.
- The packaged launcher runs the Performance and tag preparation when a symlink exists elsewhere in the helper directory.
- The launcher keeps a newer locator cache instead of replacing it with the packaged seed on the next launch.
- The loader refuses a `Div` layout whose constructor writes past the runtime's 0x100-byte buffer.
- Oversized tracking requests are dropped or replaced instead of passing through, and routes such as `/invites/soundtrack` are no longer mistaken for tracking paths.
- The font helper runs without inheriting the loader preload.
- Friends, Direct Messages, profiles and member lists no longer draw server or clan tag badges beside the name, including the tag text in the Direct Messages list and header.
- On Phoenix 2334, reaction slots and emoji suggestions keep the host emoji font, so color emoji stay visible with the system font on.
- You can see custom emoji in the quick reaction strip and **Add Reaction** menu, which use still thumbnails independently of your animation settings.
- The Guild Powerups **Boost Goal** card and the channel list's **Boost Goal** row no longer draw; their selector returns no goal, and the card's default label is blanked as a fallback.
- Guild Boosting cards, coachmarks and the get-Nitro prompt no longer draw; the id matcher covers the `gb-*` family.
- Server Boosts has no remaining entry point in the channel list.
- Your device preferences are no longer rewritten every few seconds during a call; the heartbeat stays in memory and real settings still save.
- The **Server tags** filter now clears tag data in nested updates, message search and write responses, and each profile cache.
- Large guild and member snapshots up to 64 MiB are filtered instead of passed through.
- Opening from the dock no longer waits five seconds after the tag migration has run.
- The launcher waits for an exiting client before the cache migration, so the tag cleanup runs on the first clean start.
- The package seed is copied into your cache with owner-only permissions before the loader reads it.
- Your dock favorite launches the Sleepy launcher even when it uses the stock `com.discord.libdiscord` id.
- The **Server Boosts** section no longer leaves an empty row, and its builder checks its own branch targets before patching.
- Joining a voice channel no longer moves its row when only the channel array order changes.
- You can see the first quick reaction in the right-click menu on Phoenix 0.1.0.2334.
- Blocking one sticker no longer keeps it when an unblocked sticker remains in the same message.

### Security

- Your loader fails closed when a pending-count cache entry belongs to a build the recipes were not verified on.
- The shared call index is keyed by build ID as well as base address and text length, so two images cannot collide.
- The loader always takes the response record under its lock, so a stale count cannot skip a filtered response.
- When the in-flight response table is full, the oldest record is evicted instead of leaving the new response unfiltered.
- The spawn interposers resolve their next symbols in the constructor, so a forked child does not call `dlsym`.
- The loader creates a private directory through a no-follow descriptor, and log redirection leaves `O_TMPFILE` opens alone.
- `cargo audit` reports no vulnerabilities in the loader's 23 locked crates.
- The launcher refuses a loader or settings helper that is a symlink, owned by another account, or group- or world-writable.
- The settings migration skips symlinked preference files and one bad profile cache no longer stops the remaining profiles.
- HTTP matching folds empty path segments and a trailing host dot, so encoded or dotted variants cannot slip past the filters.
- The locator and font caches force owner-only modes and use a nanosecond temporary name; a failed write leaves no temporary file.
- The DM badge hook rejects an oversized id before making a slice.
- The launcher refuses a missing, unreadable or non-ELF loader instead of starting without hooks.
- The package clears set-ID and group-writable modes inherited from the extracted tree.
- The launcher and settings page share a lock file, so concurrent edits keep each other's changes.
- The settings CLI rejects writes to a section and reads defaults from a sparse file.
- Your settings and locator files are checked before use, and toggles do not overwrite unreadable or invalid settings.
- The loader checks host patch ranges and serializes writes with page-permission restoration.
- The loader keeps request paths, queries, headers, and private payloads out of its diagnostics.
