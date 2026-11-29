# Changelog

All notable changes to the desktop client are recorded here.

This file follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and
the [Google developer documentation style guide](https://developers.google.com/style).
Versions are listed newest first.

Write entries for the reader, not for the author:

- One line per change. State what changed, not how it was found.
- Put the user-visible effect first. Keep implementation detail in
  `reference/`, and link to it.
- Use `Added`, `Changed`, `Deprecated`, `Removed`, `Fixed`, and `Security`.
  Omit a heading when it has no entries.

## [Unreleased]

### Changed

- **The repository is desktop-only.** The Android patch suite, native sink,
  phone tools and Android notes are no longer part of this tree. The old
  target is kept on the local `android` branch and `android-357.6` tag.
- **The desktop client runs Phoenix 0.1.0.2334.** The 2233 package and
  launcher are removed; `discord-phoenix` starts the extracted tree with its
  own disk-backed login and store.
- **The loader source is published.** `discord/desktop/source/` builds the shipped loader and `sigscan` with the pinned workspace.
- **The desktop loader is smaller.** Dependencies build at `opt-level = "z"`
  and the loader crate at `s`; the stripped loader is 1,303,008 bytes, 18%
  below the 1,586,272-byte build before the size pass, and warm prepare is
  about 3.9 ms.
- **HTTP response filters can replace bodies.** The host allocator is now
  located through its ELF GOT shim, so fetched profiles, member lists and
  message history are filtered as well as gateway events.
- **The Server Boosts section is skipped before layout.** The loader makes the
  sidebar's kind-0x0a branch unconditional, so the section's layout row, icon
  and empty slot are never created. The registry stays stock; the builder row,
  header and label patches run as an independent second layer for any surface
  that builds the section directly.
- **Desktop startup skips the font lookup after the first start.** The loader
  caches the system family with a fontconfig stamp and refreshes it when
  fonts change.
- **Desktop logs go to `/dev/null`.** The loader creates no log file and
  formats no record, and sends app log files, voice logs, crash reports and
  `perf-run.json` to the same place. Set `SLEEPY_LOG_PATH` to a file when
  debugging.
- **The launcher turns on the Performance settings once.** The six switches
  keep caches and effects small.
- **The first desktop start after an install is fast.** The launcher ships a
  validated locator seed, so a clean start does not scan the 460 MB binary.

### Removed

- **The optional Vulkan paint layer is gone.** The launcher never enabled
  the layer, and the GPUI row hook does the hiding. The `visualHide` switch
  is removed with it.

### Fixed

- **Server and clan tags are hidden.** Gateway events and HTTP-fetched
  messages, profiles and member lists have `primary_guild`, `guild_tag` and
  `clan_tag` removed, including the account's own `/users/@me` object.
  `GUILD_TAGS` features are stripped, the tag elements are hidden from layout,
  and the first launch removes old tag fields from the local cache. Unknown
  gateway events such as `USER_UPDATE`, `PASSIVE_UPDATE_V2` and
  `LAST_MESSAGES` are filtered too when they carry a removable field.
- **The blank first right-click reaction no longer appears.** Phoenix
  0.1.0.2334 fixes the issue; the 2233 fallback is removed.
- **Joining a voice channel no longer reorders the channel list.** Guild
  snapshots are sorted by channel position with the channel id as a stable
  tiebreak, so a reordered array does not move the joined channel.
- **Server Boosts stays hidden after a Discord rebuild.** The loader finds the
  kind branch, section label and stock exits from their own bytes instead of
  fixed offsets.
- **DM recipient changes cannot reintroduce profile decorations or server
  tags.** The gateway filter also covers `CHANNEL_RECIPIENT_ADD` and
  `CHANNEL_RECIPIENT_REMOVE`.

### Security

- **The loader keeps user text on the host.** No JavaScript runtime, webview
  or second host is added, and the loader never logs chat content, tokens or
  headers.
