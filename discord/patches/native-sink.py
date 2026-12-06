#!/usr/bin/env python3
"""Replace Phoenix's QuickJS host with the native UI/host-call sink.

The host library names a loadable library in DT_NEEDED (liblog.so on 358.4,
libjnigraphics.so on 358.7). Rename that entry, in place, to libplg.so and
install the small native library; libplg.js.so must not exist. The sink links
the renamed dependency so the host's imports still resolve.
"""

import json
import os
import shutil
import struct
import subprocess
import sys

LIBS = {
    "arm64-v8a": "libplg-arm64.so",
}

MAGIC = b"PHXPLUG-CONFIG2\0"
VERSION = 2


def configure(lib: str, host: str, abi: str) -> None:
    """Fill the plugin config block: host build ID and gateway anchor.

    The loader refuses to hook a host library whose build ID differs, so a
    Discord update runs without filters instead of patching the wrong bytes.
    """
    with open(lib, "rb") as source:
        blob = bytearray(source.read())
    at = blob.find(MAGIC)
    if at < 0:
        raise SystemExit(f"[native] {lib} has no {MAGIC!r} config block")
    if blob.find(MAGIC, at + 1) >= 0:
        raise SystemExit(f"[native] {lib} has more than one config block")
    node = shutil.which("node")
    if not node:
        raise SystemExit("[native] node is required to locate the gateway registry")
    script = os.path.join(
        os.path.dirname(os.path.abspath(__file__)), "..", "tools", "registry-anchor.mjs"
    )
    result = subprocess.run(
        [node, script, host], capture_output=True, text=True, check=False
    )
    if result.returncode != 0:
        raise SystemExit(f"[native] registry scan failed: {result.stderr.strip()}")
    found = json.loads(result.stdout)
    event = found.get("event")
    if event and event != "MESSAGE_CREATE":
        print(
            f"  [WARN] {abi}: gateway anchor from {event}; "
            "MESSAGE_CREATE and MESSAGE_UPDATE are absent in this build"
        )
    elif not event:
        print(f"  [WARN] {abi}: no gateway anchor; gateway filters are off")
    build_id = bytes.fromhex(found["buildId"])
    if len(build_id) != 20:
        raise SystemExit(f"[native] unexpected build ID length {len(build_id)}")
    struct.pack_into("<II", blob, at + 16, VERSION, 0)
    blob[at + 24 : at + 44] = build_id
    struct.pack_into("<Q", blob, at + 48, int(found["anchor"]))
    with open(lib, "wb") as target:
        target.write(blob)
    print(
        f"  [OK] {abi}: gateway anchor {found['anchor']:#x}, "
        f"build {found['buildId'][:12]}"
    )


NEEDED_CANDIDATES = (
    b"liblog.so\x00",
    b"libjnigraphics.so\x00",
)


def find_needed(blob: bytes) -> tuple[int, bytes] | None:
    """Return the offset and original name of a replaceable DT_NEEDED entry.

    358207 does not link liblog. It does link libjnigraphics, and libplg
    depends on libjnigraphics so renaming that entry keeps the host's
    AndroidBitmap imports resolvable.
    """
    if b"libplg.so\x00" in blob:
        return None
    for needle in NEEDED_CANDIDATES:
        at = blob.find(needle)
        if at < 0:
            continue
        if blob.find(needle, at + 1) >= 0:
            raise SystemExit(
                f"[native] more than one {needle[:-1].decode()} entry"
            )
        return at, needle
    raise SystemExit("[native] no replaceable DT_NEEDED entry")


def main() -> int:
    if len(sys.argv) != 2:
        raise SystemExit("usage: native-sink.py <decompiled/base>")
    base = sys.argv[1]
    here = os.path.dirname(os.path.abspath(__file__))
    installed = 0
    for abi, library in LIBS.items():
        host = os.path.join(base, "lib", abi, "liblibdiscord_wasm_host.so")
        if not os.path.exists(host):
            print(f"  [SKIP] no host for {abi}")
            continue
        with open(host, "rb") as source:
            blob = bytearray(source.read())
        found = find_needed(blob)
        if found is not None:
            at, original = found
            replacement = b"libplg.so\x00"
            blob[at : at + len(replacement)] = replacement
            # A longer original name leaves the rest of its string slot; zero
            # it so the next dynstr entry keeps its own offset.
            tail = at + len(replacement)
            end = at + len(original)
            if end > tail:
                blob[tail:end] = b"\x00" * (end - tail)
            with open(host, "wb") as target:
                target.write(blob)
        target = os.path.join(base, "lib", abi, "libplg.so")
        source = os.path.join(here, "native", library)
        if not os.path.exists(source):
            raise SystemExit(f"[native] missing {source}")
        with open(source, "rb") as src, open(target, "wb") as dst:
            dst.write(src.read())
        configure(target, host, abi)
        js = os.path.join(base, "lib", abi, "libplg.js.so")
        if os.path.exists(js):
            os.remove(js)
        installed += 1
        print(f"  [OK] {abi}: DT_NEEDED libplg.so + native sink")
    if installed == 0:
        raise SystemExit("[native] no host library for any ABI")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
