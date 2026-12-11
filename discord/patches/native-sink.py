#!/usr/bin/env python3
"""Replace Phoenix's QuickJS host with the native UI/host-call sink.

The 359.9 host library names libjnigraphics.so in DT_NEEDED. Rename that
entry, in place, to libplg.so and install the small native library;
libplg.js.so must not exist. The sink links the renamed dependency so the
host's imports still resolve.
"""

import json
import os
import shutil
import struct
import subprocess
import sys
import tempfile


LIBS = {
    "arm64-v8a": "libplg-arm64.so",
}

MAGIC = b"PHXPLUG-CONFIG2\0"
VERSION = 2


def write_atomic(path: str, data: bytes) -> None:
    """Replace a decoded file without following a planted symlink."""
    directory = os.path.dirname(os.path.abspath(path))
    try:
        fd, tmp = tempfile.mkstemp(prefix=f".{os.path.basename(path)}.", dir=directory)
        try:
            os.fchmod(fd, 0o644)
            os.write(fd, data)
            os.fsync(fd)
        finally:
            os.close(fd)
        os.replace(tmp, path)
    except OSError:
        try:
            os.unlink(tmp)
        except (OSError, UnboundLocalError):
            pass
        raise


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
        [node, script, host], capture_output=True, text=True, check=False,
        timeout=120,
    )
    if result.returncode != 0:
        raise SystemExit(f"[native] registry scan failed: {result.stderr.strip()}")
    try:
        found = json.loads(result.stdout)
        build_id = bytes.fromhex(found["buildId"])
        anchor = int(found["anchor"])
    except (ValueError, KeyError, TypeError) as err:
        raise SystemExit(f"[native] registry scan output is invalid: {err}")
    event = found.get("event")
    if event and event != "MESSAGE_CREATE":
        print(
            f"  [WARN] {abi}: gateway anchor from {event}; "
            "MESSAGE_CREATE and MESSAGE_UPDATE are absent in this build"
        )
    elif not event:
        print(f"  [WARN] {abi}: no gateway anchor; gateway filters are off")
    if len(build_id) != 20:
        raise SystemExit(f"[native] unexpected build ID length {len(build_id)}")
    if not 0 <= anchor < 1 << 64:
        raise SystemExit(f"[native] gateway anchor {anchor} is out of range")
    if at + 56 > len(blob):
        raise SystemExit(f"[native] {lib} config block runs past the file")
    struct.pack_into("<II", blob, at + 16, VERSION, 0)
    blob[at + 24 : at + 44] = build_id
    struct.pack_into("<Q", blob, at + 48, anchor)
    write_atomic(lib, bytes(blob))
    print(
        f"  [OK] {abi}: gateway anchor {found['anchor']:#x}, "
        f"build {found['buildId'][:12]}"
    )


NEEDED_CANDIDATES = (b"libjnigraphics.so\x00",)


def find_needed(blob: bytes) -> tuple[int, bytes] | None:
    """Return the offset and original name of a replaceable DT_NEEDED entry.

    359209 links libjnigraphics, and libplg depends on it, so renaming that
    entry keeps the host's AndroidBitmap imports resolvable.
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
            write_atomic(host, bytes(blob))
        target = os.path.join(base, "lib", abi, "libplg.so")
        source = os.path.join(here, "native", library)
        if not os.path.exists(source):
            raise SystemExit(f"[native] missing {source}")
        with open(source, "rb") as src:
            write_atomic(target, src.read())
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
