#!/usr/bin/env python3
"""Open the Phoenix access gate in the current target's libapp.so.

The gate moved from liblibdiscord_wasm_host.so to libapp.so. Reuse the
phoenix-unlock arm64 locator to find the inlined access grant branch and skip
it; the staff check is left stock.
"""

import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)
import target as target_info

if len(sys.argv) < 2 or not sys.argv[1]:
    print("[FAIL] usage: libapp-gate.py <decoded-tree>")
    raise SystemExit(2)
BASE = sys.argv[1]
if not target_info.require_version(BASE, "  "):
    raise SystemExit(1)
LIB = os.path.join(BASE, "lib", "arm64-v8a", "libapp.so")
if not os.path.isfile(LIB):
    print("[FAIL] libapp.so not found")
    raise SystemExit(1)
MJS = os.path.join(HERE, "libapp-gate.mjs")
TOOL = os.path.join(
    HERE, "..", "tools", "phoenix-unlock", "web", "lib", "arm64.js"
)
if not os.path.isfile(TOOL):
    print("[FAIL] phoenix-unlock arm64.js is missing")
    raise SystemExit(1)

try:
    result = subprocess.run(
        ["node", MJS, LIB, TOOL],
        capture_output=True,
        encoding="utf-8",
        errors="replace",
        timeout=120,
        check=False,
    )
except FileNotFoundError:
    print("[FAIL] node is required for the libapp gate patch")
    raise SystemExit(1)
except subprocess.TimeoutExpired:
    print("[FAIL] the libapp gate patch timed out")
    raise SystemExit(1)
except OSError as err:
    print(f"[FAIL] node could not run the libapp gate patch: {err}")
    raise SystemExit(1)

out = (result.stdout + result.stderr).strip()
if out:
    print(out)
raise SystemExit(result.returncode)
