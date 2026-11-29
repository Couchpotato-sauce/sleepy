# Discord 357.5 Alpha (357205) — Phoenix native build notes

This is the migration record for **Discord 357.5 Alpha (357205)**. The APK is
built from the base and the three config splits served by the tracker:

```sh
curl -L -o base.apk https://tracker.vendetta.rocks/tracker/download/357205/base
curl -L -o config.arm64_v8a.apk \
  https://tracker.vendetta.rocks/tracker/download/357205/config.arm64_v8a
curl -L -o config.en.apk \
  https://tracker.vendetta.rocks/tracker/download/357205/config.en
curl -L -o config.xxhdpi.apk \
  https://tracker.vendetta.rocks/tracker/download/357205/config.xxhdpi
```

The build then runs the unlock stage with an empty plugin list, decodes the
merged APK and applies the suite:

```sh
PHOENIX_PLUGINS= bash discord/scripts/00-unlock.sh discord/build/357205
bash discord/scripts/01-decode.sh discord/build/357205
bash discord/scripts/02-patch.sh discord/build/357205
bash discord/scripts/03-build.sh discord/build/357205
```

The four SHA-256 values match the `android.splits` table in Sunbird's
`web/discord.json` at `40f98f5`:

| Split | SHA-256 |
| --- | --- |
| `base` | `4ff62b1348e689f13e13798a70c35d4d375f318c671edee32dd62fcc5a0883e5` |
| `config.arm64_v8a` | `09a95e14e9dbe636aac282bba1e126d54e31bd4d7c55a29d83293fef67cce874` |
| `config.en` | `a158de2871a2339db07137fcbbfa854e6ffc45b9942876b118447609b9f051fa` |
| `config.xxhdpi` | `19719fddc295ba9cf31b8a68e29002302cb117f7379ac5d0c30dfeee55e5f669` |

## 357.5 native offsets

The stock tracker host library is
`fbf67d6c673b8378aa9c159c64926c3366ce0ffd5bc3cc2361f40721d66414f4`
(112,845,168 bytes) with build ID
`6093385856c5d3847fa54d77509d38d61291d840`. The telemetry flag moved from
`[client + 0x5cc]` to `[client + 0x5dc]`, so every pinned site moved:

| Patch | 357.4 | 357.5 |
| --- | --- | --- |
| client telemetry flag `strb w10,[x19,#0x5dc]` | `0x224A764` | `0x2260A60` |
| `client_telemetry` `tbz w9,#0,+0x40` | `0x2247658` | `0x225D958` |
| `__android_log_write` PLT | `0x6678960` | `0x66D86F0` |
| external-reports host (host table) | `0x34A4A8` | `0x34B840` |
| external-reports host (guest table) | `0x55276B` | `0x554CC3` |
| Adjust host | `0x104E20` | `0x105EE9` |
| Spotify API host | `0x358A47` | `0x35A7EF` |
| typing route | `0xE8E0A` | `0xE9E0A` |

All entries are checked byte for byte. The `tbz` instruction is unchanged
(`09 02 00 36`); the constructor store is now `6a 72 17 39`.

## Class moves

The R8 names changed in 357.5. The patch suite now uses:

| Target | 357.5 class |
| --- | --- |
| OkHttp Request | `j90/i0` |
| OkHttp Protocol | `j90/h0` (HTTP/1.1 field `i`) |
| OkHttp Response | `j90/o0` |
| OkHttp Headers | `j90/x` |
| OkHttp Chain | `o90/e` (request field `w`) |
| OkHttp interceptor | `ke/e.a(Lj90/z;)Lj90/o0;` |
| Secure-storage data key | `hq.c()`; unwrap `qk.t`, wrap `qk.u` |
| Typeface resolver | `m9.f(Context;String;IZ)Typeface;` |
| Media-scope factory | `h80.z.b(Ly40/g;)Lm80/d;` — legacy call fix, off by default |

`blocklist.py` builds the synthetic 204 with the new 13-argument Response
constructor:

```
(Lj90/i0;Lj90/h0;Ljava/lang/String;ILj90/w;Lj90/x;Lj90/q0;Lj90/o0;Lj90/o0;Lj90/o0;JJLn90/e;)V
```

`keychain.py` now reads the `data_key` in `hq.c()` and removes the `qk.t`
unwrap and `qk.u` wrap, so the key stays raw and survives a Keystore reset.
`system-font.py` matches any static method with the
`Context;String;IZ)Typeface;` descriptor instead of the old `e` name.

## Native sink

`native-sink.py` found the `MESSAGE_CREATE` registry anchor at `0x687B9D8` and
wrote config version 2 with build ID
`6093385856c5d3847fa54d77509d38d61291d840`. The host library's single
`liblog.so` `DT_NEEDED` entry is renamed to `libplg.so`; `libplg.js.so` is
absent.

## Patch result

The full suite reports **91 applied, 378 skipped, 0 failed**. The skipped set
includes the legacy media-scope, EGL-stats and camera-stats edits, which are
off by default after the 357.5 camera regression; the stock video path is
used. It also includes the JavaScript feature-removal edits whose stored
before-images no longer match the 357.5 Hermes bundle: profile tabs, wishlist,
the Settings Nitro/Boost/Manage rows, the markup-cache bound and the
guild-tag upsell. Those edits were already marked React Native only; the
native sink still hides the promo and monetisation surfaces on Phoenix.

`verify-stubs.py` on the built APK reports **27/392 core targets** and **5/5
optional targets**, with 365 name mismatches from the 357.5 Hermes bundle
rename. This is the same remap gap the 357.4 tree had (15/392), not a
regression in the native filters.

## Build

The unlock stage ran with `PHOENIX_PLUGINS=` empty, so the APK carries no
QuickJS host, no `libplg.js.so` and no ShadowHook stub. `native-sink.py`
renamed the host's `liblog.so` `DT_NEEDED` entry and installed the 429,368-byte
native sink.

| Artifact | SHA-256 |
| --- | --- |
| `discord-alpha-357.5-patched-unsigned.apk` | `7f0960d095188bc6aa26c2e97b02c4ccbd1de51774921872213fc77e4b0271c9` |
| `discord-alpha-357.5-patched-aligned-signed.apk` (build key) | `ed5f0a25333f3069867789768b1db0d288ea3d0b31aca1f428e65351af00dea9` |
| `discord-alpha-357.5-patched-phone-signed.apk` (installed 14:10) | `ba6877bf22c1ffdf4f6e3832b9d81bfbd8732d5188e5e7d41f73144dbfeb834e` |

Checks on the packaged APK:

- `versionCode=357205`, `versionName=357.5 - Alpha`, `arm64-v8a` only.
- Host library bytes `7f721739`, `10000014` and `00008052c0035fd6` at the
  three code sites; `invalid.invali`, `invalid.invalid` and `/typinX` at the
  five string sites.
- `DT_NEEDED` names `libplg.so`; `PHXPLUG-CONFIG2` has version 2, the build ID
  above and anchor `0x687B9D8`.
- `classes4.dex` is present and contains
  `dev/sleepy/discord/SleepySettingsActivity`.

## Limits

ADB was disconnected at build time. The final tree was rebuilt with the
legacy call fixes off, phone-signed with `CN=sleepy`, and installed at 14:10;
the phone reports `versionCode=357205`, `89 gateway events hooked`,
`2 message slots filtered`, `system font active`, `Google Sans loaded` and
blocked `/collectibles` and `/promotions` paths. The manifest registers
`dev.sleepy.discord.SleepySettingsActivity` with the launcher category.
Remaining on-device checks: the login, the AMOLED activity, the haptics strip
and a shop-enabled guild. The stock video path is now built; test a camera
call to confirm.
