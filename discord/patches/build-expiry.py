#!/usr/bin/env python3
"""Keep the current Android target running after its build-expiry window.

Discord checks how old the build is (14 days for expiry, 7 days for the nag
window) and stores a state tag through the result pointer in x8. Overwrite the
state function entry with `str wzr, [x8]; ret` so the caller always sees the
"not expiring" tag. Ported from astral-app/astral #1215; the current target
inlined the disconnect caller, so the exact leaf state function and its entry
bytes come from manifest.json instead of the upstream xref walk.

Usage: build-expiry.py <decompiled-base-dir>
"""

import os
import stat
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)
import target as target_info

_TARGET = target_info.load()
LIBS = (
    ("lib/arm64-v8a/libapp.so", _TARGET["libapp_build_id"]),
    ("lib/arm64-v8a/liblibdiscord_wasm_host.so", _TARGET["host_build_id"]),
)
_ENTRY = _TARGET["build_expiry"]
LITERAL = _ENTRY["literal"].encode()
STATE_RVA = target_info.hex_int(_ENTRY["state_rva"])
STATE_STOCK = bytes.fromhex(_ENTRY["state_stock"])
RETURN_NOT_EXPIRING = bytes.fromhex(_ENTRY["return_not_expiring"])


def write_atomic(path, data):
    """Replace a decoded file without writing through a planted symlink."""
    directory = os.path.dirname(path) or "."
    mode = stat.S_IMODE(os.stat(path).st_mode)
    fd, tmp = tempfile.mkstemp(prefix=".sleepy-", dir=directory)
    try:
        os.fchmod(fd, mode)
        with os.fdopen(fd, "wb") as target:
            target.write(data)
        os.replace(tmp, path)
    except BaseException:
        try:
            os.unlink(tmp)
        except OSError:
            pass
        raise


def sections(data):
    """Return {name: (addr, offset, size)} for an ELF64 little-endian file."""
    if len(data) < 64 or data[:4] != b"\x7fELF" or data[4] != 2 or data[5] != 1:
        raise ValueError("not ELF64 little-endian")
    if int.from_bytes(data[18:20], "little") != 183:
        raise ValueError("not an arm64 ELF")
    shoff = int.from_bytes(data[0x28:0x30], "little")
    shentsize = int.from_bytes(data[0x3A:0x3C], "little")
    shnum = int.from_bytes(data[0x3C:0x3E], "little")
    shstrndx = int.from_bytes(data[0x3E:0x40], "little")
    if shentsize < 64 or shnum == 0 or shstrndx >= shnum:
        raise ValueError("invalid ELF section table")
    if shoff + shnum * shentsize > len(data):
        raise ValueError("truncated ELF section headers")
    headers = []
    for index in range(shnum):
        at = shoff + index * shentsize
        if at + 64 > len(data):
            raise ValueError("truncated ELF section header")
        name_off = int.from_bytes(data[at : at + 4], "little")
        addr = int.from_bytes(data[at + 16 : at + 24], "little")
        offset = int.from_bytes(data[at + 24 : at + 32], "little")
        size = int.from_bytes(data[at + 32 : at + 40], "little")
        headers.append((name_off, addr, offset, size))
    _, _, str_off, str_size = headers[shstrndx]
    if str_off + str_size > len(data):
        raise ValueError("truncated ELF section string table")
    strings = data[str_off : str_off + str_size]
    out = {}
    for name_off, addr, offset, size in headers:
        if name_off >= len(strings) or offset + size > len(data):
            continue
        end = strings.find(b"\0", name_off)
        if end < 0:
            continue
        name = strings[name_off:end].decode("utf-8", "replace")
        out[name] = (addr, offset, size)
    return out


def loads(data):
    """Return the PT_LOAD segments as (vaddr, offset, filesz, memsz)."""
    phoff = int.from_bytes(data[0x20:0x28], "little")
    phentsize = int.from_bytes(data[0x36:0x38], "little")
    phnum = int.from_bytes(data[0x38:0x3A], "little")
    if phentsize < 56 or phoff + phnum * phentsize > len(data):
        raise ValueError("invalid ELF program header table")
    out = []
    for index in range(phnum):
        at = phoff + index * phentsize
        if int.from_bytes(data[at : at + 4], "little") != 1:
            continue
        offset = int.from_bytes(data[at + 8 : at + 16], "little")
        vaddr = int.from_bytes(data[at + 16 : at + 24], "little")
        filesz = int.from_bytes(data[at + 32 : at + 40], "little")
        memsz = int.from_bytes(data[at + 40 : at + 48], "little")
        if filesz > memsz or offset + filesz > len(data):
            raise ValueError("malformed PT_LOAD segment")
        out.append((vaddr, offset, filesz, memsz))
    if not out:
        raise ValueError("no PT_LOAD segments")
    return out


def rva_offset(load_list, rva, size):
    for vaddr, offset, filesz, _memsz in load_list:
        if vaddr <= rva and rva + size <= vaddr + filesz:
            return offset + (rva - vaddr)
    raise ValueError(f"RVA {rva:#x} is outside every file-backed PT_LOAD")


def build_id(data, secs):
    if ".note.gnu.build-id" not in secs:
        return None
    _, off, size = secs[".note.gnu.build-id"]
    if off + size > len(data):
        return None
    note = data[off : off + size]
    if len(note) < 12:
        return None
    namesz = int.from_bytes(note[0:4], "little")
    descsz = int.from_bytes(note[4:8], "little")
    if int.from_bytes(note[8:12], "little") != 3:
        return None
    if 12 + namesz > len(note) or note[12 : 12 + namesz] != b"GNU\0":
        return None
    desc_off = 12 + ((namesz + 3) // 4) * 4
    if desc_off + descsz > len(note):
        return None
    return note[desc_off : desc_off + descsz]


def literal_addresses(data, secs):
    found = []
    for name in (".rodata", ".data.rel.ro"):
        if name not in secs:
            continue
        addr, off, size = secs[name]
        if off + size > len(data):
            continue
        blob = data[off : off + size]
        at = 0
        while (hit := blob.find(LITERAL, at)) >= 0:
            found.append(addr + hit)
            at = hit + 1
    return found


def main():
    base = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else ".")
    print("=== BUILD EXPIRY BYPASS ===")
    if not target_info.require_version(base, "  "):
        return 1
    if len(RETURN_NOT_EXPIRING) > len(STATE_STOCK):
        print("  [FAIL] replacement return bytes are longer than the stock entry")
        return 1
    status = 0
    saw_literal = False
    for rel, expected_id in LIBS:
        path = os.path.join(base, rel)
        if not os.path.exists(path):
            print(f"  [FAIL] {rel} missing")
            status = 1
            continue
        with open(path, "rb") as source:
            data = bytearray(source.read())
        try:
            secs = sections(data)
            load_list = loads(data)
        except ValueError as err:
            print(f"  [FAIL] {rel}: {err}")
            status = 1
            continue
        got_id = build_id(data, secs)
        if got_id is None or got_id.hex() != expected_id:
            print(
                f"  [FAIL] {rel}: build ID {got_id.hex() if got_id else 'missing'}, "
                f"expected {expected_id}"
            )
            status = 1
            continue
        if not literal_addresses(data, secs):
            print(f"  [SKIP] {rel}: no build expiry log in this library")
            continue
        saw_literal = True
        if ".text" not in secs:
            print(f"  [FAIL] {rel}: no .text section")
            status = 1
            continue
        text_addr, _text_off, text_size = secs[".text"]
        end_rva = STATE_RVA + len(STATE_STOCK)
        if not (text_addr <= STATE_RVA and end_rva <= text_addr + text_size):
            print(f"  [FAIL] {rel}: expiry state is outside .text")
            status = 1
            continue
        try:
            off = rva_offset(load_list, STATE_RVA, len(STATE_STOCK))
        except ValueError as err:
            print(f"  [FAIL] {rel}: {err}")
            status = 1
            continue
        current = bytes(data[off : off + len(STATE_STOCK)])
        if current[: len(RETURN_NOT_EXPIRING)] == RETURN_NOT_EXPIRING:
            print(f"  [OK] {rel}: build expiry state already skipped @ {STATE_RVA:#x}")
            continue
        if current != STATE_STOCK:
            print(
                f"  [FAIL] {rel}: expiry state entry @ {STATE_RVA:#x} is "
                f"{current.hex()}, expected {STATE_STOCK.hex()}"
            )
            status = 1
            continue
        data[off : off + len(RETURN_NOT_EXPIRING)] = RETURN_NOT_EXPIRING
        write_atomic(path, data)
        print(f"  [OK] {rel}: build expiry state skipped @ {STATE_RVA:#x}")
    if not saw_literal:
        print("  [FAIL] no build expiry log literal found in any target library")
        status = 1
    return status


if __name__ == "__main__":
    sys.exit(main())
