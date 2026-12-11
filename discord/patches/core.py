#!/usr/bin/env python3
"""Core patch set for Discord 359.9 Alpha (versionCode 359209).

359.9 ships the Phoenix native client behind an access gate. The unlock stage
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

The only Hermes edit left is the length-preserving Sentry DSN replacement;
there are no function-body stubs on 359.9.

Usage: core.py <decompiled-base-dir>
"""

import hashlib
import json
import os
import re
import shutil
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

SMALI_DIRS = ["smali", "smali_classes2", "smali_classes3", "smali_classes4"]
_SMALI_DIRS_CACHE = {}


def smali_dirs(base):
    """Every ``smali*`` directory in this tree, in dex order.

    A build that adds ``smali_classes5`` must not make ``sfile`` miss a class.
    The static list stays as the fallback for callers that have no tree. The
    directory list does not change during one patch run, so cache it per tree.
    """
    cached = _SMALI_DIRS_CACHE.get(base)
    if cached is not None:
        return list(cached)
    found = tuple(
        sorted(
            d
            for d in os.listdir(base)
            if d == "smali" or re.fullmatch(r"smali_classes\d+", d)
        )
    )
    _SMALI_DIRS_CACHE[base] = found
    return list(found or SMALI_DIRS)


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
    """Replace a decoded tree file atomically.

    A crash leaves the old file intact; the exclusive temp name means another
    process cannot pre-create the path; ``os.replace`` replaces a symlink
    instead of writing through it.
    """
    directory = os.path.dirname(p) or "."
    fd, tmp = tempfile.mkstemp(prefix=".sleepy-", dir=directory)
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            f.write(s)
        os.replace(tmp, p)
    except BaseException:
        try:
            os.unlink(tmp)
        except OSError:
            pass
        raise


def wb(p, b):
    """Replace a decoded binary file atomically, without following a symlink."""
    directory = os.path.dirname(p) or "."
    fd, tmp = tempfile.mkstemp(prefix=".sleepy-", dir=directory)
    try:
        with os.fdopen(fd, "wb") as f:
            f.write(b)
        os.replace(tmp, p)
    except BaseException:
        try:
            os.unlink(tmp)
        except OSError:
            pass
        raise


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
        # The Hermes footer is a format checksum, not a security use.
        if hashlib.sha1(data[:-20], usedforsecurity=False).digest() != data[-20:]:
            with open(path, "wb") as f:
                f.write(data[:-20] + hashlib.sha1(data[:-20], usedforsecurity=False).digest())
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
    data = data[:-20] + hashlib.sha1(data[:-20], usedforsecurity=False).digest()
    wb(path, data)
    ok += 1
    print(
        f"  [OK] JS Sentry DSN nulled in place ({len(orig)} bytes, offsets preserved, footer rehashed)"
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



def patch_chat_cosmetic_accessors(base):
    """Use the Rust settings bits on Android's separate native message binder."""
    global ok, fail
    desc = "Lcom/discord/chat/bridge/Message;"
    path = sfile(base, "com/discord/chat/bridge/Message.smali")
    if not os.path.exists(path):
        print("  [FAIL] native message model missing")
        fail += 1
        return
    text = rd(path)
    updated = text
    targets = (
        ("getClanTag", "clanTag", "Ljava/lang/String;", 1),
        ("getClanBadgeUrl", "clanBadgeUrl", "Ljava/lang/String;", 1),
        ("getClanTagGuildId-qOKuAAo", "clanTagGuildId", "Lcom/discord/primitives/GuildId;", 1),
        ("getAvatarDecorationURL", "avatarDecorationURL", "Ljava/lang/String;", 2),
        ("getDisplayNameStyles", "displayNameStyles", "Lga/c;", 2),
    )
    for getter, field, type_, mask in targets:
        decl = f".method public final {getter}(){type_}"
        read = f"    iget-object v0, p0, {desc}->{field}:{type_}"
        replacement = f"""{decl}
    .locals 1

    sget v0, Ldev/sleepy/discord/SleepySettingsActivity;->nativeCosmeticFlags:I
    and-int/lit8 v0, v0, {mask:#x}
    if-eqz v0, :stock
    const/4 v0, 0x0
    return-object v0

    :stock
{read}
    return-object v0
.end method"""
        if text.count(replacement) == 1:
            continue
        # All five original accessors are nullable field reads. Do not stub
        # a method that does more work (or a field that changed descriptor).
        meta = r"(?:\n|    \.line \d+\n)*"
        original = re.compile(
            rf"^{re.escape(decl)}\n    \.locals 1\n{meta}"
            rf"{re.escape(read)}\n{meta}    return-object v0\n\.end method$",
            re.M,
        )
        if len(list(original.finditer(text))) != 1:
            print(f"  [FAIL] native chat cosmetic accessor changed: {getter}")
            fail += 1
            return
        updated = original.sub(lambda _: replacement, updated, count=1)
    if text != updated:
        wr(path, updated)
    for getter, _, _, _ in targets:
        print(f"  [OK] native chat cosmetic flag: {getter}")
    ok += len(targets)


def main():
    global ok, fail
    base = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else DEFAULT_BASE)

    version = re.search(
        r"^\s*versionCode:\s*['\"]?(\d+)",
        rd(os.path.join(base, "apktool.yml")),
        re.M,
    )
    version_code = version.group(1) if version else None
    if version_code != "359209":
        print(
            f"  [FAIL] unsupported Discord build {version_code or 'unknown'}; "
            "only 359209 is supported"
        )
        return 1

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
    # Android 17 DP leaves SystemUI's PiP overlay and dim layers stuck after
    # a call PiP transition: audio keeps running, the activity stays focused
    # and fullscreen, but the screen shows a dim PiP scrim. Disabling PiP
    # removes the transition that triggers it.
    if ' android:supportsPictureInPicture="true"' in s:
        s = s.replace(
            ' android:supportsPictureInPicture="true"',
            ' android:supportsPictureInPicture="false"',
        )
        print("  [OK] Android PiP disabled")
    else:
        print("  [SKIP] Android PiP already disabled")
    # With the manifest flag off, Activity.enterPictureInPictureMode throws.
    # fb.h still builds the black VoicePipCover and calls it from
    # onUserLeaveHint, so a pause during the failure fallback can leave the
    # cover visible. Skip the PiP entry entirely while the manifest forbids it.
    if 'android:supportsPictureInPicture="false"' in s:
        noop(
            sfile(base, "com/discord/nativeapp/voice/fb.smali"),
            ".method public static h(Lcom/discord/nativeapp/MainActivity;)V",
            "voice PiP entry disabled with the manifest",
        )
        # The React call path adds an opaque fullscreen cover before it tries
        # PiP. With the manifest flag off the attempt fails and the setActive
        # callback only rejects its promise, so the cover stayed on top and
        # blanked the call. Reject the callback and run the normal cleanup.
        method_replace(
            sfile(base, "com/discord/external_pip/ExternalPipModule.smali"),
            ".method private final enterPipMode(ZLkotlin/jvm/functions/Function1;)V",
            """.method private final enterPipMode(ZLkotlin/jvm/functions/Function1;)V
    .locals 2
    # Patch: PiP is disabled by the manifest; settle the caller and clean up.
    new-instance v0, Ljava/lang/Exception;
    const-string v1, "PiP disabled."
    invoke-direct {v0, v1}, Ljava/lang/Exception;-><init>(Ljava/lang/String;)V
    invoke-static {v0}, Lu1/e;->l(Ljava/lang/Throwable;)Lw40/m;
    move-result-object v0
    new-instance v1, Lw40/n;
    invoke-direct {v1, v0}, Lw40/n;-><init>(Ljava/lang/Object;)V
    invoke-interface {p2, v1}, Lkotlin/jvm/functions/Function1;->invoke(Ljava/lang/Object;)Ljava/lang/Object;
    const/4 v0, 0x0
    invoke-direct {p0, v0}, Lcom/discord/external_pip/ExternalPipModule;->onPipModeChanged(Z)V
    return-void
.end method""",
            "ExternalPip entry disabled with the manifest",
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
    dead_permissions = [
        "android.permission.READ_CONTACTS",
        "com.google.android.finsky.permission.BIND_GET_INSTALL_REFERRER_SERVICE",
        "android.permission.ACCESS_ADSERVICES_ATTRIBUTION",
        "com.huawei.appmarket.service.commondata.permission.GET_COMMON_DATA",
        "com.samsung.android.mapsagent.permission.READ_APP_INFO",
    ]
    for perm in dead_permissions:
        s = re.sub(
            rf'\s*<uses-permission[^>]*android:name="{re.escape(perm)}"[^>]*/>',
            "",
            s,
        )
    for perm in dead_permissions:
        if f'android:name="{perm}"' in s:
            print(f"  [FAIL] {perm} survived the manifest cleanup")
            fail += 1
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
            print("  [OK] JSWatchdogManager.updateStallTime guard")
        else:
            print("  [SKIP] JSWatchdogManager guard (pattern changed)")
    else:
        print("  [SKIP] JSWatchdogManager (not present)")
    # The 359.9 release keeps the ring in u and its init config in a0.
    ring_class, ring_config = "u", "a0"
    ring = sfile(base, f"com/discord/crash_reporting/{ring_class}.smali")
    noop_sig(
        ring,
        "(Ljava/lang/String;JLjava/lang/String;Ljava/util/Map;Ljava/util/List;)V",
        "TelemetryRing.append",
    )
    noop_sig(
        ring,
        f"(Landroid/content/ContextWrapper;Lcom/discord/crash_reporting/{ring_config};)V",
        "TelemetryRing.init (dead DB open + full scan)",
    )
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
        # MonitoringAgent is gone from the dex: the metric-monitor package now
        # ships only its React module, whose listener methods are stubbed below.
        # The JS-side `MonitoringAgent.increment` path has no native target left
        # on 359.9, so the collection path stays dead.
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
    # the JS side has no native recorder left to feed.
    print("  [SKIP] FrameMetricsAggregator/JankSessionRecorder removed in 354.1")

    print("=== AUDIT ROUND 2: shared OkHttp disk cache ===")
    # React Native 354.1 no longer ships OkHttpClientProvider; its client is
    # built in `oa/a` from an obfuscated builder. There is no per-provider
    # cache to memoise any more, so the patch is retired.
    print("  [SKIP] OkHttpClientProvider removed in 354.1 (cache patch retired)")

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
    print("  [SKIP] 359.9 uses the native sink; the legacy Hermes stub tables are gone")

    print("=== NATIVE CHAT COSMETICS ===")
    patch_chat_cosmetic_accessors(base)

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
    # JankStatsAggregator classes from the dex, so the sampling has nothing
    # left to feed.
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
