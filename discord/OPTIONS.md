# Options

This is the option list for Discord 358.2 - Alpha (`com.discord`).

Change an option with the patch manager. It writes `options.json`; the next `scripts/02-patch.sh` run applies it:

```bash
tools/patches.py edit                 # interactive list
tools/patches.py set EXTERNAL_BROWSER off
scripts/02-patch.sh build/<version>
scripts/03-build.sh  build/<version>
```

`tools/patches.py list` prints the same list without the detail.
Core patches are always enabled; if a target moved, the patch log
reports a skip instead of guessing.

A per-build `build/<version>/options.json`, when present, takes
precedence over `discord/options.json`.

## Quick reference

### Privacy & tracking

What the app reports, stores, and asks the system for.

| Patch | Default | Current | Risk | Option |
| --- | --- | --- | --- | --- |
| Hide your typing indicator | Off | Off | warning | `DISCORD_HIDE_TYPING_INDICATOR` |

### Ads & monetisation

Storefront, Nitro, quests, orbs, and promotion surfaces.

| Patch | Default | Current | Risk | Option |
| --- | --- | --- | --- | --- |
| Hide remaining promotion surfaces | On | On | safe | `DISCORD_HIDE_EXTRA_PROMOTIONS` |

### Calls & stability

Voice, video, foreground-service, and main-thread behaviour.

| Patch | Default | Current | Risk | Option |
| --- | --- | --- | --- | --- |
| Keep empty DM calls open | Off | Off | test on device | `DISCORD_DISABLE_CALL_IDLE` |

### Interface

What the app shows and how it opens links.

| Patch | Default | Current | Risk | Option |
| --- | --- | --- | --- | --- |
| Open links in your browser | Off | Off | safe | `EXTERNAL_BROWSER` |
| Quiet Super Reactions | On | On | safe | `DISCORD_QUIET_SUPER_REACTIONS` |
| Hide list dividers | Off | Off | safe | `DISCORD_HIDE_LIST_DIVIDERS` |
| Skip masked link warnings | Off | Off | warning | `DISCORD_SKIP_MASKED_LINK_WARNINGS` |
| Show blocked users' messages | Off | Off | warning | `DISCORD_SHOW_BLOCKED_MESSAGES` |

### Sleepy mod set

The rest of sleepy's Discord patch set, beyond the privacy and interface defaults.

| Patch | Default | Current | Risk | Option |
| --- | --- | --- | --- | --- |
| Sleepy's Discord mod set | On | On | warning | `DISCORD_SLEEPY_MODS` |

### Media & data

Animations, uploads, streams, and translations.

| Patch | Default | Current | Risk | Option |
| --- | --- | --- | --- | --- |
| Static sticker previews | On | On | safe | `DISCORD_STATIC_STICKERS` |
| Higher stream quality | Off | Off | warning | `DISCORD_BETTER_STREAM_QUALITY` |
| Higher video upload quality | Off | Off | warning | `DISCORD_BETTER_VIDEO_QUALITY` |

## Core patches

These are always applied.

- **Remove crash reporting** (safe). Sentry's Java and JavaScript SDKs are disabled, every DSN is blanked, and the native crash-reporting libraries are removed.
- **Remove telemetry and analytics** (safe). Analytics events, metrics, jank reports, NetStats, watchdog traces, and the telemetry ring are stubbed.
- **Turn off Phoenix telemetry and native logs** (safe). The Phoenix host library's telemetry gate is forced off at construction, and its native logcat writer is silenced.
- **Disable ad and attribution SDKs** (safe). AppsFlyer, Google Analytics, Firebase Analytics, Install Referrer, and the advertising ID are disabled.
- **Close privacy side channels** (safe). No address-book read, no installed-app enumeration, no exported Discord RPC service, and dead permissions removed.
- **Block tracking and storefront endpoints** (safe). A rebuilt OkHttp interceptor answers analytics, storefront, quest, promotion, and Spotify requests with a local 204.
- **Keep the patched JavaScript bundle** (safe). Discord cannot replace the patched Hermes bundle with an over-the-air download.
- **Remove Shop, Quests, Orbs, and Nitro surfaces** (safe). Storefront and engagement screens are hidden or nulled, and their entry points stop rendering.
- **Remove the Spotify integration** (safe). Spotify calls and track rendering are blocked; a friend's already-cached activity row can still appear.
- **Reduce startup and background work** (safe). Debug logging, logcat capture, resource monitors, and dead startup loads are removed.

## Option details

### Privacy & tracking

#### Hide your typing indicator

`DISCORD_HIDE_TYPING_INDICATOR` · default **off** · currently **off** · warning

Stops outgoing TYPING events, so other people do not see you typing.

This changes what other people see. It does not hide other people's typing from you. Covers the React Native client and Phoenix: the host library's /typing route is rewritten so the native client cannot send a typing event.

### Ads & monetisation

#### Hide remaining promotion surfaces

`DISCORD_HIDE_EXTRA_PROMOTIONS` · default **on** · currently **on** · safe

Hides Nitro upsell pills, the contact-sync prompt, group-chat Nitro banners, picker promotions, and activity previews.

Complements the core Shop/Nitro/Quests removal. Each surface is a separate component and is stubbed independently. React Native only; Phoenix draws its own surfaces.

### Calls & stability

#### Keep empty DM calls open

`DISCORD_DISABLE_CALL_IDLE` · default **off** · currently **off** · test on device

Stops Discord from leaving an empty DM call after three minutes.

The idle disconnect still runs on Discord's servers; this only removes the React Native client-side trigger.

### Interface

#### Open links in your browser

`EXTERNAL_BROWSER` · default **off** · currently **off** · safe

Web links open in your default browser instead of Discord's in-app tab.

Discord already ships the external-browser path. Nothing new runs; the app does not select the in-app tab.

#### Quiet Super Reactions

`DISCORD_QUIET_SUPER_REACTIONS` · default **on** · currently **on** · safe

Stops looping Super Reaction decorations from animating over messages.

React Native only; Phoenix draws its own reactions.

#### Hide list dividers

`DISCORD_HIDE_LIST_DIVIDERS` · default **off** · currently **off** · safe

Removes the thin separator lines between settings and other list rows.

Cosmetic. The divider component is replaced with a null renderer; the rows themselves are untouched. React Native only.

#### Skip masked link warnings

`DISCORD_SKIP_MASKED_LINK_WARNINGS` · default **off** · currently **off** · warning

Opens masked links without Discord's destination warning.

The warning exists to stop phishing. Leave this off unless you accept that risk. React Native only.

#### Show blocked users' messages

`DISCORD_SHOW_BLOCKED_MESSAGES` · default **off** · currently **off** · warning

Shows messages from blocked users without unblocking them.

React Native only; Phoenix draws its own message list.

### Sleepy mod set

#### Sleepy's Discord mod set

`DISCORD_SLEEPY_MODS` · default **on** · currently **on** · warning

Applies the rest of sleepy's Discord switches: games and activity declutter, extra upsells and trials, message cards, spoilers, swipe actions and more.

Whole-function constant stubs re-derived from sleepy's 353.2.0 catalog against the 358.2 bundle. React Native only; Phoenix draws its own screens. The silent-typing part is also enforced natively for Phoenix by patches/phoenix.py.

### Media & data

#### Static sticker previews

`DISCORD_STATIC_STICKERS` · default **on** · currently **on** · safe

Uses still sticker previews and chat images instead of animated ones.

React Native only; Phoenix draws its own sticker previews.

#### Higher stream quality

`DISCORD_BETTER_STREAM_QUALITY` · default **off** · currently **off** · warning

Reports the Nitro high and mid stream tiers as available.

Discord can reject the tier on its side. This does not grant an entitlement; it only stops the client from gating the option. React Native only.

#### Higher video upload quality

`DISCORD_BETTER_VIDEO_QUALITY` · default **off** · currently **off** · warning

Reports the increased video upload quality tier as available. Upload limits are unchanged.

Discord can reject the tier on its side. This does not grant an entitlement. React Native only.
