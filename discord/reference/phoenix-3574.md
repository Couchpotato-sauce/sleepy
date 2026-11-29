# Discord 357.4 Alpha (357204) — Phoenix native build notes

This is the migration record for **Discord 357.4 Alpha (357204)**. The APK is
built from the base and the three config splits served by the tracker:

```sh
curl -L -o base.apk https://tracker.vendetta.rocks/tracker/download/357204/base
curl -L -o config.arm64_v8a.apk \
  https://tracker.vendetta.rocks/tracker/download/357204/config.arm64_v8a
curl -L -o config.en.apk \
  https://tracker.vendetta.rocks/tracker/download/357204/config.en
curl -L -o config.xxhdpi.apk \
  https://tracker.vendetta.rocks/tracker/download/357204/config.xxhdpi
```

## Unlock

The pinned phoenix-unlock `f6d8498` patcher stops on 357.4 because its
`PhoenixLaunch` string anchor appears in **two** boolean methods. The wrapper
now pins `5bda2a9`, a local commit that filters candidates by their `Z` shorty
and patches every one. It still finds the host access evaluator and the staff
flag.

## No QuickJS

The APK is built with `PHOENIX_PLUGINS=` (empty), so upstream adds no
`libplg.js.so` and leaves the host on `liblog.so`. Two build steps then run:

1. `liblibdiscord_wasm_host.so`'s only `liblog.so` string is renamed in place to
   `libplg.so`.
2. `lib/arm64-v8a/libplg.so` is replaced with the native Rust library
   from `tools/phoenix-unlock/plugin/quiet`. It links only `liblog.so`,
   `libdl.so` and `libc.so`.

The native library installs a `hook::jni` sink before Phoenix's first UI batch.
It decodes the version-1 UI-op wire format and adds zero-size/hidden/unclickable
props to nodes whose exact accessibility id, family prefix or multi-word label
matches a promotion surface (Nitro, Shop, Quests, Orbs, wishlist, gift promos,
boost, billing, trials, storefronts and collectibles). It also drops host calls
whose frames contain analytics, shop, quest, Orb, entitlement,
content-inventory, promotion, trial, upsell, crash or known analytics-host
strings. The Settings overview's `Shop`, `Quests`, `Nitro`, `Premium`, `Orbs`,
`Wishlist`, `Boost` and `Boosts` rows are hidden; `My Subscriptions` and
`Gift Inventory` stay. Server boosts and the Guild Shop are hidden.

`patches/settings.py` compiles the AMOLED Sleepy activity into `classes4.dex`;
the native Settings row `Phoenix, Early Access` is relabeled **Sleepy settings**
and opens it. `patches/system-font.py` injects a call to
`SleepySettingsActivity.systemFontTypeface` at the top of Phoenix's Typeface
resolver. The helper returns Google Sans for `gg sans`/`ggsans` families when
`systemFont` is true (the default), loads
`/product/fonts/GoogleSans-Regular.ttf` (falling back to the Flex file),
keeps monospace, emoji and icon families, and
returns null otherwise, so the switch needs only a restart.

Host tests in `plugin/quiet` cover round-tripping every value tag, collapsing a
quest row while leaving Friends alone, leaving a non-promo batch untouched,
keeping channel labels and hiding the Settings promo rows, and blocking
analytics/Spotify/promotion frames.

## 357.4 native offsets

`patches/phoenix.py` was re-derived against the 108 MB 357.4 host library:

| Patch | Virtual address |
| --- | --- |
| client telemetry flag `strb w10,[x19,#0x5cc]` | `0x224A764` |
| `client_telemetry` `tbz` branch | `0x2247658` |
| `__android_log_write` PLT | `0x6678960` |
| external-reports host (host table) | `0x34A4A8` |
| external-reports host (guest table) | `0x55276B` |
| Adjust host | `0x104E20` |
| Spotify API host | `0x358A47` |
| typing route | `0xE8E0A` |

All entries are checked byte for byte; a mismatch fails the build.

## OkHttp blocklist

357.4 split OkHttp's `Response` and `Response.Builder`: `j90/p0` is Response and
`j90/o0` is the Builder. `patches/blocklist.py` now builds the synthetic 204
with the 13-argument `j90/p0` constructor and the new `Response` shape. The
interceptor remains `ke/e.a(Lj90/z;)Lj90/p0;`, and `RealInterceptorChain.proceed`
is `d`.

The host list has 51 entries and the Discord API path list 68. It includes
Firebase/Google analytics, AppsFlyer, Adjust, Sentry, Mux/Litix, Datadog,
Qualtrics, Braze, Amplitude, Segment and the Discord science/beacon/storefront
paths. Push/FCM hosts are deliberately left reachable.

## Telemetry audit

`tools/telemetry_audit.py` on the 357.4 APK leaves seven app-level call sites
into the Sentry RN bridge. The core patch nulls the JS SDK init and the native
Sentry facade; the OkHttp host and path rules and the native sink cover the
network side. AppsFlyer, TelemetryRing and the Android CrashReporting facade are
stubbed by the core patch suite.

## Limits

- No device run was possible in this session (ADB disconnected). The APK is
  signature- and content-verified only.
- The login persistence issue on the phone could not be reproduced. 357.4's
  `wasm_storage` is plain `SharedPreferences`; no AndroidKeyStore login store was
  found. Capture logcat after the next ADB session if the login still resets.
- The native sink replaces the promo/endpoint parts of Quiet Phoenix, not its
  message-level JS plugins (ClearURLs, FixEmbeds, FakeNitro rendering/sending,
  toasts, voice-join messages).
- The APK uses the build key. Re-sign the aligned-signed APK with Sleepy Signer
  on the phone to update the installed copy in place.
