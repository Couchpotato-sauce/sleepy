#!/usr/bin/env python3
"""Print a content hash of a decoded APK tree.

The Android build cache uses it to decide whether apktool's staging tree can
be reused. `build/` is apktool's own output and `libplg.so` is relinked by the
native-sink step, so neither belongs in the cache key.
"""

import hashlib
import os
import sys

SKIP = {"lib/arm64-v8a/libplg.so"}


def main() -> int:
    if len(sys.argv) != 2:
        raise SystemExit("usage: tree_manifest.py <decoded-base-dir>")
    root = os.path.abspath(sys.argv[1])
    digest = hashlib.sha256()
    for dirpath, dirnames, filenames in os.walk(root):
        # Skip only the top-level apktool output, not a package named build/.
        if dirpath == root:
            dirnames[:] = sorted(d for d in dirnames if d != "build")
        else:
            dirnames[:] = sorted(dirnames)
        for name in sorted(filenames):
            path = os.path.join(dirpath, name)
            rel = os.path.relpath(path, root)
            digest.update(rel.encode("utf-8", "surrogateescape"))
            digest.update(b"\0")
            if rel in SKIP:
                # The payload is relinked outside apktool, but its presence
                # still decides whether the staging tree is valid.
                digest.update(b"present\0")
                continue
            if os.path.islink(path):
                # A decoded tree must not make the cache key read through a
                # link planted beside it. Hash the link target text instead.
                digest.update(b"link\0")
                digest.update(os.readlink(path).encode("utf-8", "surrogateescape"))
                continue
            with open(path, "rb") as source:
                for block in iter(lambda: source.read(1 << 20), b""):
                    digest.update(block)
    print(digest.hexdigest())
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
