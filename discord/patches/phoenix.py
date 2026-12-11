#!/usr/bin/env python3
"""Patch the Discord 359.9 (359209) native privacy sites.

359.9 keeps only the external-reports host as the native egress; the Java,
dex and network rules cover the rest.

Usage: phoenix.py <decompiled-base-dir>
"""

import os
import re
import sys
import tempfile

HOST = "lib/arm64-v8a/liblibdiscord_wasm_host.so"


def write_atomic(path, data):
    """Replace a decoded file without writing through a planted symlink."""
    directory = os.path.dirname(path) or "."
    fd, tmp = tempfile.mkstemp(prefix=".sleepy-", dir=directory)
    try:
        with os.fdopen(fd, "wb") as target:
            target.write(data)
        os.replace(tmp, path)
    except BaseException:
        try:
            os.unlink(tmp)
        except OSError:
            pass
        raise

REPORTS = (
    b"https://phoenix-external-reports.vibeyard.tools",
    b"https://phoenix-external-reports.invalid.invali",
    1,
    "external reports host -> unreachable",
)


def build_version(base):
    try:
        with open(os.path.join(base, "apktool.yml"), encoding="utf-8") as source:
            match = re.search(
                r"^\s*versionCode:\s*['\"]?(\d+)", source.read(), re.M
            )
        return match.group(1) if match else None
    except OSError:
        return None


def main():
    base = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else ".")
    print("=== PHOENIX NATIVE TELEMETRY / LOGS ===")
    version = build_version(base)
    if version != "359209":
        print(
            f"  [FAIL] unsupported Discord build {version or 'unknown'}; "
            "only 359209 is supported"
        )
        return 1
    path = os.path.join(base, HOST)
    if not os.path.exists(path):
        print(f"  [SKIP] {HOST} not present (arm64 build?)")
        return 0
    with open(path, "rb") as source:
        data = bytearray(source.read())
    if data[:4] != b"\x7fELF" or data[4] != 2:
        print("  [FAIL] host library is not ELF64")
        return 1

    needle, replacement, count, label = REPORTS
    found = []
    start = 0
    while (at := data.find(needle, start)) >= 0:
        found.append(at)
        start = at + 1
    if not found:
        if data.count(replacement):
            print(f"  [OK] {label} (already patched)")
            return 0
        print(f"  [FAIL] {label}: {needle!r} not found")
        return 1
    if len(found) != count:
        print(
            f"  [FAIL] {label}: {needle!r} appears {len(found)} time(s), "
            f"expected {count}"
        )
        return 1
    for at in found:
        data[at : at + len(replacement)] = replacement
    print(f"  [OK] {label} ({', '.join(f'{at:#x}' for at in found)})")
    write_atomic(path, data)
    return 0


if __name__ == "__main__":
    sys.exit(main())
