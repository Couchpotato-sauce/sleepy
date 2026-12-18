#!/usr/bin/env python3
"""Replace Phoenix's QuickJS host with the native UI/host-call sink.

The current host library names libjnigraphics.so in DT_NEEDED. Rename that
entry, in place, to libplg.so and install the small native library;
libplg.js.so must not exist. The sink links the renamed dependency so the
host's imports still resolve.
"""

import json
import os
import struct
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)
import target as target_info


LIBS = {
    "arm64-v8a": "libplg-arm64.so",
}

MAGIC = b"PHXPLUG-CONFIG2\0"
VERSION = 2


def write_atomic(path: str, data: bytes) -> None:
    """Replace a decoded file without following a planted symlink."""
    directory = os.path.dirname(os.path.abspath(path))
    fd, tmp = tempfile.mkstemp(prefix=f".{os.path.basename(path)}.", dir=directory)
    try:
        os.fchmod(fd, 0o644)
        with os.fdopen(fd, "wb") as stream:
            stream.write(data)
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(tmp, path)
    except BaseException:
        try:
            os.unlink(tmp)
        except OSError:
            pass
        raise


def _bytes(blob: bytes, offset: int, size: int) -> bytes:
    if offset < 0 or size < 0 or offset + size > len(blob):
        raise ValueError("ELF field outside the file")
    return blob[offset : offset + size]


def _u16(blob: bytes, offset: int) -> int:
    return int.from_bytes(_bytes(blob, offset, 2), "little")


def _u32(blob: bytes, offset: int) -> int:
    return int.from_bytes(_bytes(blob, offset, 4), "little")


def _u64(blob: bytes, offset: int) -> int:
    return int.from_bytes(_bytes(blob, offset, 8), "little")


def _program_headers(blob: bytes):
    if len(blob) < 64 or blob[:4] != b"\x7fELF" or blob[4] != 2 or blob[5] != 1:
        raise ValueError("not ELF64 little-endian")
    if _u16(blob, 18) != 183:
        raise ValueError("not an arm64 ELF")
    phoff = _u64(blob, 0x20)
    phentsize = _u16(blob, 0x36)
    phnum = _u16(blob, 0x38)
    if phentsize < 56 or phnum == 0 or phoff + phnum * phentsize > len(blob):
        raise ValueError("invalid ELF program headers")
    out = []
    for index in range(phnum):
        at = phoff + index * phentsize
        out.append({
            "type": _u32(blob, at),
            "offset": _u64(blob, at + 8),
            "vaddr": _u64(blob, at + 16),
            "filesz": _u64(blob, at + 32),
            "memsz": _u64(blob, at + 40),
        })
    return out


def elf_build_id(blob: bytes) -> str | None:
    """Read the GNU build ID note from an ELF64 little-endian arm64 file."""
    try:
        if len(blob) < 64 or blob[:4] != b"\x7fELF" or blob[4] != 2 or blob[5] != 1:
            return None
        if _u16(blob, 18) != 183:
            return None
        shoff = _u64(blob, 0x28)
        shentsize = _u16(blob, 0x3A)
        shnum = _u16(blob, 0x3C)
        shstrndx = _u16(blob, 0x3E)
        if shentsize < 64 or shnum == 0 or shstrndx >= shnum:
            return None
        if shoff + shnum * shentsize > len(blob):
            return None
        headers = []
        for index in range(shnum):
            at = shoff + index * shentsize
            headers.append((
                _u32(blob, at),
                _u64(blob, at + 24),
                _u64(blob, at + 32),
            ))
        _, str_off, str_size = headers[shstrndx]
        strings = _bytes(blob, str_off, str_size)
        for name_off, offset, size in headers:
            if name_off >= len(strings):
                continue
            end = strings.find(b"\0", name_off)
            if end < 0 or strings[name_off:end] != b".note.gnu.build-id":
                continue
            note = _bytes(blob, offset, size)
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
            return note[desc_off : desc_off + descsz].hex()
    except ValueError:
        return None
    return None


def configure_bytes(
    data: bytearray, target: dict, host_build_id: str | None, abi: str
) -> bytes:
    """Validate and fill the plugin config block in memory."""
    at = data.find(MAGIC)
    if at < 0:
        raise SystemExit(f"[native] config block {MAGIC!r} is missing")
    if data.find(MAGIC, at + 1) >= 0:
        raise SystemExit("[native] more than one config block")
    expected_id = target["host_build_id"]
    if host_build_id != expected_id:
        raise SystemExit(
            f"[native] host build ID {host_build_id or 'missing'} does not match "
            f"the current Android target ({expected_id})"
        )
    build_id = bytes.fromhex(expected_id)
    anchor = int(target["gateway_anchor"])
    event = target.get("gateway_event")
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
    if at + 56 > len(data):
        raise SystemExit("[native] config block runs past the file")
    struct.pack_into("<II", data, at + 16, VERSION, 0)
    data[at + 24 : at + 44] = build_id
    struct.pack_into("<Q", data, at + 48, anchor)
    print(f"  [OK] {abi}: gateway anchor {anchor:#x}, build {expected_id[:12]}")
    return bytes(data)


def find_needed(blob: bytes) -> tuple[int, bytes] | None:
    """Return the file offset and original DT_NEEDED string to replace."""
    try:
        headers = _program_headers(blob)
    except ValueError as exc:
        raise SystemExit(f"[native] {exc}") from exc
    loads = [
        (entry["vaddr"], entry["offset"], entry["filesz"])
        for entry in headers
        if entry["type"] == 1 and entry["filesz"] <= entry["memsz"]
        and entry["offset"] + entry["filesz"] <= len(blob)
    ]
    dynamic = [entry for entry in headers if entry["type"] == 2]
    if len(dynamic) != 1 or not loads:
        raise SystemExit("[native] host has no single PT_DYNAMIC or PT_LOAD")
    dyn = dynamic[0]
    if dyn["offset"] + dyn["filesz"] > len(blob) or dyn["filesz"] % 16:
        raise SystemExit("[native] malformed PT_DYNAMIC")
    strtab_va = strsz = None
    needed = []
    for at in range(dyn["offset"], dyn["offset"] + dyn["filesz"], 16):
        tag, value = struct.unpack_from("<QQ", blob, at)
        if tag == 0:
            break
        if tag == 1:
            needed.append(value)
        elif tag == 5:
            strtab_va = value
        elif tag == 10:
            strsz = value
    if strtab_va is None or strsz is None:
        raise SystemExit("[native] host dynamic table has no dynstr")
    strtab_off = None
    for vaddr, offset, filesz in loads:
        if vaddr <= strtab_va and strtab_va + strsz <= vaddr + filesz:
            strtab_off = offset + (strtab_va - vaddr)
            break
    if strtab_off is None:
        raise SystemExit("[native] host dynstr is not file-backed")
    dynstr = blob[strtab_off : strtab_off + strsz]
    names = {}
    for value in needed:
        if value >= len(dynstr):
            raise SystemExit("[native] DT_NEEDED offset outside dynstr")
        end = dynstr.find(b"\0", value)
        if end < 0:
            raise SystemExit("[native] unterminated DT_NEEDED name")
        names[value] = dynstr[value : end + 1]
    if b"libplg.so\0" in names.values():
        return None
    matches = [offset for offset, name in names.items() if name == b"libjnigraphics.so\0"]
    if len(matches) != 1:
        raise SystemExit(
            f"[native] expected one libjnigraphics.so DT_NEEDED entry, found {len(matches)}"
        )
    offset = matches[0]
    end = offset + len(b"libjnigraphics.so\0")
    if any(offset < other < end for other in names if other != offset):
        raise SystemExit("[native] another DT_NEEDED shares the target string suffix")
    return strtab_off + offset, b"libjnigraphics.so\0"


def main() -> int:
    if len(sys.argv) != 2:
        raise SystemExit("usage: native-sink.py <decompiled/base>")
    base = sys.argv[1]
    if not target_info.require_version(base, "  "):
        return 1
    target = target_info.load()
    here = os.path.dirname(os.path.abspath(__file__))
    installed = 0
    for abi, library in LIBS.items():
        host = os.path.join(base, "lib", abi, "liblibdiscord_wasm_host.so")
        if not os.path.exists(host):
            print(f"  [SKIP] no host for {abi}")
            continue
        with open(host, "rb") as source:
            host_blob = bytearray(source.read())
        host_build_id = elf_build_id(bytes(host_blob))
        found = find_needed(bytes(host_blob))
        host_updated = None
        if found is not None:
            at, original = found
            replacement = b"libplg.so\0"
            if len(replacement) > len(original):
                raise SystemExit("[native] replacement DT_NEEDED name is longer")
            host_blob[at : at + len(replacement)] = replacement
            host_updated = bytes(host_blob)
        source_lib = os.path.join(here, "native", library)
        if not os.path.exists(source_lib):
            raise SystemExit(f"[native] missing {source_lib}")
        with open(source_lib, "rb") as src:
            plugin = configure_bytes(bytearray(src.read()), target, host_build_id, abi)
        if host_updated is not None:
            write_atomic(host, host_updated)
        target_lib = os.path.join(base, "lib", abi, "libplg.so")
        write_atomic(target_lib, plugin)
        js = os.path.join(base, "lib", abi, "libplg.js.so")
        if os.path.lexists(js):
            os.remove(js)
        installed += 1
        print(f"  [OK] {abi}: DT_NEEDED libplg.so + native sink")
    if installed == 0:
        raise SystemExit("[native] no host library for any ABI")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
