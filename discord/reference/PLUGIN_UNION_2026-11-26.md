# Plugin union — 2026-11-26

> Historical: the installed builds moved on after this record. The current
> phone build is 357.4 native and the desktop package is `0.1.0.2233-23`; see
> [`SUNBIRD_2026-11-27.md`](SUNBIRD_2026-11-27.md) and the changelog.

This records what happened to the plugin sets requested for the phone and the
desktop: the desktop package's 11 plugins, the Reseam patch bundle, the Valenced
repositories, the Revenge repositories, the Equicord plugins from sleepy's
Equibop backup, and sleepy's own APK patch suite.

The sets do not share a plugin API. Phoenix exposes plugin API 2 on the phone
and the desktop runtime's typed API on the desktop; Valenced and Revenge plugins target
their own JS runtimes and native Kotlin hooks; Reseam patches target the
Android APK. The union is therefore a feature port, not a loader that can run
the original bundles.

## Installed

| Target | What is installed |
| --- | --- |
| Phone | `dist/discord-alpha-357.3-patched-aligned-signed.apk`, ready for Sleepy Signer (the unsigned copy is also in `dist/`). It carries Quiet Phoenix 2.1.0 and Phoenix Toolkit 1.1.0 under Settings → Phoenix. The previous phone-signed APK is archived as `dist/archive/discord-alpha-357.3-patched-phone-signed-2.1.0-superseded.apk`. |
| Desktop | `discord-phoenix 0.1.0.2208-2` pacman package: `/opt/discord-phoenix/`, `/usr/bin/discord-phoenix`, 11 packaged plugins in `/usr/share/discord-phoenix/plugins/`, per-user state in `~/.local/share/discord-phoenix/runtime/`. It is pinned to 2208 because 2233 crashes in the desktop runtime; see [`DESKTOP_PHOENIX_2026-11-26.md`](DESKTOP_PHOENIX_2026-11-26.md). The package is built but not installed system-wide in this session. |

The phone APK was signed on-device with Sleepy's AndroidKeyStore key and
installed with ADB, so it updated the existing app in place. The desktop is
started from the **Discord Phoenix** menu entry.

The packaged plugins are local; no hosts or DNS override is installed for the
online catalog.

## Legend

- **Build** — in the APK patch suite (`patches/core.py`, `blocklist.py`,
  `phoenix.py`) or a build option.
- **Quiet** — Quiet Phoenix 2.1.0.
- **Toolkit** — Phoenix Toolkit 1.1.0.
- **Partial** — the named behaviour is present with the limit in the note.
- **Packaged** — the desktop plugin is installed from `discord-phoenix 0.1.0.2208-2`.
- **Removed** — not in the phone build or the desktop package.
- **—** — no Phoenix API for it.

## Desktop plugin set

The desktop package now ships the eight official plugins that were not
disabled in Phoenix Desktop settings, plus Declutter, NoTrack and the Equicord
extras. The ten plugins that were disabled in the desktop settings are
removed.

| Plugin | Phone | Desktop | Note |
| --- | --- | --- | --- |
| clear-urls | Quiet, Partial | Packaged | Cleans links in received messages; outgoing tracking keys are not stripped. |
| dearrow | Removed | Packaged | Removed from the phone toolkit with the other disabled Equicord mirrors. |
| fakenitro | Partial | Packaged, Partial | Reports tier 2 on the phone; the desktop plugin sends custom emoji as links and does not spoof the tier. |
| fix-embeds | Toolkit | Packaged | Rewrites X, Instagram and TikTok links you send. |
| global-badges | Removed | Removed | Community badges were a disabled Equicord plugin. |
| hide-composer-buttons | Quiet | Packaged (no-op) | Desktop Phoenix 2208 ignores UI hiding. The phone filter still hides Gift and Apps. |
| message-latency | Removed | Removed | Disabled Equicord mirror. |
| message-logger | Removed | Removed | Disabled Equicord mirror. |
| no-profile-themes | Quiet | Packaged | Decorations, nameplates, frames and effects. |
| no-reply-mention | — | Packaged | The phone API cannot change the outgoing mention list. |
| reviewdb | Removed | Removed | Disabled Equicord mirror. |
| silent-typing | Build, Quiet | Packaged | Native `/typing` route patch plus the plugin switch. |
| spoiler-mode | Toolkit | Removed | Not an Equicord plugin; removed with the desktop plugins disabled in Phoenix settings. |
| taptap | — | Removed | No phone double-tap hook; removed from the desktop package. |
| text-replace | Removed | Removed | Disabled Equicord mirror. |
| translate | Removed | Removed | Disabled Equicord mirror. |
| view-raw | Removed | Removed | Disabled Equicord mirror. |

The new desktop plugins are Declutter, NoTrack and `equicord-extras`
(SilenceUsers, StickerBlocker, ToastNotifications and VoiceJoinMessages). See
[`DESKTOP_EQUICORD_2026-11-26.md`](DESKTOP_EQUICORD_2026-11-26.md). Declutter
removes the data behind decorations, clan tags, boosts, quests, Orbs and
promotions; the Nitro, Shop and Quests rows are native GPUI elements and stay
on the 2208 runtime. NoTrack filters the science, analytics, metrics, track and
telemetry paths, and the package kills crash reporting with a patched Sentry
DSN, no crash-handler binary and a one-time local analytics purge.

## Reseam (52 patches)

**In the APK build:** Better stream quality, Better video quality, Block
analytics, Block crash reports, Chat animation switch, Disable call idle,
Hide activity invites, Hide gift button, Hide gift cards, Hide group chat
promotion, Hide link cards, Hide Nitro buttons, Hide picker promotions, Hide
quests, Hide shop entry, Hide theme activity previews, Hide typing indicator,
Keep patched bundle, Quiet Super Reactions, Show blocked messages, Skip masked
link warnings, Static chat emoji, Static chat GIFs, Static stickers.

**No longer covered:** Hide blocked messages, Keep deleted messages, Local
edit history and Precise timestamps. Their Toolkit ports were removed with the
Equicord mirrors that the backup has disabled.

**Already covered by a build option or Quiet Phoenix:** Hide contact sync
prompt (deliberately not stubbed), Hide reactions (partial), Hide reply
previews (partial).

**Not portable:** Add source cards, Colored names, Custom themes, Draft
preview, Instant chat jumps, Jump to first message, Local read state, Local
themes, Moderator badges, Premium app icons, Replies without pings, Reveal
spoilers, Server details, Sticker links (partial through FakeNitro), Freemoji
(partial through FakeNitro), Developer menu (partial: the Phoenix unlock
already exposes the staff settings), Disable message swipes.

## Valenced

### bleelblep (17)

| Plugin | Status |
| --- | --- |
| Character Counter | — (no composer text hook) |
| Custom Timestamps | — (removed with the disabled Equicord mirrors) |
| Hide Call Buttons | Quiet (`hideCallButtons`, default off) |
| Hide Servers | — (would need navigation state rewriting) |
| Live Markdown | — (no composer preview) |
| New Members | — |
| No Dividers | Quiet (`hideDividers`) |
| Pocket Browser | — (no webview tab) |
| Pronouns | — (removed with the disabled Equicord mirrors) |
| ReviewDB | — (removed with the disabled Equicord mirrors) |
| Round Corners | — (Phoenix draws its own chrome) |
| Send Tweaks | — (text replacement was removed) |
| Sharp Corners | — |
| Show Tag | — |
| Staff Tags | — |
| Text Animation | — |
| Timezones | — |

### k1ng0p (9)

| Plugin | Status |
| --- | --- |
| Last Online Tracker | — (no presence history store) |
| Profile Replies | — |
| Watchlist | — |
| Instant Actions | — (no confirmation interception) |
| Junk Cleanup | Quiet, Partial (promotions, decorations, pending, sidebar rows, composer and call buttons) |
| Platform Indicators | — |
| Platform Spoof | — |
| Plugin Browser | — |
| ValidUser | — |

### shewho (34)

| Plugin | Status |
| --- | --- |
| Auto Quest | Build (quests are blocked) |
| Better Devices | — |
| BetterInbox | — |
| Chat Bubbles | — |
| Chatbox Avatar | — |
| Diagnostics | — |
| Client Utils | — |
| CloudSync | — |
| Clyde Utils | — |
| Dreamscape | — |
| Emoji Packs | — |
| File Uploader | — |
| Font Packs | — |
| Global Emojis | — |
| Hex Color | — |
| Icon Packs | — |
| ImageStealer | — |
| Live Markdown | — |
| Markdown Toolbar | — |
| Message Tweaks | — (removed with the disabled Equicord mirrors) |
| More Alts! | — |
| Plugin Browser | — |
| Quoter | — |
| RoseLib | — |
| Server Info | — |
| Split Messages | — (one send hook cannot send several messages) |
| Themes | — |
| Tilt Physics | — |
| Toast API | — (Quiet Phoenix has its own toasts) |
| Typing Styles | — |
| Vencord Tab | — |
| ViewRaw | — (removed with the disabled Equicord mirrors) |
| VodkaXMartini Themes | — |
| YouBar+ | — |

### wolfplugs (10)

| Plugin | Status |
| --- | --- |
| AddAttachments | — |
| Bot Client | — |
| Gif Text | — |
| Global Badges | — (removed with the disabled Equicord mirrors) |
| MediaUtils | — |
| NSFW Blur | — |
| PetPet | — |
| Questify | Build (quests are blocked) |
| Sound Controls | — |
| ToyLink | — |

### accentaro (9)

| Plugin | Status |
| --- | --- |
| Better You Bar | — |
| Collapsible UI | — |
| Declutter | Quiet, Partial |
| Feeds Page | — |
| GIF Providers | — |
| GIF to Chat Input | — |
| Github Repos | — |
| Quoter | — |
| Server Drawer | — |

### slim (1)

| Plugin | Status |
| --- | --- |
| Read All Servers | — (no mark-read API) |

## Revenge

The Revenge community and WolfPlugs Revenge repositories overlap. Statuses:

| Plugin | Status |
| --- | --- |
| Anonymous File Names | — |
| Themes API | — |
| Better Chat Buttons | Quiet, Partial (extra buttons hide; no never-collapse) |
| Better Typing Indicators | — |
| Block YouTube Ads | — |
| Dashless | Toolkit |
| Developer Kit | — |
| Disable Call Idle | Build |
| Fake Nitro | Partial (tier only) |
| File Size on Picker | — |
| GIF to Chat Input | — |
| Global Badges | — (removed with the disabled Equicord mirrors) |
| Hide Blocked Messages | — (removed with the disabled Equicord mirrors) |
| Join as Lurker | — |
| Link Alert Copy | — |
| Mention Avatars | — |
| Message Link Preview | — |
| Message Logger | — (removed with the disabled Equicord mirrors) |
| No Idle | — |
| Reactions Sheet Fix | — |
| Themes | — |
| Shiki Codeblocks | — |
| Show Timeout Duration | — |
| Silent Typing | Build, Quiet |
| Sound Controls | — |
| Tenor GIF Search | — |
| Legacy Themes | — |
| Who Reacted | — |
| AddAttachments, Bot Client, Gif Text, MediaUtils, NSFW Blur, PetPet, Questify, ToyLink | Same as wolfplugs above |

## Equicord (62 enabled in the backup)

See [`EQUICORD_PORT_2026-11-26.md`](EQUICORD_PORT_2026-11-26.md). The enabled
set is covered, partially covered, or listed there as not portable. The short
version is also in that file's first table and its `Not portable` section.

## sleepy's own set

The APK patch suite, the option picker and Quiet Phoenix are the existing
Sleepy set. The 357.3 suite applies 392 core targets and 5 optional targets;
the Quiet Phoenix and Toolkit pages are the runtime layer.

## Why the rest are absent

- **Native Android plugins** (Valenced `dist.android` Kotlin, Revenge native
  hooks): Phoenix's plugin API runs JavaScript inside the Phoenix process; it
  does not expose Valenced's or Revenge's native runtime.
- **Composer and navigation UI**: API 2 has header/composer buttons, message
  accessories and actions, and profile sections; it does not have a composer
  text pipeline, bottom tabs, custom pages, a webview, or a navigation rewrite.
- **Multiple sends and read state**: `messages.onSend` returns one string or
  cancels; there is no "send these three messages" or "mark all read" call.
- **Server-side or entitlement actions**: quests, NSFW age gates, interactions
  and votes need server permission; a client cannot grant them.
- **Desktop plugins**: the desktop package ships 11 local plugins. The
  Valenced/Revenge mobile-only plugins cannot load into Desktop Phoenix, and
  the ten plugins disabled in Phoenix Desktop settings are removed. Desktop
  Declutter removes profile and promotion data; the 2208 runtime has no UI-op
  stream, so view-tree-only rows and buttons stay.

## Verification

The phone gateway and text paths were exercised with an offline API stub:
spoiler and embed rules, dashless names, blocked messages and the Quiet
Phoenix filters. The rebuilt APK passes `verify-stubs.py` with **392/392 core**
and **5/5 optional** targets. The UI matchers were not individually exercised.
The desktop package was smoke-tested: build 2208 with all 11 plugins ran for the
full test window without a fatal signal, and a Node mock exercised the
Declutter, NoTrack and Equicord-extras paths. No login was performed during
that test.
