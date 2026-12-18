"""Verify the assembled Android Message getters in a locally built unsigned APK.

Usage: verify_dex.py path/to/unsigned.apk

Server/clan tags use the three legacy clan getters (mask 1). The seven generic
Message.getTag* getters render APP/BOT/SYSTEM badges and must remain plain
field reads, as must the independent OP fallback.
"""
import re
import struct
import sys
import zipfile


def require(condition, target):
    if not condition:
        raise SystemExit(f"[FAIL] recheck {target}")


def inspect_class(data, owner):
    def u32(offset):
        return struct.unpack_from("<I", data, offset)[0]

    def u16(offset):
        return struct.unpack_from("<H", data, offset)[0]

    def leb(pos):
        result = 0
        for shift in range(0, 35, 7):
            byte = data[pos]
            pos += 1
            result |= (byte & 127) << shift
            if byte < 128:
                return result, pos
        raise ValueError("invalid ULEB128")

    def string(index):
        pos = leb(u32(u32(60) + 4 * index))[1]
        return data[pos:data.index(b"\0", pos)].decode("utf-8", "replace")

    def descriptor(index):
        return string(u32(u32(68) + 4 * index))

    def resolve(index, fields):
        pos = u32(84 if fields else 92) + 8 * index
        name = string(u32(pos + 4))
        desc = u16(pos + 2)
        if not fields:
            proto = u32(76) + 12 * desc
            if u32(proto + 8):
                return name, None
            desc = u32(proto + 4)
        return name, (descriptor(u16(pos)), descriptor(desc))

    def field(index):
        name, (cls, desc) = resolve(index, True)
        return cls, name, desc

    matches = [p for p in range(u32(100), u32(100) + 32 * u32(96), 32)
               if descriptor(u32(p)) == owner]
    if len(matches) != 1:
        return None
    pos = u32(matches[0] + 24)
    sizes = []
    for _ in range(4):
        count, pos = leb(pos)
        sizes.append(count)
    statics, methods = {}, {}
    for kind, count in enumerate(sizes):
        index = 0
        for _ in range(count):
            delta, pos = leb(pos)
            index += delta
            access, pos = leb(pos)
            if kind == 0:
                statics[field(index)] = access
            if kind < 2:
                continue
            code, pos = leb(pos)
            name, signature = resolve(index, False)
            if code and signature and name.startswith("get"):
                units = struct.unpack_from(f"<{u32(code + 12)}H", data, code + 16)
                methods.setdefault(name, []).append((signature, u16(code), u16(code + 2), units))
    return statics, methods, field


MODEL = "Lcom/discord/chat/bridge/Message;"
SETTINGS = "Ldev/sleepy/discord/SleepySettingsActivity;"
FLAGS = (SETTINGS, "nativeCosmeticFlags", "I")
STRING = "Ljava/lang/String;"
INTEGER = "Ljava/lang/Integer;"
GATED = {
    "getClanTag": (1, "clanTag", STRING),
    "getClanBadgeUrl": (1, "clanBadgeUrl", STRING),
    "getClanTagGuildId-qOKuAAo": (1, "clanTagGuildId", "Lcom/discord/primitives/GuildId;"),
    "getAvatarDecorationURL": (2, "avatarDecorationURL", STRING),
    "getDisplayNameStyles": (2, "displayNameStyles", "Lia/c;"),
}
PLAIN = {
    "getTagAccessibilityLabel": ("tagAccessibilityLabel", STRING),
    "getTagBackgroundColor": ("tagBackgroundColor", INTEGER),
    "getTagIconUrl": ("tagIconUrl", STRING),
    "getTagText": ("tagText", STRING),
    "getTagTextColor": ("tagTextColor", INTEGER),
    "getTagType": ("tagType", STRING),
    "getTagVerified": ("tagVerified", "Ljava/lang/Boolean;"),
    "getOpTagText": ("opTagText", STRING),
}


def verify(apk_path):
    with zipfile.ZipFile(apk_path) as apk:
        names = [n for n in apk.namelist() if re.fullmatch(r"classes\d*\.dex", n)]
        require("classes.dex" in names, "classes.dex")
        parsed = inspect_class(apk.read("classes.dex"), MODEL)
        require(parsed is not None, "native Message class")
        _, methods, field = parsed
        settings = None
        dex_name = None
        for name in names:
            check = inspect_class(apk.read(name), SETTINGS)
            if check is not None:
                settings, dex_name = check, name
                break
        require(settings is not None, "SleepySettingsActivity dex")
        fields, _, _ = settings
        require(fields.get(FLAGS) == 0x49, f"public static volatile nativeCosmeticFlags ({dex_name})")

        for getter, (mask, field_name, desc) in GATED.items():
            candidates = methods.get(getter, [])
            require(len(candidates) == 1, getter)
            sig, registers, incoming, words = candidates[0]
            require(sig == (MODEL, desc) and registers == 2 and incoming == 1, getter)
            require(len(words) == 11 and words[0] == 0x60 and field(words[1]) == FLAGS, getter)
            require(words[2:8] == (0xdd, mask << 8, 0x38, 4, 0x12, 0x11), getter)
            require(words[8] & 0xff == 0x54 and field(words[9]) == (MODEL, field_name, desc)
                    and words[10] == 0x11, getter)

        for getter, (field_name, desc) in PLAIN.items():
            candidates = methods.get(getter, [])
            require(len(candidates) == 1, getter)
            sig, registers, incoming, words = candidates[0]
            require(sig == (MODEL, desc) and registers == 2 and incoming == 1, getter)
            require(len(words) == 3 and words[0] & 0xff == 0x54
                    and field(words[1]) == (MODEL, field_name, desc) and words[2] == 0x11,
                    f"{getter} must stay a plain read (APP/BOT badges and OP fallback)")
    print(f"[OK] 3 clan + 2 decoration getters gated, 7 generic + OP getters plain ({dex_name})")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit("Usage: verify_dex.py <unsigned.apk>")
    verify(sys.argv[1])
