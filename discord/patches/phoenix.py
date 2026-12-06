#!/usr/bin/env python3
"""Patch the Discord 358.7 (358207) native privacy sites.

358.7 removed the old instruction telemetry flag, the `/beaker` endpoint, the
Adjust and Spotify hosts, the typing route and the `__android_log_write`
import. The external-reports host is the remaining native egress; the Java,
dex and network rules cover the rest.

Usage: phoenix.py <decompiled-base-dir>
"""

import os
import re
import sys

HOST = "lib/arm64-v8a/liblibdiscord_wasm_host.so"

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
    if version != "358207":
        print(
            f"  [FAIL] unsupported Discord build {version or 'unknown'}; "
            "only 358207 is supported"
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
    with open(path, "wb") as target:
        target.write(data)
    return 0


if __name__ == "__main__":
    sys.exit(main())
