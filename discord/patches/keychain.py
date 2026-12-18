#!/usr/bin/env python3
"""Keep the Android secure-storage data key stable across Keystore resets.

Discord stores its secure values under ``wasm_secure_storage``. The data key
that encrypts those values is itself wrapped with a key in AndroidKeyStore
(alias ``wasm_storage``, through ``fh.z()``). If that Keystore key is
invalidated, ``hq.c`` cannot unwrap the data key, generates a new one, and the
old login token becomes undecryptable. The app then asks for a login on the
next launch.

This patch removes only the wrapping step in the secure-storage class's
`c()`: the data key is stored as plain base64 in the app-private
SharedPreferences and used directly. The secure values stay AES-encrypted, but
the key is no longer tied to the Keystore. A login saved after the first run
survives a Keystore reset.

The patch is deliberately narrow. Other crypto-helper calls (the actual
secure-value encryption) are untouched.
"""

import os
import re
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)
import target as target_info

UNWRAP = re.compile(
    r"    invoke-static \{v6, v1\}, Lcom/discord/nativeapp/modules/\w+;->\w"
    r"\(Ljavax/crypto/SecretKey;\[B\)\[B\n"
    r"(?:(?:[ \t]*\.line \d+)?\n)*"
    r"    move-result-object v1\n"
)
WRAP = re.compile(
    r"    invoke-static \{v0, v1\}, Lcom/discord/nativeapp/modules/\w+;->\w"
    r"\(Ljavax/crypto/SecretKey;\[B\)\[B\n"
    r"(?:(?:[ \t]*\.line \d+)?\n)*"
    r"    move-result-object v0\n"
)
# The accessor is `c()` on the current target; R8 may rename it again.
METHOD = re.compile(
    r"\.method public (?:final )?\w+\(\)"
    r"Ljavax/crypto/spec/SecretKeySpec;"
)


def smali_dirs(base: str) -> list[str]:
    return sorted(
        name
        for name in os.listdir(base)
        if name == "smali" or re.fullmatch(r"smali_classes\d+", name)
    )


def find_target(base: str) -> tuple[str, str] | tuple[None, None]:
    """The module class whose SecretKeySpec accessor wraps the data key."""
    for smali in smali_dirs(base):
        root = os.path.join(
            base, smali, "com", "discord", "nativeapp", "modules"
        )
        if not os.path.isdir(root):
            continue
        for name in sorted(os.listdir(root)):
            if not name.endswith(".smali"):
                continue
            path = os.path.join(root, name)
            with open(path, encoding="utf-8") as f:
                s = f.read()
            if "data_key is stored raw" in s:
                return path, s
            match = METHOD.search(s)
            if match is None:
                continue
            start = match.start()
            end = s.find(".end method", start)
            if end < 0:
                continue
            body = s[start:end]
            if UNWRAP.search(body) and WRAP.search(body):
                return path, s
    return None, None


def main() -> int:
    base = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else ".")
    print("=== KEYCHAIN / SECURE STORAGE ===")
    if not target_info.require_version(base, "  "):
        return 1
    path, s = find_target(base)
    if path is None:
        print("  [FAIL] secure-storage c() class not found")
        return 1
    if "data_key is stored raw" in s:
        print("  [OK] secure data key already unwrapped")
        return 0
    match = METHOD.search(s)
    if match is None:
        print("  [FAIL] secure-storage accessor changed during patch")
        return 1
    start = match.start()
    end = s.find(".end method", start)
    if end < 0:
        print("  [FAIL] secure-storage accessor has no .end method")
        return 1
    body = s[start:end]
    body, unwrapped = UNWRAP.subn(
        "    # data_key is stored raw; no Keystore wrapping\n", body, count=1
    )
    body, wrapped = WRAP.subn("    move-object v0, v1\n", body, count=1)
    if unwrapped != 1 or wrapped != 1:
        print("  [FAIL] secure-storage wrapping calls moved")
        return 1
    s = s[:start] + body + s[end:]
    directory = os.path.dirname(path) or "."
    fd, tmp = tempfile.mkstemp(prefix=".sleepy-", dir=directory)
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            f.write(s)
        os.replace(tmp, path)
    except BaseException:
        try:
            os.unlink(tmp)
        except OSError:
            pass
        raise
    print(f"  [OK] {os.path.relpath(path, base)} c() keeps the data key stable")
    return 0


if __name__ == "__main__":
    sys.exit(main())
