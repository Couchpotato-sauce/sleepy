# Voice channel hoisting — 2026-11-28

> Superseded by
> [`desktop-voice-hoisting-2026-11-29.md`](desktop-voice-hoisting-2026-11-29.md).
> The name-keyed `libdiscord.experiment_overrides` value described here did not
> take effect. The experiment only styles the row; the final loader sorts
> guild channel snapshots by position instead.

How the desktop client's voice-channel hoisting is turned off locally, and
what to check after the next start.

## What moves

The client registers a guild experiment named
`2025-12_voice_channel_hoisting` ("Voice Channel Hoisting"). Its public
definition has `defaultConfig` `{enableWaveformIcon: false,
enableHighlight: false}` and two treatments: both waveform and highlight, or
waveform only. The binary also carries the native waveform icon
(`discord_desktop_features_ui::features_ui::voice_waveform::VoiceWaveformIcon`)
and the sidebar styles in `ui/sidebar/waveform_styles.rs`.

There is no user setting for it. The only local lever is the experiment
override that the client reads from `device_prefs.json` at startup. The
2026-11-26 test proved the key works for a local override; this pass applies
it to the hoisting experiment.

## Override

The key is a JSON **string** in `device_prefs.json`:

```json
{"libdiscord.experiment_overrides": "{\"2025-12_voice_channel_hoisting\":0}"}
```

The launcher merges this value into the existing map before `exec`, preserving
any other experiment overrides. It uses the **control bucket** (`0`), so the
client keeps the experiment's default config instead of a treatment. The write is atomic and only happens when the value
changes. The value is also present in the live tmpfs `cache.sqlite` prefs
table for the current session.

The launcher runs the merge only when no client instance is running. The
live file now carries the control bucket; the client reads the key at
startup, so the change takes effect on the next start.

## Launcher changes

Package 43 adds two things to `usr/bin/discord-phoenix`:

- The `libdiscord.experiment_overrides` merge, with the control-bucket pin.
- `umask 077` and `chmod 600` for `device_prefs.json`, its backup, and the
  login files. `device_prefs.json` carries `libdiscord.http_cookies`, so it
  stays owner-only even if the data directory mode changes later.

The package build checks that the launcher contains the experiment key; the
loader is unchanged from package 42
(`db43385d33803959a27a3d96c1f337e397464f2cfaad645be4c874a119d303c4`). The
package 43 artifact hash is
`569db82d137d2d130c048ddfed934167de72517e8e738455747d1e36a550cf5b`.

## Verification

Start the client through the launcher, then check only the override value:

```sh
python3 -I - "$HOME/.local/share/discord-phoenix/device_prefs.json" <<'PY'
import json, sys
prefs = json.load(open(sys.argv[1], encoding='utf-8'))
value = prefs.get('libdiscord.experiment_overrides', '{}')
print(json.loads(value).get('2025-12_voice_channel_hoisting'))
PY
```

The expected value is `0`. Join a voice call. The channel should stay in its
place; the waveform icon and highlight should also be absent. This is the
control-bucket test; if the channel still moves, the experiment is not the
cause and the next step is a native sidebar hook.

The pin is unconditional; there is no test environment variable. If a call
still moves the channel, report it and capture the guild id; the next step is
a native hook, not another experiment value.

Do not print the whole settings file: `device_prefs.json` contains cookies and
voice device state.
