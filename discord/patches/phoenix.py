#!/usr/bin/env python3
"""Turn off Phoenix's native telemetry and native logging.

Phoenix runs in `liblibdiscord_wasm_host.so`, outside the Java OkHttp clients
the network blocklist covers. Its telemetry is gated by one byte in the client
state, `[client + 0x5cc]`:

  * `client_telemetry` sends the `/beaker` heartbeat only when bit 0 is set;
  * two more senders run only when the byte equals 1;
  * a fourth skips when bit 0 is clear.

The byte is set once in the client constructor from a boolean argument. This
patch stores zero instead, so every one of those senders takes its "off" path.
The addresses below are for Discord 357.4 Alpha (357204) and are verified byte
for byte before writing; a version bump must re-derive them.

It also replaces the PLT stub for `__android_log_write` with `return 0`, which
silences the host library's own logcat output. Java and plugin logs are not
affected; they use their own paths.

The host library carries an external-reports endpoint at
`https://phoenix-external-reports.vibeyard.tools/v1/reports`. Its host is
rewritten to an unresolvable name so reports cannot leave the device. The
string is patched in place at a pinned file offset, with the surrounding URL
checked first.

Usage: phoenix.py <decompiled-base-dir>
"""

import os
import struct
import sys

HOST = "lib/arm64-v8a/liblibdiscord_wasm_host.so"

# 357.4 Alpha (357204). Every entry is (virtual address, expected bytes,
# replacement bytes, label). A mismatch is a build failure: this is a core
# privacy patch, not a best-effort edit.
PATCHES = [
    (
        0x224A764,
        bytes.fromhex("6a321739"),  # strb w10, [x19, #0x5cc]
        bytes.fromhex("7f321739"),  # strb wzr, [x19, #0x5cc]
        "client telemetry flag -> off at construction",
    ),
    (
        0x2247658,
        bytes.fromhex("09020036"),  # tbz w9, #0, +0x40
        bytes.fromhex("10000014"),  # b +0x40 (always take the off path)
        "client_telemetry -> always returns the disabled result",
    ),
    (
        0x6678960,
        bytes.fromhex("102500d0112247f9"),  # PLT: adrp x16, ...; ldr x17, [x16]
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

# Plain data patches: (file offset, context before, expected, replacement,
# label). The same 14-byte domain appears four times in the library; the
# context check selects the external-reports URL and leaves the OTA hosts
# alone. `invalid.invali` is the same length as `vibeyard.tools`, so no
# reference or string-table offset moves.
STRING_PATCHES = [
    (
        0x34A4A8,
        b"https://phoenix-external-reports.",
        b"vibeyard.tools",
        b"invalid.invali",
        "external reports host -> unreachable (host table)",
    ),
    (
        0x55276B,
        b"https://phoenix-external-reports.",
        b"vibeyard.tools",
        b"invalid.invali",
        "external reports host -> unreachable (guest table)",
    ),
    (
        0x104E20,
        b"https://",
        b"app.adjust.com",
        b"invalid.invali",
        "Adjust attribution host -> unreachable (native)",
    ),
    (
        0x358A47,
        b"https://",
        b"api.spotify.com",
        b"invalid.invalid",
        "Spotify API host -> unreachable (native)",
    ),
    (
        0xE8E0A,
        b"/channels/\xc0\x07",
        b"/typing",
        b"/typinX",
        "typing broadcast route -> unreachable (silent typing)",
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

    data = bytearray(open(path, "rb").read())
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

    for off, context, expected, replacement, label in STRING_PATCHES:
        current = bytes(data[off : off + len(expected)])
        if current == replacement:
            print(f"  [OK] {label} (already patched)")
            continue
        actual_context = bytes(data[off - len(context) : off])
        if current != expected or actual_context != context:
            print(
                f"  [FAIL] {label}: expected {context!r}+{expected!r} at "
                f"{off:#x}, found {actual_context!r}+{current!r}"
            )
            failures += 1
            continue
        data[off : off + len(replacement)] = replacement
        print(f"  [OK] {label} ({off:#x})")

    if failures:
        return 1
    with open(path, "wb") as f:
        f.write(data)
    return 0


if __name__ == "__main__":
    sys.exit(main())
