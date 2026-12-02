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

The core script drops from 6,195 to 4,213 lines. The remaining options in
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

The sink passed 25 tests at that point and Clippy, and `cargo audit` reports no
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
core's final pass is 49 OK, and blocklist rebuilds 53 host and 81 API rules.
The sink-only follow-up reports 65 applied, 26 skipped and 0 failed, and
`03-build.sh` replaces `libplg.so` inside the existing APK.

| File | Size | SHA-256 |
| --- | ---: | --- |
| `discord-alpha-358.2-patched-unsigned.apk` | 277,594,264 | `352b9aee…` |
| `discord-alpha-358.2-patched-aligned-signed.apk` | 278,781,363 | `05b1cd08…` |
| `discord-alpha-358.2-patched-phone-signed.apk` | 278,994,352 | `c71fe653…` (installed) |

The sink source template is `4171f9b5…` (552,296 bytes); `native-sink.py`
fills the build id and registry anchor, so the APK carries `libplg.so` as
`7f1ff49c…`. The phone-signed row is still the second-pass build; the
security-fix file is unsigned until ADB returns.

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

A second xhigh pass closed the remaining surfaces:

- Channel and chat containers no longer exempt their whole subtree, so tag
  pills and nameplates inside DM rows, the channel list and member rows hide,
  while message content, topics, forums, settings and composers stay
  untouched.
- DM and channel rows, avatars, usernames, unread states and press targets are
  protected. Short tag text is matched only when it is attached to a badge
  icon, so a short username next to a pill survives.
- Hidden children are detached from safe view and scroll parents, and later
  `ChildEdits` on those parents become a full `Children` op so the host's
  index cache stays consistent. Hidden nodes get zero gap, margin, padding,
  border, opacity and scale, which removes the empty space a pill left behind.
- Decoration, nameplate, frame, effect and animation layers are matched by
  camelCase and PascalCase ids, asset pools and Discord CDN `/assets/` media
  in profile, banner and avatar contexts. Playback stops and the media URIs
  are stripped. Real avatars, banners, attachments, emoji, stickers, typing
  indicators, spinners and call streams stay.
- The gateway filter walks top-level array payloads such as
  `PRESENCES_REPLACE` and `SESSIONS_REPLACE`, and strips DM recipient clan
  tags and collectibles.

The sink tests grow from 24 to 37, and Clippy is clean. The rebuilt APK is
installed. The second build logs `quiet: collapsed 49 promotion node(s)` and
`collapsed 107` while the home and DM surfaces settle, which shows the
matcher reaching the rows that still drew tags.

The device check after this install reports that server tags are gone from
DM rows and the channel list. Two surfaces remained: the profile pop-out drew
the tag word after its icon was hidden, and the profile card played
decorations, animations and effects.

A third pass now covers both:

- Bare `TagText`, `TagIcon`, `TagGraphic` and `TagContainer` ids are matched
  only inside a server-tag surface (profile pop-out/header, member/DM row,
  voice participant, message author). Bot, GIF, game, PayPal and
  stream-quality tags are vetoed by id and by accessibility label, so they
  stay visible.
- Row-name-styled short tag text hides only when its parent carries a tag id
  or tag asset; short usernames in pill-styled header rows stay.
- Profile-card effects hide through decoration contexts (`profileEffectLayer`,
  banner and avatar stacks, the `profile-widgets` effect chain, card
  effect/frame assets). Id-less spinners, typing and voice animations, and
  named game/activity widgets stay. Opaque widgets without effect evidence
  also stay.

The sink has 43 tests and Clippy is clean. The APK is built; the phone still
runs the earlier `c71fe653…` build because ADB is offline, so the visual check
is pending the next install.

Device sample after the first install (`dumpsys meminfo`, `dumpsys cpuinfo`,
`am start -W`):

| Measure | Value |
| --- | ---: |
| PSS | 452,121 kB (active main/chat) |
| RSS | 631,208 kB |
| Swap | 0 kB |
| CPU | 38.7% of one core (active surface) |
| Cold start | 244 ms (earlier idle sample) |

Sample after the security-fix install (`f23ed727…`, 279,088,560 bytes,
`versionCode=358200`), home surface, logged in, 23:35 CET:

| Measure | Value |
| --- | ---: |
| Cold start | 183 ms |
| PSS | 381,017 kB |
| RSS | 559,628 kB |
| Swap | 0 kB |
| GL mtrack | 58,056 kB |
| EGL mtrack | 53,284 kB |
| Graphics total | 111,340 kB |
| CPU after settling | 0% of one core |
| Startup | 89 gateway events, 2 message slots, 29 cosmetic slots |
| Crash / ANR | empty / none since boot |

Sample after the second install:

| Measure | Value |
| --- | ---: |
| PSS | 404,514 kB |
| RSS | 595,400 kB |
| Swap | 0 kB |
| Last ANR | none since boot |
| Crash buffer | empty |

ADB was connected after the build. `install-phone.sh` signed the latest
unsigned file with Sleepy Signer (`CN=sleepy`), pulled
`discord-alpha-358.2-patched-phone-signed.apk` (`c71fe653…`, 278,994,352
bytes) into `dist/`, and installed it over `com.discord`. `dumpsys` reports
`versionCode=358200` and a fresh `lastUpdateTime`; the crash buffer is empty
and no ANR has occurred since boot. The blocklist logs the expected
`/skus`, `/powerups` and `/wishlist` drops. Pressing the in-app **Sleepy
settings** row still opens `dev.sleepy.discord.SleepySettingsActivity`; the
activity is not exported, so that row is the supported launch path.

## Security audit fixes

The final Android security audit found two high issues; both are fixed in the
current build.

- `MESSAGE_CREATE` and `MESSAGE_UPDATE` were never `registry::listen`ed, so
  `filter_message` was unreachable and ClearURLs, `silenceUsers`,
  `blockedStickers` and message cosmetic/tag stripping never ran. The gateway
  install now listens for both.
- The release profile used `panic = "abort"`, so the sink's `catch_unwind`
  guard was a no-op. The profile now uses `unwind`, and `Filters::sync`
  catches panics and forwards the frame instead of crossing the host's
  `extern "C"` boundary.

Smaller fixes: `quiet.json` is `chmod 0600` before the rename; a filtered
batch with more than 65,535 props is forwarded unfiltered; the PayPal logger
rule matches the full path (the host list loses three subsumed entries); and
the APK reuse cache stores the post-build unsigned hash, so an unchanged tree
reuses the signed APK. The blocklist rebuilds 49 host + 1 path + 81 API
entries and assembles.

Remaining from that audit, not fixed here: JNI local-reference and pending
exception hardening, the one-shot `NATIVES_BOUND`, UI lock ordering,
`load_config` TOCTOU, and the documentation drift. The sink has 43 tests and
Clippy is clean.

## Still open

- The third-pass APK is built (`e75a1a8d…`, 277,515,668 bytes unsigned;
  `b3629061…`, 278,699,443 bytes test-signed) but not installed: ADB is
  offline. The phone still runs `c71fe653…` from the second pass, so the
  profile pop-out and profile-card visual check is pending.
- The final desktop and Android audits are separate passes for performance,
  unused code and OWASP/CWE. AGY reached its quota during the residual fix. The remaining audits wait for
  the AGY reset and run as separate sessions; `claude-codex` is reserved by the
  user and is not used.
- `verify-stubs.py` was deleted with `verify-asks.py`; its 358.2 target tables
  were never re-derived, so `check-no-js.sh` and `smali-check.sh` are the
  artifact gates.
- The anonymous-function guard in `patch_js` trusts the numeric function id.
  Keep `SLEEPY_JS_ONLY` with the seven verified tag targets until the remap
  tooling checks the structure.
- `filter_ops` still decodes each UI batch eagerly; a raw pre-scan is the next
  scroll-path optimization.
- `blocklist.py` and the sink still carry some subsumed rules; deduplicating
  them is a size and per-call win with no behaviour change.
