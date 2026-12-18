#!/usr/bin/env python3
"""Patch the current Android target's native privacy sites.

The target keeps only the external-reports host as the native egress; the
Java, dex and network rules cover the rest.

Usage: phoenix.py <decompiled-base-dir>
"""

import os
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)
import target as target_info

HOSTS = (
    "lib/arm64-v8a/liblibdiscord_wasm_host.so",
    "lib/arm64-v8a/libapp.so",
)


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
    b"https://phoenix-external-report.invalid.invalid",
    1,
    "external reports host -> unreachable",
)
OLD_REPLACEMENTS = (
    b"https://phoenix-external-reports.invalid.invali",
)


def main():
    base = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else ".")
    print("=== PHOENIX NATIVE TELEMETRY / LOGS ===")
    if not target_info.require_version(base, "  "):
        return 1
    status = 0
    for host in HOSTS:
        path = os.path.join(base, host)
        if not os.path.exists(path):
            print(f"  [FAIL] {host} missing")
            status = 1
            continue
        with open(path, "rb") as source:
            data = bytearray(source.read())
        if data[:4] != b"\x7fELF" or data[4] != 2:
            print(f"  [FAIL] {host} is not ELF64")
            status = 1
            continue
        needle, replacement, count, label = REPORTS
        found = []
        start = 0
        while (at := data.find(needle, start)) >= 0:
            found.append(at)
            start = at + 1
        if not found:
            if data.count(replacement):
                print(f"  [OK] {host}: {label} (already patched)")
                continue
            migrated = [old for old in OLD_REPLACEMENTS if data.count(old)]
            if migrated and all(len(old) == len(replacement) for old in migrated):
                for old in migrated:
                    data = data.replace(old, replacement)
                write_atomic(path, data)
                print(f"  [OK] {host}: {label} (reserved .invalid TLD)")
                continue
            print(f"  [FAIL] {host}: {label}: {needle!r} not found")
            status = 1
            continue
        if len(found) != count:
            print(
                f"  [FAIL] {host}: {label}: {needle!r} appears {len(found)} time(s), "
                f"expected {count}"
            )
            status = 1
            continue
        if len(needle) != len(replacement):
            print(f"  [FAIL] {host}: {label}: replacement length differs")
            status = 1
            continue
        for at in found:
            data[at : at + len(replacement)] = replacement
        print(f"  [OK] {host}: {label} ({', '.join(f'{at:#x}' for at in found)})")
        write_atomic(path, data)
    return status


if __name__ == "__main__":
    sys.exit(main())
