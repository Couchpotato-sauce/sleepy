#!/usr/bin/env python3
"""Route Discord's native font lookup through the system font.

Phoenix resolves every native Typeface through one static method with a
`Context`, family `String`, style `int` and italic `boolean` descriptor. The
patch inserts a call to the Sleepy settings helper at the top of that method. The helper returns null unless `systemFont` is on, so
the switch in the Sleepy activity controls it without a rebuild.

Usage: system-font.py <decompiled-base-dir>
"""

import os
import re
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)
import target as target_info

NEW_CALL = (
    "invoke-static {p0, p1, p2, p3}, "
    "Ldev/sleepy/discord/SleepySettingsActivity;->systemFontTypeface"
    "(Landroid/content/Context;Ljava/lang/String;IZ)Landroid/graphics/Typeface;"
)
DESCRIPTOR = re.compile(
    r"^\.method public static [\w$]+\(Landroid/content/Context;"
    r"Ljava/lang/String;IZ\)Landroid/graphics/Typeface;[^\n]*$",
    re.M,
)
LOCALS = re.compile(r"^    \.(?:locals|registers) \d+$", re.M)

INJECT = """    invoke-static {p0, p1, p2, p3}, Ldev/sleepy/discord/SleepySettingsActivity;->systemFontTypeface(Landroid/content/Context;Ljava/lang/String;IZ)Landroid/graphics/Typeface;
    move-result-object v0
    if-eqz v0, :sleepy_system_font_default
    return-object v0
    :sleepy_system_font_default
"""


def main() -> int:
    if len(sys.argv) != 2:
        raise SystemExit("usage: system-font.py <decompiled-base-dir>")
    base = os.path.abspath(sys.argv[1])
    if not os.path.isdir(base):
        raise SystemExit(f"[font] no decoded base at {base}")
    if not target_info.require_version(base, "  "):
        return 1

    matches = []
    smali_roots = sorted(
        d
        for d in os.listdir(base)
        if d == "smali" or re.fullmatch(r"smali_classes\d+", d)
    )
    for smali_dir in smali_roots:
        for root, _dirs, files in os.walk(os.path.join(base, smali_dir)):
            for name in files:
                if not name.endswith(".smali"):
                    continue
                path = os.path.join(root, name)
                try:
                    with open(path, "rb") as source:
                        raw = source.read()
                except OSError:
                    continue
                if b"Landroid/content/Context;Ljava/lang/String;IZ)Landroid/graphics/Typeface;" not in raw:
                    continue
                try:
                    text = raw.decode("utf-8")
                except UnicodeDecodeError:
                    continue
                if DESCRIPTOR.search(text):
                    matches.append((path, text))

    if not matches:
        print(f"[FAIL] font: no Typeface resolver with {DESCRIPTOR.pattern!r}")
        return 1
    if len(matches) > 1:
        names = ", ".join(os.path.relpath(path, base) for path, _ in matches)
        print(f"[FAIL] font: {len(matches)} Typeface resolvers matched ({names})")
        return 1

    path, text = matches[0]
    if NEW_CALL in text:
        print("[SKIP] font: the system-font call is already present")
        return 0

    method = DESCRIPTOR.search(text)
    start = method.end()
    method_end = text.find(".end method", start)
    locals_match = LOCALS.search(text, start)
    if not locals_match or method_end < 0 or locals_match.start() > method_end:
        print(f"[FAIL] font: no .locals in {os.path.relpath(path, base)}")
        return 1
    directive = locals_match.group(0).strip().split()
    try:
        count = int(directive[-1])
    except (IndexError, ValueError):
        print(f"[FAIL] font: malformed register directive in {os.path.relpath(path, base)}")
        return 1
    if (directive[0] == ".locals" and count < 1) or (directive[0] == ".registers" and count < 5):
        print(f"[FAIL] font: not enough registers for v0 in {os.path.relpath(path, base)}")
        return 1
    end = locals_match.end()
    patched = text[:end] + "\n" + INJECT + text[end:]
    try:
        directory = os.path.dirname(path) or "."
        fd, tmp = tempfile.mkstemp(prefix=".sleepy-", dir=directory)
        try:
            with os.fdopen(fd, "w", encoding="utf-8") as target:
                target.write(patched)
            os.replace(tmp, path)
        except BaseException:
            try:
                os.unlink(tmp)
            except OSError:
                pass
            raise
    except OSError as error:
        print(f"[FAIL] font: {error}")
        return 1
    print(
        "[OK] font: hooked "
        f"{os.path.relpath(path, base)}; the Sleepy switch controls it"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
