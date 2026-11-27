#!/usr/bin/env python3
"""Keep the Android secure-storage data key stable across Keystore resets.

Discord stores its secure values under ``wasm_secure_storage``. The data key
that encrypts those values is itself wrapped with a key in AndroidKeyStore
(alias ``wasm_storage``, through ``vg.y()``). If that Keystore key is
invalidated, ``yp.c`` cannot unwrap the data key, generates a new one, and the
old login token becomes undecryptable. The app then asks for a login on the
next launch.

This patch removes only the wrapping step in ``yp.c``: the data key is stored
as plain base64 in the app-private SharedPreferences and used directly. The
secure values stay AES-encrypted, but the key is no longer tied to the
Keystore. A login saved after the first run survives a Keystore reset.

The patch is deliberately narrow. Other ``qj.u``/``qj.v`` calls (the actual
secure-value encryption) are untouched.
"""

import os
import re
import sys

SMALI = "smali/com/discord/nativeapp/modules/yp.smali"

UNWRAP = re.compile(
    r"    invoke-static \{v6, v1\}, Lcom/discord/nativeapp/modules/qj;->u"
    r"\(Ljavax/crypto/SecretKey;\[B\)\[B\n"
    r"(?:\s*\.line \d+\n)*"
    r"    move-result-object v1\n"
)
WRAP = re.compile(
    r"    invoke-static \{v0, v1\}, Lcom/discord/nativeapp/modules/qj;->v"
    r"\(Ljavax/crypto/SecretKey;\[B\)\[B\n"
    r"(?:\s*\.line \d+\n)*"
    r"    move-result-object v0\n"
)


def main() -> int:
    base = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else ".")
    path = os.path.join(base, SMALI)
    print("=== KEYCHAIN / SECURE STORAGE ===")
    if not os.path.exists(path):
        print(f"  [SKIP] {SMALI} not present")
        return 0
    with open(path, encoding="utf-8") as f:
        s = f.read()
    if "data_key is stored raw" in s:
        print("  [OK] secure data key already unwrapped")
        return 0
    start = s.find(".method public c()Ljavax/crypto/spec/SecretKeySpec;")
    end = s.find(".end method", start)
    if start < 0 or end < 0:
        print("  [FAIL] yp.c() not found")
        return 1
    body = s[start:end]
    if not UNWRAP.search(body) or not WRAP.search(body):
        print("  [FAIL] yp.c() wrap calls changed")
        return 1
    body = UNWRAP.sub("    # data_key is stored raw; no Keystore wrapping\n", body, count=1)
    body = WRAP.sub("    move-object v0, v1\n", body, count=1)
    s = s[:start] + body + s[end:]
    with open(path, "w", encoding="utf-8") as f:
        f.write(s)
    print("  [OK] yp.c() keeps the secure data key stable")
    return 0


if __name__ == "__main__":
    sys.exit(main())
