#!/usr/bin/env python3
"""Assert that the patched Android target tree has no known telemetry hosts live.

Usage: test_telemetry_strings.py <decoded-base-dir>
"""
import json
import os
import re
import sys

base = os.path.abspath(sys.argv[1])
here = os.path.dirname(os.path.abspath(__file__))
lib_rs = os.path.join(here, "..", "patches", "native", "quiet-src", "src", "lib.rs")
with open(os.path.join(here, "..", "patches", "manifest.json"), encoding="utf-8") as source:
    target = json.load(source)["target"]
errors = []


def as_int(value):
    return int(value, 0) if isinstance(value, str) else int(value)

def read(rel):
    with open(os.path.join(base, rel), "rb") as source:
        return source.read()

def smali(rel):
    if not os.path.isfile(os.path.join(base, rel)):
        check(False, f"missing {rel}")
        return ""
    return read(rel).decode("utf-8", "replace")

def check(cond, message):
    if not cond:
        errors.append(message)

def body_of(text, signature):
    found = re.findall(r"^\.method [^\n]* " + re.escape(signature)
                       + r"\n(.*?)^\.end method$", text, re.M | re.S)
    check(len(found) == 1, f"missing or duplicate method {signature}")
    return found[0] if len(found) == 1 else ""

for rel in (
    "lib/arm64-v8a/liblibdiscord_wasm_host.so",
    "lib/arm64-v8a/libapp.so",
):
    path = os.path.join(base, rel)
    check(os.path.isfile(path), f"missing {rel}")
    if not os.path.isfile(path):
        continue
    data = read(rel)
    check(
        b"https://phoenix-external-reports.vibeyard.tools" not in data,
        f"live external reports host in {rel}",
    )
    check(
        data.count(b"https://phoenix-external-report.invalid.invalid") >= 1,
        f"external reports host was not rewritten in {rel}",
    )
    if rel.endswith("libapp.so"):
        expiry = target["build_expiry"]
        state_rva = as_int(expiry["state_rva"])
        state_return = bytes.fromhex(expiry["return_not_expiring"])
        check(
            expiry["literal"].encode() in data,
            "build expiry literal missing from libapp.so",
        )
        check(
            data[state_rva : state_rva + len(state_return)] == state_return,
            "libapp.so build expiry state was not patched",
        )

with open(lib_rs, "rb") as source:
    lib_source = source.read()
for host in (
    b"firebaseinstallations.googleapis.com",
    b"firebaseremoteconfig.googleapis.com",
):
    check(
        host + b"\\n" not in lib_source,
        f"native sink host table blocks push: {host.decode()}",
    )

blocked = os.path.join(base, "smali", "oe", "e.smali")
check(os.path.isfile(blocked), "missing patched OkHttp interceptor smali/oe/e.smali")
if os.path.isfile(blocked):
    text = read("smali/oe/e.smali").decode("utf-8", "replace")
    for host in (
        "phoenix-external-reports.vibeyard.tools",
        "firebaselogging",
    ):
        check(host in text, f"OkHttp blocklist missing {host}")
    # Push notification registration needs Firebase Installations and Remote
    # Config; blocking either host silently breaks FCM token registration.
    for host in (
        "firebaseinstallations.googleapis.com",
        "firebaseremoteconfig.googleapis.com",
    ):
        check(host not in text, f"OkHttp blocklist breaks push: {host}")

manifest = read("AndroidManifest.xml").decode("utf-8", "replace")
for needle in (
    "SENTRY_DSN",
    "SentryInitProvider",
    "SentryPerformanceProvider",
    "com.appsflyer.referrer.INSTALL_PROVIDER",
):
    check(needle not in manifest, f"manifest still contains {needle}")
check(
    'android:enabled="true" android:exported="false" '
    'android:name="com.google.android.gms.analytics.' not in manifest,
    "Google Analytics component is still enabled",
)
# Notification registration and push delivery stay with Discord's stock FCM
# path; keep the push service, messaging service and permissions in place.
for needle in (
    "POST_NOTIFICATIONS",
    "RECEIVE_BOOT_COMPLETED",
    "PhoenixPushService",
    "FirebaseMessagingService",
):
    check(needle in manifest, f"manifest lost push component: {needle}")

# §1d: RN devsupport FrameMetrics listener is no-op'd without disturbing
# the R8-multiplexed qf/b branch 0 (Ln20/g) or q3 ProductionWrite commits.
fto_rel = "smali_classes3/com/facebook/react/devsupport/inspector/FrameTimingsObserver.smali"
fto_path = os.path.join(base, fto_rel)
check(os.path.isfile(fto_path), f"missing {fto_rel}")
if os.path.isfile(fto_path):
    fto = read(fto_rel).decode("utf-8", "replace")
    marker = (
        ".method private static final frameMetricsListener$lambda$0("
        "Lcom/facebook/react/devsupport/inspector/FrameTimingsObserver;"
        "Landroid/view/Window;Landroid/view/FrameMetrics;I)V"
    )
    check(fto.count(marker) == 1, "FrameTimingsObserver listener method missing")
    if fto.count(marker) == 1:
        start = fto.index(marker)
        end = fto.index(".end method", start)
        body = fto[start:end]
        check("# Patch: no-op." in body, "FrameTimingsObserver listener was not no-op'd")
        check(
            "Landroid/view/FrameMetrics;->getMetric(I)J" not in body,
            "FrameTimingsObserver listener still reads FrameMetrics",
        )

pfb_rel = "smali/qf/b.smali"
pfb_path = os.path.join(base, pfb_rel)
check(os.path.isfile(pfb_path), f"missing {pfb_rel}")
if os.path.isfile(pfb_path):
    pfb = read(pfb_rel).decode("utf-8", "replace")
    check("check-cast p1, Ln20/g;" in pfb, "qf/b.smali n20/g branch missing or altered")
    check("FrameTimingsObserver;->c(" in pfb, "qf/b.smali FrameTimingsObserver branch altered")

q3_rel = "smali/com/discord/nativeapp/modules/q3.smali"
q3_path = os.path.join(base, q3_rel)
check(os.path.isfile(q3_path), f"missing {q3_rel}")
if os.path.isfile(q3_path):
    q3 = read(q3_rel).decode("utf-8", "replace")
    check('"FrameTrace"' in q3, "q3.smali FrameTrace anchor missing")
    check(
        q3.count("Landroid/content/SharedPreferences$Editor;->commit()Z") == 3,
        "q3.smali ProductionWrite commit() count changed from 3",
    )

# React masked playback still uses ng/j and ng/f; the live call video
# surface is voice/l6 -> voice/pa (checked below).
mgi_rel = "smali/ng/j.smali"
mge_rel = "smali/ng/f.smali"
check(os.path.isfile(os.path.join(base, mgi_rel)), f"missing {mgi_rel}")
check(os.path.isfile(os.path.join(base, mge_rel)), f"missing {mge_rel}")
if os.path.isfile(os.path.join(base, mgi_rel)):
    mgi = read(mgi_rel).decode("utf-8", "replace")
    check("new-instance v1, Landroid/view/TextureView;" in mgi, "ng/j.smali TextureView constructor moved")
if os.path.isfile(os.path.join(base, mge_rel)):
    mge = read(mge_rel).decode("utf-8", "replace")
    check(
        "Landroid/view/Surface;-><init>(Landroid/graphics/SurfaceTexture;)V" in mge,
        "ng/f.smali Surface(SurfaceTexture) constructor moved",
    )

# The current target call video factory and live texture teardown path.
native = "smali/com/discord/nativeapp/"
voice = native + "voice/"
factory = smali(native + "leyline/wc.smali")
for kind, impl in (("video", "com/discord/nativeapp/voice/l6"), ("maskedVideo", "vh/e")):
    branch = re.search(r'const-string \w+, "' + kind + r'"(.*?)(?:\n    :sswitch_|\n\.end method)', factory, re.S)
    check(branch and f"new-instance p0, L{impl};" in branch[1], f"{kind} factory changed")

check("Lcom/discord/nativeapp/voice/l6;->setStreamId(Ljava/lang/String;)V"
      in smali("smali/th/q1.smali"), "video stream binding changed")
check("Lcom/discord/nativeapp/voice/pa;-><init>(Landroid/content/Context;)V"
      in smali(voice + "l6.smali"), "live texture view changed")
texture = smali(voice + "pa.smali")
available = body_of(texture, "onSurfaceTextureAvailable(Landroid/graphics/SurfaceTexture;II)V")
destroy = body_of(texture, "onSurfaceTextureDestroyed(Landroid/graphics/SurfaceTexture;)Z")
check(available.count("Landroid/view/Surface;-><init>(Landroid/graphics/SurfaceTexture;)V") == 1
      and "Lag/w0;->u(Landroid/view/Surface;)V" in available, "live surface binding changed")
check("AtomicInteger;->incrementAndGet()I" in destroy and "VideoTiles;->v0(" in destroy,
      "live surface teardown changed")
check("VideoTiles;->N(JJLandroid/view/Surface;)Z"
      in body_of(smali("smali/ag/w0.smali"), "u(Landroid/view/Surface;)V"),
      "tile surface setter changed")
check("->nativeVideoTileSetSurface(JJLandroid/view/Surface;)Z"
      in smali("smali/com/discord/media/VideoTiles.smali"), "native tile setter changed")
pip = smali(voice + "qb.smali")
for method in ("enterPictureInPictureMode", "setPictureInPictureParams"):
    check(f"Landroid/app/Activity;->{method}(" in pip, f"PiP {method} missing")
for activity in ("com.discord.main.MainActivity", "com.discord.nativeapp.MainActivity"):
    entries = [e for e in re.findall(r"<activity\b[^>]*>", manifest)
               if f'android:name="{activity}"' in e]
    check(len(entries) == 1 and 'android:supportsPictureInPicture="true"' in entries[0],
          f"PiP disabled or activity changed for {activity}")

# Every Rust u16 UI prop constant must still match the decoded target table.
table = smali("smali/th/p2.smali")
pairs = re.findall(r'const-string (v\d+), "(\w+)"\s+(?:\.line \d+\s+)*'
                   r'const/(?:4|16) (v\d+), (0x[0-9a-f]+)\s+(?:\.line \d+\s+)*'
                   r'aput-object \1, v1, \3', table)
slots = {}
for _, name, _, num in pairs:
    slots.setdefault(name, []).append(int(num, 16))
check(len(pairs) >= 1039, f"sh/o2.smali prop table shrank to {len(pairs)} entries")
special = {
    "ID_PROP": "id",
    "NATIVE_ID": "nativeID",
    "ACCESSIBILITY_ROLE_DESC": "accessibilityRoleDescription",
    "PRESS_EVENT": "press",
    "ACCESSIBILITY_GRID": "accessibilityGrid",
}
if os.path.isfile(lib_rs):
    src = open(lib_rs, encoding="utf-8").read()
    consts = re.findall(r"^const (\w+): u16 = (\d+);", src, re.M)
    check(len(consts) >= 66, f"lib.rs prop constants shrank to {len(consts)}")
    for name, val in consts:
        parts = name.lower().split("_")
        guess = parts[0] + "".join(p.capitalize() for p in parts[1:])
        prop = special.get(name, guess)
        check(slots.get(prop) == [int(val)],
              f"wire slot drift for {name} -> {prop} at {val}")
    haptic = re.search(r"const HAPTIC: \[u16; 6\] = \[([^\]]+)\];", src)
    check(haptic is not None, "lib.rs HAPTIC table missing")
    if haptic:
        values = [int(x.strip()) for x in haptic.group(1).split(",")]
        names = [pairs_name for pairs_name in
                 ("haptic", "haptics", "longPressHaptic", "startHaptic", "stepHaptic", "dropHaptic")]
        check(values == [slots.get(n, [None])[0] for n in names],
              "haptic prop slots moved")
else:
    check(False, "lib.rs missing for prop table check")

app = read("lib/arm64-v8a/libapp.so")
for literal in (
    b"orb-wallet-entry", b"guild-profile-upsell", b"guild-cap-upsell",
    b"voice-panel-drawer-fill", b"tile-overlay-portal", b"soundboard-upsell",
    b"premium-upsell-stream-hero", b"passkey-upsell", b"forum-tag-pill",
    b"guild-tag-badge", b"reply-guild-tag", b"server-tag-row-chiplet",
):
    check(literal in app, f"recheck mobile UI literal {literal.decode()}")
del app

# Server/clan tags use the legacy clan getters. The generic Message.getTag*
# fields feed APP/BOT/SYSTEM badges (MessageTagView) and must stay unpatched,
# as must the independent OP fallback.
msg_path = os.path.join(base, "smali/com/discord/chat/bridge/Message.smali")
check(os.path.isfile(msg_path), "missing native Message model smali")
if os.path.isfile(msg_path):
    msg = read("smali/com/discord/chat/bridge/Message.smali").decode("utf-8", "replace")
    gated = (
        ("getClanTag", "clanTag", "Ljava/lang/String;", 1),
        ("getClanBadgeUrl", "clanBadgeUrl", "Ljava/lang/String;", 1),
        ("getClanTagGuildId-qOKuAAo", "clanTagGuildId", "Lcom/discord/primitives/GuildId;", 1),
        ("getAvatarDecorationURL", "avatarDecorationURL", "Ljava/lang/String;", 2),
        ("getDisplayNameStyles", "displayNameStyles", "Lia/c;", 2),
    )
    for getter, field, desc, mask in gated:
        decl = f".method public final {getter}(){desc}"
        check(msg.count(decl) == 1, f"native message accessor missing or duplicated: {getter}")
        if msg.count(decl) == 1:
            start = msg.index(decl)
            end = msg.index(".end method", start)
            body = msg[start:end]
            instructions = [line.strip() for line in body.splitlines()
                            if line.strip() and not line.lstrip().startswith((".", "#"))]
            check(instructions == [
                "sget v0, Ldev/sleepy/discord/SleepySettingsActivity;->nativeCosmeticFlags:I",
                f"and-int/lit8 v0, v0, {mask:#x}",
                "if-eqz v0, :stock",
                "const/4 v0, 0x0",
                "return-object v0",
                ":stock",
                f"iget-object v0, p0, Lcom/discord/chat/bridge/Message;->{field}:{desc}",
                "return-object v0",
            ], f"wrong flag, branch or fallback in {getter}")
    for getter, field, desc in (
        ("getTagAccessibilityLabel", "tagAccessibilityLabel", "Ljava/lang/String;"),
        ("getTagBackgroundColor", "tagBackgroundColor", "Ljava/lang/Integer;"),
        ("getTagIconUrl", "tagIconUrl", "Ljava/lang/String;"),
        ("getTagText", "tagText", "Ljava/lang/String;"),
        ("getTagTextColor", "tagTextColor", "Ljava/lang/Integer;"),
        ("getTagType", "tagType", "Ljava/lang/String;"),
        ("getTagVerified", "tagVerified", "Ljava/lang/Boolean;"),
    ):
        decl = f".method public final {getter}(){desc}"
        check(msg.count(decl) == 1, f"generic message accessor missing: {getter}")
        if msg.count(decl) == 1:
            start = msg.index(decl)
            end = msg.index(".end method", start)
            body = msg[start:end]
            check("nativeCosmeticFlags" not in body,
                  f"generic APP/BOT badge accessor was gated: {getter}")
            check(f"iget-object v0, p0, Lcom/discord/chat/bridge/Message;->{field}:{desc}" in body,
                  f"generic accessor field changed: {getter}")
    op = body_of(msg, "getOpTagText()Ljava/lang/String;")
    check("->opTagText:Ljava/lang/String;" in op and "nativeCosmeticFlags" not in op,
          "recheck the independent OP badge")
    view = smali("smali/com/discord/chat/presentation/message/MessageView.smali")
    for getter, count in (("getOpTagText", 2), ("getTagText", 2), ("getClanTag", 4)):
        check(view.count(f"Message;->{getter}()") == count, f"recheck MessageView {getter}")
    labels = smali("smali/hc/y.smali")
    check("Message;->getTagAccessibilityLabel()" in labels and "Message;->getTagText()" in labels,
          "recheck message tag accessibility path")

if errors:
    for error in errors:
        print(f"[FAIL] {error}")
    raise SystemExit(1)
print("[OK] telemetry, UI schema and accessor assertions passed")
