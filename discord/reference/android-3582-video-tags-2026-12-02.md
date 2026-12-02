# Android 358.2 video and tag follow-up — 2026-12-02

## What the installed build contained

The phone-signed `discord-alpha-358.2-patched-phone-signed.apk` bundle hashes
to `f1eee4ee6960defa2a1b41a1b0afd54043c937619217524faa45704fbadf5e0e`,
the same bundle as the built tree. The six tag stubs all return their target:

| Function | Id | Result |
| --- | ---: | --- |
| `GuildTagBadge` | 48186 | `null` |
| `BaseGuildTagChiplet` | 48187 | `null` |
| `GuildTagChiplet` | 48188 | `null` |
| `VoiceGuildTagChiplet` | 71781 | `null` |
| `useShouldDisplayGuildTag` | 47787 | `false` |
| `shouldDisplayGuildTag` | 47788 | `false` |

The shared user record's normalizer, `ensureUserPrimaryGuild` (26628), also
already returned `null`. Tags that still drew therefore did not come from the
four JS chip components or from `UserRecord.primaryGuild`.

## Server tags

The native UI matcher covered only `profile-server-tag`,
`guild-profile-server-tag` and `profile-primary-guild`. The 358.2 host library
contains other tag ids, including `tag-after-text` on message author rows and
the `server-tag-picker-*` settings surfaces. The matcher now also covers:

`profile-guild-tag`, `shell-profile-server-tag`, `guild-tag-`,
`guild_tag`, `clan-tag`, `clan_tag`, `member-guild-tag`,
`member-server-tag`, `dm-guild-tag` and `tag-after-text`.

The tag target list keeps `ensureUserPrimaryGuild` in the
`SLEEPY_JS_ONLY` pass, so the shared user record cannot reintroduce
`primaryGuild` after an update.

## Video and PIP

The 358.2 tree still carried the blank-video-view workaround even though
`options.json` had it off. The patch replaces `VideoStreamViewManager`'s
`createViewInstance` bridge with a plain `android.view.View`, so no
`TextureView`, surface or video layer is created. A call's video tiles and its
PIP window are black by design.

This pass restores the stock `VideoStreamViewManager.smali` from a fresh
decode of `apk/unlocked.apk`. The tree now has no blank-view marker, and the
options are:

```json
"DISCORD_BLANK_VIDEO_VIEWS": false,
"DISCORD_EGL_NONBLOCKING": false,
"DISCORD_STOCK_VIDEO_SURFACE": false
```

The stock path draws video and lets PIP use the client's own surface. The
known risk is the Android 17 DP11 HWUI release of the video `TextureView`
layer (`AutoBackendTextureRelease`, invalid `GrBackendTexture`). If a call or
PIP black-screens and the RenderThread aborts, set
`DISCORD_BLANK_VIDEO_VIEWS=true`, re-decode the base, and rebuild; that
workaround is the stable fallback but keeps video tiles blank.

## Native sink

`tools/build-quiet.sh` rebuilt the sink with NDK r28c. The 24 tests pass and
Clippy is clean. The binary carries the reentrant UI lock, the `catch_unwind`
around every filter, the 8192-id hidden-node cap and the broader tag matcher.
This is the scroll-time guard set from the 357.6 note; the exact channel-list
crash still needs a device trace to confirm the trigger.

## Build

`02-patch.sh` reports 65 applied, 39 skipped and 0 failed; core's final pass
is 49 OK. `03-build.sh` produced:

| File | Size | SHA-256 |
| --- | ---: | --- |
| `dist/discord-alpha-358.2-patched-unsigned.apk` | 277,579,304 | `1c5d8823…` |
| `dist/discord-alpha-358.2-patched-aligned-signed.apk` | 278,764,979 | `a3ef492b…` |

The bundled bundle is
`58b2f8f37ef6217b8b9230e8c436eee19b136dd2851dc21f18db6a86cc8a541e`;
the bundled `libplg.so` is
`65de7feb81243d62ff41bcd851aa2b721145e1470b82afa105510c552477e758`.

No ADB device is connected. Sign the unsigned APK on the phone with Sleepy
Signer (`CN=sleepy`) and install it over `com.discord`; do not uninstall. The
old phone-signed APK stays in `dist/` as the fallback.
