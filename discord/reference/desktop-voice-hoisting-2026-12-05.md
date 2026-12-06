# Voice channel hoisting fix — 2026-12-05

> Superseded by
> [`desktop-sidebar-hoist-2026-12-06.md`](desktop-sidebar-hoist-2026-12-06.md).
> The `channel_hoisting` override and experiment strip did not stop the 2498
> pin. The store has no `channel_hoisting` key, and the live test with the
> channel sort off still showed the hoist, so the native active-now path is
> the remaining cause.

## Symptom

The channel list jumps when you join a voice channel in a server: the client
pins the joined voice channel to the top of its category and moves it back
when you leave. The earlier channel-array sort did not stop it because the
client receives the array in position order; the move comes from the client's
own hoisting, not a reordered snapshot.

## Cause

Phoenix 0.1.0.2498 carries a per-guild user setting named
`channel_hoisting`. Its serde field table in the binary has the key in a
16-byte inline record (file offset `39290688`), and the gateway READY schema
uses `user_guild_settings`. The client hoists the connected voice channel
unless that setting is false. The `2025-12_voice_channel_hoisting` experiment
is the visual half: its metadata at `104812834` names the treatments "Both
waveform and highlight" and "Waveform icon only". Removing the assignment
leaves the experiment at its default, where neither treatment is on.

The original fix was commit `13360ac` ("disable voice channel hoisting and
clear boost badge"). Commit `ce234c0` replaced it with the channel-array sort
and removed the hoisting module. The live report shows the sort alone does not
keep the joined channel in place, so this note restores the setting override
and keeps the sort.

## Fix

`discord/desktop/source/crates/sleepy-quiet/src/filters/gateway.rs`:

- `force_channel_hoisting` sets `channel_hoisting` false on every
  user-guild-settings object. A partial update is recognized by the key
  itself; otherwise the object is the one with `guild_id` plus `muted` or
  `message_notifications`. It runs on `READY`, `READY_SUPPLEMENTAL` and
  `USER_GUILD_SETTINGS_UPDATE`.
- `strip_voice_hoisting` removes the `2025-12_voice_channel_hoisting` entry
  from `guild_experiments` and `experiments`, including the map form, to a
  depth of 12.
- The HTTP response filter forces the same setting off on
  `GET /users/@me/guilds/settings`, so a bulk fetch after READY cannot restore
  the client's default.
- `sort_guild_channels` still sorts each guild snapshot's `channels` array by
  `position` with the channel id as a stable tiebreak. Positions are not
  rewritten, so an administrator's server-side move still controls order.

The filter parses `USER_GUILD_SETTINGS_UPDATE` even when the declutter
prefilter sees no marker, because that event can carry only the setting.

## Validation

- `cargo test -p sleepy-quiet`: 72 passed, 1 ignored. The new tests cover the
  settings walk, a partial `USER_GUILD_SETTINGS_UPDATE`, the READY override,
  the experiment removal and the guild-settings HTTP response.
- `cargo clippy -p sleepy-quiet --all-targets -- -D warnings`: clean.
- `build.sh` passes the release hook/sigs tests and the 2498 check.
- `sigscan check` reports the same five known misses (Wayland frame, settings
  label, message body, message context menu, native text fields) and `ok` for
  every other locator.
- Loader `051725a688a7950b076635a0ec28609e420c49a055d67b8976aa33ab3f70df78`,
  1,199,408 bytes. It is installed under `~/.local/lib/discord-phoenix`; the
  running client keeps its previous mapping until the next start.
- The packaged seed is unchanged because the gateway change moves no locator.
- The live visual check is pending a restart when no voice call is active.

## Rollback

There is no setting switch. Rebuild without the two functions and the
`USER_GUILD_SETTINGS_UPDATE` route to return to the position-sort-only
behavior.
