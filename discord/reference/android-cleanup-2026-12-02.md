# Android source cleanup and security pass — 2026-12-02

## Scope

A read-only Gemini 4 Hydrogen audit of the 358.2 patch tree, followed by an
implementation pass in the build workspace. The goal was stock Discord plus
the Sleepy plugins and the privacy changes, with the dropped device and call
fixes removed from the source rather than left behind dead flags.

## Removed from the patch source

The dropped custom fixes had no callers after the 358.2 rebase, but their
functions, option reads and manifest rows still shipped in the patch scripts.
They are gone now:

- Functions: `patch_js_body_edits`, `patch_incoming_call_nonblocking`,
  `patch_video_egl_main_thread_block`, `patch_video_surface_direct_renderer`,
  `patch_blank_video_views`, `patch_jank_measurement`,
  `patch_react_compiler_flag`, `patch_bound_surface_release`,
  `patch_strip_intl_cache`, `patch_video_capture_resolution`,
  `patch_media_scope_supervisor`, `patch_webrtc_camera_log_spam`,
  `patch_media_log_level`, `patch_foreground_service_type`,
  `patch_blocking_ota_recovery`, `patch_media_callback_visibility`,
  `patch_camera_mirror`, `patch_right_edge_back` and
  `patch_3541_experiments`.
- The `EglRenderer.logStatistics` entry in `patch_call_path_overhead` and the
  RN Fabric flag provider block.
- Options: `DISCORD_LEGACY_CALL_FIXES`, `DISCORD_EGL_NONBLOCKING`,
  `DISCORD_STOCK_VIDEO_SURFACE`, `DISCORD_BLANK_VIDEO_VIEWS`,
  `DISCORD_LOWER_CAPTURE`, `DISCORD_REACT_COMPILER`,
  `DISCORD_INCOMING_CALL_NO_BLOCK`, `DISCORD_BOUND_SURFACE_RELEASE`,
  `DISCORD_STRIP_INTL`, `DISCORD_STRIP_CAMERA_FPS_LOG` and
  `DISCORD_LOWER_MEDIA_LOGLEVEL`, plus their `manifest.json` rows and
  `build/358200/options.json` keys. `opt` and `opt_int` are gone with them.
- Files: `core.py.bak`, `__pycache__/`, `rightedge/RightEdgeBack.smali`, the
  16 unreferenced `.hasm` pairs and `tools/verify-asks.py`.

The core script drops from 6,195 to 4,207 lines. The remaining options in
`options.json` are the Sleepy features (promotions, mods, Super Reactions,
stickers), the disabled user choices (list dividers, typing indicator, call
idle, stream and video quality, masked-link warnings, blocked messages) and
the external-browser switch.

## Blocklist fix

`BlockedResponse` used `if-gez` where it needed `if-ltz` in `withoutQuery`,
`pathOf` and `hostOf`. `if-gez` branches when the value is greater than or
equal to zero, so:

- a URL without `?` fell through to `substring(0, -1)` and threw
  `StringIndexOutOfBoundsException` on Fresco and React Native requests;
- `pathOf` sent a URL with `://` to the no-scheme path, so the `/api/` check
  was always false and none of the 81 API rules could match.

The branches are inverted correctly, and host rules now match a new `hostOf`
authority helper instead of the full URL. A search term or path that names a
tracker host no longer drops an unrelated request. The duplicate
`bugsnag.com` host entry is removed. Both generated smali files assemble with
`tools/smali-check.sh`.

## Native sink hardening

- `Reader::need` uses checked addition, and every length-prefixed allocation
  is capped by the bytes left in the frame, so a malformed short op cannot
  reserve megabytes before EOF.
- Strings must be valid UTF-8 instead of being lossily expanded.
- `Op::Root` resets `SLEEPY_ROW` and unlistens from the dispatch sink, so a
  reused view id cannot launch the Sleepy settings activity.
- `gateway::filter_event` checks all four UI flags before its early return,
  and `clean_urls` has the same depth limit as the other walks.
- `rename_sleepy_text` excludes `guild` accessibility ids.
- `quiet.json` reads are capped at 1 MiB. The settings page merges the
  existing file on save, so `serverBoost` and future keys survive, and its
  styled-typeface cache is an `AtomicReferenceArray`.

The sink passes 25 tests and Clippy, and `cargo audit` reports no
vulnerabilities in the 31 locked crates of the plugin workspace.

## PIP and the channel list

The PIP black screen on the installed December 1 APK came from the leftover
`patch_blank_video_views` workaround: it replaced `createViewInstance` with a
plain `View`, so a call's PIP window had no surface. The December 2 tree has
the stock `VideoStreamViewManager` and the option is gone from the source.

With the stock surface, a PIP or video black screen is the Android 17 DP11
HWUI `TextureView` release abort and is not a Sleepy change. The channel-list
freeze during calls is mixed: the reentrant UI lock, panic guard and
hidden-node cap cover the known Sleepy causes, while the stock client's GC
and buffer-queue ANR on Android 17 remain. A device crash trace is still the
only way to separate the two for a specific event.

## Build

The cleaned suite applies to a pristine 358.2 decode with 56 OK and 0 failed.
On the build tree, `02-patch.sh` reports 82 applied, 52 skipped and 0 failed;
core's final pass is 50 OK, and blocklist rebuilds 53 host and 81 API rules.

| File | Size | SHA-256 |
| --- | ---: | --- |
| `discord-alpha-358.2-patched-unsigned.apk` | 277,471,436 | `650466f4…` |
| `discord-alpha-358.2-patched-aligned-signed.apk` | 278,658,483 | `b073a42d…` |
| `discord-alpha-358.2-patched-phone-signed.apk` | 278,965,680 | `34518d58…` |

The sink source template is `e878063d…`; `native-sink.py` fills the build id
and registry anchor, so the APK carries `libplg.so` as `e514c586…`.

## Tag and decoration follow-up

The first installed build still drew server/clan tags and profile decorations.
The underlying approaches in the other mods:

- Original Sleepy (React Native) stubs the Hermes functions
  `parseAvatarDecorationData`, `Nameplate`, `ProfileFrame`,
  `WrappedProfileEffect`, `GuildTagBadge`, `BaseGuildTagChiplet` and
  `GuildTagChiplet`, plus the two display gates.
- Sunbird's native plugin strips `avatar_decoration_data`, `collectibles`,
  `nameplate`, `profile_effect`, `theme_colors`, `profile_frame`,
  `display_name_styles`, `primary_guild`, `guild_tag` and `clan_tag` from
  gateway events.
- Phoenix native draws its own screens, so Hermes stubs alone do not remove
  the visuals. The native sink already strips gateway fields, but cached
  records and unnamed native containers remained.

AGY Hydrogen xhigh replaced the prefix-only sink matcher with a structural
matcher:

- A bounded `UiTree` follows parents, children, deletes and roots, and
  inherits protected-surface state.
- Cosmetic ids are matched through `accessibilityId`, `nativeId` and `id`;
  asset props (`uri`, `src`, `poster`, `cacheKey`, `artboard`,
  `stateMachine`, `frameName`, `referencedAssets`) are matched for avatar
  decoration, nameplate, profile effect/frame, collectible, clan badge and
  guild/server tag URLs.
- Accessibility hints and labels match structured phrases, never `text`.
- Single-child wrappers and unnamed tag pill containers are hidden; banner
  containers are hidden only when a shallow descendant carries a cosmetic
  marker and the banner has no real avatar/banner content.
- The profile roots, avatar, banner, stage, username, tabs, dock frames and
  message content are protected.
- `gateway.rs` now recurses through nested arrays (for `READY_SUPPLEMENTAL`),
  strips the `clan` tag object, adds `avatar_decoration`, and covers
  `USER_PROFILE_UPDATE`, `GUILD_MEMBER_PROFILE_UPDATE`, the passive updates,
  thread events, call/stage events and `SESSIONS_REPLACE`.

`cache.sqlite` was not edited in the sink: it has no SQLite crate dependency,
`phx.Db` is read-only and needs the started host, system `libsqlite.so` is
outside the NDK ABI, and editing it under the constructor's loader lock is
unsafe. The gateway and render filters are the supported path.

The sink tests grow from 24 to 33, and Clippy is clean. The rebuilt APK is
installed; the You surface now logs `quiet: collapsed 8 promotion node(s)`
and the startup line reports 28 cosmetic slots (up from 19). A visual
tag/decoration check remains for the user.

Device sample after install (`dumpsys meminfo`, `dumpsys cpuinfo`,
`am start -W`):

| Measure | Value |
| --- | ---: |
| PSS | 452,121 kB (active main/chat) |
| RSS | 631,208 kB |
| Swap | 0 kB |
| CPU | 38.7% of one core (active surface) |
| Cold start | 244 ms (earlier idle sample) |

ADB was connected after the build. `install-phone.sh` signed the latest
unsigned file with Sleepy Signer (`CN=sleepy`), pulled
`discord-alpha-358.2-patched-phone-signed.apk` (`34518d58…`, 278,965,680
bytes) into `dist/`, and installed it over `com.discord`. `dumpsys` reports
`versionCode=358200`; startup logs show 89 gateway events, 2 message slots,
28 cosmetic slots, the system font and Google Sans active, and the expected
blocklist drops. Opening the You surface logged `quiet: collapsed 8 promotion
node(s)`. The crash buffer is empty. Pressing the in-app **Sleepy settings**
row logged `quiet: opened Sleepy settings` and resumed
`dev.sleepy.discord.SleepySettingsActivity`; the activity is not exported,
so that row is the supported launch path.

## Still open

- `verify-stubs.py` still reads the old target tables; re-derive it for 358.2
  before using it as a gate.
- The anonymous-function guard in `patch_js` trusts the numeric function id.
  Keep `SLEEPY_JS_ONLY` with the seven verified tag targets until the remap
  tooling checks the structure.
- `filter_ops` still decodes each UI batch eagerly; a raw pre-scan is the next
  scroll-path optimization.
- `blocklist.py` and the sink still carry some subsumed rules; deduplicating
  them is a size and per-call win with no behaviour change.
