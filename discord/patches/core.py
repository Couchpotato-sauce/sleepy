#!/usr/bin/env python3
"""Core patch set for Discord 358.2 Alpha (versionCode 358200).

358.2 ships the Phoenix native client behind an access gate. The unlock stage
(``scripts/00-unlock.sh``) forces Phoenix on before this suite runs, so the
Java and native patches here apply to the app that hosts both clients. The
React Native JavaScript patches still apply to the bundled RN fallback, but
Phoenix draws its own screens.

Discord still ships an R8-obfuscated dex: class and method *names* that the
suite used to rely on are gone for most internal code (React Native modules
keep theirs). Two consequences:

  * a patch that used to name a class directly now locates it by a string or a
    method descriptor, and
  * a patch whose target has genuinely been removed is reported as retired
    rather than failing the build.

The Hermes function IDs in ``patch_js`` were re-derived for this bundle by
``tools/remap_hermes.py`` + ``tools/remap_by_module.py``, then merged with
``tools/merge_remap.py``.

Usage: core.py <decompiled-base-dir>
"""

import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
DEFAULT_BASE = os.path.join(HERE, "..", "decompiled", "base")


def _load_options():
    """Defaults from ``patches/manifest.json``, overridden by a selection file.

    The selection file is ``discord/options.json`` (written by
    ``tools/patches.py``) or the path in ``PATCH_OPTIONS``. It accepts either
    ``{"options": {...}}`` or a flat ``{KEY: value}`` map.
    """
    values = {}
    try:
        with open(os.path.join(HERE, "manifest.json"), encoding="utf-8") as f:
            manifest = json.load(f)
        for patch in manifest.get("patches", []):
            if patch.get("option"):
                values[patch["option"]] = patch.get("default")
    except (OSError, ValueError):
        pass
    selection = os.environ.get("PATCH_OPTIONS") or os.path.join(
        os.path.dirname(HERE), "options.json"
    )
    if selection and os.path.exists(selection):
        try:
            with open(selection, encoding="utf-8") as f:
                chosen = json.load(f)
        except (OSError, ValueError) as exc:
            print(f"  [SKIP] cannot read options file {selection}: {exc}")
            return values
        if not isinstance(chosen, dict):
            print(f"  [SKIP] options file {selection} must contain an object")
            return values
        chosen = chosen.get("options", chosen)
        if not isinstance(chosen, dict):
            print(
                f"  [SKIP] options file {selection}: 'options' must be an object"
            )
            return values
        values.update(chosen)
    return values


OPTIONS = _load_options()



def opt_bool(key, default):
    """Read a boolean option, rejecting a hand-edited non-boolean value."""
    value = OPTIONS.get(key, default)
    if isinstance(value, bool):
        return value
    if isinstance(value, str):
        return value.strip().lower() in ("1", "true", "yes", "on")
    if isinstance(value, (int, float)):
        return bool(value)
    return default




ok = 0
fail = 0
skipped = 0

SMALI_DIRS = ["smali", "smali_classes2", "smali_classes3", "smali_classes4"]


def smali_dirs(base):
    """Every ``smali*`` directory in this tree, in dex order.

    A build that adds ``smali_classes5`` must not make ``sfile`` miss a class.
    The static list stays as the fallback for callers that have no tree.
    """
    found = sorted(
        d
        for d in os.listdir(base)
        if d == "smali" or re.fullmatch(r"smali_classes\d+", d)
    )
    return found or SMALI_DIRS


def sfile(base, rel):
    """Resolve a class path against whichever dex dir holds it in this build."""
    for d in smali_dirs(base):
        p = os.path.join(base, d, rel)
        if os.path.exists(p):
            return p
    return os.path.join(base, smali_dirs(base)[0], rel)


def find_smali_with(base, needle, label=None, unique=False):
    """Return a smali file containing ``needle``, or None.

    Used for targets whose class name is R8 output and moves between releases.
    Scans each dex directory once; the tree is ~190 MB, which is cheap next to
    the Hermes work in this same run. With ``unique``, more than one match is
    refused rather than silently editing the first one.
    """
    matches = []
    for d in smali_dirs(base):
        root = os.path.join(base, d)
        if not os.path.isdir(root):
            continue
        for dirpath, _, files in os.walk(root):
            for name in files:
                if not name.endswith(".smali"):
                    continue
                p = os.path.join(dirpath, name)
                try:
                    with open(p, encoding="utf-8") as f:
                        if needle in f.read():
                            matches.append(p)
                            if len(matches) > 1 and not unique:
                                return matches[0]
                except (OSError, UnicodeDecodeError):
                    continue
    if not matches:
        if label:
            print(
                f"  [SKIP] {label}: no file contains {needle!r} "
                "(target removed?)"
            )
        return None
    if unique and len(matches) > 1:
        if label:
            print(
                f"  [SKIP] {label}: {len(matches)} files contain {needle!r}; "
                "refusing to guess"
            )
        return None
    return matches[0]


def find_smali_with_all(base, needles, label=None):
    """Return the one smali file containing every needle, or None.

    R8 moves helper classes between releases, so a patch that names an
    obfuscated path is one bump away from silently missing its target. This
    combines several stable markers (a platform API, a returned type) to keep
    locating the class without a hardcoded name.
    """
    matches = []
    for d in smali_dirs(base):
        root = os.path.join(base, d)
        if not os.path.isdir(root):
            continue
        for dirpath, _, files in os.walk(root):
            for name in files:
                if not name.endswith(".smali"):
                    continue
                p = os.path.join(dirpath, name)
                try:
                    with open(p, encoding="utf-8") as f:
                        text = f.read()
                except (OSError, UnicodeDecodeError):
                    continue
                if all(needle in text for needle in needles):
                    matches.append(p)
    if len(matches) == 1:
        return matches[0]
    if label:
        if matches:
            print(
                f"  [SKIP] {label}: {len(matches)} files match; "
                "refusing to guess"
            )
        else:
            print(f"  [SKIP] {label}: target removed?")
    return None


def method_decl(s, sig):
    """Regex for a method declaration, ignoring its (possibly obfuscated) name."""
    return re.compile(
        r"^\.method [^\n]*?[\w$<>]+" + re.escape(sig) + r"[^\n]*$", re.M
    )


def method_replace_sig(path, sig, new_body, label):
    """Replace a method by descriptor instead of by name.

    354.1 obfuscates internal method names (``CrashReporting.captureException``
    is now ``CrashReporting.c``), but descriptors are part of the call ABI and
    do not change. ``new_body`` may be a callable taking the matched declaration
    line.
    """
    global ok, fail
    if not os.path.exists(path):
        print(f"  [FAIL] {label}: file missing")
        fail += 1
        return
    s = rd(path)
    m = method_decl(s, sig).search(s)
    if not m:
        print(f"  [FAIL] {label}: method {sig} not found")
        fail += 1
        return
    decl = m.group(0)
    body = new_body(decl) if callable(new_body) else new_body
    a = m.start()
    e = s.index(".end method", a) + len(".end method")
    wr(path, s[:a] + body + s[e:])
    ok += 1
    print(f"  [OK] {label}")


def noop_sig(path, sig, label, ret="V", retval=""):
    """``noop`` for an obfuscated method, addressed by descriptor."""

    def build(decl):
        if ret == "V":
            return f"""{decl}
    .locals 0
    # Patch: no-op.
    return-void
.end method"""
        op = (
            "return-object v0"
            if ret.startswith("L") or ret.startswith("[")
            else "return-wide v0"
            if ret in ("J", "D")
            else "return v0"
        )
        return f"""{decl}
    .locals 1
    # Patch: stub.
    {retval}
    {op}
.end method"""

    method_replace_sig(path, sig, build, label)


def rd(p):
    with open(p, encoding="utf-8") as f:
        return f.read()


def wr(p, s):
    with open(p, "w", encoding="utf-8") as f:
        f.write(s)


def method_replace(path, marker, new_body, label):
    global ok, fail
    if not os.path.exists(path):
        print(f"  [FAIL] {label}: file missing")
        fail += 1
        return
    s = rd(path)
    try:
        a = s.index(marker)
    except ValueError:
        print(f"  [FAIL] {label}: marker not found")
        fail += 1
        return
    e = s.index(".end method", a) + len(".end method")
    wr(path, s[:a] + new_body + s[e:])
    ok += 1
    print(f"  [OK] {label}")


def noop(path, marker, label, ret="V", retval=""):
    """Replace a method with a stub. ret is the smali return type."""
    if ret == "V":
        body = f"""{marker}
    .locals 0
    # Patch: no-op.
    return-void
.end method"""
    else:
        # smali's opcode for a 32-bit return is `return vAA`, not
        # `return-value`; only object and wide returns take a suffix.
        if ret.startswith("L") or ret.startswith("["):
            op = "return-object v0"
        elif ret in ("J", "D"):
            op = "return-wide v0"
        else:
            op = "return v0"
        body = f"""{marker}
    .locals 1
    # Patch: stub.
    {retval}
    {op}
.end method"""
    method_replace(path, marker, body, label)


def patch_ota_bundle(base):
    """Make the app always run the APK's (patched) JS bundle.

    Discord's BundleUpdater applies `assets/index.android.bundle.patch` on first
    launch and stores the result under the SharedPreferences key
    `key_android_js_bundle`; any bundle it later downloads is stored the same
    way
    and takes precedence over the APK asset. That silently bypasses every
    JS-side change we make (the nulled Sentry DSN included) - the app keeps
    running a bundle built from the ORIGINAL asset.

    Three changes, all length-preserving where strings are involved:
      1. rename the two pref keys, so a stored bundle is not found and the asset
         is used instead;
      2. point the OTA host at a non-resolving domain so no new bundle can be
         downloaded and re-introduced;
      3. drop the shipped patch asset (it would re-create the old bundle).
    """
    global ok, fail
    # Check the renamed key first: a re-run has no original key left to find,
    # and "already applied" must not look like "target disappeared".
    if find_smali_with(base, "key_android_js_bundlX"):
        print("  [SKIP] OTA bundle already neutralised")
        return
    # BundleUpdater's class name is R8 output in 354.1 (`w6/z`), so locate the
    # class by the pref key it owns instead of by name.
    path = find_smali_with(
        base, "key_android_js_bundle", "OTA bundle pref key", unique=True
    )
    if path is None:
        return
    s = rd(path)

    renamed = 0
    for old, new in (
        (
            "key_android_js_bundle_release_name",
            "key_android_js_bundle_release_namX",
        ),
        ("key_android_js_bundle", "key_android_js_bundlX"),
    ):
        assert len(old) == len(new)
        n = s.count(old)
        if n:
            s = s.replace(old, new)
            renamed += n
    if not renamed:
        print("  [FAIL] bundle pref keys not found")
        fail += 1
        return

    # OTA host: discord.com -> a same-length, non-resolving domain. The
    # register is R8 output, so match it rather than a fixed `v2`.
    s, ota = re.subn(
        r'const-string (v\d+), "discord\.com"',
        r'const-string \1, "invalid.com"',
        s,
    )
    if ota == 0:
        print("  [FAIL] OTA host constant not found - bundle not pinned")
        fail += 1
        return
    wr(path, s)

    asset = os.path.join(base, "assets/index.android.bundle.patch")
    removed = False
    if os.path.exists(asset):
        os.remove(asset)
        removed = True

    ok += 1
    print(
        f"  [OK] OTA bundle neutralised (renamed {renamed} pref key(s), "
        f"{ota} OTA host const(s), patch asset removed={removed})"
    )


def patch_js_sentry_dsn(base):
    """Null the JS Sentry DSN inside the Hermes bundle (length-preserving).

    The native SDK is already disabled, but `@sentry/react-native` still reads
    its
    DSN out of the bundle and keeps running in JS: breadcrumb processing, scope
    management, promise-rejection tracking and the associated console noise. The
    DSN lives in the Hermes string table, which is a packed blob with a separate
    offset table, so it is replaced IN PLACE with a same-length string - every
    string offset stays valid. The replacement is not a valid DSN, so the JS SDK
    disables itself instead of shipping envelopes (which the blocklist already
    204s anyway).
    """
    global ok, fail
    path = os.path.join(base, "assets/index.android.bundle")
    if not os.path.exists(path):
        print("  [FAIL] JS bundle missing")
        fail += 1
        return
    with open(path, "rb") as f:
        data = f.read()
    if b"https://0.0.0.0/000" in data:
        if hashlib.sha1(data[:-20]).digest() != data[-20:]:
            with open(path, "wb") as f:
                f.write(data[:-20] + hashlib.sha1(data[:-20]).digest())
            print("  [OK] JS Sentry DSN already nulled; Hermes footer rehashed")
        else:
            print("  [SKIP] JS Sentry DSN already nulled")
        return
    pat = re.compile(
        rb"https://[0-9a-z.-]+\.sentry\.io/api/\d+/envelope/\?sentry_version=\d+"
        rb"&sentry_key=[0-9a-f]+&sentry_client=[A-Za-z0-9._%]+"
    )
    m = pat.search(data)
    if not m:
        print("  [FAIL] JS Sentry DSN not found in bundle")
        fail += 1
        return
    orig = m.group(0)
    repl = b"https://0.0.0.0/" + b"0" * (len(orig) - len("https://0.0.0.0/"))
    assert len(repl) == len(orig)
    data = data[: m.start()] + repl + data[m.end() :]
    # The Hermes footer is SHA-1(all bytes except the last 20) stored in the
    # last
    # 20 bytes; an in-place edit invalidates it and makes HBC tooling refuse the
    # file, so recompute it.
    data = data[:-20] + hashlib.sha1(data[:-20]).digest()
    with open(path, "wb") as f:
        f.write(data)
    ok += 1
    print(
        f"  [OK] JS Sentry DSN nulled in place ({len(orig)} bytes, offsets preserved, footer rehashed)"
    )


def find_tool(name):
    """Return the absolute path of a toolchain binary, or None.

    Walks up from this file so the patch suite keeps working wherever it
    sits in the tree (it used to live under build/<ver>/patches/).
    """
    here = os.path.dirname(os.path.abspath(__file__))
    for _ in range(4):
        candidate = os.path.join(here, "tools", name)
        if os.path.exists(candidate):
            return candidate
        here = os.path.dirname(here)
    return None


def patch_js(base):
    """No-op telemetry, logging and analytics inside the Hermes bundle.

    Native patches kill the SDKs and the network, but Discord's JavaScript still
    builds the payloads, drives the logger and writes its own debug buffer.
    This step reaches into the bundle's bytecode and replaces the bodies of the
    offending functions with `return undefined`.

    Two groups are targeted:

    * ``discord_common/js/packages/logger/Logger.tsx`` — the debug-level methods
      (`verbose`, `log`, `trace`, …). Silencing these removes the bulk of the
      in-memory JS debug log, including the `[NetStats]`/`[Sentry]` lines that
      survive every native-side kill.
    * ``utils/SentryUtils.native.tsx`` — the whole Sentry JS API surface.

    Only functions that return ``undefined`` are touched: a stub that returned
    the wrong shape would break callers that await a promise.

    The bundle is Hermes bytecode (HBC v98), so this uses the portable
    `hermes-decomp` binary. Function IDs are per-bundle, so each one is verified
    by decompiling it and checking the name before the body is reassembled.
    """
    global ok, fail
    tool = find_tool("hermes-decomp")
    bundle = os.path.join(base, "assets/index.android.bundle")
    if tool is None:
        print("  [FAIL] hermes-decomp not found in the toolchain")
        fail += 1
        return
    if not os.path.exists(bundle):
        print("  [FAIL] JS bundle missing")
        fail += 1
        return

    # function id -> name the decompiler prints for it (346.2 bundle).
    TARGETS = {
"61647": "MobileShopButtonCoachmark",
        "61647": "MobileShopButtonCoachmark",
        "61646": "CollectiblesShopEntryButton",
        "61646": "CollectiblesShopEntryButton",
        "70499": "BalanceWidgetMenuWrapper",
        "70499": "BalanceWidgetMenuWrapper",
        "67698": "UserSettingsEditUserProfile",
        "67698": "UserSettingsEditUserProfile",
        "61217": "GiftPurchaseButton",
        "55167": "OrbsPriceTag",
        "55167": "OrbsPriceTag",
        "64153": "AddToWishlistGrid",
        "64153": "AddToWishlistGrid",
        "59379": "ChatInputActionButtonGiftOrThread",
        "59379": "ChatInputActionButtonGiftOrThread",
        "60926": "QuestOrbsRewardModal",
        "60926": "QuestOrbsRewardModal",
        "50956": "NitroUpsellButton",
        "50956": "NitroUpsellButton",
        # Logger.tsx - every non-error logging level. Only `warn` and `error`
        # are kept, so genuine problems still surface.
        "77967": "logDangerously",
        "77475": "log",
        "77969": "verboseDangerously",
        "77970": "verbose",
        "77478": "info",
        "77481": "trace",
        "77976": "fileOnly",
        # AnalyticsUtils.tsx - the `[Analytics]` debug reporters and the
        # central event tracker. `track` is what every feature calls to emit a
        # science event; it also samples CPU and memory per event via
        # expandEventProperties, so silencing it removes that cost too.
        "25682": "debugLogEvent",
        "25753": "trackNetworkAction",
        # AppAnalyticsUtils.tsx - trackWithMetadata is the emitter behind the
        # forum/clickstream trackers (modules/forums/tracking/Tracking.tsx).
        "37541": "trackWithMetadata",
        # Found by cross-referencing NoTrack (maisymoe/strife), a Strife client
        # mod that no-ops the same surfaces from JS. These two are
        # AnalyticsActionHandlers, reached independently of `track`:
        #   handleTrack       - builds {key,event,properties,fingerprint,
        #                       timestamp} and calls extractId(fingerprint)
        #   handleFingerprint - computes old_/new_fingerprint via
        #                       extractId(fingerprint) - fingerprint tracking
        # Stubbing `track` does NOT neutralise either. NoTrack's third target,
        # submitLiveCrashReport, is already inert on Android: one body is a
        # promise stub already and the other is gated on isWindows().
        # --- Nitro upsell openers (Equicord's noNitroUpsell approach, adapted).
        # There is no single premium-upsell gate in this bundle: only
        # per-surface experiments (MobileStickerPickerUpsellRestyle,
        # MobileGoLiveUpsell, ...), each component mounted independently.
        # These two openers are the chokepoints - every upsell alert, action
        # sheet and modal launches through one of them.
        #   openPremiumModal          16 call sites, all event handlers whose
        #                             body is a bare call statement; no caller
        #                             reads the returned promise
        #   openPremiumUpsellActionSheet  9 call sites, same shape
        # Both offsets are unique (the shared-body guard would refuse them
        # otherwise).
        "49471": "openPremiumModal",
        "50876": "openPremiumUpsellActionSheet",
        # NitroUpsellButton - the inline "Get Nitro" button, 11 consumers
        # (GoLiveActionSheet, StickerDetail, TieredTenureBadge, MarketingBanner,
        # ShopNitroUpsellBanner, ...). Widest-reaching single component.
        "50956": "NitroUpsellButton",
        # The gift buttons themselves. Stubbing NitroUpsellButton removed the
        # "Get Nitro" prompts but not the gift affordances - these are separate
        # components, and the chat-input one sits next to the message box.
        "59386": "ChatInputActionButtonGift",
        "59379": "ChatInputActionButtonGiftOrThread",
        # 354.1 has one named GiftButton and one GiftPurchaseButton; the
        # React Compiler pair collapsed, so a single row each is enough.
        "55179": "GiftButton",
        # --- Orbs, the quest currency. The real gate is
        # `useVirtualCurrencyMobileEnabled`, handled in OBJECT_FALSE_TARGETS
        # (it returns an object, so no boolean stub can express it, and it
        # shares its body with an alias, so it needs the SHARED_OK entry).
        # These are the rendering components that gate sits in front of, kept
        # as defence in depth so orbs stay gone even if the gate is re-enabled
        # by a future bundle. All shared=1.
        #
        # `canUseMoreQuestOrbs` is deliberately NOT stubbed: it is a
        # *Nitro-perk* check, and forcing it false resolves the multiplier
        # badge to UPSELL and ADDS upsell UI - the opposite of the intent.
        "70498": "BalanceWidgetMenu",          # You-tab orb balance widget
        # 63908 BalanceWidgetMenuWrapper is already covered by the
        # 70917/70918 pair the structural walk added above; the stale
        # 348.2 id is dropped rather than left to skip forever.
        "68804": "QuestHomeOrbShopCarousel",   # in-quest orb purchase carousel
        # DROPPED in 349.5 - `OrbsBalance`, `OrbsPriceTag` and `EditSection`
        # no longer exist anywhere in the bundle: no module path, no name
        # string, no function. Discord removed or renamed them, so there is
        # nothing left to hide. The orb gate itself is still handled, by the
        # `useVirtualCurrencyMobileEnabled` {enabled:false} stub, which is the
        # source rather than a screen.
        "60926": "QuestOrbsRewardModal",
        "60926": "QuestOrbsRewardModal",
        # --- Profile customization. `canUsePremiumProfileCustomization` looks
        # like the gate but covers one section of five, and the `*AbstractUI`
        # illustrations share a 99-way *live image* body that must not be
        # touched. The entry points are the lever.
        # (EditSection dropped - see above.)
        "67698": "UserSettingsEditUserProfile",
        # --- Shop. No Shop tab exists to close (MainTabsConstants has only
        # guilds/icymi/notifications; RootNavigator has you/settings), so these
        # are the entry points and the screen itself.
        "61646": "CollectiblesShopEntryButton",
        "61646": "CollectiblesShopEntryButton",
        "61647": "MobileShopButtonCoachmark",
        "61647": "MobileShopButtonCoachmark",
        "70860": "CollectiblesShopInternal",
        "70860": "CollectiblesShopInternal",
        "70858": "CollectiblesShopV2",
        "70858": "CollectiblesShopV2",
        # --- Shop surfaces OUTSIDE the shop screen.
        #
        # 71380/71379 and 71382/71381 above are the shop *screen*, so everything
        # the screen renders is already gone. The entries below are reached from
        # somewhere else entirely, which is why nulling the screen did not
        # remove them:
        #
        # `modules/user_settings/shop/native/CollectiblesShopScreen.tsx` is the
        # component the `CollectiblesShopSetting` route renders. Hiding the
        # *route* (shop_setting_predicate) closes the Settings path, but the
        # shop also has a deep-link entry (`useCollectiblesShopDeepLinkProps`),
        # so the screen component itself is nulled too.
        #
        # "Shop This Look" - an action sheet opened from a message/attachment
        # context menu, plus its marketing coachmark. Neither lives inside the
        # shop screen.
        #
        # The opener (`openShopThisLookActionSheet`, 62159) is deliberately NOT
        # patched: its body is deduplicated with `showGummyCustomColorSheet`
        # (69939) from `modules/display_name_styles`, so stubbing it would take
        # an unrelated display-name feature with it. Nulling the sheet's own
        # component instead means that if the opener still runs, the sheet opens
        # empty rather than showing shop content.
        #
        # `modules/game_profile/native/components/GameProfileShopCarousel.tsx`
        # - a shop carousel rendered on a game profile page.
        #
        # Every id below is the `isReactCompilerEnabled() == false` branch (the
        # live one) with the compiled sibling listed too, so a flag flip cannot
        # bring any of them back.
        "70855": "CollectiblesShopScreen",
        "70855": "CollectiblesShopScreen",
        "63748": "ShopThisLookActionSheet",
        "63748": "ShopThisLookActionSheet",
        "63764": "ShopThisLookMarketingCoachmark",
        "63764": "ShopThisLookMarketingCoachmark",
        "61492": "GameProfileShopCarousel",
        "61492": "GameProfileShopCarousel",
        # --- Wishlist
        "64153": "AddToWishlistGrid",
        "64153": "AddToWishlistGrid",
        "64154": "AddToWishlistItemCard",
        # --- Quests, in Settings.
        # 62298 stubs the *screen* the row navigates to, which is not what puts
        # the row on screen - the row stayed visible on device for exactly that
        # reason. The row's visibility is decided by the route's own
        # `usePredicate`, and the whole chain is now traced:
        #
        #   SettingHookHarness (61429) reads SETTING_RENDERER_CONFIG[key] and
        #   treats `false === cfg.usePredicate()` as hidden; toSettingListItems
        #   (99355) then filters rows through `isBlocked`.
        #
        # `modules/user_settings/defs/native/QuestHomeSetting.tsx` (factory
        # 14531) builds that route with `usePredicate` as closure 62294, whose
        # body is `getIsEligibleForQuests()`. 62294 is the lever, and it is
        # *not* the shared body that made getIsEligibleForQuests itself
        # unpatchable - offset 1fd3172 has exactly one function on it.
        # It is stubbed in FALSE_TARGETS below, not here: the harness compares
        # with `false ===`, so returning undefined would leave the row visible.
        "68629": "QuestHomeSetting",
        "68629": "QuestHomeSetting",
        # LogAggregator.tsx - feeds the debug panel's log buffer.
        # --- modules/app_analytics/AppAnalyticsManager.tsx
        # Verified dead by reading the bodies: `_trackStartSpeaking` builds a
        # 9-field object plus two `Object.assign` merges (getGameMetadata,
        # getPacketStats) and `_trackStartListening` does the same, purely to
        # hand the result to `trackWithMetadata` - which this same suite already
        # stubs to a bare `debugger;` (fn 33307). So every field is computed,
        # every object allocated, and the result discarded.
        #
        # `_trackStartSpeaking` runs on every SpeakingStore aggregate transition,
        # i.e. every time someone in the call starts or stops talking, and
        # `_trackStartListening` alongside it. Both bodies are unique
        # (offset 2147d68 / 2147e54, one function each), and both return nothing.
        "75885": "_trackStartSpeaking",
        "75886": "_trackStartListening",
        # The 60-second interval callback that keeps them firing for the whole
        # call. Its entire body is `_trackStartSpeaking(); _trackStartListening();`
        # - an Interval started on joining voice and stopped by `_reset()` on
        # leave. Stubbing this is the cleanest lever: it kills the recurring
        # cost while leaving the channel-tracking bookkeeping in 107062 intact.
        #
        # NOT stubbed in the same module: `VoiceStateAnalytics.setSpeaking`
        # (59640) and `updateVoiceStates` (59637). `setSpeaking` WRITES store
        # state (`self.totalSpeakers[arg0] = arg1`), and while the only reader
        # found is the disconnect analytics payload, a write-shaped function is
        # not something to no-op on inference. Left alone.
        # 349.5's anonymous 60-second voice-analytics interval callback has no
        # structural match in 354.1's bundle; its two callees (_trackStart
        # Speaking / _trackStartListening) are stubbed below, so the timer left
        # behind does nothing observable. Retired rather than guessed at.
        # SessionHeartbeatScheduler.tsx - the periodic heartbeat that pings the
        # API on a timer and emits a breadcrumb every time. No-op'ing the
        # initialiser means the scheduler is never started, so the timer and
        # its listeners are never created.
        "39151": "initSessionHeartbeatScheduler",
        # QuestFetchManager.tsx - handlePostConnectionOpen installs the
        # recurring setInterval that refetches quests forever. The endpoints
        # are already blocked, so this is pure wasted timer + network churn.
        "120058": "handlePostConnectionOpen",
        # SentryUtils.native.tsx - Sentry JS API surface.
        "25579": "captureCrash",
        "25586": "triggerMemoryWarning",
        "25587": "markCrashHandled",
        # actions/SurveyActionCreators.tsx - the void half of the app-rating
        # survey: a dispatcher update plus an APP_NOTICE_* analytics event.
        "70539": "overrideSurvey",
        "70540": "surveyHide",
        # app-start-performance/AppStartPerformance.tsx - the recorders behind
        # `mark()`/`markAndLog()`, called at every startup milestone and on
        # every traced operation. Each one appends a formatted string to an
        # in-memory log; none of them return anything. The `time`/`timeAsync`
        # wrappers and the `isTracing` getter are left alone because callers
        # consume their results.
        "20631": "resumeTracing",
        "20633": "markAndLog",
        "20634": "addImportLogDetail",
        "20635": "markWithDelta",
        "20636": "markAt",
        "20637": "addDetail",
        "20640": "setServerTrace",
        # modules/tti_analytics/TTITracker.tsx - records per-milestone timings
        # and import counts that are assembled into the startup analytics
        # payload. `measure`/`serialize*`/`time` return values and stay.
        "20588": "recordStart",
        "20590": "recordEnd",
        # modules/resource_usage/MonitoringAgent.tsx - accumulates client
        # metrics and POSTs them to `/metrics/v2` on a 2-minute timer. That
        # endpoint was not blocked, so this was a live upload. `increment` is
        # called from ~25 modules.
        "36065": "increment",
        # metrics/MetricsAggregator.tsx, BrowserMetricsAggregator.tsx and
        # SessionFlusher.tsx were removed in 356.7: the bundle has no
        # captureAggregateMetrics, sanitizeMetricKey, getBucketKey or
        # bucketsTotalWeight strings. Their six stubs are retired. Do not
        # point the old ids at a neighbour; in 356.7 they are unrelated live
        # functions (auth-app delete, notification settings, user lookup).
        # analytics/useTrackImpression.tsx - builds its own trackMaker and
        # posts to `/science` without going through AnalyticsUtils.track, so
        # the earlier stub did not cover it. Void; all callers discard.
        "37873": "trackImpression",
        # Sentry's core addBreadcrumb (module 773). The Flux dispatcher adds a
        # breadcrumb for every action; with the DSN blank there is no egress,
        # but this stops the collection at the source.
        # --- always-on sampling / startup work that only fed telemetry ---
        # websocketTelemetryHook: installs a patched global WebSocket whose
        # per-message handler JSON.parses every gateway frame a second time
        # and appends to the (disabled) telemetry ring.
        "77864": "installWebsocketTelemetryHook",
        # ProcessUtils 1 Hz sampler retired: 354.1's anonymous replacement has
        # no structural match and the old id now names an unrelated function
        # (`monthsRegex`). Its only consumer was the telemetry ring, which is
        # stubbed above.
        # Voice call 1 Hz samplers feeding the voice-quality analytics payload.
        # 354.1: 115029 resolved to 88911 by matching the body
        # (`incrementNetworkStats` + `takeSample` + transportBaseline).
        "89085": "sampleStats",  # VoiceQuality.sampleStats
        "89105": "sampleStats",  # SystemResponsiveness.sampleStats
        # A fourth per-call sampler, missed in the 347.5 round. Runs on every
        # call stats callback: incrementNetworkStats -> updateSystemResourceStats
        # -> updateVideoEffectStats -> receivedStats. 347.5's equivalent (98345,
        # 112 bytes) was identified but never added.
        "89192": "sampleStats",  # video-effect / system-resource sampler
        # 5-minute voice-quality payload builder.
        "89347": "_handleVoiceQualityPeriodicsStats",
        # Gateway READY analytics: 58075 JSON.stringify's the whole READY
        # payload ~14 times on 1% of connects; 58073 walks every guild.
        "64417": "logReadyPayloadReceived",
        "64418": "getConnectionPath",
        "64419": "getReadyPayloadByteSizeAnalytics",
        "64420": "logGatewayConnected",
        # Per-request URL regexes + telemetry ring append.
        "75688": "trackHttpRequest",
        # AutoAnalytics navigator lifecycle -> trackWithMetadata/track.
        "74227": "componentDidMount",
        "74228": "componentDidUpdate",
        # MessageCacheStats recorders: write into an unbounded Map that is only
        # read by the stubbed analytics emitter.
        "45887": "recordChannelFetchStart",
        "45888": "recordChannelFetchedLocal",
        "45889": "recordChannelFetchedNetwork",
        # module_2: called by ~10k modules at import to fill a Set read only by
        # the stubbed TTITracker.
        # MemoryExperiment: module-scope 60s timer that never clears (the
        # bytecode passes the callback to clearInterval, not the timer id).
        # Anonymous, so it has no name to match on: identified by the module
        # path it references (modules/memory/MemoryExperiment.tsx). 354.1's
        # replacement could not be located structurally; retired rather than
        # guessed at. The 60 s timer only fed the stubbed tracker.
        # timerUtils: stringifies slow-timer records for the stubbed track.
        "77906": "setupLibdiscoreTimersMonitor",
        # net_stats/NetStats.tsx - the local sampler. Its network side is
        # already dead (submitEventsImmediately is stubbed), but it still wrote
        # to Storage every 5s, sampled the radio every 60s and accumulated
        # per-message counters. `track` and `writeExistingEventStorage` are
        # async, but every caller is a timer that discards the result, so the
        # no-op shape is safe — verified in the Hermes VM
        # (tools/hermes-test/harness-async.js). `getQueuedEvent` is a read whose
        # value is consumed and is left alone.
        "38952": "handleAppStateChange",
        "39119": "writeExistingEventStorage",
        "38954": "track",
        "38956": "f39936",
        "38957": "f39937",
        "38958": "f39938",
        # modules/promotions/PromotionsManager.tsx - POST_CONNECTION_OPEN
        # handler that fetches `/promotions` on every launch. No cache opcode,
        # so the no-op shape; its caller (the lifecycle manager) discards it.
        # 77913 DROPPED in 349.5. Its body is shared with two functions in
        # `usePromotionMarketingComponent` (a different module), so stubbing
        # it would stop those too - and it buys nothing: `/promotion`,
        # `/bogo-promotions` and `/outbound-promotions` are all in
        # blocklist.py, so the fetch it triggers is already dead.
        # "77913": "onPostConnectionOpen",
        # errors/native/SentryInitUtils.tsx - the JS SDK initialiser. Stubbing
        # it means no client is ever bound, so none of the automatic
        # integrations (global error handlers, breadcrumbs, promise-rejection
        # tracking) are installed at all. `routingInstrumentation` is a separate
        # export and is unaffected.
        "25594": "initSentry",
    }
    # Promise-returning pollers and fetchers. Their callers do `fn().then(…)`
    # or `await fn()`, so `return undefined` would throw. This body returns a
    # resolved promise instead. It is compiler output — `hermesc` compiled
    # `function f(){ return Promise.resolve() }` — and was executed in a real
    # Hermes VM to confirm the shape (see tools/hermes-test/).
    #
    # Both lookups share inline-cache slot 0 on purpose: `patch-function` does
    # not grow a function's register file or cache region, so the stub must not
    # use more than the original body did. The two receivers are the global
    # object and the `Promise` constructor, whose shapes can never be equal, so
    # the shared slot always misses and the result stays correct.
    PROMISE_TARGETS = {
        # THE central analytics emitter - `AnalyticsUtils.trackMaker()` returns
        # this. Proven by disassembly rather than by name: module 1250 exports
        # `trackMaker` as `CreateClosure ..., 23107`, and 23107's only closure
        # is `CreateClosureLongIndex r1, r1, 73760`. So 73760 is the `track`
        # every feature calls to emit a science event, and it is the one that
        # builds event properties and super properties per event.
        #
        # It was NOT being stubbed. The TARGETS entry below lists
        # "23080": "track", which is a *different* function that happens to
        # share the name - it is one of the ~76 closures created inside module
        # 1242 (the analytics store), not the one trackMaker returns. Ten
        # functions in this bundle are named `track`; matching by name picked
        # the wrong one. Both are stubbed now.
        #
        # It returns a promise (early paths `return Promise.resolve()`, the
        # normal path returns the dispatcher's result), so it takes the promise
        # shape - an awaiting caller must still get a resolved promise.

        # actions/SurveyActionCreators.tsx - the app-rating survey poll. The
        # two fetch functions hit the network and emit analytics events; the
        # two void ones dispatch and emit an event.
        "44156": "surveyFetch",
        "70541": "surveySeen",
        # storefront price/product/config fetchers. The shop is already 204'd at
        # the network layer; this removes the failed request and its handling.
        "50452": "fetchSocialLayerStorefrontSkuForApplication",
        # actions/QuestActionCreators.tsx - the quest fetchers the UI calls on
        # a timer (useAdRefreshLoop / useQuestHooks poll every second while a
        # quest is active). The endpoints are already 204'd; this stops the
        # calls being made at all. Every call site ignores the promise.
        # analytics/AnalyticsTrackingStore.tsx - `submitEventsImmediately` is
        # the single POST behind both `/science` and `/beaker`. Every caller
        # discards the resolved value, so a resolved promise is shape-safe.
        # This is the chokepoint that also covers NetStats' direct submission
        # and the JankSessionManager events.
        "81622": "submitEventsImmediately",
        # Storefront / quest fetchers, killed via the implementation each
        # exported trampoline forwards to rather than the export itself.
        # The exports are `function f() { return g.apply(this, arguments) }`,
        # and Hermes deduplicates that body — it is shared with up to 57 other
        # headers — so patching the export would silently no-op dozens of
        # unrelated API calls (that is the bug that hung the app on its loading
        # screen). The `_`-prefixed implementations have unique bodies, so they
        # are the safe target. Every caller discards the promise.
        "56040": "_maybeFetchProductsBySkuIds",
        "54783": "_fetchStorefrontPricesForApplicationId",
        "54784": "_fetchStorefrontPricesForSkuIds",
        "50448": "_fetchSocialLayerStorefrontConfig",
        "51379": "_fetchCurrentQuests",
        "51149": "_sendHeartbeat",
        "51389": "_fetchClaimedQuests",
        "51390": "_fetchQuestToDeliver",
        "51391": "_fetchEarnedQuestToDeliver",
        "56044": "_maybeFetchCollectionsWithProducts",
        # CONNECTION_OPEN roots found by logging what the interceptor 204s at
        # runtime. Each of these fired on every launch without the user opening
        # anything, and each hits an already-blocked endpoint.
        "48727": "fetchGuildAffinities",           # /users/@me/affinities/guilds
        "43020": "subscribePlayerStateNotifications",  # api.spotify.com/me/player
    }
    # Stubs that must return a number rather than undefined: a caller reads
    # `.length` of the result, or treats it as a boolean.
    # Functions whose callers test the result as a boolean. Returning a
    # constant false hides the surface without removing the function, so any
    # caller that also does bookkeeping still runs.
    FALSE_TARGETS = {
        # 349.5: plain closure in QuestDockWithVisibilityContext's factory
        # (14889), found via the `PutByIdStrict ..., "useIsMobileQuestDock
        # VisibleToUser"` store rather than by name - the hook is no longer
        # named in the function table.
        "68991": "useIsMobileQuestDockVisibleToUser",
        # The Quest row in Settings. This is the route's own `usePredicate`
        # closure from `defs/native/QuestHomeSetting.tsx` (factory 14531), and
        # it must return exactly `false`: SettingHookHarness tests
        # `false === cfg.usePredicate()`, so an undefined return leaves the row
        # on screen. Stubbing *this* rather than `getIsEligibleForQuests` is the
        # whole point - the predicate is a unique 34-byte body, while the
        # function it calls is the unpatchable shared one.
        "68340": "usePredicate",
        # The other two rows that carry the word "Quests" in Settings:
        #
        #   modules/user_settings/defs/native/UseDataForQuestsSetting.tsx
        #   modules/user_settings/defs/native/UseDataForQuests3PSetting.tsx
        #
        # Both are `createToggle({ parent: MobileUserSettings.DATA_AND_PRIVACY,
        # usePredicate(){...}, ... })` and both already carry their own
        # predicate, so - like the Quest row above - the row is hidden by
        # stubbing that closure and nothing else:
        #
        #     usePredicate() { return !useIsAdTopicOptOutClientEnabled(); }
        #
        # The two bodies are byte-identical (`GetParentEnvironment ... Not r0`
        # / `Ret r0`, 12 instructions each, same offsets), so Hermes folded
        # them onto one offset and ONE entry does both. They are listed
        # separately anyway: the patcher's shared-body guard refuses a
        # deduplicated body unless every sharer is declared in SHARED_OK
        # (which it is, for both).
        #
        # Note these are NOT the `...SponsoredContentSetting` siblings in the
        # same modules. Those pass the imported `useIsAdTopicOptOutClientEnabled`
        # itself as their predicate, so hiding them would mean editing the
        # route object rather than stubbing a closure - and their titles are
        # about ad personalisation, not quests. Left alone on purpose.
        # Named `usePredicate` (the real function-table name), not
        # `UseDataForQuestsSetting.usePredicate`: the patcher's post-stub check
        # looks for `function <name>(` in the decompilation, so a descriptive
        # label makes it skip the target it was just told to patch. The guard
        # against the wrong body is the SHARED_OK alias set, not the label.
        # Only 71516 is listed. 71528 is the *same body* (same offset, same
        # 37 bytes) so stubbing one stubs both; listing it too would add a
        # permanent `decompiler did not name it` SKIP on the second pass,
        # because by then the body it points at is already the stub.
        "70664": "usePredicate",
        # --- Guild Shop (creator monetisation).
        #
        # `modules/creator_monetization/guild_shop/` holds only two modules, and
        # both are visibility gates - the same shape as the quest gates above,
        # so they are stubbed to `false` rather than chasing the screen
        # component, which is not under any shop-named module.
        #
        #     useGuildShopVisibleInGuild  exports the hook (live 39223 /
        #                                 compiled 39222) and a plain
        #                                 `isGuildShopVisibleInGuild` (39224)
        #     useGuildShopPreviewVisible  RC pair, live 39226 / compiled 39225
        #
        # Every one of these is a boolean gate, so they take FALSE rather than
        # the NOOP shape: a strict `=== false` caller would not accept
        # `undefined`, and `return 0` is not `false` to one either.
        "42864": "useGuildShopVisibleInGuild",
        "42864": "useGuildShopVisibleInGuild",
        "42865": "isGuildShopVisibleInGuild",
        "42866": "useGuildShopPreviewVisible",
        "42866": "useGuildShopPreviewVisible",
        # --- Guild/clan tags, from the same plugin. The component nulls above
        # hide the chips; these two gates also stop the callers that *decide*
        # whether to build a tag row, so nothing is constructed at all.
        #
        # `shouldDisplayGuildTag` is a plain boolean predicate; the other is a
        # hook returning a boolean. Both take FALSE - a strict `=== false`
        # caller would not accept the NOOP shape, and `return 0` is not `false`
        # to one either.
        "47788": "shouldDisplayGuildTag",
        "47787": "useShouldDisplayGuildTag",
        # Billing / Nitro / boost / subscriptions. These four defs *already*
        # carry a `usePredicate`, so the row can be hidden by stubbing that
        # closure - no object surgery, exactly like the Quest row above and
        # unlike the CollectiblesShop row (which had no predicate and needed
        # its route object edited).
        #
        # Every one of these predicates guards a backend that is already dead
        # in this build: the storefront, collectibles and subscription
        # endpoints are 204'd, so the rows lead to screens that cannot do
        # anything. Each body is unique (verified by body offset), so stubbing
        # one cannot take an unrelated setting with it.
        # Gift Inventory. 349.5 keeps the exact body
        # (`isPremiumGiftingSupported()`), now anonymous at 68590.
        # libdiscore action telemetry. `actionHandler` runs on EVERY redux
        # action and hands the JSON-serialised payload to
        # `dispatchAction(json, shouldCollectMetrics())`. The sampling rate
        # is server-controlled:
        #
        #     getMetricsSampleRate() -> treatmentId 1: 0.01, 2: 0.05,
        #                               3: 1, else 0
        #
        # so Discord can turn on action-payload collection for this client
        # at any time, up to MAX_EMISSIONS_PER_APP_LAUNCH (5) per launch.
        # Present in 348.2 as well and never covered - found while looking
        # for NEW telemetry, which is the honest way round.
        #
        # `actionHandler` itself must NOT be stubbed: `dispatchAction` is
        # the store's own dispatch (11 refs, incl. `_dispatchWithLogging`),
        # not a telemetry sink. Cutting the gate leaves the bridge intact
        # and stops the collection.
        "32701": "shouldCollectMetrics",
        "68335": "usePredicate",                     # Gift Inventory
        # Manage Subscriptions: 354.1 dropped the wrapper that used to carry
        # this name and passes `useHasPremiumSubscriptionToDisplay` straight
        # to the route. Stubbing that shared predicate would also hide the
        # You-tab banner and settings overview entries, so the row is left to
        # the route body edit in `manage_subs` instead.
        "69420": "useHasGuildRoleSubscriptionsSetting",  # Server Subscriptions
        # Restore Subscription: body matches 348.2 exactly
        # (`useStateFromStores(...).verified && !isAndroid()`), now an RC pair.
        # 69609 is the *action* closure in that module - wrong target.
        "69539": "useHasPremiumRestoreSubscriptionSetting",
        # NOT PATCHABLE: `getIsEligibleForQuests` (348.5 id 52676) shares its
        # 37-byte body with six unrelated capability checks
        # (isPremiumGiftingSupported, isActionPickSupported,
        # isImageCaptureIntentSupported, ...). Hermes stores that body once, so
        # the guard refuses it and always will. `useIsMobileQuestDockVisibleToUser`
        # below is the working lever for the same dock.
        # modules/slayer_storefront/SlayerStorefrontUtils.tsx
        #   Guild-sidebar GUILD_GAME_SHOP row (fn 66028 `JmpFalse L938`) and
        #   the canSeeGameShop / GAME_SHOP redirect.
        "42599": "hasSocialLayerStorefront",
        # modules/quests/.../QuestHooks.native.tsx
        #   The alternate quest-dock lever. `getIsEligibleForQuests` cannot be
        #   patched - its 37-byte body is byte-identical to six unrelated
        #   capability checks (isPremiumGiftingSupported,
        #   isActionPickSupported, isImageCaptureIntentSupported, ...) and
        #   Hermes stores it once, so the shared-body guard refuses it. This
        #   hook has its own body and a single consumer
        #   (QuestDockWithVisibilityContext, fn 63559).
        # (62451 removed: it was a stale 348.2 id for the hook above, which
        #  is now 68858.)
        # modules/spotify/SpotifyActionCreators.tsx
        #   `fetchIsSpotifyProtocolRegistered()` asks the *on-device Spotify app*
        #   whether Discord can talk to it over a local protocol. That is the
        #   path blocking api.spotify.com can never reach: the playback state
        #   comes over a local socket, not the network, and the client then
        #   broadcasts it in its presence - which is why other people still see
        #   the song. Reporting it unregistered means nothing to broadcast.
        "43025": "fetchIsSpotifyProtocolRegistered",
        # The track renderer. `isListeningOnSpotify` gates what *your* app
        # decides is a Spotify activity, but a friend's Spotify presence is
        # rendered by this component directly - which is why stubbing the gate
        # left other people's songs still visible.
        "57772": "SpotifyTrack",
    }

    ZERO_TARGETS = {
        # Boolean consumed in an `if (...)`, gating quest items in the activity
        # panel. `getIsEligibleForQuests` (the broader predicate) shares its
        # body with seven unrelated capability checks and is permanently
        # unpatchable.
        # Resolved from the `PutByIdStrictLong ..., "useShouldShowQuests
        # ActivityPanelItem"` store in factory 10912.
        "51364": "useShouldShowQuestsActivityPanelItem",
        # modules/.../SpotifyUtils.tsx - the one real Spotify gate. Every one
        # of its 8 call sites tests it in an `if (...)`, so a falsy constant is
        # the correct shape. Blocking api.spotify.com is deliberate, so this
        # removes the remaining branding: presence, "Play on Spotify", the
        # Spotify embed in activity cards, and the outbound Spotify activity
        # the client would otherwise broadcast.
        # The other half of the libdiscore telemetry gate - `return 0` makes
        # `shouldCollectMetrics()` false at the source rather than at the
        # consumer, and covers any other caller of the rate.
        "32699": "getMetricsSampleRate",
        "55265": "isListeningOnSpotify",
        # analytics/ZoomedInAnalyticsExperiment.tsx - falsy guarantees the
        # 500 ms TelemetryRing export loop can never start.
        "27815": "isZoomedExperimentEnabled",
        # NOTE: pako's `deflate` (fn 58131) is deliberately NOT stubbed. Its
        # only telemetry use is GatewaySocket's identifyCompressedByteSize, but
        # it is the same function object `decodeImage.tsx` calls to encode
        # PNG/APNG chunks — stubbing it broke image decoding and the app hung on
        # the loading screen. A per-connect deflate is not worth that.
    }
    OBJECT_FALSE_TARGETS = {
        # modules/virtual_currency/hooks/native/useVirtualCurrencyMobileEnabled
        # The orb gate: `{enabled: !isMetaQuest()}`. Every orb surface reads
        # `.enabled` off the result, and `YouScreenUserProfileContent` builds
        # the BalanceWidgetMenu element only `if (enabled)` - so forcing this
        # false removes orbs at the source rather than hiding each screen that
        # shows them.
        #
        # `isVirtualCurrencyEnabled` (fn 57119) is the SAME body under a second
        # name; Hermes deduplicated them. Patching 57120 therefore disables
        # 57119 as well - verified, and that is the desired outcome for both.
        # The shared-body guard refuses this by default, hence the SHARED_OK
        # entry above, which re-verifies the sharer set every run.
        "35906": "useVirtualCurrencyMobileEnabled",
    }
    # React function components that should draw nothing.
    NULL_TARGETS = {
        # modules/collectibles/profile_effects/native/ProfileEffect.tsx
        #   The animated decoration layer that plays over the profile *card* -
        #   a looping video/composite drawn behind the avatar and banner. This
        #   is the "profile card animation" the user asked to block; the
        #   profile *picture* decoration is a different module
        #   (collectibles/avatar_decorations/) and is deliberately untouched.
        #
        # `WrappedProfileEffect` already has an early `return null` when the
        # effect has not resolved, so a null return is a state the component
        # and every caller already handle - this is not a new shape for them.
        # 349.5: renamed to an anonymous memo() pair, but the body is
        # unchanged - `let thumbnailUrlOverride = arg0; ... arg0.skuId` - and
        # the pair is the module's `default` export.
        "50601": "WrappedProfileEffect",
        "50601": "WrappedProfileEffect",

        # --- The Wishlist *grid* on a profile.
        #
        # These are a different surface from the profile TAB that
        # `profile_tabs` / `wishlist_index` remove. Those edit the segmented
        # control's tab list; the user still saw "Wishlist" on their own
        # profile and on other people's, which is this: a grid of wishlisted
        # items rendered as a section of the profile body, for any profile.
        #
        # modules/user_profile/native/UserProfileWishlistGrid.tsx
        #   `CreateClosure r3, r3, 62758` sits immediately before
        #   `PutByIdStrict r2, r3, 0, "default"`, so 62758 is the export. It is
        #   a plain function, not an RC pair - this module has none on its
        #   default.
        #
        # modules/user_profile/native/UserProfileWishlistSuggestionsGrid.tsx
        #   That module has FOUR RC pairs for inner components and one for the
        #   export. The export is the FIRST pair: r1 is set at L564 and is
        #   never written again before `PutByIdStrict r2, r1, 0, "default"`.
        #   The last pair (62773/62772) is stored to environment slot 18 and is
        #   NOT the export - 62773 decompiles to a `useStateFromStores` +
        #   `useMemo` hook, and stubbing a hook would hand its callers a null
        #   where they expect a subscription result. 62767 is the real one, and
        #   it is already a gate:
        #       if (useIsMobileWishlistSuggestionsEnabled(...)) { ...grid... }
        #       return null;
        #   so `null` is a return value its callers already handle.
        #
        # Both are React components, so they take the null shape: `undefined`
        # is only a legal component return from React 18 on and `0` renders as
        # the text "0", whereas null renders nothing in every version - and
        # the grid already has an empty/failed state its callers handle.
        # modules/quests/native/QuestHome.tsx (factory 14807) - the Quests
        # home screen itself. Every mobile entry point into it is already
        # gated (`useShouldShowQuestsActivityPanelItem`,
        # `useIsMobileQuestDockVisibleToUser`, `floating_nav_quests`, and the
        # Settings row via 68593), but the screen is the thing a route name
        # navigates to and routes are cheap to reach. Nulling the export means
        # that even if something still navigates there, nothing renders.
        #
        # Export is `memo(isReactCompilerEnabled() ? A : B)` - the closure pair
        # is created at L827/L834 and fed straight to `memo()`, whose result is
        # stored as `"default"`. 68629 is the `false` branch (the live one) and
        # 68628 the compiled one; both are listed so a flag flip cannot bring
        # it back.
        "68678": "QuestHome",
        "68678": "QuestHome",
        "64129": "UserProfileWishlistGrid",
        "64148": "UserProfileWishlistSuggestionsGrid",
        "64148": "UserProfileWishlistSuggestionsGrid",
        # --- Collectible clutter, ported from the Revenge "declutter" plugin.
        #
        # Everything below was resolved by MODULE PATH + EXPORT SLOT, not by
        # name: the plugin's own `kmmiio-lib` filters match on
        # `exports.default.name`, and the 349.5 React-Compiler closures are
        # anonymous in the function table, so the name-based discovery it uses
        # does not work on this bundle.
        #
        # For every pair, the FIRST id is the `isReactCompilerEnabled() == false`
        # branch (the live one) and the second is the compiled sibling, so a
        # flag flip cannot bring the clutter back.
        #
        # All of these are React function components taking a props object
        # (`arg0.nameplate`, `arg0.primaryGuild`, `{source, size}`, ...), so
        # `return null` is the correct "draw nothing" shape.

        # modules/collectibles/avatar_decorations/AvatarDecorationUtils.tsx
        #   THE choke point for avatar decorations, and deliberately the only
        #   decoration target. Its callers are the data transforms that bring a
        #   decoration into the client at all - `transformUser` (23962, 50210),
        #   `transformGuildMember` (67166), `handleGuildMemberUpdate` (27261),
        #   `handleGuildMemberProfileUpdate` (27310),
        #   `getAvatarDecorationFromServerMember` (27263) - and every one of
        #   them only *assigns* the result (`PutByIdStrict ..., "avatarDecorationData"`),
        #   never dereferences it.
        #
        #   Null is a first-class return here, not a new shape: the function
        #   has two existing `return null` paths (non-object input, and
        #   `parseSkuIdFromServerData` returning null). Downstream,
        #   `getAvatarDecoration` (45453) explicitly handles a null
        #   `member.avatarDecoration` and falls back to `arg0.avatarDecoration`,
        #   which this edit also makes null - so no default decoration appears.
        #
        #   Stubbing the *render* hooks (`useAvatarDecoration`, the Avatar
        #   component's prop) is therefore unnecessary, which matters because
        #   those are the ones whose callers could have thrown. This also covers
        #   native chat rows, which the plugin can only reach through its
        #   runtime native bridge and which no static JS edit could otherwise
        #   touch.
        "27770": "parseAvatarDecorationData",

        # modules/collectibles/nameplates/native/Nameplate.tsx
        "50614": "Nameplate",
        # modules/collectibles/profile_frames/native/ProfileFrame.tsx
        "50658": "ProfileFrame",
        # modules/collectibles/profile_effects/native/ProfileEffect.tsx
        "50601": "WrappedProfileEffect",
        # modules/guild_tag/native/GuildTag.tsx - default (GuildTagChiplet),
        # GuildTagBadge and BaseGuildTagChiplet. All three are rendered as
        # chips next to names. 357.6 ids resolved from the module factory.
        "48188": "GuildTagChiplet",
        "48186": "GuildTagBadge",
        "48187": "BaseGuildTagChiplet",
        # modules/guild_tag/native/GuildTag.tsx - the default chip wrapper.
        "51141": "GuildTag",
        # modules/guild_tag/GuildTagBadges.tsx - the badge row.
        "70477": "GuildTagBadges",
        # modules/guild_tag/native/VoiceGuildTag.tsx - only the chiplet draws.
        "71781": "VoiceGuildTagChiplet",
        # modules/guild_tag/GuildTagUtils - the shared user record's tag
        # normalizer. Nulling it removes `primaryGuild` from every user record,
        # so tags drawn outside the four chip components (member rows,
        # profiles, DM rows) have no data to render.
        "26628": "ensureUserPrimaryGuild",
        # --- 354.1 Hexagon campaign (2026-09-hexagon-campaign-client).
        # Its two experiment gates share their tiny bodies with unrelated
        # config readers, so the components are stubbed instead. Each name is
        # campaign-specific; the general theme carousel and font picker are
        # deliberately untouched.
        "70094": "HexagonCampaignAppIconSection",
        "67740": "UserProfileHexagonCampaignDisplayNameStyleEditButton",
        "67735": "HexagonCampaignDisplayNameStylePromo",
        "68814": "HexagonCampaignSheet",
    }
    # Hooks whose callers iterate the result. See EMPTY_ARRAY_HASM.
    EMPTY_ARRAY_TARGETS = {
        # modules/user_profile/hooks/useBadges.tsx - the profile badge row.
        #
        # `[]` is this hook's own existing return on two of its paths
        # (`if (null == arg0) return [];` and `if (badges == null) badges = [];`),
        # so it is a shape every caller already handles rather than a new one.
        "50654": "useBadges",
        "50654": "useBadges",
    }
    # --- The rest of sleepy's Discord switch set, re-derived for this
    # bundle. These are whole-function constant stubs from sleepy's
    # per-feature patch table: the same function, rewritten to return the
    # same constant. Feature descriptions live in sleepy's catalog; the
    # generated tables are keyed by this bundle's function ids so the
    # remap tools update them on a version bump like every other table.
    SLEEPY_TARGETS = {
        "34023": "BadgesCoachmarkBindings",
        "36943": "applyVideoQualityMode",
        "42491": "hideInlineGuildCapUpsell",
        "49565": "openPremiumPlanSelectionActionSheet",
        "50873": "handleShowUpsellAlert",
        "51027": "handleShowEmojiUpsellAlert",
        "56130": "openSocialLayerStorefrontUnsupportedOnMobileAlert",
        "56132": "openSocialLayerStorefrontProductDetailsModal",
        "56133": "closeSocialLayerStorefrontProductDetailsModal",
        "56134": "openSocialLayerStorefrontGiftModal",
        "53816": "openFavoritesGuildLimitUpsell",
        "51201": "OrbsBadgeCoachmark",
        "51204": "TieredTenureBadgeCoachmark",
        "57456": "openGroupDMNitroCapLimitSheet",
        "57459": "navigateToNitroHomePage",
        "57462": "showChatGDMUpsellActionSheet",
        "59311": "openGroupDMNitroCapInfoActionSheet",
        "60634": "dismissUpsellCTA",
        "50970": "openScheduledMessagesLimitUpsell",
        "63945": "NoProgressGraphic",
        "55166": "PriceTag",
        "67746": "openCustomizeBadgesSheet",
        "70444": "openPasskeyUpsell",
        "70445": "openPasskeyUpsellPromoSheet",
        "71873": "BoostProgressBarCoachmark",
        "71874": "GuildPowerupsBoostToUnlockCoachmark",
        "75994": "openDmSettingsUpsellModal",
    }
    SLEEPY_NULL_TARGETS = {
        "34022": "BadgesCoachmarkRiveInner",
        "39580": "StageBoostingActionSheet",
        "39590": "PremiumGuildSubscribeModal",
        "60428": "GuildBoostingSubscribeButton",
        "49472": "PremiumModal",
        "49570": "PremiumPlanSelectionActionSheet",
        "49569": "PremiumPlanSelectionActionSheetCTA",
        "49572": "PremiumPlanSelectionActionSheetWithOrderCTX",
        "49619": "PremiumPlanActionSheetHeader",
        "50794": "DoubleTapNitroAlert",
        "54916": "SlayerStorefrontItemCard",
        "50878": "PremiumUpsellHero",
        "50879": "PremiumUpsellActionSheet",
        "50911": "ScheduledMessageNitroUpsellBar",
        "49470": "SuperReactionCoachmarkActionSheet",
        "61228": "PremiumUpsellTooltipActionSheet",
        "51028": "RoleSubscriptionEmojiUpsellAlert",
        "50984": "GlobalEmojiUpsell",
        "50985": "AnimatedEmojiUpsell",
        "50986": "PremiumGuildIdentityUpsell",
        "50987": "CustomProfilesUpsell",
        "50988": "CustomAppIconsUpsell",
        "50989": "LongerMessageUpsell",
        "50990": "GuildCapUpsell",
        "50991": "UploadUpsell",
        "50992": "PremiumUpsellAlert",
        "51050": "EmojiPickerListPremiumSearchUpsell",
        "51071": "PremiumFeatureUpsell",
        "54082": "StickersPremiumUpsellAlert",
        "54090": "StickerPickerPremiumSearchUpsell",
        "56144": "SocialLayerStorefrontProductDetailsModal",
        "56145": "WrappedSocialLayerStorefrontProductDetailsModal",
        "56161": "SocialLayerStorefrontGiftModal",
        "56164": "SocialLayerStorefrontGiftPurchaseSection",
        "55278": "LeaderboardWinnerBadge",
        "53817": "FavoritesGuildUpsellSheet",
        "53819": "PromoSheet",
        "51200": "OrbsBadgeCoachmarkImg",
        "51267": "BadgeDetailsSheetContent",
        "51268": "BadgeDetailsPage",
        "51269": "BadgeDetailsSheet",
        "57457": "GroupDMNitroCapLimitSheet",
        "57463": "ChatGDMUpsellActionSheet",
        "59312": "GroupDMNitroCapInfoActionSheet",
        "59388": "PremiumAnimatedGiftButton",
        "59935": "EmojiPremiumUpsell",
        "59942": "ChannelAutocompleteEmojiUpsell",
        "60426": "GuildPowerupsBoostButton",
        "60582": "GuildDirectoryNicknameUpsell",
        "60583": "GuildDirectoryNicknameUpsellModal",
        "56166": "SocialLayerStorefrontProductSelfPurchaseSuccessModal",
        "56167": "SocialLayerStorefrontProductGiftPurchaseSuccessModal",
        "56180": "SocialLayerStorefrontWishlistItemCard",
        "61281": "GroupDMNitroCapCoachmark",
        "50955": "NitroLimitUpsellBar",
        "63947": "BadgeDirectoryNuxCoachmark",
        "55156": "FractionalNitroPreview",
        "55173": "ShopNitroUpsellPromoSheet",
        "56082": "NitroAcquiredHeader",
        "56083": "FractionalNitroCollectedActionSheet",
        "56088": "UnlockWithNitroButton",
        "50182": "NitroOrbsDeliveredModal",
        "50325": "PremiumPlanWhatYouLoseActionSheet",
        "50366": "NitroHomeHeader",
        "50369": "PremiumNitroHome",
        "61033": "PremiumMarketingPage",
        "61112": "PremiumMarketingFloatingSubscribeButton",
        "61139": "PremiumGroupEducationActionSheet",
        "61142": "NitroCreditEducationActionSheet",
        "61147": "GuildBoostingUpsell",
        "61153": "PremiumSubscriptionPricingUpsell",
        "61156": "PremiumSubscriptionUpsell",
        "61157": "BoostPurchaseNitroBanner",
        "61179": "PremiumPlanSelectYearlyUpsellModal",
        "61197": "OutboundPromotionCard",
        "61199": "OutboundPromotionClaimAlert",
        "65632": "ContactSyncUpsellCTA",
        "67629": "UserProfileUpsellButton",
        "67747": "BadgeVisibilityMenu",
        "67751": "CustomizeBadgesSheet",
        "67753": "UserProfileUpsellCard",
        "67852": "PreviewNitroCard",
        "67853": "GetNitroCard",
        "67855": "UserProfilePremiumUpsellCard",
        "67832": "UserProfileFloatingUpsell",
        "67867": "PasswordlessUpsell",
        "68345": "ProfileToActivityUpsellActionSheet",
        "68348": "BaseUpsellActionSheet",
        "68536": "XboxTwoWayLinkUpsell",
        "68538": "OneWayToTwoWayLinkUpsell",
        "68539": "PlayStationTwoWayLinkUpsell",
        "69646": "SettingsAppearanceChannelListPreviewNitroUpsellComponent",
        "69647": "SettingsAppearanceChannelListPreviewNitroUpsell",
        "69853": "VideoUploadQualityNitroUpsell",
        "70447": "PasswordlessUpsellPromoSheet",
        "70480": "PremiumTrialOfferActionSheetContent",
        "67834": "UserProfileTryItOutGetPremiumUpsell",
        "71125": "ActivityPrivacyUpsellActionSheet",
        "72040": "GuildRoleSubscriptionsUpsellActionSheet",
        "72041": "IAPUpsellActionSheet",
        "72042": "GenericUpsellActionSheet",
        "72043": "CreatorMonetizationOnboardingV2UpsellActionSheet",
        "72044": "GuildRoleSubscriptionTierTemplateUpsellActionSheet",
        "72061": "GuildUpsellChannelList",
        "72071": "GameCommunityMultiGuildUpsellCard",
        "74484": "GroupDMNitroCapBanner",
        "74685": "BadgeCustomizationProfileCoachmark",
        "74692": "YouExpiringTrialOfferCard",
        "75038": "AppIconsCoachmarkActionSheet",
        "75039": "GiftingPromotionCoachmarkActionSheet",
        "70531": "PremiumMarketingMomentActionSheet",
        "75051": "PremiumDiscountOfferActionSheetContent",
        "75055": "HasBadgeCoachmark",
        "75056": "NewBadgeCoachmark",
        "75057": "GiftingBadgesCoachmarkActionSheet",
        "75060": "CollectiblesMobileAnnouncementActionSheet",
        "75062": "NitroFileUploadAnnouncementPromoSheet",
        "75064": "NitroFileUploadUpsellPromoSheet",
        "72562": "PremiumSoundboardFeatureUpsell",
        "75480": "VoicePanelGamesSection",
        "75995": "DmSettingsUpsellActionSheet",
        "76910": "GuildSettingsServerTagUpsellCard",
        "77500": "GuildPremiumRoleSubscribeButton",
        "69354": "QuestDockWithVisibilityContext",
        "75266": "QuestActivityButton",
        "63603": "GuildBoostingMarketingPersistentCta",
        "60359": "GuildPowerupsBoostInfo",
        "61133": "BoostedGuildTierProgressCircle",
        "63605": "GuildBoostingMarketingCtaBar",
        "71986": "GuildPowerupsChannelRowIndicator",
        "71987": "GuildPowerupsCoachmarkHost",
        "71988": "GuildPowerupsCoachmark",
        "71989": "GuildPowerupsChannelRow",
        "71991": "GuildPowerupsProgressBar",
        "76570": "renderBoostProgressBar",
        "71668": "HappeningNow",
        "47965": "VoicePanelAudioConsoleSection",
        "75552": "VoicePanelFloatingCTAContainer",
        "71983": "ConjureChannelRow",
        "72447": "ConjureYouBarButton",
        "38964": "useDisplayNameStyles",
        "65934": "ContextMenuDivider",
        "41098": "FormSeparator",
        "70915": "ListItemSeparator",
        "68512": "ItemSeparator",
        "71716": "DottedLineSeparator",
        "77542": "SectionSeparator",
        "74367": "MessageVerticalSeparator",
        "74368": "MediaVerticalSeparator",
        "74369": "CardVerticalSeparator",
        "53922": "AutocompleteFormDivider",
        "72351": "GuildsBarSeparator",
        "72349": "GuildsBarHomeDrawerSeparator",
        "68770": "QuestHomeBounties",
        "59434": "JumpToPresentButton",
        "72359": "GuildsBarEmptyNUX",
    }
    SLEEPY_FALSE_TARGETS = {
        "24986": "disableActivityHostLeftNitroUpsell",
        "33978": "ageEligibleForPremiumUpsell",
        "42624": "isOnSocialLayerStorefrontPage",
        "49625": "useShouldShowPremiumTrialUserSettingsAvatarBadge",
        "63719": "useIsShopThisLookMobileEnabled",
        "48168": "isPlayingGameActivity",
        "50875": "maybeOpenPremiumUpsellActionSheet",
        "55261": "isGameActivity",
        "72047": "useIsGuildEligibleForRoleSubscriptionsUpsell",
        "74691": "useShouldShowExpiringTrialOfferCard",
        "48554": "useShouldDisplaySpoilerObscurity",
        "56904": "useIsMessageSwipeActionsEnabled",
        "68987": "useIsMobileQuestDockRenderedBase",
        "57745": "shouldShowEmojiRow",
        "48822": "useICYMIEnabled",
        "71923": "getChannelListSectionHasFooterDivider",
    }
    SLEEPY_TRUE_TARGETS = {
        "48553": "computeGlobalSpoilerDisplay",
    }
    SLEEPY_ZERO_TARGETS = {
        "68989": "useMobileQuestDockHeight",
        "71663": "getMessagesItemHappeningNowHeight",
    }
    SLEEPY_EMPTY_ARRAY_TARGETS = {
        "58920": "useTypingUserIdsForDisplay",
    }
    SLEEPY_ALL_IDS = set()

    NOOP_HASM = "0000  LoadConstUndefined r0\n0001  Ret r0\n"
    TRUE_HASM = "0000  LoadConstTrue r0\n0001  Ret r0\n"
    # For callers that read a property of the result (`deflate(...).length`) or
    # treat it as a boolean.
    ZERO_HASM = "0000  LoadConstUInt8 r0, 0\n0001  Ret r0\n"
    # React function components. `undefined` is only a legal return in React 18
    # and later, and `0` renders as the literal text "0" - so neither the no-op
    # nor the zero stub is right for one. `null` renders nothing in every React
    # version, which is what "do not draw this" means.
    NULL_HASM = "0000  LoadConstNull r0\n0001  Ret r0\n"
    # Boolean-returning gates. `return 0` is not `false` to a
    # strict caller, so these get their own shape rather than reusing ZERO.
    FALSE_HASM = "0000  LoadConstFalse r0\n0001  Ret r0\n"
    # Hooks whose callers iterate the result. `undefined`, `null` and `0` all
    # throw on `.map` / `.filter` / `.length`, so a collection needs its own
    # shape. Only used where the function's own body already returns `[]` on
    # one of its paths - that is the evidence the shape is one its callers
    # handle, not a guess.
    EMPTY_ARRAY_HASM = "0000  NewArray r0, 0\n0001  Ret r0\n"
    # Some gates return an OBJECT whose property the caller reads, e.g.
    # `useVirtualCurrencyMobileEnabled().enabled`. `return false` hands the
    # caller `undefined` and the property read throws - so a boolean stub is
    # actively wrong there, not merely imprecise. This shape returns
    # `{enabled: false}`.
    #
    # It reuses the ORIGINAL body's `NewObjectWithBufferLong` template rather
    # than constructing an object, so the result has the same shape as the
    # real return value and costs no register or inline-cache growth. The
    # caller of this generator substitutes BUFFER_INDEX from the original
    # disassembly; see patch_js.
    # The register and operands are filled in from the original disassembly
    #, not written down: the buffer index is per-function and the object
    # register varies. Nothing here is stable across a version bump.
    OBJECT_FALSE_TEMPLATE = (
        "GetParentEnvironment r{env}, {depth}\n"
        "NewObjectWithBuffer{width} r{obj}, {buf}, {shape}\n"
        "LoadConstFalse r0\n"
        "PutOwnBySlotIdx r{obj}, r0, 0\n"
        "Ret r{obj}\n"
    )
    # `GetById`, NOT `GetByIdShort`.
    #
    # The short form carries its property name in an 8-bit operand, and on the
    # 349.5 bundle that operand is mis-resolved: the identical HASM that
    # decompiles to `Promise.resolve()` on 348.2 comes back as
    # `Promise.hash()` on 349.5, and asking for "race" yields `Promise.value()`
    # - the name is read from the function's existing (now stale) inline-cache
    # region rather than from the instruction, so it is not even stable per
    # function. The long form takes a full-width string reference and is
    # unaffected: it renders exactly the property asked for. Verified for
    # resolve/race/all at cache index 0 and 1.
    #
    # Cache index 0 is kept because CACHE_OPCODE below already proves the
    # function owns an inline-cache region and `patch-function` cannot grow
    # one - staying at slot 0 is what makes this safe to write. Before this
    # change 17 PROMISE_TARGETS failed verification; after it, 0 do.
    PROMISE_HASM = (
        "0000  GetGlobalObject r0\n"
        '0001  TryGetById r1, r0, 0, "Promise"\n'
        '0002  GetById r0, r1, 0, "resolve"\n'
        "0003  Call1 r0, r0, r1\n"
        "0004  Ret r0\n"
    )
    # Any of these means the function already owns an inline-cache region, so
    # the stub's slot 0 is safe to use.
    CACHE_OPCODE = re.compile(
        r"\b(?:TryGetById|GetByIdShort|GetById|PutById|PutByIdStrict)\b"
    )

    def run(*args):
        return subprocess.run(
            [tool, *args], capture_output=True, text=True, timeout=900
        )

    def already_stubbed(text):
        """True if a decompiled body is exactly one of the stub shapes.

        Matching on substrings is not enough: real Discord code calls
        `Promise.resolve()` (so `AnalyticsUtils.track` looked "already stubbed"
        and was silently skipped). Compare against the exact statements a stub
        decompiles to instead.
        """
        allowed = {
            "debugger;",
            "const resolved = Promise.resolve();",
            "return resolved;",
            "return Promise.resolve();",
            "return 0;",
            "return false;",
            "return true;",
            "return null;",
            "return [];",
        }
        body = text.split("{", 1)[-1].rsplit("}", 1)[0]
        return all(
            not line.strip() or line.strip() in allowed
            for line in body.split("\n")
        )

    # Hermes deduplicates identical function bodies, so many function headers can
    # point at one bytecode body. `patch-function` rewrites the *body*, so
    # patching one of those also rewrites every sibling. Stubbing
    # `maybeFetchCollectionsWithProducts` — whose rest-args trampoline body is
    # shared with 57 headers including `fetchConversationMessages` and
    # `deleteChannel` — silently no-op'd dozens of unrelated API calls and hung
    # the app on its loading screen. Refuse to patch any body that is not unique.
    # Parse from the RIGHT, not by field count. The table is
    #   `ID  Name(padded)  Offset  Size`
    # and the name column is hostile to naive parsing in two ways that both
    # bite in the dangerous direction:
    #
    #   * 58,646 of 128,469 rows have an EMPTY name (anonymous functions), so a
    #     `(\S*)`-style pattern drops them outright;
    #   * names can contain SPACES (`get ActivityIndicator`), so a fixed
    #     field count drops those 335 too.
    #
    # Dropping a row undercounts how many headers share a body, and
    # undercounting is the exact error that hung the app on its loading screen:
    # a body read as "unique" was patched out from under 57 siblings,
    # including `fetchConversationMessages`, and dozens of unrelated API calls
    # silently no-op'd. Overcounting is harmless. Offset and size are always
    # the final two fields, so take the name as whatever sits between the id
    # and them.
    offsets, shared, aliases, ids_at = {}, {}, {}, {}
    for line in run("dump", "--kind", "functions", bundle).stdout.split("\n"):
        parts = line.split()
        if len(parts) < 3:
            continue
        fid, off = parts[0], parts[-2]
        if not fid.isdigit() or not re.fullmatch(r"[0-9a-f]{4,8}", off):
            continue
        name = " ".join(parts[1:-2])
        offsets[fid] = off
        shared[off] = shared.get(off, 0) + 1
        aliases.setdefault(off, set()).add(name)
        ids_at.setdefault(off, set()).add(fid)

    # Bodies Hermes deduplicated across headers that are provably the SAME
    # function under different names, so patching all of them at once is the
    # intent rather than a side effect.
    #
    # The guard's refusal is mechanical - it counts headers per offset - and
    # that is the right default: a body shared with 57 unrelated headers
    # silently no-op'd dozens of API calls and hung the app on its loading
    # screen. But it also blocks genuine aliases, where every sharer is the
    # same predicate.
    #
    # Every entry declares the exact set of names expected at that offset. If
    # the bundle ever disagrees - one extra unrelated header lands on the same
    # body - the patch is refused, so the check cannot rot into a blind
    # allowlist.
    # Keyed by function id, not by body offset: `patch-function` rewrites
    # bodies, and a stub whose length differs from the original shifts every
    # later offset. A hardcoded offset would silently stop matching (or worse,
    # start matching a different function). The id is stable; the offset is
    # resolved fresh each run and the alias set is re-verified against it.
    SHARED_OK = {
        # Keyed by the *hook* name; any of the declared ids may be the one that
        # gets patched, and all of them point at the same body.
        #
        # `useVirtualCurrencyMobileEnabled` and `isVirtualCurrencyEnabled` are
        # one predicate - `{enabled: !isMetaQuest()}` - exported under a hook
        # name and a plain name. It is the semantic gate for orbs: every orb
        # surface reads `.enabled` off it, so disabling it removes the whole
        # feature rather than one screen of it.
        "useVirtualCurrencyMobileEnabled": {
            "useVirtualCurrencyMobileEnabled",
            "isVirtualCurrencyEnabled",
        },
        # The "Use data for quests" settings predicates (71516 / 71528). Same
        # 12-instruction body at 2506814, 37 bytes, and both are named
        # `usePredicate` - so the alias set is exactly that one name.
        "usePredicate": {"usePredicate"},
    }

    done, skipped = 0, 0
    with tempfile.TemporaryDirectory() as td:
        stubs = {}
        for kind, text in (
            ("noop", NOOP_HASM),
            ("true", TRUE_HASM),
            ("promise", PROMISE_HASM),
            ("zero", ZERO_HASM),
            ("null", NULL_HASM),
            ("false", FALSE_HASM),
            ("emptyarray", EMPTY_ARRAY_HASM),
        ):
            path = os.path.join(td, f"{kind}.hasm")
            with open(path, "w", encoding="utf-8") as f:
                f.write(text)
            stubs[kind] = path

        work = [(fn, name, "noop") for fn, name in TARGETS.items()]
        work += [(fn, name, "false") for fn, name in FALSE_TARGETS.items()]
        work += [(fn, name, "promise") for fn, name in PROMISE_TARGETS.items()]
        work += [(fn, name, "zero") for fn, name in ZERO_TARGETS.items()]
        work += [(fn, name, "null") for fn, name in NULL_TARGETS.items()]
        work += [
            (fn, name, "emptyarray")
            for fn, name in EMPTY_ARRAY_TARGETS.items()
        ]
        work += [
            (fn, name, "objfalse")
            for fn, name in OBJECT_FALSE_TARGETS.items()
        ]
        if DISCORD_SLEEPY_MODS:
            SLEEPY_ALL_IDS.update(SLEEPY_TARGETS)
            SLEEPY_ALL_IDS.update(SLEEPY_NULL_TARGETS)
            SLEEPY_ALL_IDS.update(SLEEPY_FALSE_TARGETS)
            SLEEPY_ALL_IDS.update(SLEEPY_TRUE_TARGETS)
            SLEEPY_ALL_IDS.update(SLEEPY_ZERO_TARGETS)
            SLEEPY_ALL_IDS.update(SLEEPY_EMPTY_ARRAY_TARGETS)
            work += [(fn, name, "noop") for fn, name in SLEEPY_TARGETS.items()]
            work += [
                (fn, name, "null") for fn, name in SLEEPY_NULL_TARGETS.items()
            ]
            work += [
                (fn, name, "false")
                for fn, name in SLEEPY_FALSE_TARGETS.items()
            ]
            work += [
                (fn, name, "true") for fn, name in SLEEPY_TRUE_TARGETS.items()
            ]
            work += [
                (fn, name, "zero") for fn, name in SLEEPY_ZERO_TARGETS.items()
            ]
            work += [
                (fn, name, "emptyarray")
                for fn, name in SLEEPY_EMPTY_ARRAY_TARGETS.items()
            ]
        # SLEEPY_JS_ONLY restricts the stub pass to the named components. It
        # exists for builds that must not touch the broad re-mapped tables:
        # the named targets are re-verified by decompiling them before the
        # edit, so a smaller set is a smaller blast radius. Format:
        # `SLEEPY_JS_ONLY=GuildTagChiplet,GuildTagBadge`.
        only = {
            name.strip()
            for name in os.environ.get("SLEEPY_JS_ONLY", "").split(",")
            if name.strip()
        }
        if only:
            work = [item for item in work if item[1] in only]
            print(f"  [INFO] SLEEPY_JS_ONLY: {len(work)} target(s) selected")
        ids_by_kind = {}
        for fn, _name, kind in work:
            ids_by_kind.setdefault(kind, set()).add(fn)

        for fn, name, kind in work:
            off = offsets.get(fn)
            if off and shared.get(off, 1) > 1:
                expected = SHARED_OK.get(name)
                found = aliases.get(off, set())
                if expected is not None and found == expected:
                    print(
                        f"  [OK] {name}: body shared, but every sharer is a "
                        f"declared alias ({', '.join(sorted(found))})"
                    )
                elif (
                    fn in SLEEPY_ALL_IDS
                    and ids_at.get(off, set()) <= ids_by_kind.get(kind, set())
                ):
                    # sleepy's table lists every alias of a component so the
                    # stub applies whichever copy the React Compiler
                    # experiment selects. If every header at this body is one
                    # of those same-kind targets, patching one is the intent.
                    print(
                        f"  [OK] {name}: body shared with "
                        f"{shared[off] - 1} same-kind sleepy target(s)"
                    )
                else:
                    why = (
                        "sharers are not the vetted alias set "
                        f"(expected {', '.join(sorted(expected))}; "
                        f"found {', '.join(sorted(found)) or 'none'})"
                        if expected is not None
                        else "cannot patch safely"
                    )
                    print(
                        f"  [SKIP] {name}: body shared with "
                        f"{shared[off] - 1} other function(s) - {why}"
                    )
                    skipped += 1
                    continue
            dec = run("decompile", "--function", fn, bundle)
            # The decompiler names an anonymous function after its id (`f52476`).
            # That is the normal state for every React Compiler component from
            # 349.5 on: the component is an arrow passed to `memo()`, so the
            # bare identifier never reaches the function table and the name in
            # our table is the *old* one. Accepting the id-derived name keeps a
            # real guard (the id must exist, and must be anonymous) while not
            # rejecting precisely the targets the structural remap resolved.
            # Identity for those is established by the module-path chain that
            # produced the id, not by a name that no longer exists.
            anon = f"function f{fn}("
            if f"function {name}(" not in dec.stdout and anon not in dec.stdout:
                print(f"  [SKIP] {fn} {name}: decompiler did not name it")
                skipped += 1
                continue
            if os.environ.get("PATCH_JS_DEBUG"):
                print(f"  [DBG] {fn} {name} kind={kind} lines={dec.stdout.count(chr(10))}")
            if already_stubbed(dec.stdout):
                continue  # already a no-op
            if kind == "promise":
                dis = run("disasm", "--function", fn, bundle)
                if not CACHE_OPCODE.search(dis.stdout):
                    print(
                        f"  [SKIP] {name}: no inline-cache slot for the "
                        "promise stub (patch-function cannot grow one)"
                    )
                    skipped += 1
                    continue
            # `objfalse` is the one shape that cannot come from the shared
            # table: its operands are read out of this function's own body.
            stub = None
            if kind == "objfalse":
                # Reuse the original body's own object template and registers.
                # `return false` would hand the caller `undefined` and the
                # `.enabled` read would throw, so this has to return a real
                # object - and one with the same shape as the real one.
                dis = run("disasm", "--function", fn, bundle)
                menv = re.search(
                    r"GetParentEnvironment r(\d+), (\d+)", dis.stdout
                )
                mobj = re.search(
                    # `NewObjectWithBuffer` (no `Long`) is the same
                    # instruction with narrower operands, emitted when the
                    # buffer index is small. 349.5 uses it for the orb
                    # gate, so requiring the Long form made this SKIP.
                    r"NewObjectWithBuffer(?:Long)? r(\d+), (\d+), (\d+)",
                    dis.stdout,
                )
                if not menv or not mobj:
                    print(
                        f"  [SKIP] {name}: no object template in the original "
                        "body to build an {enabled:false} stub from"
                    )
                    skipped += 1
                    continue
                stub = os.path.join(td, f"objfalse_{fn}.hasm")
                with open(stub, "w", encoding="utf-8") as f:
                    f.write(
                        OBJECT_FALSE_TEMPLATE.format(
                            # Keep whatever width the original used: the stub
                            # must not be wider than the instruction it
                            # replaces, because patch-function cannot grow the
                            # function's layout.
                            width="Long" if "Long" in mobj.group(0) else "",
                            env=menv.group(1),
                            depth=menv.group(2),
                            obj=mobj.group(1),
                            buf=mobj.group(2),
                            shape=mobj.group(3),
                        )
                    )
            else:
                stub = stubs[kind]
            tmp = os.path.join(td, f"p{fn}.hbc")
            r = run(
                "patch-function",
                "--function",
                fn,
                "--hasm",
                stub,
                "--output",
                tmp,
                bundle,
            )
            if not os.path.exists(tmp):
                print(f"  [FAIL] {name}: {r.stderr.strip()[:110]}")
                fail += 1
                continue
            chk = run("decompile", "--function", fn, tmp)
            if f"function {name}(" not in chk.stdout and anon not in chk.stdout:
                print(f"  [FAIL] {name}: verification failed")
                fail += 1
                continue
            if kind == "promise":
                if "Promise.resolve()" not in chk.stdout:
                    print(f"  [FAIL] {name}: promise stub did not take")
                    fail += 1
                    continue
            elif kind == "false":
                if "return false;" not in chk.stdout:
                    print(f"  [FAIL] {name}: false stub did not take")
                    fail += 1
                    continue
            elif kind == "true":
                if "return true;" not in chk.stdout:
                    print(f"  [FAIL] {name}: true stub did not take")
                    fail += 1
                    continue
            elif kind == "null":
                if "return null;" not in chk.stdout:
                    print(f"  [FAIL] {name}: null stub did not take")
                    fail += 1
                    continue
            elif kind == "emptyarray":
                if "return [];" not in chk.stdout:
                    print(f"  [FAIL] {name}: empty-array stub did not take")
                    fail += 1
                    continue
            elif kind == "zero":
                if "return 0;" not in chk.stdout:
                    print(f"  [FAIL] {name}: zero stub did not take")
                    fail += 1
                    continue
            elif kind == "objfalse":
                if "{ enabled: false }" not in chk.stdout:
                    print(
                        f"  [FAIL] {name}: {{enabled:false}} stub did not take"
                    )
                    fail += 1
                    continue
            elif not already_stubbed(chk.stdout):
                print(f"  [FAIL] {name}: no-op stub did not take")
                fail += 1
                continue
            shutil.copy2(tmp, bundle)
            done += 1
    # hermes-decomp writes a large sidecar bytecode cache next to the bundle;
    # apktool would pack it into the APK (+50 MB). Drop it.
    for stray in (bundle + ".hdcache", bundle + ".hbc"):
        if os.path.exists(stray):
            os.remove(stray)
            print(f"  [OK] removed tooling sidecar {os.path.basename(stray)}")

    if done:
        ok += 1
        print(
            f"  [OK] Hermes no-op'd at bytecode level: {done} function(s)"
            + (
                f", {skipped} id(s) did not match (left alone)"
                if skipped
                else ""
            )
        )
    else:
        print("  [SKIP] JS targets already no-op'd")


def patch_js_feature_removal(base):
    """Remove UI the user asked to be gone, by editing a body rather than stubbing it.

    `patch_js` replaces a whole body with a constant. That cannot express
    "keep this function, but leave one entry out of the array it builds", which
    is what hiding the Wishlist profile tab needs: the tab is not a function
    that can return false, it is one element of the list `useMemo` hands to the
    segmented control.

    Each edit is stored as a **before/after pair of disassembled bodies** under
    ``patches/hasm/``. HASM operands are bundle-specific - buffer indices,
    object shapes and closure function ids are all per-bundle - so a stale
    after-image would not fail, it would write plausible garbage. The guard is
    therefore an exact match: the function's current body must disassemble to
    the stored *before* image before the *after* image is written. Anything
    else (a new bundle, a different decompiler version) is a SKIP with the
    reason printed, never a guess.

    Re-running is safe: a body equal to the after-image is reported as already
    applied.
    """
    global ok, fail
    tool = find_tool("hermes-decomp")
    bundle = os.path.join(base, "assets/index.android.bundle")
    if tool is None or not os.path.exists(bundle):
        print("  [FAIL] hermes-decomp or the JS bundle is missing")
        fail += 1
        return
    hasm_dir = os.path.join(os.path.dirname(os.path.abspath(__file__)), "hasm")

    def run(*args):
        return subprocess.run(
            [tool, *args], capture_output=True, text=True, timeout=900
        )

    # Both tab-list edits below target the REACT-COMPILER-DISABLED branch.
    #
    # 349.5 ships every component twice:
    #     JmpTrue L554, r1                       ; isReactCompilerEnabled()
    #     CreateClosureLongIndex r1, r5, <B>     ; false -> B   <- the live one
    #     Jmp L561
    #     L554: CreateClosureLongIndex r1, r5, <A>  ; true -> A
    # and the experiment defaults to false, so B is what actually runs. Patching
    # A is dead code that round-trips, verifies and does nothing - which is
    # exactly how the Wishlist tab survived the first attempt.
    EDITS = [
        # YOU_SCREEN tab list, `modules/user_profile/native/YouScreenUserProfileContent.tsx`.
        #
        # 115638 is a closure of 19029 (354.1), the `isReactCompilerEnabled() == false`
        # variant. It builds `items` and pushes Main unconditionally, Board
        # under env[17], Activity under env[18], and **Wishlist with no guard
        # at all** - every account has a wishlist tab, empty or not.
        #
        # The previous revision of this edit flipped the Board guard
        # (`JmpFalseLong L300, r2` -> `r0`), which removed the wrong tab.
        #
        # The wishlist push is `0235 Call2 r2, r3, r1, r2` (r1 = items, r2 =
        # the built tab, r3 = items.push) and is immediately followed by
        # `023a Ret r1`. `Call2` with four register operands and `JmpLong` are
        # both 5 bytes, so replacing it with `JmpLong L586` (586 = 0x23a, the
        # `Ret`) deletes the push with **zero** shift: every L<n> operand and
        # every instruction offset in the body is untouched. The element
        # construction above it still runs and is discarded.
        (
            "115638",
            "You screen profile tabs: build Main/Activity only (no Board, no Wishlist)",
            "profile_tabs",
        ),
        # OTHER PEOPLE'S profiles, `modules/user_profile/native/UserProfileContent.tsx`.
        #
        # 107579 is a closure of 15046 (354.1), the `isReactCompilerEnabled() == false`
        # variant of the same component. Its tab list is built the same way
        # (Main / Board / Activity / Wishlist) but here the Wishlist push
        # *is* guarded:
        #
        #     01f7  LoadFromEnvironment r1, r5, 24   ; the "show wishlist" flag
        #     01fb  JmpFalse L622, r1
        #           ... NewObjectWithBufferLong r3, 19560, 837508 (id: "wishlist")
        #           ... r2.push(r3)
        #     L622: 026e Ret r2
        #
        # `r0` is `LoadConstUndefined` at 001c and is never written again
        # anywhere before the guard (verified by scanning every write to every
        # register in the body), so testing `r0` makes the branch always fire
        # and the Wishlist tab is never appended. Same opcode, same label,
        # same register width - byte-neutral.
        (
            "107579",
            "other users' profile tabs: build Main/Activity only (no Board, no Wishlist)",
            "profile_tabs_other",
        ),
        # modules/messages/native/renderer/MarkupParsers.tsx (fn 8685).
        #
        # The message-markup AST cache is built as
        #     { max: Infinity, maxAge: 15 * MINUTE, updateAgeOnGet: true }
        # `max: Infinity` makes lru-cache's `trim()` early-return, so nothing
        # caps the entry count - and `updateAgeOnGet` refreshes the clock on
        # every read, so frequently-read content never expires at all. These
        # are on the message-render path, so it grows for as long as the app
        # runs. GC pressure of exactly the shape the ANR shows.
        #
        # `max` is slot 0 of a serialized object buffer, so it cannot be
        # swapped as an operand. The clamp goes after the construction instead,
        # overwriting the slot with Discord's own scale (2000, the bound the
        # neighbouring message-preview cache uses). The function has NO jumps
        # at all, so the insertion cannot invalidate an `L<n>` target.
        (
            "8685",
            "markup cache: bound the entry count (max: Infinity)",
            "markup_cache_bound",
        ),
        (
            "64806",
            "useProfileTabIndices: wishlistTabIndex is always -1",
            "wishlist_index",
        ),
        # `floating_nav_quests` is retired: 354.1's FloatingNav no longer
        # builds a Quests button at all (no `getIsEligibleForQuests` or
        # `QuestsIcon` reference in its body), so there is nothing to remove.
        (
            "17970",
            "Settings: CollectiblesShop route gets the (false) usePredicate",
            "shop_setting_predicate",
        ),
        # The two `spotify_recent_activity` edits are retired for 354.1: the
        # filter (module `modules/user_profile/hooks/useUserProfileActivity.tsx`,
        # closure 129392) now handles listened sessions through a different
        # shape, and the old byte-neutral condition no longer exists. The
        # network blocklist still stops Spotify calls, and `SpotifyTrack` is
        # stubbed, so only a friend's already-cached activity row can remain.
        # Re-derive the filter against 129392 before re-enabling these edits.
        # --- Billing / Nitro rows. Their backends are already dead in this
        # build (the storefront, collectibles and subscription endpoints are
        # 204'd), so each row navigates to a screen that can no longer do
        # anything.
        #
        # These three have NO `usePredicate`, so unlike the Quest row they
        # cannot be hidden by stubbing a closure - the route object itself gets
        # one, the same edit that removed the CollectiblesShop row.
        #
        # ONLY these three. The same edit applied to all nine premium/billing
        # defs at once corrupted the JS heap and the app died in ~130 s with a
        # garbage fault in libhermesvm, plus "something isn't a function" on the
        # Settings screen. The failure is in one of 14524 / 14527 / 15418, which
        # are therefore NOT edited here. Each of these three was then applied
        # and run on the device *individually* before being added:
        #   14522 alone 200 s clean, 14529 with it clean, 14518 with both clean.
        # The remaining rows those defs own are either already covered by the
        # predicate stubs below or only appear with an active subscription.
        # 354.1 factory ids: PremiumSetting.tsx, PremiumManagePlanSetting.tsx,
        # and PremiumGuildBoostingSetting.tsx.
        ("17026", "Settings: Nitro / Manage Nitro row", "premium_setting"),
        ("17032", "Settings: Manage Plan row", "manage_plan"),
        ("17034", "Settings: Manage Subscriptions row", "manage_subs"),
        ("17039", "Settings: Server Boost row", "guild_boosting"),
        # The guild-tag upsell is returned as `{creatableGuilds,
        # isUpsellVisible}`. `r0` is the constant zero in this body and is not
        # written again, so putting slot 1 from it keeps the guild list while
        # forcing `isUpsellVisible` false. Byte-neutral.
        ("64286", "Profile: guild-tag upsell hidden", "guild_tag_upsell"),
        # --- Billing / Nitro / boost / gifting settings rows. Their backends
        # are already dead in this build (the storefront, collectibles and
        # subscription endpoints are 204'd), so every one of these rows
        # navigates to a screen that can no longer do anything.
        #
        # Same lever as the CollectiblesShop row above: `createRoute` /
        # `createPressable` copy the config straight through, `SettingHookHarness`
        # hides any entry where `false === cfg.usePredicate()`, and four of these
        # defs already carry a `usePredicate` while five carry none. Appending
        # `DefineOwnById ... "usePredicate"` handles both cases with one shape -
        # it overwrites the existing slot where there is one (the ordinary
        # compiled form of a property assignment) and adds the slot where there
        # is not. All nine point at 62294, the Quest predicate now stubbed to
        # `return false`, so there is exactly one "always false" closure in the
        # bundle rather than nine.

    ]

    def _norm(lines):
        """Instruction text only, offsets and labels stripped.

        The offset column is recomputed by the assembler, and labels move with
        the instructions they name, so neither carries information about
        whether a body is the one we meant to write.
        """
        out = []
        for l in lines:
            if not l.strip() or re.match(r"^L\d+:$", l.strip()):
                continue
            out.append(" ".join(l.split()[1:]).strip())
        return out


    def bad_jumps(hasm_text):
        """Jump targets in `hasm_text` that are not instruction boundaries.

        THIS IS THE CHECK THAT MATTERS, and it is not a style rule.

        Label names in HASM are `L<decimal offset>`, and the assembler resolves
        a jump operand *numerically*: `JmpFalse L855, r10` becomes "jump to byte
        855", not "jump to wherever the line `L855:` happens to sit". While a
        body keeps its length that is harmless, because every label's name still
        equals its offset. The moment an edit changes the length, every label
        after the change point is stale - so a jump can land in the middle of a
        4-byte instruction.

        That is not a theoretical failure. `floating_nav_quests` originally
        dropped one byte by turning `JmpFalse` into a shorter `Jmp`, which moved
        `NewArray r13, 4` from 855 to 854; the jump still said 855, landed one
        byte into the instruction, and the app segfaulted in libhermesvm within
        20 seconds, every launch. `bin-diff` did not flag it and re-assembling
        the emitted body reproduced it, so nothing else in the pipeline could
        have caught it.

        The fix for both affected edits was to make them byte-neutral - change
        an operand, not the instruction count - which keeps every label honest.
        This check enforces the consequence rather than the rule, so a future
        edit that shifts bytes is allowed as long as no jump actually breaks.
        """
        starts = set()
        insns = []
        for l in hasm_text.split("\n"):
            m = re.match(r"^\s*([0-9a-f]+)\s+(\S.*)$", l)
            if m:
                starts.add(int(m.group(1), 16))
                insns.append((int(m.group(1), 16), m.group(2).strip()))
        bad = []
        for off, body in insns:
            m = re.match(r"Jmp\w*\s+L(\d+)", body)
            if m and int(m.group(1)) not in starts:
                bad.append(f"0x{off:x} {body}")
        return bad

    def emit(fn, src):
        r = run("emit-hasm", "--function", fn, src)
        return _norm(r.stdout.split("\n")), r.stdout

    def read(name):
        with open(os.path.join(hasm_dir, name), encoding="utf-8") as f:
            return _norm(f.read().split("\n")), f

    done = 0
    for fn, what, stem in EDITS:
        apath = os.path.join(hasm_dir, stem + ".after.hasm")
        with open(apath, encoding="utf-8") as f:
            raw_after = f.read().split("\n")
        before, after = read(stem + ".before.hasm")[0], _norm(raw_after)
        cur, _ = emit(fn, bundle)
        # "Already applied" must allow for the assembler's byte-preserving
        # filler, because the body on disk carries it and the stored
        # after-image does not. Comparing them raw made every re-run of an
        # applied edit fall through to the drift check and report a false SKIP.
        if [i for i in cur if i != "AsyncBreakCheck"] == after:
            print(f"  [OK] {what} (already applied)")
            continue
        if cur != before:
            print(
                f"  [SKIP] {what}: fn {fn} does not match the stored "
                f"before-image ({len(cur)} instructions vs {len(before)}) - "
                "the bundle drifted; re-derive the edit, do not force it"
            )
            continue
        tmp = bundle + ".edit.hbc"
        r = run(
            "patch-function",
            "--function",
            fn,
            "--hasm",
            apath,
            "--output",
            tmp,
            bundle,
        )
        if not os.path.exists(tmp):
            print(f"  [FAIL] {what}: {r.stderr.strip()[:110]}")
            fail += 1
            continue
        # The after-image is itself the assertion: re-emitting from the
        # patched bundle and comparing proves the assembler produced the body
        # that was written and nothing else.
        #
        # `AsyncBreakCheck` is the one permitted difference. When an edit makes
        # a body shorter the assembler must still emit exactly as many bytes,
        # or every later function's offset moves, so it fills the gap with
        # `AsyncBreakCheck` - a load of the "should we interrupt" flag and a
        # branch, emitted routinely by hermesc at statement boundaries. It is
        # filler, not code. Everything else must match line for line, and the
        # filler is required to *be* AsyncBreakCheck rather than absorbed by a
        # loose comparison.
        got, got_raw = emit(fn, tmp)
        got_unpadded = [i for i in got if i != "AsyncBreakCheck"]
        pad = len(got) - len(got_unpadded)
        if got_unpadded != after:
            diff = next(
                (
                    f"line {i}: {a!r} != {b!r}"
                    for i, (a, b) in enumerate(zip(got_unpadded, after))
                    if a != b
                ),
                f"length {len(got_unpadded)} vs {len(after)}",
            )
            print(f"  [FAIL] {what}: round-trip mismatch ({diff})")
            os.remove(tmp)
            fail += 1
            continue
        # The assembled body must not contain a jump into the middle of an
        # instruction. See bad_jumps() - this is the check that would have
        # caught the floating_nav_quests crash, and it is asserted against the
        # body that is about to be written, not against the source.
        broken = bad_jumps(got_raw)
        if broken:
            print(
                f"  [FAIL] {what}: {len(broken)} jump(s) land mid-instruction "
                f"in the assembled body ({'; '.join(broken[:3])}). The edit "
                "shifted byte offsets and the L<n> operands now name stale "
                "positions - make the edit byte-neutral (change an operand, "
                "not the instruction count) or re-target the jumps."
            )
            os.remove(tmp)
            fail += 1
            continue
        shutil.copy2(tmp, bundle)
        os.remove(tmp)
        done += 1
        print(f"  [OK] {what}" + (f" (+{pad} filler)" if pad else ""))

    for stray in (bundle + ".hdcache", bundle + ".edit.hbc"):
        if os.path.exists(stray):
            os.remove(stray)

    if done:
        ok += 1


# --- Extra UI/behaviour patches, ported from the Reseam patch set (347.12)
# and the Valenced plugin collection. Every target is located by
# (name, string literals, parameter count) rather than by a hardcoded id, so a
# new bundle does not silently point a stub at the wrong function.
DISCORD_HIDE_EXTRA_PROMOTIONS = opt_bool("DISCORD_HIDE_EXTRA_PROMOTIONS", True)
DISCORD_SLEEPY_MODS = opt_bool("DISCORD_SLEEPY_MODS", True)
DISCORD_QUIET_SUPER_REACTIONS = opt_bool("DISCORD_QUIET_SUPER_REACTIONS", True)
DISCORD_HIDE_LIST_DIVIDERS = opt_bool("DISCORD_HIDE_LIST_DIVIDERS", False)
DISCORD_HIDE_TYPING_INDICATOR = opt_bool("DISCORD_HIDE_TYPING_INDICATOR", False)
DISCORD_DISABLE_CALL_IDLE = opt_bool("DISCORD_DISABLE_CALL_IDLE", False)
DISCORD_STATIC_STICKERS = opt_bool("DISCORD_STATIC_STICKERS", False)
DISCORD_BETTER_STREAM_QUALITY = opt_bool("DISCORD_BETTER_STREAM_QUALITY", False)
DISCORD_BETTER_VIDEO_QUALITY = opt_bool("DISCORD_BETTER_VIDEO_QUALITY", False)
DISCORD_SKIP_MASKED_LINK_WARNINGS = opt_bool(
    "DISCORD_SKIP_MASKED_LINK_WARNINGS", False
)
DISCORD_SHOW_BLOCKED_MESSAGES = opt_bool("DISCORD_SHOW_BLOCKED_MESSAGES", False)


def patch_js_extra(base):
    """Apply the optional UI/behaviour stubs to the Hermes bundle.

    Each entry is a whole-function stub. The matcher is the same three-part
    identity Reseam uses: function-table name, distinctive string literals in
    the body, and parameter count. That is enough to survive a version bump
    without a hardcoded id, and it refuses ambiguous matches instead of
    guessing.

    Nothing here is a security boundary: the network blocklist and the core
    telemetry stubs above are. These are interface options whose value is
    letting the user remove what Discord keeps re-adding.
    """
    global ok, fail
    tool = find_tool("hermes-decomp")
    bundle = os.path.join(base, "assets/index.android.bundle")
    if tool is None or not os.path.exists(bundle):
        print("  [FAIL] hermes-decomp or the JS bundle is missing")
        fail += 1
        return

    def run(*args):
        global fail
        result = subprocess.run(
            [tool, *args], capture_output=True, text=True, timeout=900
        )
        if result.returncode != 0:
            print(
                "  [FAIL] hermes-decomp "
                f"{' '.join(args[:2])} failed: {result.stderr.strip()[:100]}"
            )
            fail += 1
        return result

    TRUE_HASM = "0000  LoadConstTrue r0\n0001  Ret r0\n"
    NOOP_HASM = "0000  LoadConstUndefined r0\n0001  Ret r0\n"
    FALSE_HASM = "0000  LoadConstFalse r0\n0001  Ret r0\n"
    NULL_HASM = "0000  LoadConstNull r0\n0001  Ret r0\n"

    # (option, function name, strings, param count, stub kind, label)
    work = []
    if DISCORD_HIDE_EXTRA_PROMOTIONS:
        work += [
            (
                "PremiumFeatureUpsellPill",
                ["native.PremiumFeatureUpsell", "featureName", "ShinyButton"],
                1,
                "null",
                "Hide small Nitro upsell pills",
            ),
            # ContactSyncUpsellCTA is deliberately not stubbed. Nulling the
            # contact-sync prompt also removed the Add Friends entry point on
            # the Friends screen in the fallback client.
            (
                "GroupDMNitroUpsellBanner",
                ["GroupDMNitroAcquisitionStrategy", "onFloatingListInsetChange"],
                1,
                "null",
                "Hide the group-chat Nitro banner",
            ),
            (
                "PremiumExpressionPickerSearchUpsell",
                ["ctaText", "PressableOpacity", "upsell"],
                1,
                "null",
                "Hide emoji/sticker search promotions",
            ),
            (
                "ActivityCardsItem",
                ["FlashList", "cards", "animatedStyles"],
                1,
                "null",
                "Hide activity cards in the Appearance preview",
            ),
            (
                "showNitroLockedToast",
                ["getNitroLockedMessage", "presentError"],
                1,
                "noop",
                "Hide the Nitro-locked toast",
            ),
            (
                "GuildProfileCreateTagUpsell",
                ["useGuildTagCreationUpsell", "GuildProfileCreateTagUpsell"],
                1,
                "null",
                "Hide the guild-profile tag upsell",
            ),
            (
                "UserProfilePremiumTryItOutSection",
                ["UserProfilePremiumTryItOutSection", "onPreviewPremium"],
                1,
                "null",
                "Hide the premium try-it-out section",
            ),
            (
                "UserProfilePremiumTryItOutUpsell",
                ["UserProfilePremiumTryItOutUpsell", "isVisible"],
                1,
                "null",
                "Hide the premium try-it-out upsell",
            ),
            (
                "PremiumTryItOutModal",
                ["PremiumUpsellTypes", "PremiumTryItOutModal"],
                1,
                "null",
                "Hide the premium try-it-out modal",
            ),
            (
                "openPremiumTryItOutModal",
                ["TrackUserProfileEditActions", "openPremiumTryItOutModal"],
                1,
                "noop",
                "Do not open the premium try-it-out modal",
            ),
            (
                "ReferralProgramEntryPointActionSheet",
                ["ReferralProgramEntryPointActionSheet", "ContentDismissActionType"],
                1,
                "null",
                "Hide the referral-program action sheet",
            ),
            (
                "OrbsArcadeQuestHomeSection",
                ["ORBS_ARCADE_GAME_TILE_MAX_WIDTH", "OrbsArcadeQuestHomeSection"],
                1,
                "null",
                "Hide the Orbs Arcade quest-home section",
            ),
            (
                "HexagonCampaignQuestHomeHeader",
                ["HEXAGON_CAMPAIGN_AD_CONTENT_ID", "HexagonCampaignQuestHomeHeader"],
                0,
                "null",
                "Hide the sponsored Hexagon campaign header",
            ),
        ]
    if DISCORD_QUIET_SUPER_REACTIONS:
        work.append(
            (
                "SuperReactionLocalImageAnimation",
                ["useSuperReactionAnimationSourceFromLocalImage", "animationSource"],
                1,
                "null",
                "Stop Super Reaction decorations from looping",
            )
        )
    if DISCORD_STATIC_STICKERS:
        work.append(
            (
                "shouldAnimateSticker",
                ["ANIMATE_ON_INTERACTION", "NEVER_ANIMATE"],
                2,
                "false",
                "Use static sticker previews",
            )
        )
    if DISCORD_BETTER_STREAM_QUALITY:
        work.append(
            (
                "canStreamQuality",
                ["STREAM_HIGH_QUALITY", "STREAM_MID_QUALITY", "canUserUse"],
                2,
                "true",
                "Allow the higher stream quality tiers",
            )
        )
    if DISCORD_BETTER_VIDEO_QUALITY:
        work.append(
            (
                "canUseHighVideoUploadQuality",
                ["INCREASED_VIDEO_UPLOAD_QUALITY", "canUserUse"],
                1,
                "true",
                "Allow high-quality video uploads",
            )
        )
    if DISCORD_DISABLE_CALL_IDLE:
        work.append(
            (
                "disconnect",
                [
                    "countVoiceStatesForChannel",
                    "sendBotMessage",
                    "selectVoiceChannel",
                ],
                0,
                "noop",
                "Stop empty DM calls from timing out",
            )
        )
    if DISCORD_HIDE_TYPING_INDICATOR:
        work += [
            (
                "handleTypingStartLocal",
                ["FAKE_PLACEHOLDER_PRIVATE_CHANNEL_ID", "prevSend"],
                1,
                "false",
                "Do not record your typing locally",
            ),
            (
                "",
                ["TYPING", "HTTP", "timeout"],
                0,
                "noop",
                "Do not send outgoing typing events",
            ),
        ]
    if DISCORD_SHOW_BLOCKED_MESSAGES:
        work.append(
            (
                "isBlockedForMessage",
                ["interactionMetadata", "interaction_metadata", "BLOCKED"],
                1,
                "false",
                "Show messages from blocked users",
            )
        )
    if DISCORD_SKIP_MASKED_LINK_WARNINGS:
        work.append(
            (
                "isLinkTrusted",
                ["getRecipientId", "isFriend", "DM"],
                2,
                "true",
                "Skip the masked-link destination warning",
            )
        )
    if DISCORD_HIDE_LIST_DIVIDERS:
        work.append(
            (
                "TableRowDivider",
                [],
                1,
                "null",
                "Hide the lines between settings/list rows",
            )
        )
    if not work:
        print("  [SKIP] no extra JS patches enabled")
        return

    # Function table, and body sharing map. Identical bodies are deduplicated
    # by Hermes, so a stub is only written when the body is unique.
    by_name, offsets, shared = {}, {}, {}
    for line in run("dump", "--kind", "functions", bundle).stdout.split("\n"):
        parts = line.split()
        if len(parts) < 3:
            continue
        fid, off = parts[0], parts[-2]
        if not fid.isdigit() or not re.fullmatch(r"[0-9a-f]{4,8}", off):
            continue
        name = " ".join(parts[1:-2])
        by_name.setdefault(name, []).append(fid)
        offsets[fid] = off
        shared[off] = shared.get(off, 0) + 1

    sig_re = re.compile(r"function\s+[^\s(]*\(([^)]*)\)")
    arg_re = re.compile(r"arg\d+")

    def param_count(src):
        m = sig_re.search(src)
        if not m or not m.group(1).strip():
            return 0
        return len(arg_re.findall(m.group(1)))

    def is_stub(src):
        if not src.strip() or "{" not in src or "}" not in src:
            return False
        body = src.split("{", 1)[-1].rsplit("}", 1)[0]
        allowed = {
            "debugger;",
            "return null;",
            "return false;",
            "return true;",
            "return 0;",
        }
        return all(
            not line.strip() or line.strip() in allowed
            for line in body.split("\n")
        )

    def candidates(name, strings):
        ids = list(by_name.get(name, []))
        if not ids and strings:
            sets = [
                set(re.findall(r"Function (\d+) \(", run("xref", "--query", s, bundle).stdout))
                for s in strings
            ]
            ids = sorted(set.intersection(*sets)) if sets else []
        return list(dict.fromkeys(ids))

    # A string-only target can xref to thousands of functions. Decompiling
    # every one to read its arity is minutes of work for an optional RN UI
    # stub, and a broad candidate set is not an identity. Past this limit the
    # target is reported as a skip rather than guessed at.
    MAX_CANDIDATES = 200

    def resolve(name, strings, params):
        ids = candidates(name, strings)
        if len(ids) > MAX_CANDIDATES:
            print(
                f"  [SKIP] {name or strings[0]}: {len(ids)} candidates "
                f"(limit {MAX_CANDIDATES})"
            )
            return None
        by_params = []
        for fid in ids:
            dec = run("decompile", "--function", fid, bundle).stdout
            if dec and param_count(dec) == params:
                by_params.append((fid, dec))
        if len(by_params) == 1:
            # A unique name plus the expected arity is identity enough. The
            # string check is a disambiguator, not a requirement: some
            # components reference their marker strings through closures, so
            # they never appear in the function's own decompilation.
            return by_params[0][0]
        hits = [fid for fid, dec in by_params if all(s in dec for s in strings)]
        if len(hits) == 1:
            return hits[0]
        if len(hits) > 1 or len(by_params) > 1:
            return None
        return ""

    stubs = {}
    with tempfile.TemporaryDirectory() as td:
        for kind, text in (
            ("true", TRUE_HASM),
            ("false", FALSE_HASM),
            ("null", NULL_HASM),
            ("noop", NOOP_HASM),
        ):
            p = os.path.join(td, kind + ".hasm")
            with open(p, "w", encoding="utf-8") as f:
                f.write(text)
            stubs[kind] = p

        applied = 0
        for name, strings, params, kind, label in work:
            fid = resolve(name, strings, params)
            if fid == "":
                print(f"  [SKIP] {label}: matcher not found")
                continue
            if fid is None:
                print(f"  [SKIP] {label}: matcher is ambiguous")
                continue
            if is_stub(run("decompile", "--function", fid, bundle).stdout):
                print(f"  [OK] {label} (already applied)")
                continue
            off = offsets.get(fid)
            if off and shared.get(off, 1) > 1:
                print(
                    f"  [FAIL] {label}: body shared with "
                    f"{shared[off] - 1} other function(s)"
                )
                fail += 1
                continue
            tmp = os.path.join(td, "p" + fid + ".hbc")
            r = run(
                "patch-function",
                "--function",
                fid,
                "--hasm",
                stubs[kind],
                "--output",
                tmp,
                bundle,
            )
            if not os.path.exists(tmp):
                print(f"  [FAIL] {label}: {r.stderr.strip()[:110]}")
                fail += 1
                continue
            chk = run("decompile", "--function", fid, tmp).stdout
            if kind == "noop":
                # `LoadConstUndefined; Ret` decompiles to an empty body (or a
                # bare `debugger;`). Either is the intended no-op shape.
                body = chk.split("{", 1)[-1].rsplit("}", 1)[0]
                took = all(
                    line.strip() in ("", "debugger;")
                    for line in body.split("\n")
                )
            else:
                took = {
                    "null": "return null;",
                    "false": "return false;",
                    "true": "return true;",
                }[kind] in chk
            if not took:
                print(f"  [FAIL] {label}: stub did not take")
                fail += 1
                os.remove(tmp)
                continue
            shutil.copy2(tmp, bundle)
            applied += 1
            print(f"  [OK] {label}")
        if applied:
            ok += 1
    for stray in (bundle + ".hdcache", bundle + ".hbc"):
        if os.path.exists(stray):
            os.remove(stray)


def patch_interceptor_registration(base):
    """Move Discord's RN interceptors from the NETWORK list to the APPLICATION list.

    `requestStatsInterceptor` (blocklist) answers a matched request
    with a synthetic HTTP 204 without calling `chain.proceed()`. OkHttp permits
    that for application interceptors only: for a network interceptor that does
    not call proceed() exactly once it throws

        IllegalStateException: network interceptor ... must call proceed()
        exactly once

    on the OkHttp Dispatcher thread, which is a FATAL EXCEPTION and kills the
    process. React Networking adds the interceptor to
    `OkHttpClient$Builder->d` (networkInterceptors); `c` is the application list
    (the Builder constructor allocates `c` first, and okhttp3's source declares
    `interceptors` before `networkInterceptors`). Both React Networking
    registration sites are moved.
    """
    global ok, fail
    # 358.2: the stats interceptor is `ke/e`; the OkHttpClient.Builder is
    # `j90/e0`. Its `a(Lj90/z;)V` adds to the application list `c`, and its
    # `b(Lj90/z;)V` adds to the network list `d`. Two clients still call `b`,
    # where a synthetic 204 without proceed() is fatal. Rewrite only the `b`
    # call that receives a freshly built `ke/e`, by register.
    interceptor = "Lke/e;"
    builder = "Lj90/e0;"
    ctor = re.compile(r"new-instance ([vp]\d+), Lke/e;")
    patched = 0
    already = 0
    for d in smali_dirs(base):
        root = os.path.join(base, d)
        if not os.path.isdir(root):
            continue
        for dirpath, _, files in os.walk(root):
            for name in files:
                if not name.endswith(".smali"):
                    continue
                p = os.path.join(dirpath, name)
                try:
                    s = rd(p)
                except (OSError, UnicodeDecodeError):
                    continue
                if interceptor not in s or builder not in s:
                    continue
                letters = []
                for m in ctor.finditer(s):
                    reg = re.escape(m.group(1))
                    add = re.search(
                        rf"invoke-virtual \{{[^}}]*\b{reg}\b[^}}]*\}}, "
                        rf"Lj90/e0;->([ab])\(Lj90/z;\)V",
                        s[m.end(): m.end() + 800],
                    )
                    if add is None:
                        continue
                    if add.group(1) == "a":
                        already += 1
                        continue
                    letters.append(m.end() + add.start(1))
                if not letters:
                    continue
                chars = list(s)
                for at in letters:
                    chars[at] = "a"
                wr(p, "".join(chars))
                patched += len(letters)
                print(
                    "  [OK] interceptor registration moved to the "
                    f"application list ({name})"
                )
    if patched:
        ok += 1
    elif already:
        ok += 1
        print(
            "  [OK] interceptor already registered on the application list "
            f"({already} client(s))"
        )
    else:
        print(
            "  [SKIP] no registration of the stats interceptor found "
            "(shape changed?)"
        )












def patch_external_browser(base):
    """Open every link in the system browser instead of in-app. ON by default.

    See EXTERNAL_BROWSER above for the why. The mechanics:

    Discord's whole link surface is one React Native module,
    `com/discord/browser_manager/BrowserManagerModule`, plus the singleton it
    delegates to. The JS side (`modules/links/native/BrowserManager.tsx`) reads
    three constants from it once, keeps them in a store, and then
    `browserManagerOpenUrl` branches on `selectedBrowser`:

        WebBrowserType = { SAFARI: 0, IN_APP: 1, CHROME: 2 }

        IN_APP -> NativeBrowserManager.openInAppURL(url)
                     -> BrowserManager.tryOpenUrlWithCustomTabs(...)
                     -> Chrome Custom Tabs, rendered inside Discord's task
        CHROME -> NativeBrowserManager.openInChromeURL(url)
                     -> BrowserManager.tryOpenUrlExternally(...)
                     -> ACTION_VIEW, i.e. the real system browser

    So there are two independent edits here, and they are deliberately
    redundant:

    1. `getTypedExportedConstants()` is the source of that store. Stock it
       reads a cached `SELECTED_BROWSER` and falls back to IN_APP (1) when
       Chrome Custom Tabs are available. Both halves are changed: the cache key
       is renamed to one nothing ever writes, and the fallback becomes CHROME
       (2). The app therefore believes the user picked Chrome, which also keeps
       its own settings UI self-consistent.

    2. `openInAppURL` is re-pointed at `tryOpenUrlExternally`. This is what
       makes the change a guarantee rather than a default: the two methods have
       **identical descriptors**
       (Landroid/content/Context;Ljava/lang/String;Lkotlin/jvm/functions/Function1;)V,
       so the edit is a method-name swap in one `invoke-virtual` with no
       register or signature change at all. Anything that still selects IN_APP
       - a stale store, a future caller, a deep link that passes an explicit
       selectedBrowser - lands in the system browser anyway.

    Deliberately NOT changed: `openTrackedCustomTab`. It is called from exactly
    one place, `modules/vibegrations/native/VibegrationsDesignFeedbackOverlay.tsx`
    (via f138378 <- 96218 <- 46230 <- 8101 <- 16594), and its callback is
    `Function1<Boolean, Unit>` where `tryOpenUrlExternally` wants
    `Function1<Unit, Unit>` - the generics erase, so the swap compiles and then
    throws ClassCastException on the callback's Boolean cast. One survey
    overlay is not worth that.

    `openPlayStoreInline` is left alone: it is a Play Store deep link, not a
    web link, and forcing it external is what `tryOpenUrlExternally` would do
    anyway.
    """
    global ok, fail
    rel = "com/discord/browser_manager/BrowserManagerModule.smali"
    p = sfile(base, rel)
    if not os.path.exists(p):
        print(f"  [FAIL] {rel} missing")
        fail += 1
        return
    s = rd(p)

    def body_of(text, marker):
        a = text.index(marker)
        e = text.index(".end method", a) + len(".end method")
        return a, e, text[a:e]

    # --- 1. getTypedExportedConstants: always report CHROME ---------------- #
    marker = ".method public getTypedExportedConstants()Ljava/util/Map;"
    if marker not in s:
        print("  [FAIL] getTypedExportedConstants not found (shape changed?)")
        fail += 1
        return
    a, e, body = body_of(s, marker)
    if "SELECTED_BROWSER_IGNORED" in body:
        print("  [OK] browser default already forced to CHROME")
    else:
        reads = re.findall(r'const-string (v\d+), "SELECTED_BROWSER"', body)
        if len(reads) != 1:
            print(
                f"  [FAIL] SELECTED_BROWSER cache read found {len(reads)} "
                "times (expected 1)"
            )
            fail += 1
            return
        fallbacks = re.findall(r"const/4 (v\d+), 0x1", body)
        if len(fallbacks) != 1:
            print(
                f"  [FAIL] IN_APP fallback constant found {len(fallbacks)} "
                "times (expected 1)"
            )
            fail += 1
            return
        body = body.replace(
            f'const-string {reads[0]}, "SELECTED_BROWSER"',
            f'const-string {reads[0]}, "SELECTED_BROWSER_IGNORED"',
        ).replace(f"const/4 {fallbacks[0]}, 0x1", f"const/4 {fallbacks[0]}, 0x2")
        s = s[:a] + body + s[e:]
        print(
            "  [OK] BrowserManager selectedBrowser -> CHROME "
            "(cache read bypassed, IN_APP fallback removed)"
        )

    # --- 2. openInAppURL: hard-redirect to the external browser ------------ #
    marker2 = (
        ".method public openInAppURL(Ljava/lang/String;"
        "Lcom/facebook/react/bridge/Promise;)V"
    )
    if marker2 not in s:
        print("  [FAIL] openInAppURL not found (shape changed?)")
        fail += 1
        return
    a, e, body = body_of(s, marker2)
    if "Patch: delegate to openInChromeURL" in body:
        print("  [OK] openInAppURL already redirected to the external browser")
    else:
        # openInAppURL and openInChromeURL have identical descriptors, so the
        # simplest guarantee is to make the former call the latter. The
        # Custom Tabs delegate moved from `t6/a.c` to `l9/a.c` in 356.7; a
        # body replacement survives that rename and the try/catch reshuffle.
        new_body = (
            ".method public openInAppURL(Ljava/lang/String;"
            "Lcom/facebook/react/bridge/Promise;)V\n"
            "    .locals 0\n\n"
            "    # Patch: delegate to openInChromeURL - opens the system browser.\n"
            "    invoke-virtual {p0, p1, p2}, "
            "Lcom/discord/browser_manager/BrowserManagerModule;"
            "->openInChromeURL(Ljava/lang/String;"
            "Lcom/facebook/react/bridge/Promise;)V\n\n"
            "    return-void\n"
            ".end method"
        )
        s = s[:a] + new_body + s[e:]
        print(
            "  [OK] openInAppURL -> external browser "
            "(in-app path unreachable)"
        )

    wr(p, s)
    ok += 1


def patch_crash_reporting_clinit(base):
    """Stop loading seven exception classes at startup for a disabled feature.

    `CrashReporting.<clinit>` runs the first time anything touches the class -
    which `MainApplication.performInitialization` does early, to call
    `CrashReporting.init(...)`. Discord's own TTI instrumentation times that
    window and prints it as `CrashReporting.init()`; on the reported run it was
    **28 ms**.

    Almost none of that is the call. `CrashReporting.init` already short-circuits
    on `isDisabled()`, which this patch set forces true. The cost is the static
    initializer, which existed to build one list:

        7 x  const-class Ljava/net/UnknownHostException; ... (and 6 more)
             Reflection.getOrCreateKotlinClass(...)      <- 7 class loads
             new-array v7, 7, [Lkotlin/reflect/KClass;
             ... 7 aput-object ...
             CollectionsKt.listOf(array)
             -> ignoreNetworkExceptionList

    Each `const-class` makes ART resolve and load that class, and each
    `getOrCreateKotlinClass` drags in the Kotlin reflection stack. All of it
    feeds `isIgnorableNetworkException`, which decides whether a network
    exception is worth *reporting* to Sentry - and Sentry is removed from this
    build at every layer.

    The rewrite keeps the field non-null (there is one reader, and it calls
    `.contains` on it) by building the same list from a zero-length array.
    `INSTANCE` is still created, so the call site is unaffected.

    This is work that a disabled feature still pays for on the startup path.
    """
    global ok, fail
    rel = "com/discord/crash_reporting/CrashReporting.smali"
    p = sfile(base, rel)
    if not os.path.exists(p):
        print(f"  [FAIL] {rel} missing")
        fail += 1
        return
    s = rd(p)
    if "Patch: the 7 exception KClasses" in s:
        print("  [OK] CrashReporting <clinit> already trimmed")
        return
    a = s.find(".method static constructor <clinit>()V")
    if a < 0:
        print("  [FAIL] CrashReporting <clinit> not found")
        fail += 1
        return
    e = s.index(".end method", a) + len(".end method")
    body = s[a:e]
    if "getOrCreateKotlinClass" not in body:
        print("  [SKIP] <clinit> no longer loads KClasses (shape changed?)")
        return
    body = re.sub(r"\n\s+const-class v\d+, L[^;]+;", "", body)
    body = re.sub(
        r"\n\s+invoke-static \{v\d+\}, "
        r"Lkotlin/jvm/internal/Reflection;->getOrCreateKotlinClass"
        r"\(Ljava/lang/Class;\)Lkotlin/reflect/KClass;",
        "",
        body,
    )
    body = re.sub(r"\n\s+move-result-object v\d+", "", body)
    body = re.sub(r"\n\s+aput-object v\d+, v7, v\d+", "", body)
    body = re.sub(r"\n\s+const/4 v0, 0x[1-6]", "", body)
    body = re.sub(r"const/4 v7, 0x7", "const/4 v7, 0x0", body)
    marker = (
        "    # Patch: the 7 exception KClasses this used to build were loaded\n"
        "    # eagerly at startup, purely to decide whether a network exception\n"
        "    # is worth *reporting*. Nothing is reported in this build, so the\n"
        "    # list is empty and the loads are gone.\n"
    )
    body = body.replace("    const/4 v7, 0x0", marker + "    const/4 v7, 0x0", 1)
    if "getOrCreateKotlinClass" in body or "const-class" in body:
        print("  [FAIL] reflection survived the rewrite")
        fail += 1
        return
    if "ignoreNetworkExceptionList" not in body or "INSTANCE:Lcom/discord/" not in body:
        print("  [FAIL] the field or INSTANCE was lost")
        fail += 1
        return
    wr(p, s[:a] + body + s[e:])
    ok += 1
    print(
        "  [OK] CrashReporting <clinit> no longer loads 7 exception classes "
        "for a disabled feature"
    )







# Open every web link in the system browser instead of in-app. ON by default.
#
# Discord renders links in Chrome Custom Tabs inside its own task
# (`openInAppURL` -> `tryOpenUrlWithCustomTabs`), so a link to a shop page, a
# quest page or anything else keeps you inside the app, under its toolbar,
# with its session. `openInChromeURL` already exists and does the right thing -
# a plain `ACTION_VIEW` that hands off to the default browser - it is just not
# what the default browser setting selects.
#
# This is on by default, unlike the flags above, because it is not a trade-off:
# there is no case where the in-app tab is better than the browser the user
# actually chose, and the alternative path is already shipped and exercised on
# every device that has no Custom Tabs provider. It needs no device pass to be
# safe - it is a routing change, not a new code path.
EXTERNAL_BROWSER = opt_bool("EXTERNAL_BROWSER", True)















def patch_sentry_native_libs(base):
    """Remove Sentry's native libraries and disarm their loader.

    `libsentry.so` (707 KB) and `libsentry-android.so` (16 KB) are the Sentry
    NDK: a signal handler that catches native crashes, walks the stack and
    writes envelopes. Nothing loads them - `io/sentry/ndk/SentryNdk.<clinit>`
    is the only thing that calls `loadNativeLibraries`, and `SentryNdk` is
    referenced from nowhere outside the SDK, so the class never initialises.
    They are dead weight, and dead weight that is a crash-reporting stack is
    worth not shipping at all.

    Deleting a `.so` is only safe if nothing can call `System.loadLibrary` for
    it, so this also no-ops the loader. Without that, a future bundle that
    *did* touch `SentryNdk` would get an `UnsatisfiedLinkError` rethrown out
    of `loadNativeLibraries` (its catch-all rethrows) instead of quietly doing
    nothing. The loader also loads "log", which is Android's own `liblog.so` -
    a system library, not ours.

    `libcrash-reporting.so` is Discord's own Sentry native sink. Its only
    loader is `NativeCrashReporting.<clinit>`, which the Sentry patch above
    replaces, and its JNI entry is no-oped there as well.
    """
    print("=== SENTRY NATIVE LIBS ===")
    global ok, fail

    loader = sfile(base, "io/sentry/ndk/SentryNdk.smali")
    if os.path.exists(loader):
        src = rd(loader)
        marker = ".method public static declared-synchronized loadNativeLibraries()V"
        if marker in src:
            if "Patch: native libs removed" in src:
                print("  [SKIP] loadNativeLibraries already disarmed")
            else:
                i = src.index(marker)
                e = src.index(".end method", i) + len(".end method")
                wr(
                    loader,
                    src[:i]
                    + marker
                    + "\n    .locals 0\n\n"
                    + "    # Patch: native libs removed - no-op so that a\n"
                    + "    # System.loadLibrary for a deleted .so can never throw.\n"
                    + "    return-void\n"
                    + ".end method"
                    + src[e:],
                )
                print("  [OK] SentryNdk.loadNativeLibraries -> no-op")
    else:
        print("  [SKIP] SentryNdk.smali missing")

    removed = 0
    for abi in os.listdir(os.path.join(base, "lib")) if os.path.isdir(
        os.path.join(base, "lib")
    ) else []:
        for name in (
            "libsentry.so",
            "libsentry-android.so",
            "libcrash-reporting.so",
        ):
            f = os.path.join(base, "lib", abi, name)
            if os.path.exists(f):
                os.remove(f)
                removed += 1
    if removed:
        print(f"  [OK] removed {removed} crash-reporting .so file(s)")
    else:
        print("  [SKIP] no crash-reporting .so files present")

    # apktool carries files it does not understand through `unknown/`. These
    # are all Sentry build metadata: none is read at runtime.
    junk = [
        "assets/sentry-proguard-uuid",
        "unknown/io/sentry",
        "unknown/META-INF/io/sentry",
        "unknown/META-INF/native-image/io.sentry",
        "unknown/META-INF/sentry-android-replay_release.kotlin_module",
    ]
    n = 0
    for rel in junk:
        t = os.path.join(base, rel)
        if os.path.isdir(t):
            shutil.rmtree(t)
            n += 1
        elif os.path.exists(t):
            os.remove(t)
            n += 1
    print(f"  [OK] removed {n} sentry build metadata entr(ies)")


def patch_sentry_breadcrumb_facade(base):
    """Sever the Sentry breadcrumb facade, not just Discord's gate.

    `CrashReporting.isDisabled()` is forced true, and it gates `CrashReporting`
    `init` — so `SentryAndroid.init` never runs and the Hub keeps no client,
    which makes every capture a no-op. That is the *behavioural* kill, and it
    rests on one app-level boolean that Discord could rename or repurpose in
    any release.

    Three call sites bypass `CrashReporting` entirely and reach the SDK facade
    directly, so the boolean never sees them:

        com.discord.view.ReactViewManagerOverride.addView
        com.discord.view.ScreenOverride.startRemovalTransition
        com.discord.view.ScreenOverride.endRemovalTransition

    All three, and `CrashReporting.addBreadcrumb` too, resolve to the same
    method. No-op'ing it there kills the source for every caller at once and
    keeps working regardless of what Discord does to `isDisabled`.

    The facade class is obfuscated and its name moves between releases
    (`Lio/sentry/c4;` here), so it is read out of `CrashReporting`'s own call
    site rather than hardcoded.
    """
    print("=== SENTRY BREADCRUMB FACADE ===")
    crash = sfile(base, "com/discord/crash_reporting/CrashReporting.smali")
    if not os.path.exists(crash):
        print("  [SKIP] CrashReporting.smali missing")
        return
    m = re.search(
        r"L(io/sentry/[A-Za-z0-9$]+);->([A-Za-z0-9$]+)"
        r"\(Lio/sentry/Breadcrumb;\)V",
        rd(crash),
    )
    if not m:
        print("  [SKIP] no Sentry breadcrumb call site found in CrashReporting")
        return
    cls, meth = m.group(1), m.group(2)
    path = sfile(base, cls + ".smali")
    if not os.path.exists(path):
        print(f"  [FAIL] Sentry facade class not found: {cls}")
        fail += 1
        return
    s = rd(path)
    marker = None
    for line in s.split("\n"):
        if (
            line.startswith(".method")
            and f"{meth}(Lio/sentry/Breadcrumb;)V" in line
            and "static" in line
        ):
            marker = line.strip()
            break
    if marker is None:
        print(f"  [SKIP] {cls}->{meth}(Breadcrumb) not found")
        return
    if "Patch: breadcrumbs are dead" in s:
        print("  [SKIP] Sentry breadcrumb facade already stubbed")
        return
    global ok
    noop(path, marker, f"{cls}->{meth}(Breadcrumb) (all breadcrumb sources)")
    print(
        "  [OK] SDK breadcrumb facade no-op'd - covers the three view call "
        "sites that bypass CrashReporting.isDisabled()"
    )





def patch_call_path_overhead(base):
    """Strip work that runs on the voice/video call path and during stalls.

    Two of these are JNI entry points the native layers call directly, so the
    `CrashReporting.isDisabled()` gate never sees them — they reach the Sentry
    facade on their own:

      * `WebrtcCrashReporting.reportWebrtcException` — native WebRTC calls this
        on an exception, and it goes straight to `Sentry.captureException`.
        It has no DEX callers at all, which is why a reference search misses it.
      * `CrashReporting.libdiscoreEmitRustPanic` — the Rust panic reporter.

    The worst of them is the profiler pair. `findSampleTrace` enables the Hermes
    sampling profiler, dumps a `.cpuprofile` to disk, reads the whole file back
    and JSON-parses it — and it is only reached from
    `JSWatchdogManager.saveStallReport`, i.e. *because the JS thread has just
    stalled*. It amplifies a stall at the exact moment the app can least afford
    it. Returning null leaves the stall report itself intact, just without the
    profile.

    `ReleaseProfiler.startProfiling` is the JS-callable switch for the same
    profiler and is declared `isBlockingSynchronousMethod`, so it runs inline on
    the JS thread. Refusing to start it leaves `stopProfiling` nothing to dump;
    `stopProfiling` is left alone deliberately, because JS awaits its promise
    and a half-stubbed version would hang the caller.
    """
    print("=== CALL-PATH OVERHEAD (voice/video + stall path) ===")
    for rel, marker, label, ret, retval in [
        (
            "com/discord/js_watchdog/HermesSamplingProfilerUtil.smali",
            ".method public final findSampleTrace(Ljava/io/File;)Ljava/lang/String;",
            "HermesSamplingProfilerUtil.findSampleTrace (profiler dump + JSON parse on stall)",
            "Ljava/lang/String;",
            'const/4 v0, 0x0',
        ),
        (
            "com/releaseprofiler/ReleaseProfilerModule.smali",
            ".method public final startProfiling()Z",
            "ReleaseProfilerModule.startProfiling (JS-thread Hermes profiler switch)",
            "Z",
            "const/4 v0, 0x0",
        ),
        (
            "com/discord/crash_reporting/WebrtcCrashReporting.smali",
            ".method public static reportWebrtcException(Ljava/lang/Throwable;)Ljava/lang/String;",
            "WebrtcCrashReporting.reportWebrtcException (JNI -> Sentry.captureException)",
            "Ljava/lang/String;",
            'const-string v0, ""',
        ),
        (
            "com/discord/crash_reporting/CrashReporting.smali",
            ".method public static final libdiscoreEmitRustPanic(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
            "CrashReporting.libdiscoreEmitRustPanic (JNI -> Sentry)",
            "Ljava/lang/String;",
            'const-string v0, ""',
        ),
        (
            "com/discord/crash_reporting/PerformanceTracing.smali",
            ".method private final startTransaction(Lcom/discord/crash_reporting/TraceTransaction;)V",
            "PerformanceTracing.startTransaction",
            "V",
            "",
        ),
    ]:
        target = sfile(base, rel)
        if not os.path.exists(target):
            print(f"  [SKIP] {label}: target removed in 354.1")
            continue
        noop(target, marker, label, ret=ret, retval=retval)



def main():
    global ok, fail
    base = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else DEFAULT_BASE)

    print("=== OPTIONS ===")
    try:
        with open(os.path.join(HERE, "manifest.json"), encoding="utf-8") as f:
            manifest = json.load(f)
        for patch in manifest.get("patches", []):
            if patch.get("type") != "option":
                continue
            key = patch.get("option")
            state = "on " if opt_bool(key, patch.get("default")) else "off"
            print(f"  [{state}] {patch['name']} ({key})")
    except (OSError, ValueError):
        print("  [SKIP] option manifest unreadable")

    print("=== MANIFEST ===")
    p = f"{base}/AndroidManifest.xml"
    s = rd(p)
    before = s
    s = re.sub(
        r' android:requiredSplitTypes="[^"]*" android:splitTypes="[^"]*"', "", s
    )
    s = re.sub(
        r'    <uses-permission android:name="com.google.android.gms.permission.AD_ID"/>\n',
        "",
        s,
    )
    # Permissions the app no longer has any live use for. Each was verified
    # against the patched tree before being listed - a permission is only
    # removed when nothing reachable references it, because stripping one that
    # is still used turns a working call into a SecurityException.
    #
    #   READ_CONTACTS                       - only reference is the RN
    #       permission-request module; contact sync itself is stubbed out, so
    #       the app never reads the address book. Removing the declaration
    #       makes that structural rather than dependent on our stub holding.
    #   BIND_GET_INSTALL_REFERRER_SERVICE   - referenced only by the Play
    #       Install Referrer SDK and AppsFlyer, both dead: InstallReferrerModule
    #       is stubbed and AppsFlyerLib.start() has no callers anywhere, so
    #       nothing ever binds the service.
    #   ACCESS_ADSERVICES_ATTRIBUTION       - Privacy Sandbox attribution.
    #   GET_COMMON_DATA (Huawei)            - 0 references in the dex.
    #   READ_APP_INFO (Samsung)             - 0 references in the dex.
    # The last three are dead declarations with no code behind them at all.
    for perm in [
        "android.permission.READ_CONTACTS",
        "com.google.android.finsky.permission.BIND_GET_INSTALL_REFERRER_SERVICE",
        "android.permission.ACCESS_ADSERVICES_ATTRIBUTION",
        "com.huawei.appmarket.service.commondata.permission.GET_COMMON_DATA",
        "com.samsung.android.mapsagent.permission.READ_APP_INFO",
    ]:
        s = re.sub(
            rf'\s*<uses-permission[^>]*android:name="{re.escape(perm)}"[^>]*/>',
            "",
            s,
        )
    for m in [
        "com.android.vending.splits.required",
        "com.android.vending.splits",
        "com.android.vending.derived.apk.id",
    ]:
        s = re.sub(
            rf'    <meta-data android:name="{re.escape(m)}"[^>]*/>\n', "", s
        )
    s = s.replace(
        'android:extractNativeLibs="false"', 'android:extractNativeLibs="true"'
    )
    # The native crash reporter reads its DSN from this meta-data entry.
    s = re.sub(
        r'    <meta-data android:name="com\.discord\.nativeapp\.SENTRY_DSN"[^>]*/>\n',
        "",
        s,
    )
    # Sentry providers: remove entirely.
    for prov in [
        "io.sentry.android.core.SentryInitProvider",
        "io.sentry.android.core.SentryPerformanceProvider",
    ]:
        s = re.sub(
            rf'<provider[^>]*android:name="{re.escape(prov)}"[^>]*/>\n', "", s
        )
    # Google Analytics components: inert.
    for nm in ["AnalyticsReceiver", "AnalyticsService", "AnalyticsJobService"]:
        s = s.replace(
            f'android:enabled="true" android:exported="false" android:name="com.google.android.gms.analytics.{nm}"',
            f'android:enabled="false" android:exported="false" android:name="com.google.android.gms.analytics.{nm}"',
        )
    # DiscordRpcService is exported with no permission and does no caller check,
    # so any installed app can bind it and push arbitrary presence frames.
    s = s.replace(
        '<service android:exported="true" android:name="com.discord.socialrpc.DiscordRpcService">',
        '<service android:exported="false" android:name="com.discord.socialrpc.DiscordRpcService">',
    )
    # AppsFlyer package-visibility query - its only init site is no-op'd.
    s = re.sub(
        r'\s*<intent>\s*<action android:name="com\.appsflyer\.referrer\.INSTALL_PROVIDER"/>\s*</intent>',
        "",
        s,
    )
    # NOTE: firebase datatransport / FCM components are intentionally left
    # untouched so push notification registration keeps working.
    if s != before:
        wr(p, s)
        ok_ = 1
        print(
            "  [OK] manifest cleaned (splits, AD_ID, 5 dead permissions, "
            "sentry providers and DSN, GA)"
        )
    else:
        print("  [WARN] manifest unchanged (already clean?)")

    print("=== SENTRY ===")
    # 354.1 obfuscated CrashReporting's method names (`captureException` is now
    # `c`, `addBreadcrumb` is `a`, ...) and dropped `isDisabled()` entirely.
    # Descriptors are stable, so every event-producing entry point is stubbed
    # by descriptor. With all of them inert there is nothing left to gate.
    crash = sfile(base, "com/discord/crash_reporting/CrashReporting.smali")
    # Sentry's event type is R8-renamed per build (`s4` in 354.1, `t4` in
    # 356.7). Read it from the method that takes a Context, rather than
    # hardcoding a descriptor that silently stops matching after a bump.
    persist_sig = "(Landroid/content/Context;Lio/sentry/s4;)V"
    crash_src = rd(crash) if os.path.exists(crash) else ""
    found = re.search(
        r"\((Landroid/content/Context;Lio/sentry/[^;]+;)\)V", crash_src
    )
    if found:
        persist_sig = f"({found.group(1)})V"
    for sig, label in [
        ("(Ljava/lang/Throwable;Z)V", "CrashReporting.captureException"),
        (
            "(Ljava/lang/String;Ljava/lang/String;"
            "Lcom/discord/crash_reporting/i;)V",
            "CrashReporting.captureMessage(tag,msg,level)",
        ),
        (
            "(Lcom/discord/crash_reporting/h;Ljava/lang/String;"
            "Ljava/lang/String;)V",
            "CrashReporting.captureMessage(tag,exception)",
        ),
        (persist_sig, "CrashReporting.persistLastCrashInfo"),
        (
            "(Ljava/lang/String;Ljava/util/Map;Ljava/lang/String;"
            "Lcom/discord/crash_reporting/g;Z)V",
            "CrashReporting.addBreadcrumb",
        ),
    ]:
        noop_sig(crash, sig, label)
    method_replace(
        sfile(base, "io/sentry/react/RNSentryModuleImpl.smali"),
        ".method public initNativeSdk(Lcom/facebook/react/bridge/ReadableMap;Lcom/facebook/react/bridge/Promise;)V",
        """.method public initNativeSdk(Lcom/facebook/react/bridge/ReadableMap;Lcom/facebook/react/bridge/Promise;)V
    .locals 1
    sget-object v0, Ljava/lang/Boolean;->FALSE:Ljava/lang/Boolean;
    invoke-interface {p2, v0}, Lcom/facebook/react/bridge/Promise;->resolve(Ljava/lang/Object;)V
    return-void
.end method""",
        "RNSentryModuleImpl.initNativeSdk -> false (JS SDK self-disables)",
    )
    # No envelope ever leaves the JS side, even if the SDK is somehow active.
    method_replace(
        sfile(base, "io/sentry/react/RNSentryModuleImpl.smali"),
        ".method public captureEnvelope(Ljava/lang/String;Lcom/facebook/react/bridge/ReadableMap;Lcom/facebook/react/bridge/Promise;)V",
        """.method public captureEnvelope(Ljava/lang/String;Lcom/facebook/react/bridge/ReadableMap;Lcom/facebook/react/bridge/Promise;)V
    .locals 1
    # Patch: telemetry off - drop the envelope.
    const/4 v0, 0x0
    invoke-interface {p3, v0}, Lcom/facebook/react/bridge/Promise;->resolve(Ljava/lang/Object;)V
    return-void
.end method""",
        "RNSentryModuleImpl.captureEnvelope",
    )
    # Two Sentry Replay / breadcrumb lambdas still had app-level callers.
    # The screenshot lambda is replaced with a latch-only body: the caller
    # waits on that latch with a timeout, so a bare no-op would stall it.
    # The breadcrumb lambda is void and has no waiter, so a no-op is enough.
    impl = sfile(base, "io/sentry/react/RNSentryModuleImpl.smali")
    if os.path.exists(impl):
        method_replace_sig(
            impl,
            "([[BLandroid/app/Activity;"
            "Ljava/util/concurrent/CountDownLatch;)V",
            lambda decl: f"""{decl}
    .locals 0
    # Patch: no screenshot capture; settle the caller's latch immediately.
    invoke-virtual {{p2}}, Ljava/util/concurrent/CountDownLatch;->countDown()V
    return-void
.end method""",
            "RNSentryModuleImpl screenshot capture -> none (latch settled)",
        )
        # 357.6 moved the hint type from `Lio/sentry/x0;` to
        # `Lio/sentry/w0;`, and the two-argument descriptor is now shared by
        # the `j` bridge and the lambda it forwards to. Target the named
        # lambda so the bridge call cannot keep emitting breadcrumbs.
        noop(
            impl,
            ".method private static synthetic lambda$addBreadcrumb$6"
            "(Lcom/facebook/react/bridge/ReadableMap;Lio/sentry/w0;)V",
            "RNSentryModuleImpl breadcrumb lambda -> no-op",
        )

    dsns = [
        "9a42ef460144a03b30c8b2d5321cfe11",
        "70545531dfe34835bf4dd0996821e8b6",
        "90509cba01573ee4e14a2f5e15aee5ca",
    ]
    for rel in [
        "com/discord/client_info/BuildConfig.smali",
        "com/discord/client_info/ClientInfo.smali",
        "com/discord/client_info/react/ClientInfoModule.smali",
        "com/discord/crash_reporting/CrashReporting.smali",
    ]:
        p = sfile(base, rel)
        if not os.path.exists(p):
            continue
        s = rd(p)
        c = 0
        for d in dsns:
            o = f'"https://{d}@o64374.ingest.sentry.io/5992375"'
            if o in s:
                s = s.replace(o, '""')
                c += 1
        if c:
            wr(p, s)
            print(f"  [OK] blanked {c} DSN(s) in {rel}")

    # The native crash reporter and the JS bridge carry their own copies of
    # the DSN in obfuscated classes. Blank every Sentry-shaped string literal
    # so no code path has a destination left.
    dsn = re.compile(
        r'const-string(?:/jumbo)? ([vp]\d+), "https://[0-9a-f]{32}@[^"]+"'
    )
    swept = 0
    for smali in smali_dirs(base):
        for root, _, files in os.walk(os.path.join(base, smali)):
            for name in files:
                if not name.endswith(".smali"):
                    continue
                path = os.path.join(root, name)
                src = rd(path)
                src, count = dsn.subn(r'const-string \1, ""', src)
                if count:
                    wr(path, src)
                    swept += count
    print(f"  [OK] blanked {swept} Sentry DSN literal(s) across smali")

    # `NativeCrashReporting.<clinit>` loads libcrash-reporting.so and
    # `initNative` enters it. Both are removed below, so skip the load and
    # make the JNI entry a no-op.
    native = sfile(base, "com/discord/crash_reporting/NativeCrashReporting.smali")
    if os.path.exists(native):
        src = rd(native)
        clinit = ".method static constructor <clinit>()V"
        if clinit in src and "Patch: native crash reporting removed" not in src:
            i = src.index(clinit)
            e = src.index(".end method", i) + len(".end method")
            src = src[:i] + f"""{clinit}
    .locals 1

    # Patch: native crash reporting removed - do not load the deleted library.
    new-instance v0, Lcom/discord/crash_reporting/NativeCrashReporting$Companion;

    invoke-direct {{v0}}, Ljava/lang/Object;-><init>()V

    sput-object v0, Lcom/discord/crash_reporting/NativeCrashReporting;->a:Lcom/discord/crash_reporting/NativeCrashReporting$Companion;

    return-void
.end method""" + src[e:]
        native_marker = ".method public static final native initNative(Z)V"
        if native_marker in src:
            i = src.index(native_marker)
            e = src.index(".end method", i) + len(".end method")
            src = src[:i] + """.method public static final initNative(Z)V
    .locals 0

    # Patch: native crash reporting removed.
    return-void
.end method""" + src[e:]
        wr(native, src)
        print("  [OK] NativeCrashReporting loader and JNI entry disarmed")
    else:
        print("  [SKIP] NativeCrashReporting.smali missing")

    print("=== APPSFLYER / ADS / REFERRER ===")
    # `DeepLinks.init` is gone (the whole deep-link helper was refactored).
    # 354.1 initialises AppsFlyer from MainApplication lambdas, so the SDK's
    # own concrete entry points are stubbed instead. `AFa1uSDK` is the only
    # subclass of AppsFlyerLib and `getInstance()` returns it.
    af = sfile(base, "com/appsflyer/internal/AFa1uSDK.smali")
    method_replace_sig(
        af,
        "(Ljava/lang/String;Lcom/appsflyer/AppsFlyerConversionListener;"
        "Landroid/content/Context;)Lcom/appsflyer/AppsFlyerLib;",
        lambda decl: f"""{decl}
    .locals 0
    # Patch: attribution SDK off - return `this` without initialising.
    return-object p0
.end method""",
        "AppsFlyerLib.init -> no-op",
    )
    noop_sig(af, "(Landroid/content/Context;)V", "AppsFlyerLib.start")
    noop_sig(
        af,
        "(Lcom/appsflyer/deeplink/DeepLinkListener;)V",
        "AppsFlyerLib.subscribeForDeepLink",
    )
    method_replace(
        sfile(base, "com/discord/ads/AdsModule.smali"),
        ".method public getGoogleAdvertisingId(Lcom/facebook/react/bridge/Promise;)V",
        """.method public getGoogleAdvertisingId(Lcom/facebook/react/bridge/Promise;)V
    .locals 1
    invoke-direct {p0, p1}, Lcom/discord/ads/AdsModule;->resolveWithNullId(Lcom/facebook/react/bridge/Promise;)V
    return-void
.end method""",
        "AdsModule.getGoogleAdvertisingId",
    )
    method_replace(
        sfile(base, "com/discord/analytics/InstallReferrerModule.smali"),
        ".method public final get(Lcom/facebook/react/bridge/Promise;)V",
        """.method public final get(Lcom/facebook/react/bridge/Promise;)V
    .locals 1
    const/4 v0, 0x0
    invoke-interface {p1, v0}, Lcom/facebook/react/bridge/Promise;->resolve(Ljava/lang/Object;)V
    return-void
.end method""",
        "InstallReferrerModule.get",
    )

    print("=== WATCHDOG / TELEMETRY RING / TOUCH ===")
    # The guard below suppresses a stall report only when the gap since the
    # last JS ping is 500 ms or less. `updateStallTime` is driven by a
    # `scheduleAtFixedRate(task, 1500, 1000)` timer, and the timestamp it is
    # handed is the *previous ping*, not the previous timer tick — so how much
    # this actually filters depends on the JS ping cadence, which we have not
    # measured. Treat it as "skips short gaps", not as "only reports real
    # stalls". The expensive half of this path is `findSampleTrace`, which is
    # stubbed outright in `patch_call_path_overhead`.
    p = sfile(base, "com/discord/js_watchdog/JSWatchdogManager.smali")
    if os.path.exists(p) and ":cond_no_stall" in rd(p):
        print("  [SKIP] JSWatchdogManager guard (already applied)")
    elif os.path.exists(
        p
    ) and ".method private final updateStallTime(JLjava/lang/String;Z)V" in rd(
        p
    ):
        s = rd(p)
        a = s.index(
            ".method private final updateStallTime(JLjava/lang/String;Z)V"
        )
        e = s.index(".end method", a) + len(".end method")
        body = s[a:e]
        ms = [mm.start() for mm in re.finditer(r"sub-long/2addr v0, p1", body)]
        if len(ms) == 2:
            ins = ms[1] + len("sub-long/2addr v0, p1")
            guard = """
    const-wide/16 v2, 0x0
    cmp-long v2, v0, v2
    if-lez v2, :cond_no_stall
"""
            body = body[:ins] + guard + body[ins:]
            r = body.rindex("return-void")
            body = (
                body[:r]
                + ":cond_no_stall\n\n    return-void"
                + body[r + len("return-void") :]
            )
            wr(p, s[:a] + body + s[e:])
            ok_ = 1
            print("  [OK] JSWatchdogManager.updateStallTime guard")
        else:
            print("  [SKIP] JSWatchdogManager guard (pattern changed)")
    else:
        print("  [SKIP] JSWatchdogManager (not present)")
    # 354.1 folded TelemetryRing into an obfuscated class. 357.3 renamed that
    # class from `u` to `s` and its init parameter type from `a0` to `y`.
    # Both methods take descriptor targets so the names do not matter.
    ring = sfile(base, "com/discord/crash_reporting/s.smali")
    if os.path.exists(ring):
        noop_sig(
            ring,
            "(Ljava/lang/String;JLjava/lang/String;Ljava/util/Map;"
            "Ljava/util/List;)V",
            "TelemetryRing.append",
        )
        noop_sig(
            ring,
            "(Landroid/content/ContextWrapper;Lcom/discord/crash_reporting/y;)V",
            "TelemetryRing.init (dead DB open + full scan)",
        )
    else:
        print("  [SKIP] TelemetryRing: obfuscated class not found")
    noop(
        sfile(
            base, "com/discord/analytics/touch/TouchEventAnalyticsModule.smali"
        ),
        ".method public enableTouchLogging()V",
        "enableTouchLogging",
    )

    print("=== ROOT TELEMETRY MODULES ===")
    for rel, marker, label in [
        (
            "smali/com/discord/crash_reporting/TelemetryRingModule.smali",
            ".method public append(Ljava/lang/String;DLjava/lang/String;Lcom/facebook/react/bridge/ReadableMap;Lcom/facebook/react/bridge/ReadableArray;)V",
            "TelemetryRingModule.append",
        ),
        (
            "smali/com/discord/crash_reporting/TelemetryRingModule.smali",
            ".method public clear()V",
            "TelemetryRingModule.clear",
        ),
        (
            "smali/com/discord/metric_monitor/MetricMonitorModule.smali",
            ".method public addListener(Ljava/lang/String;)V",
            "MetricMonitorModule.addListener",
        ),
        (
            "smali/com/discord/metric_monitor/MetricMonitorModule.smali",
            ".method public removeListeners(D)V",
            "MetricMonitorModule.removeListeners",
        ),
        # MonitoringAgent is gone from 354.1's dex: the metric-monitor package
        # now ships only its React module, whose listener methods are stubbed
        # below. The JS-side `MonitoringAgent.increment` Hermes function is
        # still stubbed in patch_js, so the collection path stays dead.
        (
            "smali/com/discord/jank_stats/JankSessionModule.smali",
            ".method public hydrateLaunchId(Ljava/lang/String;)V",
            "JankSessionModule.hydrateLaunchId",
        ),
        (
            "smali/com/discord/jank_stats/JankSessionModule.smali",
            ".method public ackReports(Lcom/facebook/react/bridge/ReadableArray;)V",
            "JankSessionModule.ackReports",
        ),
        (
            "smali/com/discord/jank_stats/JankStatsModule.smali",
            ".method public startTracking()V",
            "JankStatsModule.startTracking",
        ),
        (
            "smali/com/discord/jank_stats/JankStatsModule.smali",
            ".method public stopTracking()V",
            "JankStatsModule.stopTracking",
        ),
        (
            "com/discord/tti_manager/TTIManagerModule.smali",
            ".method public trackTTILogged()V",
            "TTIManagerModule.trackTTILogged",
        ),
        (
            "com/discord/tti_manager/TTIManagerModule.smali",
            ".method public logToDevice(Ljava/lang/String;)V",
            "TTIManagerModule.logToDevice",
        ),
        (
            "com/discord/tti_manager/TTIManagerModule.smali",
            ".method public reportFullyDrawn()V",
            "TTIManagerModule.reportFullyDrawn",
        ),
        (
            "smali/com/discord/push_notification_monitor/PushNotificationMonitorModule.smali",
            ".method public clearLogs()V",
            "PushNotificationMonitorModule.clearLogs",
        ),
    ]:
        noop(
            sfile(
                base, rel.split("/", 1)[1] if rel.startswith("smali") else rel
            ),
            marker,
            label,
        )

    # Promise-returning telemetry readers -> empty containers
    method_replace(
        sfile(base, "com/discord/crash_reporting/TelemetryRingModule.smali"),
        ".method public snapshot(Lcom/facebook/react/bridge/ReadableArray;DLcom/facebook/react/bridge/ReadableMap;Ljava/lang/Double;Lcom/facebook/react/bridge/Promise;)V",
        """.method public snapshot(Lcom/facebook/react/bridge/ReadableArray;DLcom/facebook/react/bridge/ReadableMap;Ljava/lang/Double;Lcom/facebook/react/bridge/Promise;)V
    .locals 1
    new-instance v0, Lcom/facebook/react/bridge/WritableNativeMap;
    invoke-direct {v0}, Lcom/facebook/react/bridge/WritableNativeMap;-><init>()V
    invoke-interface {p5, v0}, Lcom/facebook/react/bridge/Promise;->resolve(Ljava/lang/Object;)V
    return-void
.end method""",
        "TelemetryRingModule.snapshot",
    )
    method_replace(
        sfile(base, "com/discord/jank_stats/JankSessionModule.smali"),
        ".method public getPendingReports(Lcom/facebook/react/bridge/Promise;)V",
        """.method public getPendingReports(Lcom/facebook/react/bridge/Promise;)V
    .locals 1
    new-instance v0, Lcom/facebook/react/bridge/WritableNativeArray;
    invoke-direct {v0}, Lcom/facebook/react/bridge/WritableNativeArray;-><init>()V
    invoke-interface {p1, v0}, Lcom/facebook/react/bridge/Promise;->resolve(Ljava/lang/Object;)V
    return-void
.end method""",
        "JankSessionModule.getPendingReports",
    )
    method_replace(
        sfile(base, "com/discord/jank_stats/JankStatsModule.smali"),
        ".method public requestReport()Lcom/facebook/react/bridge/WritableMap;",
        """.method public requestReport()Lcom/facebook/react/bridge/WritableMap;
    .locals 1
    new-instance v0, Lcom/facebook/react/bridge/WritableNativeMap;
    invoke-direct {v0}, Lcom/facebook/react/bridge/WritableNativeMap;-><init>()V
    return-object v0
.end method""",
        "JankStatsModule.requestReport",
    )
    method_replace(
        sfile(
            base,
            "com/discord/push_notification_monitor/PushNotificationMonitorModule.smali",
        ),
        ".method public getPushNotificationLogs(Ljava/lang/String;Lcom/facebook/react/bridge/Promise;)V",
        """.method public getPushNotificationLogs(Ljava/lang/String;Lcom/facebook/react/bridge/Promise;)V
    .locals 1
    new-instance v0, Lcom/facebook/react/bridge/WritableNativeArray;
    invoke-direct {v0}, Lcom/facebook/react/bridge/WritableNativeArray;-><init>()V
    invoke-interface {p2, v0}, Lcom/facebook/react/bridge/Promise;->resolve(Ljava/lang/Object;)V
    return-void
.end method""",
        "PushNotificationMonitorModule.getPushNotificationLogs",
    )

    print("=== LOG NOISE (perf) ===")
    # 354.1 removed `com.discord.logging.Log`; its remaining log facade is
    # `yc/a`, whose methods take (tag, message, throwable) and forward to
    # Timber. The level split is no longer visible from the names, and the
    # debug-level Hermes logger stubs already remove the expensive JS side, so
    # this native half is retired rather than guessed at.
    print("  [SKIP] Log.d facade was removed in 354.1 (see yc/a)")

    print("=== AUDIT ROUND 2: logcat child / per-frame jank / dead DB ===")
    # Crash reporting keeps a child /system/bin/logcat process alive for the
    # whole app lifetime. 357.3 moved the reader out of `wa/e` (now an
    # unrelated abstract type) into a `()J` method that starts logcat with no
    # `-d` and drains it. Its caller treats a run shorter than one second as an
    # immediate exit and stops after ten tries, so returning 0 ends the reader
    # without leaving a child. Locate the method by the command it runs; the
    # bug-report dumps use `-d` and are left alone.
    logcat_done = False
    for d in smali_dirs(base):
        root = os.path.join(base, d)
        if not os.path.isdir(root):
            continue
        for dirpath, _, files in os.walk(root):
            for name in files:
                if not name.endswith(".smali"):
                    continue
                p = os.path.join(dirpath, name)
                try:
                    text = rd(p)
                except (OSError, UnicodeDecodeError):
                    continue
                if (
                    "# Patch: no persistent logcat child" not in text
                    and (
                        "/system/bin/logcat" not in text
                        or "ProcessBuilder" not in text
                    )
                ):
                    continue
                for mm in re.finditer(r"(?m)^\.method[^\n]*\(\)J[^\n]*$", text):
                    a = mm.start()
                    e = text.find(".end method", a)
                    if e < 0:
                        continue
                    block = text[a:e]
                    if "# Patch: no persistent logcat child" in block:
                        print(
                            "  [OK] permanent logcat reader -> no child "
                            "(already applied)"
                        )
                        logcat_done = True
                        break
                    if (
                        '"/system/bin/logcat"' not in block
                        or '"-d"' in block
                    ):
                        continue
                    body = f"""{mm.group(0)}
    .locals 2
    # Patch: no persistent logcat child. The caller treats a short run as an
    # immediate exit and stops after ten tries.
    const-wide/16 v0, 0x0
    return-wide v0
.end method"""
                    wr(p, text[:a] + body + text[e + len(".end method") :])
                    print("  [OK] permanent logcat reader -> no child")
                    ok += 1
                    logcat_done = True
                    break
                if logcat_done:
                    break
            if logcat_done:
                break
        if logcat_done:
            break
    if not logcat_done:
        print("  [SKIP] permanent logcat reader not found (shape changed?)")
    # The per-frame FrameMetrics/JankStats recorders are gone from this dex;
    # their JS-side consumers are already stubbed in patch_js.
    print("  [SKIP] FrameMetricsAggregator/JankSessionRecorder removed in 354.1")

    print("=== AUDIT ROUND 2: shared OkHttp disk cache ===")
    # React Native 354.1 no longer ships OkHttpClientProvider; its client is
    # built in `oa/a` from an obfuscated builder. There is no per-provider
    # cache to memoise any more, so the patch is retired.
    print("  [SKIP] OkHttpClientProvider removed in 354.1 (cache patch retired)")

    print(
        "=== LAUNCH CRASH FIX: interceptor must not short-circuit as a network interceptor ==="
    )
    patch_interceptor_registration(base)

    print("=== OTA BUNDLE (so JS-side patches actually take effect) ===")
    patch_ota_bundle(base)
    # ActivityDelegate (blocking OTA recovery) and JankSessionRecorder are no
    # longer in 354.1's dex; the OTA host/pref-key pins above are what still
    # matter, and they are applied unconditionally.
    print("  [SKIP] ActivityDelegate blocking-OTA path removed in 354.1")
    patch_crash_reporting_clinit(base)
    print("  [SKIP] JankSessionRecorder removed in 354.1")

    print("=== LINKS: system browser instead of the in-app tab ===")
    if EXTERNAL_BROWSER:
        patch_external_browser(base)
    else:
        print("  [SKIP] EXTERNAL_BROWSER=False - links stay in the in-app tab")

    print("=== JS SENTRY DSN ===")
    patch_js_sentry_dsn(base)

    print("=== JS TELEMETRY / LOGGING (Hermes bytecode) ===")
    js_only = bool(os.environ.get("SLEEPY_JS_ONLY"))
    if os.environ.get("SLEEPY_SKIP_JS") == "1" and not js_only:
        print("  [SKIP] Hermes stub tables disabled for this build")
    else:
        patch_js(base)
        if not js_only:
            print("=== JS OPTIONAL UI / BEHAVIOUR (Hermes bytecode) ===")
            patch_js_extra(base)
            print("=== JS FEATURE REMOVAL (body edits, not stubs) ===")
            patch_js_feature_removal(base)

    print("=== JS DIAGNOSTIC POLLS (NetStats / RN Sentry bridge) ===")
    # `modules/network/NetStats.android.tsx` polls the native module every few
    # seconds and logs "[NetStats]: Updating Network Info {...}" into Discord's
    # JS debug buffer. Never calling the callback stops both the logging and the
    # collection: no network/resource stats are gathered at all. The other
    # DeviceResourceUsageManagerModule getters are left alone (cpu core count is
    # used for pool sizing).
    method_replace(
        sfile(
            base,
            "com/discord/resource_usage/DeviceResourceUsageManagerModule.smali",
        ),
        ".method public final getNetworkUsage(Lcom/facebook/react/bridge/Callback;)V",
        """.method public final getNetworkUsage(Lcom/facebook/react/bridge/Callback;)V
    .locals 0
    # Patch: resource telemetry off - the JS poll never gets an answer, so
    # nothing is collected and "[NetStats]: Updating Network Info" is not logged.
    return-void
.end method""",
        "DeviceResourceUsageManagerModule.getNetworkUsage (hang -> no NetStats poll)",
    )
    # The byte-counter recorder class is gone in 354.1 (only its React module
    # survives). Its JS reader is stubbed by `DeviceResourceUsageManagerModule`
    # above, and the rebuilt interceptor no longer increments the counters, so
    # there is nothing left to zero.

    # The RN Sentry bridge: the JS SDK adds every breadcrumb through this
    # method.
    # No-op'ing it keeps breadcrumbs out of the native Sentry scope entirely.
    method_replace(
        sfile(base, "io/sentry/react/RNSentryModuleImpl.smali"),
        ".method public addBreadcrumb(Lcom/facebook/react/bridge/ReadableMap;)V",
        """.method public addBreadcrumb(Lcom/facebook/react/bridge/ReadableMap;)V
    .locals 0
    # Patch: telemetry off - drop JS breadcrumbs at the bridge.
    return-void
.end method""",
        "RNSentryModuleImpl.addBreadcrumb",
    )

    print("=== SYSTRACE / DEBUG INSTRUMENTATION ===")
    # The RN Systrace module is pure debug instrumentation: it emits trace
    # events for the JS bridge. Nothing in the app depends on it.
    systrace = sfile(base, "com/discord/systrace/SystraceModule.smali")
    for marker, label in [
        (
            ".method public beginEvent(Ljava/lang/String;)V",
            "SystraceModule.beginEvent",
        ),
        (".method public endEvent()V", "SystraceModule.endEvent"),
        (
            ".method public counterEvent(Ljava/lang/String;D)V",
            "SystraceModule.counterEvent",
        ),
        (
            ".method public endAsyncEvent(Ljava/lang/String;D)V",
            "SystraceModule.endAsyncEvent",
        ),
    ]:
        noop(systrace, marker, label)
    method_replace(
        systrace,
        ".method public beginAsyncEvent(Ljava/lang/String;)D",
        """.method public beginAsyncEvent(Ljava/lang/String;)D
    .locals 2
    # Patch: debug instrumentation off.
    const-wide/16 v0, 0x0
    return-wide v0
.end method""",
        "SystraceModule.beginAsyncEvent",
    )

    print("=== SENTRY LOGCAT SPAM (crash-reporting entry points) ===")
    # The event-producing methods were stubbed by descriptor in the SENTRY
    # section above; only the JNI entry point and the breadcrumb batch remain
    # to be cut here. The batch is still reachable from libdiscore.
    crash = sfile(base, "com/discord/crash_reporting/CrashReporting.smali")
    noop_sig(
        crash,
        "(Ljava/nio/ByteBuffer;)V",
        "CrashReporting.addBreadcrumbBatchBinary",
    )
    noop(
        crash,
        ".method public static final libdiscoreAddBreadcrumb(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V",
        "CrashReporting.libdiscoreAddBreadcrumb",
    )

    print("=== AUDIT ROUND 2: privacy / attack surface ===")
    # The contact helpers moved from `ta/h` to `ld/h` in 356.7. Locate the
    # class by its ContactsContract use and its returned map type instead of
    # its R8 name. The React module (`ContactSyncManagerModule`) still calls
    # them. Return an empty map and no photos, so the callback plumbing keeps
    # working but no address book is read.
    contacts = find_smali_with_all(
        base,
        (
            "ContactsContract$CommonDataKinds$Phone",
            "Ljava/util/LinkedHashMap;",
        ),
        label="Contacts helper",
    )
    if contacts is None:
        print("  [SKIP] contacts are not read by this build (helper not found)")
    else:
        method_replace_sig(
            contacts,
            "(Lcom/facebook/react/bridge/ReactApplicationContext;)"
            "Ljava/util/LinkedHashMap;",
            lambda decl: f"""{decl}
    .locals 1
    # Patch: no address book read.
    new-instance v0, Ljava/util/LinkedHashMap;
    invoke-direct {{v0}}, Ljava/util/LinkedHashMap;-><init>()V
    return-object v0
.end method""",
            "Contacts.getContactsMap -> empty (no address book read)",
        )
        noop_sig(
            contacts,
            "(Landroid/net/Uri;Lcom/facebook/react/bridge/"
            "ReactApplicationContext;)Ljava/lang/String;",
            "Contacts.getImageForContactId -> null (no contact photo read)",
            ret="Ljava/lang/String;",
            retval="const/4 v0, 0x0",
        )
        noop_sig(
            contacts,
            "(Lcom/facebook/react/bridge/ReactApplicationContext;"
            "Ljava/lang/String;)Ljava/lang/String;",
            "Contacts.getImageForContactId(id) -> null (no contact photo read)",
            ret="Ljava/lang/String;",
            retval="const/4 v0, 0x0",
        )
    # Installed-app fingerprinting: canOpenUrlScheme probes 23 hard-coded
    # third-party packages. isDiscordVariantInstalled is a separate caller and
    # is left untouched so Discord variant detection keeps working.
    method_replace(
        sfile(base, "com/discord/intents/IntentsModule.smali"),
        ".method public canOpenUrlScheme(Ljava/lang/String;)Z",
        """.method public canOpenUrlScheme(Ljava/lang/String;)Z
    .locals 1
    const/4 v0, 0x0
    return v0
.end method""",
        "IntentsModule.canOpenUrlScheme -> false (no app enumeration)",
    )
    # React Native Fabric: Discord gates four RN flags on a server experiment.
    # These two are React Native's OWN defaults (verified against
    # ReactNativeFeatureFlagsDefaults in this APK), so forcing them on only
    # removes Discord's override. Confirmed on-device that this does not cause
    # the launch crash (that was the network-interceptor 204 short-circuit).
    # The provider moved from `ol/c` to `to/c` in 356.7. Locate the concrete
    # implementer by its method instead of its R8 name. Its methods cache a
    # Boolean override; forcing the two RN defaults on is the same edit as
    # before.
    flags = find_smali_with(
        base,
        ".method public final enableAccumulatedUpdatesInRawPropsAndroid()Z",
        label="RN Fabric flag provider",
        unique=True,
    )
    if flags is None:
        print("  [SKIP] RN Fabric flags: provider not found")
    else:
        for flag in (
            "enableAccumulatedUpdatesInRawPropsAndroid",
            "usePullModelOnAndroid",
        ):
            method_replace(
                flags,
                f".method public final {flag}()Z",
                f""".method public final {flag}()Z
    .locals 1
    const/4 v0, 0x1
    return v0
.end method""",
                f"RN Fabric flag {flag} -> true",
            )

    print("=== EXO ALIASES ===")
    aliases = {
        "exo_controls_fastforward": "exo_icon_fastforward",
        "exo_controls_fullscreen_enter": "exo_icon_fullscreen_enter",
        "exo_controls_fullscreen_exit": "exo_icon_fullscreen_exit",
        "exo_controls_next": "exo_icon_next",
        "exo_controls_pause": "exo_icon_pause",
        "exo_controls_play": "exo_icon_play",
        "exo_controls_previous": "exo_icon_previous",
        "exo_controls_repeat_all": "exo_icon_repeat_all",
        "exo_controls_repeat_off": "exo_icon_repeat_off",
        "exo_controls_repeat_one": "exo_icon_repeat_one",
        "exo_controls_rewind": "exo_icon_rewind",
        "exo_controls_shuffle_off": "exo_icon_shuffle_off",
        "exo_controls_shuffle_on": "exo_icon_shuffle_on",
        "exo_controls_vr": "exo_icon_vr",
        "exo_notification_fastforward": "exo_icon_fastforward",
        "exo_notification_next": "exo_icon_next",
        "exo_notification_pause": "exo_icon_pause",
        "exo_notification_play": "exo_icon_play",
        "exo_notification_previous": "exo_icon_previous",
        "exo_notification_rewind": "exo_icon_rewind",
        "exo_notification_small_icon": "exo_icon_circular_play",
        "exo_notification_stop": "exo_icon_stop",
        "exo_styled_controls_audiotrack": "exo_ic_audiotrack",
        "exo_styled_controls_check": "exo_ic_check",
        "exo_styled_controls_fastforward": "exo_ic_forward",
        "exo_styled_controls_fullscreen_enter": "exo_ic_fullscreen_enter",
        "exo_styled_controls_fullscreen_exit": "exo_ic_fullscreen_exit",
        "exo_styled_controls_next": "exo_ic_skip_next",
        "exo_styled_controls_overflow_hide": "exo_ic_chevron_left",
        "exo_styled_controls_overflow_show": "exo_ic_chevron_right",
        "exo_styled_controls_pause": "exo_ic_pause_circle_filled",
        "exo_styled_controls_play": "exo_ic_play_circle_filled",
        "exo_styled_controls_previous": "exo_ic_skip_previous",
        "exo_styled_controls_repeat_all": "exo_icon_repeat_all",
        "exo_styled_controls_repeat_off": "exo_icon_repeat_off",
        "exo_styled_controls_repeat_one": "exo_icon_repeat_one",
        "exo_styled_controls_rewind": "exo_ic_rewind",
        "exo_styled_controls_settings": "exo_ic_settings",
        "exo_styled_controls_shuffle_off": "exo_icon_shuffle_off",
        "exo_styled_controls_shuffle_on": "exo_icon_shuffle_on",
        "exo_styled_controls_speed": "exo_ic_speed",
        "exo_styled_controls_subtitle_off": "exo_ic_subtitle_off",
        "exo_styled_controls_subtitle_on": "exo_ic_subtitle_on",
        "exo_styled_controls_vr": "exo_icon_vr",
    }
    p = f"{base}/res/values/drawables.xml"
    if os.path.exists(p):
        s = rd(p)
        c = 0
        for n, t in aliases.items():
            o = f'<drawable name="{n}" />'
            r = f'<drawable name="{n}">@drawable/{t}</drawable>'
            if o in s:
                s = s.replace(o, r)
                c += 1
        wr(p, s)
        print(f"  [OK] exo aliases restored ({c})")
    else:
        print("  [SKIP] drawables.xml missing")

    print("=== RESOURCE MONITORS ===")
    # 354.1 removed the DeviceResourceUsageManager / PerformanceTracing /
    # JankStatsAggregator classes from the dex. Their JS consumers are stubbed
    # in patch_js, so the sampling has nothing left to feed.
    print("  [SKIP] native resource/jank monitors removed in 354.1")
    # EmojiCompat: Discord uses it zero times, but AndroidX Startup still
    # initialises it and, after the first activity resumes, posts a load that
    # can reach the Google Fonts provider. 354.1's observer is `t2/j`; stubbing
    # `onResume` keeps the singleton built (so `EmojiCompat.get()` cannot
    # throw) while skipping the load.
    emoji = sfile(base, "t2/j.smali")
    if os.path.exists(emoji):
        noop(
            emoji,
            ".method public final onResume(Landroidx/lifecycle/v;)V",
            "EmojiCompatInitializer load (Google Fonts provider IPC)",
        )
    else:
        print("  [SKIP] EmojiCompat initializer observer not found")

    patch_call_path_overhead(base)
    patch_sentry_breadcrumb_facade(base)
    patch_sentry_native_libs(base)

    print("=== PERF EXPERIMENTS ===")
    print("  [SKIP] experiment pins dropped - stock experiments are kept")

    print("=== FCM / NOTIFICATIONS ===")
    print(
        "  [KEEP] FirebaseMessaging.getToken() left stock -> push works again"
    )
    print("  [KEEP] firebase datatransport components left stock")

    print("=== RETIRED TARGETS (reported, not silently missed) ===")
    for label in (
        "Spotify activity filter: the 354.1 filter shape changed; "
        "network blocking and SpotifyTrack stay active",
        "Floating nav Quests button: 354.1's FloatingNav no longer builds it",
        "Native MonitoringAgent: removed from the 354.1 dex",
    ):
        print(f"  [SKIP] {label}")

    print(f"\n=== CORE DONE: {ok} OK, {fail} FAIL ===")
    return 1 if fail else 0


if __name__ == "__main__":
    sys.exit(main())
