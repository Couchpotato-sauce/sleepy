# Android element hiding — 2026-11-29

## Scope

This note records the review for hiding profile decorations and server/clan
tags on the Android 357.6 build, and the native changes made after reading the
Valenced and Revenge plugin repositories.

## Plugin review

Accentaro's Declutter plugin is the most complete public example. It hides:

- Avatar decorations through `useAvatarDecoration`, `getAvatarDecoration` and
  `Avatar`'s `avatarDecoration` prop.
- Nameplates through `useNameplate` and the `Nameplate` component.
- Profile frames through `useProfileFrame` and the profile frame component.
- Profile effects and display-name styles through their hook/result objects.
- Server tags through `useShouldDisplayGuildTag`, `shouldDisplayGuildTag`,
  `getUserPrimaryGuild`, `GuildTag` and `VoiceGuildTag`.
- Message decorations and tags by nulling `avatarDecorationURL`,
  `clanTagGuildId`, `clanTag` and `clanBadgeUrl` in `createMessageContent`,
  including the referenced message.

The other checked repositories use the same module or prop approach. These are
JavaScript patches and cannot run in Sleepy, which has no JavaScript runtime.
They confirm the field names and the surfaces the native filters must cover.

## Native coverage

The sink already strips the raw API fields:

- Decorations: `avatar_decoration_data`, `collectibles`, `nameplate`,
  `profile_effect`, `theme_colors`, `profile_frame` and
  `display_name_styles`.
- Server tags: `primary_guild`, `guild_tag`, `clan_tag` and
  `clan_tag_update`.

The gateway filter covers READY, guild, member, presence, voice, relationship
and channel events, and message create/update. This change adds
`CHANNEL_RECIPIENT_ADD` and `CHANNEL_RECIPIENT_REMOVE`, which can carry a user
object when a group DM recipient changes. The UI filter also hides the profile
decoration and server-tag accessibility ids as a fallback.

## Cleanup

`patches/native/quiet-src/Cargo.toml` carried a `[profile.release]` section
that the phoenix-unlock workspace root ignores. It was removed, which also
removes Cargo's ignored-profile warning. The workspace root still builds with
`opt-level = "s"`, fat LTO, `panic = "abort"`, one codegen unit and strip.

## Verification

- `cargo test -p quiet`: 24 passed.
- Stable and nightly Clippy: clean.
- `libplg.so`: 437,536 bytes, SHA-256
  `45652f3722ca522bc1a44cd44a17c4941ebfdff2ca54e95b7219b2f3ebb9d3a7`.
- The APK was not rebuilt or signed; the source and sink template are ready for
  the next `02-patch.sh` and `03-build.sh` run.
