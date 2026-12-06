# Desktop joined-voice-channel hoisting — 2026-11-29

> Superseded by
> [`desktop-voice-hoisting-2026-12-05.md`](desktop-voice-hoisting-2026-12-05.md).
> The per-guild `channel_hoisting` setting is the ordering switch; the
> experiment only styles the row. The final loader forces the setting off and
> removes the experiment assignment, and keeps the snapshot position sort.

## Symptom

Joining a voice channel moves its row to the top of the guild's channel list
in the desktop client. The user wants the row to stay where it is.

## Why the first fix did nothing

The launcher wrote
`{"2025-12_voice_channel_hoisting": 0}` into `libdiscord.experiment_overrides`
in `device_prefs.json`. That key is **not** the experiment switch: the string
table places it next to `build_override`, `steps_to_reproduce` and
`external_url`, that is, the bug-report payload, and the experiment store keys
assignments by numeric id (the cached `meta.experiments` blob and
`libdiscord.apex_tracked_exposures` both use ids such as `1650187189`). A
name-keyed override is ignored, which is why the row kept moving. The
`2025-12_voice_channel_hoisting` entry in the web bundle is the guild-settings
"Default Channels" experiment (its description is about the waveform icon
variants), not the sidebar sort.

## What the loader does now

The client's settings struct has a per-guild `channel_hoisting` field. The
gateway filter now walks `READY`, `READY_SUPPLEMENTAL` and
`USER_GUILD_SETTINGS_UPDATE`, finds user-guild-settings objects (`guild_id`
plus `muted` or `message_notifications`) and sets `channel_hoisting: false`.
The walk is recursive over the parsed payload and returns whether it changed
anything, so an event without settings is forwarded untouched.

Covered by `forces_channel_hoisting_off` in `filters/gateway.rs`; the loader
tests and clippy pass. Package 71 carries the change.

## Status

Needs a client restart to load (never restart during a call). Unverified on
screen: the field may be one this build ignores. If the row still moves after
the restart, the next step is the native channel-list sort (the sidebar is
GPUI, `discord_desktop::nav`), not another prefs pin.
