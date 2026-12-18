# Upstream Phoenix mods review, December 18, 2026

Checked sunbird, astral, phencord, ProtonDev-sys, discord-phoenix-lite,
re-discord-phoenix-rust, protonncord-phoenix and DiscordPhoenixPatcher through
December 18, 2026 against the current desktop and Android targets.

## Ported

- **Astral #1280 (`bccd023c`) — `Op::ChildSubset = 12`.** The wire op uses the
  same `id i32, count i32, ids…` layout as `SetChildren`, but guests ignore it
  instead of replacing the full child list. The Android sink now decodes,
  preserves and mirrors it as a non-replacing opcode instead of failing the
  batch with `unknown op`.
- **Astral #1215 (`dfb4e7f7`) — mobile build expiry.** The arm64 state function
  returns the not-expiring tag; the Android patch overwrites its entry with
  `str wzr, [x8]; ret` and checks the `libapp.so` build ID and entry bytes.
  360205 inlined the disconnect caller, so the upstream xref walk fails; the
  exact leaf state function is pinned at `0xdcec84` for libapp build
  `4b7bfe730c4605ef4cdb3ba3d21d9cbd771948ab`. The wasm host has no expiry log
  and is skipped.

## Checked, no change needed

- **Astral #1297** verifies the OkHttp response shape before patching. The
  rebuilt target `blocklist.py` profile (`n90`/`s90`/`oe`, four registrations)
  passes its own byte checks and applies all 72 API entries.
- **Astral #1308 / #1327** add hook points that Sleepy's sink installs through
  its own JNI dispatch; no code port is required.
- **Sunbird PR #757** covers twin desktop build-expiry states. The current
  desktop target exposes only one state (`0x1aa08550`); the desktop locator already takes that state
  and needs no twin patch.
- **DiscordPhoenixPatcher PR #39** adds the current Android/desktop targets to its build list; only the version
  list changed.
- **Phencord `f2bf352`** (GOT-indirect prologue relocation) and `24c7ba7`
  (emoji disabled-reason locator fallback) describe locator hardening Sleepy's
  own exact-build bounds and anchors already cover; no descriptor change fits
  the current builds.
- **Sunbird PR #772** (mobile cross-namespace host lookup): Sleepy's Android
  plugin already walks loaded objects with `dl_iterate_phdr`.
- **Sunbird `b3262ca3`** (Spotify Free Listen Along): left unported because
  Android deliberately blocks the Spotify integration and the desktop client
  does not carry the Spotify Free surface.
- **discord-phoenix-lite, re-discord-phoenix-rust, protonncord-phoenix**: no
  portable Android/Linux counterpart; their URL-prefix guard is already covered.
