#!/usr/bin/env python3
"""Point Desktop Phoenix's embedded crash endpoints at unresolvable hosts.

Desktop Phoenix 2233 carries its Sentry DSN, its errmon error-telemetry
endpoint and its external-reports host as literals in the main binary. The
crash handler receives the DSN from the app, so one edit covers both. Each
replacement keeps the URL/JSON valid and the same length, which avoids moving
any string-table offsets; only the host is changed. The bytes are checked
before writing, so a different build fails loudly instead of shipping a
half-patched client.

Usage: patch_sentry.py <discord-phoenix binary>
"""

import os
import sys
import tempfile

SENTRY_HOST = b"o64374.ingest.us.sentry.io"
SENTRY_UNRESOLVED = b"unresolved.invalid.invalid"
SENTRY_DSN = (
    b"https://bf46dfc4bf056a8290a99b9d2b0a93fe@"
    + SENTRY_HOST
    + b"/4512273212899328"
)
ERRMON_HOST = b"phoenix-errmon.vibeyard.tools"
# Same length as ERRMON_HOST (29 bytes).
ERRMON_UNRESOLVED = b"unresolved.invalid.invalid.xx"
ERRMON_ENDPOINTS = (
    b"https://phoenix-errmon.vibeyard.tools/v1/batch",
    b"https://unresolved.invalid.invalid.xx/v1/batch",
)
EXTERNAL_REPORTS_HOST = b"phoenix-external-reports.vibeyard.tools"
# Same length as EXTERNAL_REPORTS_HOST (39 bytes).
EXTERNAL_REPORTS_UNRESOLVED = b"phoenix-external-reports.invalid.invali"
CREDENTIAL = b'"credential":"'

def restore_hover_emoji(data):
    """Undo the old hover preview redirect when repackaging a 2233 install."""
    start = 0xD770076
    legacy = bytes.fromhex("4180bf58ffffff00e92b020000904d8bb718ffffff")
    if data[start : start + len(legacy)] == legacy:
        data[start + 8 : start + 14] = bytes.fromhex("0f842a020000")
        print("  [OK] restored the stock hover reaction preview")


def scrub_credential(data):
    """Replace the errmon client credential in place with same-length filler.

    The endpoint host is patched separately; the credential is useless once
    the host is dead, but it should not ship in a binary that may be copied.
    Only the credential in the errmon config (the one next to the endpoint)
    is touched.
    """
    for endpoint in ERRMON_ENDPOINTS:
        if data.count(endpoint) != 1:
            continue
        at = data.index(endpoint)
        start = data.rfind(CREDENTIAL, max(0, at - 400), at)
        if start < 0:
            continue
        value = start + len(CREDENTIAL)
        end = data.find(b'"', value)
        if end < 0 or end == value:
            continue
        if not any(byte != ord("x") for byte in data[value:end]):
            print("  [OK] errmon credential -> already scrubbed")
            return True
        data[value:end] = b"x" * (end - value)
        print("  [OK] errmon credential -> scrubbed")
        return True
    print("  [FAIL] errmon credential not found next to the endpoint")
    return False


def replace_once(data, needle, replacement, label):
    """Patch one literal, or confirm it is already patched."""
    if len(needle) != len(replacement):
        print(f"  [FAIL] {label} replacement length changed")
        return False
    if data.count(replacement) == 1 and data.count(needle) == 0:
        print(f"  [OK] {label} -> unresolvable host (already patched)")
        return True
    count = data.count(needle)
    if count != 1:
        print(f"  [FAIL] expected one {label}, found {count}")
        return False
    offset = data.index(needle)
    data[offset : offset + len(needle)] = replacement
    print(f"  [OK] {label} -> unresolvable host (offset {offset:#x})")
    return True


def replace_all(data, needle, replacement, label):
    """Patch every copy of a host, or confirm all copies are patched."""
    if len(needle) != len(replacement):
        print(f"  [FAIL] {label} replacement length changed")
        return False
    count = data.count(needle)
    if count == 0:
        if data.count(replacement) > 0:
            print(f"  [OK] {label} -> unresolvable host (already patched)")
            return True
        print(f"  [FAIL] {label} not found")
        return False
    data[:] = data.replace(needle, replacement)
    print(f"  [OK] {label} -> unresolvable host ({count} copies)")
    return True


def main():
    if len(sys.argv) != 2:
        print("usage: patch_sentry.py <discord-phoenix binary>", file=sys.stderr)
        return 2
    path = sys.argv[1]
    print("=== DESKTOP CRASH ENDPOINTS ===")
    try:
        with open(path, "rb") as source:
            data = bytearray(source.read())
    except OSError as exc:
        print(f"  [FAIL] cannot read {path}: {exc}")
        return 1
    ok = replace_once(
        data,
        SENTRY_DSN,
        SENTRY_DSN.replace(SENTRY_HOST, SENTRY_UNRESOLVED),
        "Sentry DSN",
    )
    ok = replace_once(data, ERRMON_HOST, ERRMON_UNRESOLVED, "errmon endpoint") and ok
    ok = replace_all(
        data,
        EXTERNAL_REPORTS_HOST,
        EXTERNAL_REPORTS_UNRESOLVED,
        "external-reports endpoint",
    ) and ok
    ok = scrub_credential(data) and ok
    if not ok:
        return 1
    restore_hover_emoji(data)
    mode = os.stat(path).st_mode & 0o777
    fd, tmp = tempfile.mkstemp(dir=path.parent, prefix=path.name + ".", suffix=".tmp")
    try:
        with os.fdopen(fd, "wb") as handle:
            handle.write(data)
            handle.flush()
            os.fsync(handle.fileno())
        os.chmod(tmp, mode)
        os.replace(tmp, path)
    except BaseException:
        try:
            os.unlink(tmp)
        except FileNotFoundError:
            pass
        raise
    return 0


if __name__ == "__main__":
    sys.exit(main())
