#!/usr/bin/env python3
"""Replace Phoenix's QuickJS host with the native UI/host-call sink.

The host library names liblog.so in DT_NEEDED so the runtime is loaded beside
it. Rename that entry, in place, to libplg.so and install the small native
library; libplg.js.so must not exist.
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


def find_needed(blob: bytes) -> int | None:
    if b"libplg.so\x00" in blob:
        return None
    needle = b"liblog.so\x00"
    at = blob.find(needle)
    if at < 0:
        raise SystemExit("[native] no liblog.so DT_NEEDED entry")
    if blob.find(needle, at + 1) >= 0:
        raise SystemExit("[native] more than one liblog.so entry")
    return at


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
        at = find_needed(blob)
        if at is not None:
            blob[at : at + len("liblog.so")] = b"libplg.so"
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
