# Android 357.6 rebase, video workaround and patch re-derivations — 2026-11-29

## Source

Discord 357.6 Alpha (`versionCode 357206`, `357.6 - Alpha`), the Android
build Sunbird now offers in `web/discord.json` (verified with Sunbird v0.4.1).
The base and the `arm64_v8a`, `en` and `xxhdpi` splits were fetched from the
Sunbird tracker and every file matches the published sha256:

| Split | sha256 |
| --- | --- |
| base | `a3acd82a…` |
| config.arm64_v8a | `56f2fccc…` |
| config.en | `9983bd16…` |
| config.xxhdpi | `4faa7f9b…` |

The pinned phoenix-unlock commit (`5bda2a9`, 356.7 era) merges and unlocks the
splits. It reports host build
`14c6c56e122f62c300ad5fbce5b768b1ed2afab6` and gateway registry anchor
`0x69258f0`.

357.6 ships four dex files (`smali` … `smali_classes4`), so the Sleepy
settings activity now compiles into **classes5.dex**. `settings.py` picks the
slot after the tree's highest `smali_classesN` and clears stale
`out/classes*.dex` files; `03-build.sh` adds whichever slots exist and skips a
name the APK already has.

## Patch re-derivations

- `phoenix.py` — 357.6 moved the telemetry code. New instruction offsets,
  verified byte for byte:
  - `0x22dabdc` — `strb w10, [x19, #0x61e]` → store zero (telemetry flag).
  - `0x22d7938` — `tbz w9, #0, +0x40` after `ldrb w9, [x0, #0x61e]` → `b`
    to the disabled path.
  - `0x67846f0` — `__android_log_write` PLT stub → `mov w0, #0; ret`.
  The string patches are now content-searched and count-checked instead of
  pinned: external reports ×2, Adjust, Spotify, the typing route, and the
  `/beaker` endpoint (new; it removes the client-telemetry heartbeat even
  before the flag is read).
- `blocklist.py` — the OkHttp chain's proceed method is `E0` in 357.6
  (`o90/e->E0(Lj90/i0;)Lj90/o0;`); the rest of the profile matches.
- `keychain.py` — the secure-storage class moved from `hq` to `lr`; the
  unwrap/wrap helpers are `ai.o`/`ai.p`. The patch now discovers the class by
  its `c()` method and those call shapes instead of a hardcoded name.

Two skips remain:

- `RNSentryModuleImpl` breadcrumb lambda — the lambda signature changed. The
  Sentry SDK is disarmed through the other entry points.
- The two Hermes bundle edits (Settings Boost row, guild-tag upsell) no longer
  match the 357.6 bundle. The native UI filter already hides those ids.

## The video black-screen crash

Android 17 DP11 (`blazer:17/DP11.261030.003`) aborts the RenderThread when
HWUI releases Discord's video `TextureView` layer:

```
Fatal signal 6 (SIGABRT) in RenderThread
Abort message: AutoBackendTextureRelease.cpp Invalid GrBackendTexture
  Width==63, height==63, format==1, usage==0x300
  Width==672, height==384, format==35, usage==0x400900
#05 libhwui DeferredLayerUpdater::apply
```

Forcing the stock frames path made it worse: the window buffer queue starved
(`dequeueBuffer failed, error = -110; switching to fallback` every 4 s, one
dequeue timeout per frame) and the app raised an input-dispatch ANR. Both
Discord renderers therefore end in a black, unresponsive call on this ROM.

`DISCORD_BLANK_VIDEO_VIEWS` (default on) makes `VideoStreamViewManager`
create a plain `android.view.View` and no-ops its four view hooks for
non-`dg.i` views. No `TextureView`, `SurfaceTexture` or HWUI video layer is
created. Audio calls, chat and the rest of the client are unaffected; video
tiles render blank until the ROM or Discord fixes the release. Set the option
off and re-decode to test a newer client.

## Scroll stalls and scroll-time crashes

The UI-op path had two hazards that a scroll-heavy batch can hit:

- The global `UI_LOCK` was a plain `Mutex`. `apply_ops` calls
  `GuestHost.invoke`, which re-enters the hooked JNI method on the same
  thread, so a nested UI batch could deadlock the thread against itself. The
  lock is now reentrant per thread (`lock_ui` with a thread-local held flag).
- A panic anywhere in a filter would unwind across the `extern "system"` JNI
  entry, which aborts the process. `sink()` now wraps every filter in
  `catch_unwind` and forwards the frame unfiltered on failure.

`HIDDEN_NODES` is also capped at 8192 ids (a missed `Delete` cannot grow it
without bound), and the tests that clear the shared hidden set are serialized
so the persistence test cannot be raced by a parallel test.

## Build cache

`03-build.sh` now hashes every input that reaches the APK: the decoded tree
(`tree-manifest.py`, excluding `build/` and `libplg.so`), the native sink the
patcher wrote into the tree, the settings dex, and the output name. The
behavior matches the desktop build:

| Inputs | Result | Time |
| --- | --- | --- |
| unchanged | reuse the built and signed APK | 1 s |
| only `libplg.so` changed | rewrite the library entry in the existing APK, re-sign | 3 s |
| tree or dex changed | apktool rebuild (staging reused when the tree hash matches) | 26 s |

The rewrite preserves every other zip entry and stores the library
uncompressed. Stamps live in `out/.sleepy-{key,tree,dex,lib}`.

## Boost data on Android

The gateway filter now reports boosted guilds as unboosted: for every guild
object it sets `premium_tier`, `premium_subscription_count` and
`premium_progress_bar_enabled` to zero, sets `premium_guild_since` to null,
removes the `premium_guild_badge*` and `boost_goal` keys, and drops the
`TIERLESS_BOOSTING*`, `GUILD_BOOSTING` and `GUILD_BOOSTS` features. This is
the same normalization the desktop loader does; the UI matcher and this data
pass cover each other. `quiet.json` gates it with `serverBoost` (default on).
The same pass strips the shop and role-subscription features
(`ROLE_SUBSCRIPTIONS_*`, `GUILD_PRODUCTS`, `GUILD_SHOP`, `SERVER_SHOP`,
`CREATOR_STORE_PAGE`, creator monetization), and the UI matcher covers the
`guild-role-subscriptions*`, `server-subscriptions*` and
`premium_guild_subscriptions*` ids, so Server Subscriptions is gone from the
Browse Channels area.

## Verification

- Android sink: 21 tests, clippy `-D warnings` clean; `libplg-arm64.so`
  rebuilt with the extra gateway events.
- Loader: `cargo test -p sleepy-quiet` and clippy clean;
  `cargo test --release -p phoenix-hook -p phoenix-sigs` passes; `sigscan
  check` reports every locator `ok`.
- APK: unsigned `0b60f99e…`, aligned-signed `a93636cd…`,
  `versionCode=357206`. The install over `com.discord` runs when the phone is
  back on ADB; signing uses Sleepy Signer (`CN=sleepy`) only.
