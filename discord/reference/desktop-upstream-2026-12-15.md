# Upstream Phoenix mods review, December 15, 2026

Reviewed the upstream checkouts and open pull requests through December 15,
2026 against the Phoenix 2.0.101729 desktop loader and the 360201 Android
patches. Only changes with a concrete counterpart here or a useful trap to
record are listed.

## Ported or recorded

**Phencord #12 (`7a7dc2b`, `d2503f0`), NoTrack upload futures and crash
reports.** Sleepy already drops `/science` (with the badge policy),
`/beaker`, `/metrics/v2` and the error-reporting routes at the request filter
before the transport sends them, so the future-poll hooks are not needed.
The launcher now also exports `DISCORD_DESKTOP_CRASH_REPORTS=0` by default,
alongside the existing crash-handler spawn block. The launcher test checks
the exported value.

**phoenix-tracker.** The latest Linux canary entry is `4c1068f`
(`linux-x64-canary`, `20261215081431`), matching the extracted 101729
binary and live manifest. No newer build is listed.

**ProtonDev-sys/protonncord-phoenix #149 (`3fb0fc5`), recover from Discord
Phoenix updates and avoid repeat startup scans.** Its cached-location
revalidation by Discord build, rollback history and per-feature failure
isolation match Sleepy's seed behavior: the loader reuses the packaged seed
only for the matching build key and validates every hit on each start.

## Reference only

**Sunbird release 0.8.4 and highlight scanning.** The recent
commits withhold `access_token` fields in traffic capture, scan highlight
runs and shared quoted strings in one pass, add read-all counts and a plugin
harness. Sleepy has no traffic-capture UI or highlight plugin; the
single-pass quoted-string idea is a small code-size trick only and does not
change the loader recipe.

**Sunbird Gerrit and open PRs (#742, #739, #738 and the plugin/runtime
series).** They add ghost server-list buttons in plain text, voice plugins,
tests and plugin runtime features. None changes the Linux loader or the
360201 Android patch suite.

**Phencord #5, live UI tap.** It hooks GPUI `Div` layout/text builders and
attaches only when an enabled plugin declares `HookCaps::UI`; Sleepy has no
plugin host and does not inject plugin UI. Keep the hook-location idea in
mind only if Sleepy ever injects its own row builders.

**Phencord #7-#11 and #13.** The loader-core Windows, safe-mode, presence,
text, sound and macOS scanner work has no Linux or Android counterpart.

**Astral.** The December 14-15 commits add an addon catalog/signature path,
a Mark All As Read plugin fix and dependency updates. Its Android
compatibility scan still records 360200/beta 359113, not 360201, and it has
no Linux 101729 loader recipe. Open PRs #1176 (assets) and #1182
(libsqlite3-sys) have no counterpart here.

**DiscordPhoenixPatcher.** The December 13 commits cover experiment-list
and error handling; #42 remains reference only. No Linux loader change.

**vibecord, gpui-pre-windows, re-discord-phoenix-rust and
discord-phoenix-lite.** The two Windows/plugin checkouts are not present
locally and remain excluded; the other two have no new commits since
December 11.
