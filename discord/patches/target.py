#!/usr/bin/env python3
"""Current Android target metadata from manifest.json.

Every patcher and gate reads the target here. A Discord bump updates the
target object and the obfuscated recipes instead of renaming scripts, builds
or docs.
"""

import json
import os
import re

HERE = os.path.dirname(os.path.abspath(__file__))
MANIFEST = os.path.join(HERE, "manifest.json")


def load():
    with open(MANIFEST, encoding="utf-8") as source:
        return json.load(source)["target"]


def build_version(base):
    try:
        with open(os.path.join(base, "apktool.yml"), encoding="utf-8") as source:
            match = re.search(
                r"^\s*versionCode:\s*['\"]?(\d+)", source.read(), re.M
            )
        return match.group(1) if match else None
    except OSError:
        return None


def require_version(base, indent="  "):
    """True when `base` is the current Android target."""
    target = load()
    got = build_version(base)
    expected = str(target["version_code"])
    if got != expected:
        print(
            f"{indent}[FAIL] unsupported Discord build {got or 'unknown'}; "
            f"expected the current Android target ({expected})"
        )
        return False
    return True


def hex_int(value):
    return int(value, 16) if isinstance(value, str) else int(value)
