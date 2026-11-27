# Equicord plugin port — updated 2026-11-27

This notes how the Equicord plugins enabled on sleepy's Equibop install map to
the phone and the desktop clients. The source is the Equicord backup dated
2026-11-26: 430 plugins registered, 62 enabled. Plugins disabled in the backup
are not ported. Thirteen of the enabled plugins are API-only dependencies with
no user-facing behaviour; two more are internal concatenation helpers.

## Current phone build — 357.4 native

The phone has no QuickJS host. The native sink hooks Phoenix's gateway
registry on the store thread and filters `MESSAGE_CREATE` and `MESSAGE_UPDATE`
before the original handler:

| Equicord plugin | What the native sink does | Limits |
| --- | --- | --- |
| ClearURLs | Strips tracking parameters from links in message text and embed URLs. | Message links only. Links opened from a profile or the in-app browser are not cleaned. |
| SilenceUsers | Drops a message whose author is in the silenced-user list. | Create and update. |
| StickerBlocker | Removes listed sticker IDs; drops the message when no content, attachment or embed remains. | Reads `sticker_items` only. |
| NoPendingCount | Hides the friend and message request badges by exact accessibility id; the request rows and Pending tab stay. | The premium-offer badge id is a best guess. |
| ToastNotifications | Shows an Android toast for a new direct or group message. | Friend-server messages, Do Not Disturb, streamer mode, position and timeout are not implemented; a message sent from another client can toast because the sink has no account id. |
| Declutter | Hides the promo rows, upsell ids and icons through the UI-op filter. | The enabled backup rows are covered; single-word channel labels stay visible. |
| SilentTyping | The APK's `/typing` route rewrite. | Unchanged. |
| System font | The Typeface resolver calls the Sleepy helper; the device font replaces gg sans. | Read once per process; restart to apply. |
| Questify/NoNitroUpsell/Anammox | The promotion and sweep filters hide quests, Nitro upsells, boosts, billing and gift promos. | The DM option in Anammox and quest auto-complete are not ported. |

Open **Sleepy settings** from the launcher to change the switches and the ID
lists. The activity writes `quiet.json`; the sink reads it at process start.
The switches now gate their filters: analytics blocking, promo declutter,
pending counts, link cleaning, haptics and message toasts.

Not ported in this build: **VoiceJoinMessages** (needs a synthetic local
message), **FakeNitro tier** (`READY` does not pass through the registry),
**EquiTweaks adopt-tag** (id not captured). NoTrack, crash reporting and the
console logger stay covered at the APK level.

The Hermes target gate (`verify-stubs.py`) does not pass on this 357.4 tree:
the target table's ids no longer match the bundle's function names. The React
Native fallback is not the UI Phoenix draws, so the native filters above do not
depend on it. Re-derive the table from a pristine bundle before claiming a
passing gate.

The desktop port is the `discord-phoenix 0.1.0.2233-23` package. Its filters
are native; [DESKTOP_EQUICORD_2026-11-26.md](DESKTOP_EQUICORD_2026-11-26.md)
holds the details. NoPendingCount is now native there too: the loader hooks the
DM badges, the Friends-row count and the Home badge, with two switches in the
Sleepy tab. The package also hides the boost and shop families and writes the
desktop system font into every hooked GPUI style.

The enabled plugins with no native equivalent or only a partial one are listed
in [`MISSING_PLUGINS_2026-11-27.md`](MISSING_PLUGINS_2026-11-27.md), excluding
Questify and VoiceJoinMessages.

## Historical phone build — Quiet Phoenix 2.1.0 (357.3 JS)

The sections below describe the previous JavaScript port. They are kept for
the mapping, not as the current behaviour.

## Phone: new behaviour in 2.1.0

| Equicord plugin | What the build does | Limits |
| --- | --- | --- |
| ClearURLs | Strips tracking parameters from links in message content and embed URLs before Phoenix stores them. | Message links only. A link opened from a profile, settings or the in-app browser is not cleaned. |
| SilenceUsers | Drops `MESSAGE_CREATE` from user IDs listed in the setting. | Create only. An edit or a reaction from a silenced user still arrives. |
| StickerBlocker | Removes listed sticker IDs from `MESSAGE_CREATE`; hides the message when nothing else remains. | Reads `sticker_items` only. IDs are entered in the plugin settings. |
| NoPendingCount | Hides small numeric badges whose container names a pending friend request, message request or premium offer. | Accessibility-id matcher. The request rows and the Pending tab stay. Needs a device pass. |
| Declutter | Hides clan tags, display-name styles, the Library and Family Center rows, and the adopt-tag prompt. The existing filters cover avatar decorations, nameplates, profile frames and effects, billing, gifts, and shop/quest rows. | Audio menus are not matched. Usernames are not forced visible. |
| EquiTweaks | Hides the adopt-tag prompt (`disableAdoptTagPrompt`). | The other EquiTweaks switches were off in the backup. |
| ToastNotifications | Shows an Android toast for new direct messages, group messages and friends' server messages while the app is open. | No position, timeout, opacity or maximum-count controls. Streamer mode and Do Not Disturb are not checked. |
| VoiceJoinMessages | Posts a local message in a friend's one-to-one DM when they join a voice channel. | One-to-one DMs only. No group DM, server channel, member count or self option. |
| FakeNitro | Rewrites `user.premium_type` to 2 in `READY`, so Phoenix offers the Nitro client controls. | Client-side gate only. Discord can reject an entitlement; this does not grant Nitro. |
| SilentTyping | The existing native `/typing` route patch and switch. | Unchanged. The backup's indicator-hiding sub-switches are all off, so the separate incoming-typing filter stays off. |

## Phone: covered before 2.1.0

| Equicord plugin | Where it is covered |
| --- | --- |
| DisableCallIdle | `DISCORD_DISABLE_CALL_IDLE` removes the client-side idle trigger. |
| NoTrack | The core patch removes analytics and NetStats at the source. |
| CrashHandler, ConsoleJanitor | Sentry, telemetry and the permanent logcat reader are removed at the APK level; Spotify logging is gone with the Spotify integration. |
| Questify | Quest API requests are blocked and the quest UI is hidden. Quest auto-complete is not ported because the requests it needs are blocked. |
| NoNitroUpsell, Anammox | The promotion and decoration filters and the store blocklist cover the enabled surfaces. The unavailable-emoji-list item is only partial. |
| Experiments | phoenix-unlock exposes the staff settings and DevTools pages. There is no experiment picker. |
| EquibopStreamFixes | The React Native quality constants and the FakeNitro tier cover the client gates. Phoenix's native encoder limits, bitrate floor and keyframe interval are not patched. |
| VoiceMessages | Phoenix uses its own noise-suppression and echo-cancellation defaults; the plugin's two settings are not exposed. |

## Phone: removed in Toolkit 1.1.0

The first port put features from Equicord plugins that the backup has disabled
into Phoenix Toolkit. Toolkit 1.1.0 removes them:

| Removed feature | Disabled Equicord plugin |
| --- | --- |
| PronounDB pronouns | UserMessagesPronouns |
| Custom timestamp format | CustomTimestamps |
| Message send latency | MessageLatency |
| Translate action | Translate |
| ReviewDB profile section | ReviewDB |
| Community badges | GlobalBadges |
| Deleted-message log and edit history | MessageLogger |
| Text replacement rules | TextReplace |
| DeArrow titles and thumbnails | Dearrow |
| Blocked-message hiding | NoBlockedMessages |

Spoiler mode, the X/Instagram/TikTok embed fixer and dashless channel names are
not Equicord mirrors and stay. Quiet Phoenix keeps its own promotion,
decoration and UI filters, including the switches that match enabled Equicord
plugins.

## Desktop: packaged plugins

The desktop package ships 11 plugins. The enabled Equicord mirrors are:

| Equicord plugin | Desktop plugin | What it does | Limits |
| --- | --- | --- | --- |
| ClearURLs | `clear-urls` | Cleans tracking parameters in received and sent message links. | Message links only. |
| FakeNitro | `fakenitro` | Sends custom emoji as links and renders fake emoji and stickers. | This desktop plugin does not spoof the account tier. |
| SilentTyping | `silent-typing` | Drops the outgoing typing request. | None. |
| Declutter | `declutter` | Strips profile cosmetics, clan tags, boost fields, quests, Orbs and promotion payloads. | UI-only buttons and rows stay; the 2208 runtime has no UI-op stream. |
| NoTrack | `notrack` | Filters `/science`, `/analytics`, `/metrics`, `/track` and `/telemetry` uploads and keeps the badge and broadcaster-stream events. | Crash reporting is killed by the package: patched Sentry DSN, no crash-handler binary, and a one-time local analytics purge. |
| SilenceUsers | `equicord-extras` | Drops messages from listed user IDs. | Create and update. |
| StickerBlocker | `equicord-extras` | Removes listed stickers and hides a message that becomes empty. | Reads `sticker_items` only. |
| ToastNotifications | `equicord-extras` | Shows a native banner for DMs, group DMs and friends' server messages. | No position, timeout, opacity or streamer-mode controls. |
| VoiceJoinMessages | `equicord-extras` | Posts a local DM message when a friend joins a voice channel. | One-to-one DMs only; no member count. |

The package also keeps the official DeArrow, embed-fixer, composer-filter,
profile-cosmetic-filter and no-reply-mention plugins. The ten plugins disabled
in Phoenix Desktop settings are not packaged; see
[`DESKTOP_EQUICORD_2026-11-26.md`](DESKTOP_EQUICORD_2026-11-26.md).



## Not portable

These have no Phoenix equivalent in plugin API 2, or they are desktop-only:

- **Desktop or Electron:** `FixDiscordCss`, `VesktopPatches`, `WebKeybinds`,
  `WebScreenShareFixes`, `WebContextMenus`, `DisableDeepLinks`,
  `SupportHelper`, `LoadingQuotes`, `AltKrispSwitch`.
- **Framework and API-only:** `Settings`, `EquicordHelper`, the seven API
  plugins, `ConcatenatedComponentExtractor`, `ConcatenatedModules`,
  `ProfileSectionsAPI`, `BadgeAPI`, `ContextMenuAPI`, `NoticesAPI`,
  `AudioPlayerAPI`, `HeaderBarAPI`.
- **Needs a gateway send, voice control or on-device ML:** `VoiceRejoin`,
  `WaitForSlot`, `FollowVoiceUser`, `HomeTyping`, `ReadAllNotificationsButton`,
  `WhosWatching`, `ScheduledMessages`, `VoiceMessageTranscriber`,
  `VoiceDownload`, `VolumeBooster`, `BetterImageEditor`.
- **Native embed rendering:** `FixYoutubeEmbeds`, `BetterYouTubeEmbeds`,
  `YoutubeAdblock`, `TidalEmbeds`.
- **Server-side defaults:** `NewGuildSettings`.

## Verification

The phone gateway paths were exercised with an offline stub: READY tier
rewrite, link cleaning, silenced messages, blocked stickers, message toasts and
one voice-join message. The UI matchers are not device-tested for this rebuild.
The pending badge, clan tag, username style, Library/Family Center and
adopt-tag matchers all depend on accessibility ids that were not captured from
this Discord version. `verify-stubs.py` reports **392/392 core** and **5/5
optional** targets in the rebuilt APK.

The desktop plugins were loaded by the real 2208 runtime in a separate profile:
all 11 loaded, the gateway hooks registered, and the app ran for the full test
window with no fatal signal. A Node mock exercised the Declutter field
removal and response emptying, the NoTrack science filter and the Equicord
extras message, toast and voice-join paths. The desktop UI paths cannot be
tested because the runtime does not expose them.

The backup's `EquiTweaks.noMirroredCamera` is false, but this build keeps the
camera unmirror patch from earlier releases. The port does not change that
build-level behaviour.

The Valenced, Revenge, Reseam and desktop sets requested for the same build
are mapped separately in
[`PLUGIN_UNION_2026-11-26.md`](PLUGIN_UNION_2026-11-26.md). Phoenix Toolkit now
holds only the non-Equicord parts of those sets.
