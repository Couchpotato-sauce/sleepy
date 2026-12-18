#!/usr/bin/env python3
"""Fail closed when a built APK contains a Sleepy JavaScript host or plugin."""

import re
import sys
import zipfile

PLUGIN_NAME = re.compile(
    r"(?:^|/)(?:libplg\.js\.so|.*quickjs.*|.*rquickjs.*|.*\.(?:js|mjs|cjs))$",
    re.IGNORECASE,
)
NATIVE_NAME = re.compile(r"\.so$", re.IGNORECASE)
ENGINE = (b"quickjs", b"rquickjs", b"js_newruntime", b"js_newcontext", b"js_eval")
REQUIRED = "lib/arm64-v8a/libplg.so"


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: check-no-js.sh <apk>", file=sys.stderr)
        return 2
    apk = sys.argv[1]
    try:
        with zipfile.ZipFile(apk) as archive:
            entries = archive.infolist()
            names = [entry.filename for entry in entries]
            matches = [name for name in names if PLUGIN_NAME.search(name)]
            if matches:
                print(f"JavaScript host or plugin file found in {apk}", file=sys.stderr)
                for name in matches:
                    print(name, file=sys.stderr)
                return 1
            if names.count(REQUIRED) != 1:
                print(
                    f"native sink {REQUIRED} must appear exactly once in {apk}",
                    file=sys.stderr,
                )
                return 1
            for entry in entries:
                if entry.is_dir() or not NATIVE_NAME.search(entry.filename):
                    continue
                tail = b""
                try:
                    with archive.open(entry) as stream:
                        while True:
                            chunk = stream.read(1 << 20)
                            if not chunk:
                                break
                            window = (tail + chunk).lower()
                            if any(needle in window for needle in ENGINE):
                                print(
                                    f"JavaScript engine symbols found in {entry.filename}",
                                    file=sys.stderr,
                                )
                                return 1
                            tail = window[-64:]
                except (OSError, RuntimeError, zipfile.BadZipFile, EOFError, ValueError) as exc:
                    print(
                        f"could not scan {entry.filename} in {apk}: {exc}",
                        file=sys.stderr,
                    )
                    return 1
    except (OSError, zipfile.BadZipFile, RuntimeError, ValueError) as exc:
        print(f"could not read {apk}: {exc}", file=sys.stderr)
        return 1
    print(f"no Sleepy JavaScript host or plugin files in {apk}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
