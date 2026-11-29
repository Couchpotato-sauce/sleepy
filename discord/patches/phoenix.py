#!/usr/bin/env python3
"""Turn off Phoenix's native telemetry and native logging.

Phoenix runs in `liblibdiscord_wasm_host.so`, outside the Java OkHttp clients
the network blocklist covers. Its telemetry is gated by one byte in the client
state, `[client + 0x61e]` on 357.6:

  * `client_telemetry` sends the `/beaker` heartbeat only when bit 0 is set;
  * two more senders run only when the byte equals 1;
  * a fourth skips when bit 0 is clear.

The byte is set once in the client constructor from a boolean argument. This
patch stores zero instead, so every one of those senders takes its "off" path.
The instruction addresses below are for Discord 357.6 Alpha (357206) and are
verified byte for byte before writing; a version bump must re-derive them.

It also replaces the PLT stub for `__android_log_write` with `return 0`, which
silences the host library's own logcat output. Java and plugin logs are not
affected; they use their own paths.

The host library carries an external-reports endpoint at
`https://phoenix-external-reports.vibeyard.tools/v1/reports`. Its host is
rewritten to an unresolvable name so reports cannot leave the device. The
string patches below search for the exact URL or route text and require the
expected occurrence count, so they survive a version bump as long as the text
is still there.

Usage: phoenix.py <decompiled-base-dir>
"""

import os
import struct
import sys

HOST = "lib/arm64-v8a/liblibdiscord_wasm_host.so"

# 357.6 Alpha (357206). Every entry is (virtual address, expected bytes,
# replacement bytes, label). A mismatch is a build failure: this is a core
# privacy patch, not a best-effort edit.
PATCHES = [
    (
        0x22DABDC,
        bytes.fromhex("6a7a1839"),  # strb w10, [x19, #0x61e]
        bytes.fromhex("7f7a1839"),  # strb wzr, [x19, #0x61e]
        "client telemetry flag -> off at construction",
    ),
    (
        0x22D7938,
        bytes.fromhex("09020036"),  # tbz w9, #0, +0x40 (after ldrb [x0,#0x61e])
        bytes.fromhex("10000014"),  # b +0x40 (always take the disabled path)
        "client_telemetry -> always returns the disabled result",
    ),
    (
        0x67846F0,
        bytes.fromhex("d02500d011e241f9"),  # PLT: adrp x16, ...; ldr x17, [x16]
        bytes.fromhex("00008052c0035fd6"),  # mov w0, #0; ret
        "__android_log_write PLT -> return 0 (native logcat off)",
    ),
]
# Off by default and not re-derived for 357.3. The tuple below is the 356207
# anchor; enabling PHOENIX_ENABLE_OTA=1 on this build fails the byte check.
# The manifest host is behind Cloudflare Access and still needs a Vibeyard
# token even when the local check is enabled.
OTA_PATCH = (
    0x550061C,
    bytes.fromhex("c9010036"),  # tbz w9, #0, +0x38 (updates are switched off)
    bytes.fromhex("0e000014"),  # b +0x38 (proceed with the update check)
    "OTA kill switch -> update check enabled",
)

# Plain data patches searched by content: (needle, replacement, expected
# occurrence count, label). Every replacement is the same length as its
# needle, so no reference or string-table offset moves. A count mismatch is a
# build failure; `invalid.invali` matches the length of `vibeyard.tools`.
STRING_PATCHES = [
    (
        b"https://phoenix-external-reports.vibeyard.tools",
        b"https://phoenix-external-reports.invalid.invali",
        2,
        "external reports host -> unreachable",
    ),
    (
        b"https://app.adjust.com",
        b"https://invalid.invali",
        1,
        "Adjust attribution host -> unreachable",
    ),
    (
        b"https://api.spotify.com",
        b"https://invalid.invalid",
        1,
        "Spotify API host -> unreachable",
    ),
    (
        b"/channels/\xc0\x07/typing",
        b"/channels/\xc0\x07/typinX",
        1,
        "typing broadcast route -> unreachable",
    ),
    (
        b"/beaker",
        b"/beakeX",
        1,
        "client telemetry endpoint -> unreachable",
    ),
]

def va_to_offset(data, va):
    phoff = struct.unpack_from("<Q", data, 32)[0]
    phnum = struct.unpack_from("<H", data, 56)[0]
    phentsize = struct.unpack_from("<H", data, 54)[0]
    for i in range(phnum):
        p_type, _, p_off, p_vaddr, _, p_filesz = struct.unpack_from(
            "<IIQQQQ", data, phoff + i * phentsize
        )
        if p_type == 1 and p_vaddr <= va < p_vaddr + p_filesz:
            return va - p_vaddr + p_off
    raise ValueError(f"{va:#x} is not in a loadable segment")


def main():
    base = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else ".")
    path = os.path.join(base, HOST)
    print("=== PHOENIX NATIVE TELEMETRY / LOGS ===")
    if not os.path.exists(path):
        print(f"  [SKIP] {HOST} not present (arm64 build?)")
        return 0

    with open(path, "rb") as source:
        data = bytearray(source.read())
    if data[:4] != b"\x7fELF" or data[4] != 2:
        print("  [FAIL] host library is not ELF64")
        return 1

    patches = list(PATCHES)
    if os.environ.get("PHOENIX_ENABLE_OTA") == "1":
        patches.append(OTA_PATCH)
    failures = 0
    for va, expected, replacement, label in patches:
        try:
            off = va_to_offset(data, va)
        except ValueError as exc:
            print(f"  [FAIL] {label}: {exc}")
            failures += 1
            continue
        current = bytes(data[off : off + len(expected)])
        # The replacement can be shorter than the expected instruction (the
        # log stub is 8 bytes over a 12-byte PLT entry), so compare only the
        # bytes that are actually rewritten.
        if current[: len(replacement)] == replacement:
            print(f"  [OK] {label} (already patched)")
            continue
        if current != expected:
            print(
                f"  [FAIL] {label}: expected {expected.hex()} at "
                f"{va:#x}, found {current.hex()}"
            )
            failures += 1
            continue
        data[off : off + len(replacement)] = replacement
        print(f"  [OK] {label} ({va:#x})")

    for needle, replacement, count, label in STRING_PATCHES:
        found = []
        start = 0
        while (at := data.find(needle, start)) >= 0:
            found.append(at)
            start = at + 1
        if not found:
            patched = data.count(replacement)
            if patched:
                print(f"  [OK] {label} (already patched)")
                continue
            print(f"  [FAIL] {label}: {needle!r} not found")
            failures += 1
            continue
        if len(found) != count:
            print(
                f"  [FAIL] {label}: {needle!r} appears {len(found)} time(s), "
                f"expected {count}"
            )
            failures += 1
            continue
        for at in found:
            data[at : at + len(replacement)] = replacement
        print(f"  [OK] {label} ({', '.join(f'{at:#x}' for at in found)})")

    if failures:
        return 1
    with open(path, "wb") as f:
        f.write(data)
    return 0


if __name__ == "__main__":
    sys.exit(main())
