# Android server-tag removal — 2026-12-01

## Why tags were still visible

The native gateway filter strips `primary_guild`, `guild_tag`, `clan_tag` and
`clan_tag_update` from messages and cosmetic events, and the UI matcher hides
the profile-page tag ids. The 357.6 patch log showed that every GuildTag
component and gate was still a `[SKIP]`:

- `shouldDisplayGuildTag` and `useShouldDisplayGuildTag`: decompiler did not
  name the old ids.
- `GuildTag`, `GuildTagBadge`, `BaseGuildTagChiplet`, `GuildTagChiplet` and
  `VoiceGuildTagChiplet`: old ids pointed at other functions or shared bodies.

Those targets had been stale since 357.4. Anything built from a cached or
fetched user object that the gateway filter did not see could still draw a
tag chip.

## Re-derived 357.6 ids

The bundle's Metro modules identify the factories, and their closure tables
map each export to a function id:

| Module | Factory | Export | Function id |
| --- | --- | --- | ---: |
| `modules/guild_tag/native/GuildTag.tsx` | `F8724` | `GuildTagBadge` | 48182 |
| | | `BaseGuildTagChiplet` | 48183 |
| | | `GuildTagChiplet` (default) | 48184 |
| `modules/guild_tag/native/VoiceGuildTag.tsx` | `F17869` | `VoiceGuildTagChiplet` | 71775 |
| `modules/guild_tag/GuildTagUtils.tsx` | `F8580` | `useShouldDisplayGuildTag` | 47783 |
| | | `shouldDisplayGuildTag` | 47784 |

The two gates take `false`; the four components take `null`. The component
stubs cover both React Compiler variants because the module factory creates
the pair. The stale ids `50906`, `47952`, `47953`, `71467`, `47954`, `47554`
and `47553` are removed from the tables.

## Sentry patch drift

The patch suite's only `[FAIL]` on 357.6 was the Sentry breadcrumb lambda:
the hint type moved from `Lio/sentry/x0;` to `Lio/sentry/w0;`. The two-argument
descriptor is now shared by the `j` bridge and
`lambda$addBreadcrumb$6`, so the patch targets the named lambda instead of the
descriptor. The Smali patch applies and `core.py` reports 49 OK, 0 FAIL.

## Build and artifacts

- `discord/tools/build-quiet.sh` could not run because the NDK is not present
  at `.research/android-ndk/android-ndk-r28c`; the native sink source did not
  change, so the checked-in `libplg-arm64.so` was used.
- `cargo test -p quiet`: 24 passed.
- `cargo clippy -p quiet --no-deps -- -D warnings`: clean.
- `02-patch.sh`: core, blocklist, phoenix, keychain, native-sink, settings and
  system-font scripts ran; the final core pass is 49 OK, 0 FAIL.
- `03-build.sh` rebuilt the APK. The final `assets/index.android.bundle`
  contains `return null` for 48182/48183/48184/71775 and `return false` for
  47783/47784.
- Unsigned APK: `discord/dist/discord-alpha-357.6-patched-unsigned.apk`,
  267,152,951 bytes, SHA-256
  `b7f1d45e981605aaa98cf822de44352a74a7d420d9ba32e944180025d7e4b30b`.
- Desktop-test-signed APK:
  `discord/dist/discord-alpha-357.6-patched-aligned-signed.apk`, SHA-256
  `edd6f9a50021cd40d719b55b7f83015294df599b9b9c613539d17a542c85ca88`.
  This uses the test keystore and does not install over `com.discord`.

## On-device step

No ADB device was connected, so the phone-signed install was not run. The
existing `discord-alpha-357.6-patched-phone-signed.apk` is from November 29 and
predates this fix; sign the new unsigned APK on the phone with Sleepy Signer
and install over `com.discord`. Do not uninstall.

## 358.2 (December 1, later the same day)

The rebase to 358200 moved the tag functions again. They were re-derived from
the module path and verified by decompiling each function in the pristine
bundle:

| Function | 358.2 id |
| --- | ---: |
| `GuildTagBadge` | 48186 |
| `BaseGuildTagChiplet` | 48187 |
| `GuildTagChiplet` | 48188 |
| `VoiceGuildTagChiplet` | 71781 |
| `useShouldDisplayGuildTag` | 47787 |
| `shouldDisplayGuildTag` | 47788 |

The broad Hermes tables are not applied on this build. `SLEEPY_JS_ONLY` runs
the six tag stubs only, and the packaged bundle was checked after the build:
the four components return `null` and the two gates return `false`. See the
[358.2 rebase note](android-3582-2026-12-01.md).
