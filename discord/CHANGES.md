# What's different in this Discord build

This version is based on **Discord 357.4 Alpha (357204)** and runs Discord's
Phoenix native client, unlocked with
[phoenix-unlock](https://github.com/mantikafasi/phoenix-unlock).

The changes are the same kind as before: no crash reporting, no telemetry, no
ads or storefront prompts, and fixes for calls that froze or dropped. This
release also adds an option picker: run `tools/patches.py edit`, or read
[`OPTIONS.md`](OPTIONS.md), to turn individual behaviour patches on or off
before building.

## Phoenix

Phoenix is Discord's new native client. phoenix-unlock removes its access gate,
so it starts on any account, and enables the Staff Settings and DevTools pages.
The QuickJS plugin host is **not included**. `libplg.so` is a 345 KB native
Rust library instead: it reads Phoenix's UI-op wire format and collapses
promotion rows, Orbs, quest cards and composer gift nodes to zero layout size,
and drops analytics, shop, quest and Orb host calls. There is no JavaScript
engine or bundled plugin bundle in the APK.

The privacy, network and call patches edit the Android host app and the OkHttp
clients that both clients use. Phoenix's own telemetry gate is switched off,
its native logcat writer is silenced, and the external-reports, Adjust and
Spotify hosts are patched to unresolvable names.

The native sink replaces Quiet Phoenix's promotional filtering. Message-level
plugins that needed JS (ClearURLs content rewrites, FixEmbeds, FakeNitro
sending, toasts and voice-join messages) are not in this build. See
[`reference/PHOENIX_3574.md`](reference/PHOENIX_3574.md) for the split.

### Equicord plugins, ported

If you used Equibop, most of the plugins you had on are now part of the Phoenix
build. Under Settings → Phoenix you can:

- clean tracking parameters out of links in messages;
- hide messages from listed user IDs and remove listed stickers;
- hide pending request counts, clan tags, username styles, the Library and
  Family Center rows, and the adopt-tag prompt;
- show a toast for new DMs, group messages and friends' server messages;
- post a local message in a friend's DM when they join a voice call;
- report a Nitro tier to this device only. Discord can still refuse the
  entitlement, so this does not grant Nitro.

Silent typing, call-idle, quest and Nitro removal, and the telemetry stripping
were already in the build. Voice rejoin, scheduled messages, voice
transcription, the embed fixes and the desktop-only plugins have no Phoenix
equivalent. The full list is in
[`reference/EQUICORD_PORT_2026-11-26.md`](reference/EQUICORD_PORT_2026-11-26.md).

The desktop client carries the same enabled set through its own plugin API:
Declutter, NoTrack, silenced users, sticker blocking, message toasts and
voice-join messages, plus ClearURLs, FakeNitro, SilentTyping, the embed fixer
and the profile-cosmetic filter. Desktop Declutter removes the data behind
decorations, clan tags, boosts, quests, Orbs and promotions; the 2208 desktop
runtime cannot hide buttons and rows that live only in its native view tree,
so the Nitro, Shop and Quests rows remain. Desktop NoTrack filters the
science, analytics, metrics, track and telemetry paths, and the package kills
crash reporting with a patched Sentry DSN, no crash-handler binary and a
one-time local analytics purge.

### More plugin ports

Phoenix Toolkit keeps the portable parts of the desktop plugin set that are not
Equicord mirrors. Under **Settings → Phoenix → Phoenix Toolkit** you can turn
on:

- spoiler mode for everything you send;
- X, Instagram and TikTok embed fixes;
- spaces in channel names.

Native-only plugins such as themes, chat bubbles, voice effects, file
uploaders and multi-account switching have no Phoenix API. The full matrix is
in [`reference/PLUGIN_UNION_2026-11-26.md`](reference/PLUGIN_UNION_2026-11-26.md).

### Installing this build

The phone APK in `dist/` is aligned and signed with the build key; re-sign
`dist/discord-alpha-357.3-patched-aligned-signed.apk` with Sleepy Signer to
install over your existing Discord and keep your login and app data. The
unsigned copy is also there for a signer that wants one. The desktop copy is
the `discord-phoenix 0.1.0.2208-2` pacman package; see the README for its paths
and launcher.

This is a modified copy of the Discord Android app. Nothing about how you chat,
call or use Discord has been redesigned — the changes are all about what the app
does **behind the scenes**.

The short version: **this version stops the app's analytics and crash
reporting, removes the store and promotion surfaces from the React Native
client, and fixes the call-freeze paths described below.** Messaging, voice,
video, notifications, and file uploads are unchanged.

---

## What changed

- **No ads, no Nitro popups, no "get more" buttons.** Tapping where they used to
  be does nothing instead of opening a sales page.
- **No Spotify.** The integration is gone on purpose (see below).
- **The Shop and Quest areas are gone** from the app.
- **Static stickers, higher stream and upload tiers, masked-link bypass,
  visible blocked messages, and no list dividers** are on by default in the
  React Native fallback.
- **The plugin has switches for what you keep.** Under Settings → Phoenix you
  can turn silent typing, game activity, Wishlist and Board tabs, message cards,
  rating prompts, ICYMI, jump-to-present, call-screen extras and Conjure AI on
  or off without rebuilding the APK.
- **Calls are more stable.** The specific bug where a call would drop but the
  notification still said you were connected is fixed.
- **Your camera preview is not mirrored.** Your own video no longer appears
  left-right flipped.
- **Add Friends controls stay put, and swiping from the right goes back.**
  Swipe-to-reply in DMs keeps its native behaviour.
- **Background work is lower.** Analytics, jank recording, the permanent
  logcat child, and several startup loads no longer run, which can reduce
  battery use and stutter.

---

## Tracking — the app no longer reports what you do

Discord normally sends a steady stream of information about how you use the app:
which screens you open, which buttons you press, how long sessions last, and how
well your device is performing. It also runs a crash reporter called **Sentry**
that collects diagnostics.

In this build:

- **All of that reporting is switched off.** Roughly a hundred separate places in
  the app that used to send these reports now do nothing.
- **The crash reporter is dead at every level** — the part built into the app,
  the part that runs inside the JavaScript engine, and the part that would
  normally start automatically when the app launches.
- **The app no longer keeps a background `logcat` process.** Discord used to
  read every system log line into its crash-report buffer for as long as the
  app was open. The reader's start method now returns immediately, so the
  child never starts. Crash reports are not assembled or sent anyway.
- **Debug-level logging is off.** The app's own debug logging is silenced; real
  errors are still recorded so problems remain diagnosable.
- **The app no longer describes itself as modified** to Discord's servers.

The network blocklist covers the known analytics hosts and API paths listed in
the source. A new endpoint on a new host or path is not blocked until it is
added to that list.

---

## Advertising and attribution

These are the services apps use to work out who installed them and how to target
advertising. All are disabled:

- AppsFlyer (and its short-link domain)
- Google Analytics and Firebase Analytics
- Google's advertising ID — the permission is removed from the app entirely
- The Google Play install referrer
- Adjust, Amplitude, Segment, and Braintree's analytics endpoint
- Google's mobile ads beacon and PayPal's conversion tracking

---

## Money — stores, quests, Nitro

Everything that exists to take payment or drive engagement is blocked or hidden:

- **The Shop** — all storefront, price, catalogue and purchase requests are
  refused before they leave the phone, and the Shop button no longer appears.
- **Quests** — the quest dock that appears over the app is hidden, quest data is
  never requested, and the Quests entry is gone from Settings.
- **Orbs** — the in-app currency is switched off at the source. The balance
  widget, orb price tags and the orb shop carousel no longer appear anywhere.
- **Wishlists** — the "add to wishlist" buttons are gone.
- **Profile decoration** — the decoration, effect, frame and nameplate screens
  are no longer reachable, and the "Edit Profile" entry does nothing.
- **Nitro and subscriptions** — the popups, banners and "Get Nitro" buttons no
  longer open anything. This includes the gift button's sales paths.
- **Guild boosts, gifts, wishlists, virtual currency, role subscriptions,
  referral programmes and promotions** — all blocked.
- **The guild shop row** in the channel sidebar is hidden.
- **Newer sales prompts** — the Nitro-locked toast, premium try-it-out section
  and popup, referral sheet, guild-profile tag upsell, Orbs Arcade section and
  Hexagon campaign surfaces are hidden in the React Native client.
- **Newer billing paths and PayPal's analytics logger** are blocked.

If you already have Nitro, it still works. The app stops advertising it and
stops opening the store surfaces.

---

## Spotify — removed on purpose

The Spotify integration is switched off: connecting an account, "Listen Along",
the Spotify card in your profile, and the app broadcasting what you're listening
to.

**This is intentional, not a bug.** It was a deliberate choice when the build was
made, so do not report it as something that needs fixing.

---

## Privacy

- **Your contacts are no longer read.** The app used to read your address book to
  suggest friends; it now returns an empty list instead.
- **It no longer checks which other apps you have installed.** Discord used to
  probe for around twenty different social and gaming apps.
- **Discord's game-integration service is no longer exposed to other apps.** It
  used to be reachable by anything on your phone with no permission check.

---

## Stability and speed — the freeze fixes

The original problem report was a call that froze the phone and then dropped,
while the notification still claimed you were connected. Several separate causes
were found and fixed:

- **Calls dropping while still showing "connected".** When you put the app in the
  background during a call, Android was demoting the call from a "microphone" task
  to a "background data" task — which silently cuts your microphone. The app now
  keeps claiming the microphone. *This is the main fix and the one worth testing.*
- **The app was making freezes worse.** When the app noticed its JavaScript was
  struggling, it responded by taking a full performance profile of the struggling
  code, writing it to disk and reading it back. It now doesn't.
- **A timer that ran forever.** Every video tile had a timer firing every four
  seconds, doing work whose result was thrown away. Removed.
- **A 60-second timer that never stopped.** Removed.
- **Every network request was doing unnecessary work.** The app was assembling a
  copy of all its own request headers — including a very large one — and then
  searching that text 81 times, on every single request. It now looks only at the
  web address.
- **Log noise removed.** Debug logging was slowed down or removed; genuine errors
  are still logged.

---

## What has not changed

- **Messaging, voice, video, notifications and file uploads work normally.**
- **You can't buy anything.** If you need to make a purchase, use the official
  Discord app.
- **Removed screens do nothing when you tap where they were.** They don't open a
  blank page.
- **Discord can still identify you** from your account, your IP address and
  normal usage. This build stops the extra reporting. It doesn't make you
  anonymous.

---

## If something goes wrong

The two things worth checking after a call:

1. **That calls stay connected when you background the app.** Start a call, press
   home, wait a minute, come back. If the call survived, the main fix is working.
2. **That audio and video still work normally** in a call.

If you find a problem, note what you were doing and report it.
