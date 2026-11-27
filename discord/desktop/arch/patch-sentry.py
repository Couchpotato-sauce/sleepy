#!/usr/bin/env python3
"""Point Desktop Phoenix's embedded Sentry DSN at an unresolvable host.

Desktop Phoenix 2233 carries its crash-reporting DSN as a literal in the main
binary. The crash handler receives it from the app, so one edit covers both.
The replacement keeps the URL valid and the same length, which avoids moving
any string-table offsets; only the host is changed. The bytes are checked
before writing, so a different build fails loudly instead of shipping a
half-patched client.

Usage: patch-sentry.py <discord-phoenix binary>
"""

import sys

DSN = b"https://bf46dfc4bf056a8290a99b9d2b0a93fe@o64374.ingest.us.sentry.io/4512273212899328"
# Same length as "o64374.ingest.us.sentry.io" (26 bytes).
HOST = b"o64374.ingest.us.sentry.io"
UNRESOLVED = b"unresolved.invalid.invalid"


def main():
    if len(sys.argv) != 2:
        print("usage: patch-sentry.py <discord-phoenix binary>", file=sys.stderr)
        return 2
    path = sys.argv[1]
    print("=== DESKTOP SENTRY DSN ===")
    try:
        data = bytearray(open(path, "rb").read())
    except OSError as exc:
        print(f"  [FAIL] cannot read {path}: {exc}")
        return 1
    if len(HOST) != len(UNRESOLVED):
        print("  [FAIL] replacement host length changed")
        return 1
    if data.count(DSN.replace(HOST, UNRESOLVED)) == 1:
        print("  [OK] embedded Sentry DSN -> unresolvable host (already patched)")
        return 0
    count = data.count(DSN)
    if count != 1:
        print(f"  [FAIL] expected one embedded Sentry DSN, found {count}")
        return 1
    offset = data.index(DSN)
    data[offset : offset + len(DSN)] = DSN.replace(HOST, UNRESOLVED)
    with open(path, "wb") as handle:
        handle.write(data)
    print(f"  [OK] embedded Sentry DSN -> unresolvable host (offset {offset:#x})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
