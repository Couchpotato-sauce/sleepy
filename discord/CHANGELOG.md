# Changelog

This changelog follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the [Google developer documentation style guide](https://developers.google.com/style).

## [Unreleased]

### Changed

- You can install the client as the `discord-phoenix` pacman package, with the app tree under `/opt` and the launcher in `/usr/bin`.
- You can build the native loader and `sigscan` from `discord/desktop/source/` with the pinned workspace.
- You run the extracted Phoenix 0.1.0.2334 tree with its own disk-backed login and store.
- The stripped loader is smaller, inspects only the main executable during startup, and drops the ineffective decoder-field rename; see the [desktop audit](reference/desktop-audit-2026-11-30-final.md).
- Your first launch after installation uses a packaged locator seed to avoid a full scan.
- You skip the font lookup on later launches until your font configuration changes.
- Your launcher enables the six Performance settings once and discards app logs by default.

### Removed

- The desktop tree no longer ships the Android hook backend, the retired Sentry patch helper, unused modal locators, or the uncalled offline file-offset helpers.
- The optional Vulkan layer and its `visualHide` setting are removed; native row hooks still hide promotions.
- The unverified **Experiments page** toggle is removed; Discord keeps control of its staff state.

### Fixed

- Friends, Direct Messages, profiles and member lists no longer draw server or clan tag badges beside the name, including the tag text in the Direct Messages list and header.
- Reaction slots and emoji suggestions keep the host emoji font, so color emoji stay visible with the system font on.
- Custom emoji in the quick reaction strip and the Add Reaction submenu use their static PNG image, so animated emoji no longer leave a blank slot.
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

- The launcher refuses a missing, unreadable or non-ELF loader instead of starting without hooks.
- The package clears set-ID and group-writable modes inherited from the extracted tree.
- The launcher and settings page share a lock file, so concurrent edits keep each other's changes.
- The settings CLI rejects writes to a section and reads defaults from a sparse file.
- Your settings and locator files are checked before use, and toggles do not overwrite unreadable or invalid settings.
- The loader checks host patch ranges and serializes writes with page-permission restoration.
- The loader keeps request paths, queries, headers, and private payloads out of its diagnostics.
