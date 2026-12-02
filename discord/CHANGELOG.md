# Changelog

This changelog follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the [Google developer documentation style guide](https://developers.google.com/style).

## [Unreleased]

### Changed

- The stripped loader is 128 KB smaller than the 2383-pass build and prepares in about 4.9 ms: a built-in instruction formatter replaces the iced Intel formatter, the 2383 builder search compiles only into `sigscan`, and the hot filters allocate less.
- Your cache database is written less often: the loader coalesces Phoenix's store persist flushes from 2 seconds to 120 seconds and enlarges the SQLite page cache, which cut disk writes by 84% in a 120-second replay. Clean shutdown still flushes; `SLEEPY_NO_STORE_COALESCE=1` keeps the stock behavior and `SLEEPY_STORE_PERSIST_SECS` sets the interval.
- Science and tracking requests are dropped before their bodies are parsed when badge tracking is off.
- The loader accepts Phoenix 2383's GPUI child-push and string-element shapes while keeping the 2334 locator results; see the [2383 note](reference/desktop-2383-2026-12-02.md).
- The emoji host-font exemption applies only to Phoenix 2334. Newer builds draw emoji labels with the system font, so you can check whether the client fixed the glyphs.
- The launcher fills any missing Performance switches when your performance preference object already exists, so a partial object cannot leave one off.
- You can install the client as the `discord-phoenix` pacman package, with the app tree under `/opt` and the launcher in `/usr/bin`.
- You can build the native loader and `sigscan` from `discord/desktop/source/` with the pinned workspace.
- You run the extracted Phoenix 0.1.0.2334 tree with its own disk-backed login and store.
- The stripped loader is smaller, inspects only the main executable during startup, and drops the ineffective decoder-field rename; see the [desktop audit](reference/desktop-audit-2026-11-30-final.md).
- The loader hides ids through the `Div::id(ElementId)` path as well as the string variants.
- Your first launch after installation uses a packaged locator seed to avoid a full scan.
- You skip the font lookup on later launches until your font configuration changes.
- Your launcher re-enforces the six Performance settings on idle launches when the `desktop.performance` object exists; deleting it opts out. It discards app logs by default.

### Removed

- The dormant scrollbar patch is removed; Phoenix 0.1.0.2334 no longer contains the scrollbar rules it looked for, so every start scanned for nothing.
- The desktop tree no longer ships the Android hook backend, the retired Sentry patch helper, unused modal locators, or the uncalled offline file-offset helpers.
- The optional Vulkan layer and its `visualHide` setting are removed; native row hooks still hide promotions.
- The unverified **Experiments page** toggle is removed; Discord keeps control of its staff state.
- The reaction-animation experiment is removed; message reactions follow **Freeze animated images**, and the menus keep their still thumbnails.

### Fixed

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
