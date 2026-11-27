# Enabled Equicord plugins not natively ported — 2026-11-27

Source: `equicord-all-backup-2026-11-26.json` (430 plugins registered, 62
enabled). Excluded on request: **Questify** (used to declutter quests) and
**VoiceJoinMessages** (the VC-join notifier).

The native build covers ClearURLs, SilenceUsers, StickerBlocker,
NoPendingCount, Declutter, NoTrack, CrashHandler, ConsoleJanitor,
DisableCallIdle, SilentTyping and the promotion/upsell surfaces. The entries
below are the enabled plugins with no native equivalent or only a partial one.

## No native equivalent

| Plugin | What it does | Why it is not native yet |
| --- | --- | --- |
| `VoiceRejoin` | Rejoins a voice channel after a disconnect. | Needs the voice gateway and a reconnect timer. |
| `WaitForSlot` | Waits for a full voice channel and joins when a slot opens. | Needs voice-state subscriptions and a queued join. |
| `FollowVoiceUser` | Follows a friend between voice channels. | Needs voice-state tracking and a join call. |
| `HomeTyping` | Shows the typing indicator on the Home tab. | Needs the typing store and a synthetic event. |
| `ReadAllNotificationsButton` | Marks every channel read in one action. | Needs a bulk read call and a new button. |
| `WhosWatching` | Shows who is watching a stream. | Needs the stream/voice participant view. |
| `ScheduledMessages` | Sends a message at a set time. | Needs a timer and a scheduled send. |
| `VoiceMessageTranscriber` | Transcribes voice messages on-device. | Needs an ML model and audio decoding. |
| `VoiceDownload` | Downloads voice messages. | Needs the attachment pipeline. |
| `VolumeBooster` | Raises voice volume above 100%. | Needs the WebRTC audio sink. |
| `BetterImageEditor` | Adds image-editor controls. | Needs a native editor surface. |
| `NewGuildSettings` | Applies defaults when joining a server. | Server-side defaults; no client surface to patch. |
| `EquibopStreamFixes` | Unlocks stream quality options beyond the current bypass. | The Go Live quality bypass is native; resolution/bitrate controls are not. |
| `FakeNitro` | Spoofs emoji/sticker/GIF perks and stream quality. | Only the stream-quality bypass is native; the cosmetic spoofs were removed. |
| `Experiments` | Opens the experiment picker. | The staff Experiments page exists; there is no native picker. |
| `VoiceMessages` | Sets noise suppression and echo cancellation. | Phoenix uses its own defaults; the two settings are not exposed. |
| `ToastNotifications` | Toast options for friend servers, DND, streamer mode, position and timeout. | Direct and group message toasts exist; the extra options do not. |
| `NoPendingCount` | Hides friend, message and premium-offer counts. | Friend and message counts are native; the premium-offer badge is a best-guess id. |
| `Anammox` | Hides DMs, quests, boosts, billing and gift upsells. | The promo filters cover the quest, boost, billing and gift surfaces; the DM switch has no equivalent. |

## Desktop or Electron only

These have no meaningful Phoenix native surface:

`WebKeybinds`, `WebScreenShareFixes`, `WebContextMenus`, `DisableDeepLinks`,
`SupportHelper`, `LoadingQuotes`, `AltKrispSwitch`, `FixDiscordCss`,
`VesktopPatches`.

## Embed or media only

These need native embed rendering or a media pipeline, not a UI filter:

`FixYoutubeEmbeds`, `BetterYouTubeEmbeds`, `YoutubeAdblock`, `TidalEmbeds`.

## Framework and API entries

These are not user-facing plugins and are intentionally absent:
`Settings`, `EquicordHelper`, `ConcatenatedComponentExtractor`,
`ConcatenatedModules`, `BadgeAPI`, `ContextMenuAPI`, `NoticesAPI`,
`AudioPlayerAPI`, `HeaderBarAPI`, `ProfileSectionsAPI`, and the other
`*API` dependencies.

## Covered at a different layer

- **NoTrack** — the APK blocks analytics at the host and the desktop filters
  `/science`, `/analytics`, `/metrics`, `/track` and `/telemetry`.
- **CrashHandler, ConsoleJanitor** — Sentry and the permanent logcat reader
  are removed at the APK/package level.
- **DisableCallIdle** — `DISCORD_DISABLE_CALL_IDLE` removes the client idle
  trigger.
- **SilentTyping** — the `/typing` route and the outgoing typing request are
  dropped.
- **Declutter** — the native UI-op and Div filters cover the enabled cosmetic,
  promo, boost and shop rows.
- **NoNitroUpsell** — the new exact ids, family prefixes and host paths hide
  the Nitro surfaces it targets.
