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
  and the loader crate at `s`; the stripped loader is 1,305,408 bytes, 18%
  below the 1,586,272-byte build before the size pass, and warm prepare is
  about 3.6 ms.
- **The Server Boosts section clears its badge fields.** The loader clears the
  two badge spans after the section builder returns, so the section has no
  glyph or empty slot of its own. The row and header branch patches stay.
- **The Server Boosts section is removed.** The loader forces the section
  builder's own no-header and empty-row branches and blanks the shared
  `Server Boosts` label, so the header and row do not draw. The boost goal
  and exact labels stay hidden.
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
  validated locator seed, so a clean start does not scan the 459 MiB binary.

### Removed

- **The optional Vulkan paint layer is gone.** The launcher never enabled
  the layer, and the GPUI row hook does the hiding. The `visualHide` switch
  is removed with it.

### Fixed

- **The blank first right-click reaction no longer appears.** Phoenix
  0.1.0.2334 fixes the issue; the 2233 fallback is removed.
- **Joining a voice channel no longer reorders the channel list.** The loader
  disables the `2025-12_voice_channel_hoisting` experiment, and the gateway
  and HTTP filters remove its assignment as a second layer.
- **Server Boosts stays hidden after a Discord rebuild.** The loader finds the
  section label and both stock exits from their own bytes instead of fixed
  offsets.
- **DM recipient changes cannot reintroduce profile decorations or server
  tags.** The gateway filter also covers `CHANNEL_RECIPIENT_ADD` and
  `CHANNEL_RECIPIENT_REMOVE`.

### Security

- **The loader keeps user text on the host.** No JavaScript runtime, webview
  or second host is added, and the loader never logs chat content, tokens or
  headers.
