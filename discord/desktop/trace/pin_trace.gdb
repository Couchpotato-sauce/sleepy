# Phoenix 100825, Linux AMD64. Sourcing this file never attaches or runs a target.
# For a controlled same-view switch trial, opt in with pin-run PID scroll-switch 30.
set auto-load off
set debuginfod enabled off
set auto-solib-add off
set pagination off
set confirm off
set history save off
set history size 0
set logging enabled off
set print thread-events off
set print inferior-events off
set print frame-arguments none
set print address off
set python print-stack none
set breakpoint always-inserted off
set non-stop off
set mi-async off
set follow-fork-mode parent
set detach-on-fork on
set may-call-functions off

python
import getpass
import math
import os
import stat
import struct
import threading
import time
import warnings
from collections import deque

import gdb

BUILD = bytes.fromhex('d63169eff12bb3b2d558d431230859ba1d5391a4')
HIT_CAP, LINE_CAP = 200000, 192
SNAP_CAP, DESC_CAP = 1024, 4096
HANDLE_CAP = 16  # distinct map-observed handles for the whole switch trial
RESTORE_CAP, RESTORE_HITS, RESTORE_SECS = 16, 128, 1.0
CLAMP_HITS, CLAMP_SECS = 256, 0.5
EPS = 2.0  # px; "bottom" requires a scrollable range
VOICE_IN, VOICE_OUT = 0xd6335e4, 0xd6335ea
MAP_HIT, MAP_MISS, SEEK, SETTER = 0xd63022d, 0xd6302cf, 0xd639145, 0x12c4bdb2
SCROLL_SITES = {
    0x12dadee5: ('pending_restore', 'rbp', 0),
    0x12daf5f6: ('pending_restore', 'r14', 0),
    0x12dadf4f: ('tail', 'rbp', 0),
    0x12daf663: ('tail', 'r14', 0),
    0x12dadf82: ('clamp', 'rbp', 0),
    0x12daf697: ('clamp', 'r14', 0),
    0x12daf868: ('clamp', 'r14', 0),
    0x12db0e7b: ('anchor', 'r14', 2),
    SETTER:     ('setter', 'rbx', 1),
}
HOLDER_INIT, HOLDER_FIRST_FILL = 0x1219c616, 0x1270cf24
RETURN_CLASS = {0xd61096c: 'direct_reveal', 0x12bb503b: 'animation',
                0x12bb504e: 'animation', HOLDER_INIT: 'holder_init_restore',
                HOLDER_FIRST_FILL: 'holder_first_fill_restore'}
HOLDER_STACK = {HOLDER_INIT: (0x98, 0x878), HOLDER_FIRST_FILL: (0x48, 0xec8)}
# Clamp sites run on every layout. Keep them out of the steady probe set;
# only scroll-switch enables them, briefly, after a verified handle change.
CLAMP_PROBES = tuple(site for site, info in SCROLL_SITES.items() if info[0] == 'clamp')
SCROLL_PROBES = tuple(site for site in SCROLL_SITES if site not in CLAMP_PROBES)
PROBES = {'voice': (VOICE_IN, VOICE_OUT),
          'scroll': (MAP_HIT, MAP_MISS, SEEK, *SCROLL_PROBES)}
BUCKETS = ('ordinary', 'suggested', 'active_now')

# Exact function entries, instructions at the probes, and contextual guards.
# At each clamp also guard the immediately following offset store.
COMMON = {
    0xd63211b: '55 41 57 41 56 41 55 41 54 53 48 81 ec f8 07 00 00',
}
GUARDS = {
    'voice': {
        **COMMON,
        0x15912916: '55 41 57 41 56 41 55 41 54 53 48 81 ec 68 04 00 00',
        0x1590449b: '41 57 41 56 53 48 89 f3 49 89 fe 4c 8b 7f 10',
        0x1591229c: '55 41 57 41 56 41 55 41 54 53 48 81 ec 88 03 00 00',
        0x1590003d: '55 41 57 41 56 41 55 41 54 53 48 83 ec 78',
        0xd59f239: '55 41 57 41 56 41 55 41 54 53 48 81 ec 08 01 00 00',
        0xd632662: 'ff 15 58 a4 18 0b',
        0xd632683: 'ff 15 3f a4 18 0b',
        0xd6335b0: '48 8d 84 24 d0 00 00 00 48 89 44 24 20',
        VOICE_IN:  'ff 15 2e 68 18 0b',
        VOICE_OUT: '48 8b 8c 24 50 02 00 00',
        0xd59f8a2: '80 78 1c 00',
        0xd59f8a6: '0f 84 03 02 00 00',
    },
    'scroll': {
        0xd6301e6: '55 41 57 41 56 41 55 41 54 53 48 81 ec c8 0a 00 00',
        0xd6301fd: '49 89 ce 49 89 d5',  # guild and view registers
        0xd630223: '0f 84 a6 00 00 00',
        0xd630229: '48 8b 40 18',
        MAP_HIT:   '48 ff 00',
        MAP_MISS:  '48 8d 35 3a 2a 90 0a',
        0xd610841: '55 41 57 41 56 41 55 41 54 53 48 83 ec 58',
        0xd6341c9: 'e8 73 c6 fd ff',
        0xd610966: 'ff 15 3c ad 0f 0b',
        0x12438828: 'ff 25 aa b7 42 06',  # Direct reveal tail-jumps through this thunk.
        0xd638f0f: '55 41 57 41 56 41 55 41 54 53 48 83 ec 68',
        SEEK:      'ff 15 6d 3a 18 0b',
        0xf75e0f9: '41 57 41 56 41 54 53 48 83 ec 48',
        0x12bb5035: 'ff 15 9d ef ca 05',
        0x12bb5048: 'ff 15 8a ef ca 05',
        0x12c4bcd0: '53 48 83 ec 10 f2 0f 11 44 24 08 48 8b 1f',
        0x12c4bda4: '66 0f 57 c0 f2 0f 10 4c 24 08 f2 0f 5f c8',  # nonnegative clamp
        SETTER:    'f2 0f 11 8b 88 00 00 00',
        0x1219c320: '55 41 57 41 56 41 55 41 54 53 48 81 ec 78 0c 00 00',
        0x1219c5db: 'ff 15 7f e7 5b 06',
        0x1219c5e1: '66 0f d6 84 24 98 00 00 00',
        0x1219c607: 'f3 0f 7e 84 24 98 00 00 00',
        0x1219c610: 'ff 15 c2 79 6c 06',
        HOLDER_INIT: '80 bc 24 78 08 00 00 02',
        0x1219c64d: 'ff 15 0d 1f 78 06',
        0x1270bfb0: '55 41 57 41 56 41 55 41 54 53 48 81 ec 00 10 00 00',
        0x1270ccaf: 'ff 15 ab e0 04 06',
        0x1270cccf: 'f2 0f 11 44 24 48',
        0x1270cf18: 'f2 0f 10 44 24 48',
        0x1270cf1e: 'ff 15 b4 70 15 06',
        HOLDER_FIRST_FILL: '80 bc 24 c8 0e 00 00 02',
        0x1270cf63: 'ff 15 f7 15 21 06',
        0x12dac9f0: '55 41 57 41 56 41 55 41 54 53 48 81 ec 18 06 00 00',
        0x12dadee5: 'f2 0f 11 85 88 00 00 00',
        0x12daf5f6: 'f2 41 0f 11 86 88 00 00 00',
        0x12dadf4f: 'f2 0f 11 85 88 00 00 00',
        0x12daf663: 'f2 41 0f 11 86 88 00 00 00',
        0x12dadf82: 'f2 0f 5d c1 f2 0f 11 85 88 00 00 00',
        0x12daf697: 'f2 0f 5d c1 f2 41 0f 11 86 88 00 00 00',
        0x12daf868: 'f2 0f 5d c1 f2 41 0f 11 86 88 00 00 00',
        0x12db0e7b: 'f2 41 0f 11 96 88 00 00 00',
    },
}
GOT = {  # site -> (RIP-relative slot, R_X86_64_RELATIVE addend)
    'voice': {0xd632662: (0x187bcac0, 0x1591229c),
              0xd632683: (0x187bcac8, 0x1590003d),
              VOICE_IN: (0x187b9e18, 0xd59f239)},
    'scroll': {SEEK: (0x187bcbb8, 0xf75e0f9),
               0xd610966: (0x1870b6a8, 0x12438828),
               0x12438828: (0x18863fd8, 0x12c4bcd0),
               0x12bb5035: (0x18863fd8, 0x12c4bcd0),
               0x12bb5048: (0x18863fd8, 0x12c4bcd0),
               0x1219c5db: (0x1875ad60, 0x12c4b430),
               0x1219c610: (0x18863fd8, 0x12c4bcd0),
               0x1219c64d: (0x1891e560, 0x12c4bad0),
               0x1270ccaf: (0x1875ad60, 0x12c4b430),
               0x1270cf1e: (0x18863fd8, 0x12c4bcd0),
               0x1270cf63: (0x1891e560, 0x12c4bad0)},
}
BRANCH = {'voice': {0xd59f8a6: 0xd59faaf},
          'scroll': {0xd630223: MAP_MISS, 0xd6341c9: 0xd610841}}


class Invalid(Exception):
    pass


def require(ok):
    if not ok:
        raise Invalid()


def emit(line):
    gdb.write('pin ' + line + '\n')


def bool3(value):
    return 'unknown' if value is None else ('yes' if value else 'no')


def same(a, b):
    return 'unknown' if a is None else ('same' if a == b else 'changed')


def count(n):
    return ('0', '1', '>1')[min(n, 2)]


def finite(*values):
    require(all(math.isfinite(x) for x in values))


def delta(new, old):
    if old is None:
        return 'unknown'
    d = new - old
    finite(d)
    return '%+.3f' % d


def bottom(y, maximum):
    return None if maximum is None else maximum > EPS and abs(maximum - y) <= EPS


class Elf:
    def __init__(self, file):
        self.file = file
        s = os.fstat(file.fileno())
        require(stat.S_ISREG(s.st_mode))
        self.size = s.st_size
        self.identity = (os.major(s.st_dev), os.minor(s.st_dev), s.st_ino)
        self.header = self.read(0, 64)
        ident, kind, machine, ver, _, ph, _, _, ehsize, phsize, nph, *_ = \
            struct.unpack('<16sHHIQQQIHHHHHH', self.header)
        require(ident[:7] == b'\x7fELF\x02\x01\x01' and (kind, machine, ver) == (3, 62, 1))
        require(ehsize == 64 and phsize == 56 and 0 < nph <= 64)
        loads, notes, dynamic = [], [], []
        for p in struct.iter_unpack('<IIQQQQQQ', self.read(ph, nph * phsize)):
            kind, flags, off, va, _, filesz, memsz, _ = p
            require(off + filesz <= self.size)
            if kind == 1:  # PT_LOAD
                require(filesz <= memsz and (va - off) % 4096 == 0)
                loads.append((off, va, filesz, flags))
            elif kind == 4:  # PT_NOTE
                notes.append((off, va, filesz))
            elif kind == 2:  # PT_DYNAMIC
                dynamic.append((off, filesz))
        self.loads = loads
        require(len(dynamic) == 1 and dynamic[0][1] <= 4096)
        self.dynamic = dynamic[0]
        found = []
        for off, va, size in notes:
            require(size <= 65536)
            data = self.read(off, size)
            pos = 0
            while pos < size:
                require(pos + 12 <= size)
                namesz, descsz, kind = struct.unpack_from('<III', data, pos)
                name_at = pos + 12
                desc_at = name_at + (namesz + 3 & ~3)
                pos = desc_at + (descsz + 3 & ~3)
                require(pos <= size)
                if kind == 3 and data[name_at:name_at + namesz] == b'GNU\0':
                    require(data[desc_at:desc_at + descsz] == BUILD)
                    found.append((va + desc_at, off + desc_at))
        require(len(found) == 1)
        self.note, note_offset = found[0]
        require(self.file_pos(self.note, len(BUILD)) == note_offset)
        require(self.file_pos(0, len(self.header)) == 0)

    def read(self, off, size):
        require(0 <= off <= off + size <= self.size)
        data = os.pread(self.file.fileno(), size, off)
        require(len(data) == size)
        return data

    def file_pos(self, rva, size, execute=False):
        offsets = [off + rva - va for off, va, n, flags in self.loads
                   if va <= rva and rva + size <= va + n and (not execute or flags & 1)]
        require(len(offsets) == 1)
        return offsets[0]

    def relocations(self):
        slots = {slot for group in GOT.values() for slot, _ in group.values()}
        tags = dict(struct.iter_unpack('<qQ', self.read(*self.dynamic)))
        size = tags.get(8, 0)  # DT_RELASZ
        require(tags.get(9) == 24 and 0 < size <= 32 * 1024 * 1024 and size % 24 == 0)
        table = self.read(self.file_pos(tags[7], size), size)  # DT_RELA
        found = {}
        for rva, info, addend in struct.iter_unpack('<QQq', table):
            if rva in slots:
                require(rva not in found)
                found[rva] = (info, addend)
        return found


class Mapping:
    def __init__(self, elf, rows):
        self.elf, self.rows = elf, rows
        page = os.sysconf('SC_PAGE_SIZE')
        require(page == 4096)
        bases = {lo - (va & -page) - (fo - (off & -page))
                 for lo, _, fo, executable in rows if executable
                 for off, va, n, flags in elf.loads
                 if flags & 1 and (off & -page) <= fo < off + n}
        require(len(bases) == 1)
        self.base = bases.pop()
        require(self.base > 0 and self.base % page == 0)
        self.addr(0, len(elf.header))
        self.addr(elf.note, len(BUILD))

    @classmethod
    def from_proc(cls, elf, pid):
        rows = []
        with open('/proc/%d/maps' % pid, 'rb') as maps:
            for line in maps:
                span, perms, off, dev, ino = line.split(None, 5)[:5]
                major, minor = (int(s, 16) for s in dev.split(b':'))
                if (major, minor, int(ino)) == elf.identity:
                    lo, hi = (int(s, 16) for s in span.split(b'-'))
                    rows.append((lo, hi, int(off, 16), b'x' in perms))
        return cls(elf, rows)

    def addr(self, rva, n, execute=False):
        address = self.base + rva
        want = self.elf.file_pos(rva, n, execute)
        require(any(lo <= address and address + n <= hi and off + address - lo == want
                    and (not execute or x) for lo, hi, off, x in self.rows))
        return address


def synthetic_mapping(elf, base):
    rows = [(base + (va & ~4095), base + ((va + n + 4095) & ~4095),
             off & ~4095, bool(flags & 1)) for off, va, n, flags in elf.loads if n]
    result = Mapping(elf, rows)
    require(result.base == base)
    return result


def verify_group(group, elf, relocs, mapping, inferior=None):
    for rva, guard in GUARDS[group].items():
        expected = bytes.fromhex(guard)
        n = len(expected)
        off = elf.file_pos(rva, n, execute=True)
        require(off == rva - 0x1000 and elf.read(off, n) == expected)
        address = mapping.addr(rva, n, execute=True)
        if inferior is not None:
            require(bytes(inferior.read_memory(address, n)) == expected)
    for rva, target in BRANCH[group].items():
        insn = bytes.fromhex(GUARDS[group][rva])  # exact bytes verified above
        require(insn[:1] == b'\xe8' or insn[:2] == b'\x0f\x84')
        require(rva + len(insn) + struct.unpack('<i', insn[-4:])[0] == target)
        mapping.addr(target, 1, execute=True)
    for rva, (slot, target) in GOT[group].items():
        insn = bytes.fromhex(GUARDS[group][rva])
        require(insn[:2] in (b'\xff\x15', b'\xff\x25') and len(insn) == 6)
        require(rva + 6 + struct.unpack('<i', insn[2:])[0] == slot)
        require(relocs.get(slot) == (8, target))
        address, dest = mapping.addr(slot, 8), mapping.addr(target, 1, execute=True)
        if inferior is not None:
            require(struct.unpack('<Q', inferior.read_memory(address, 8))[0] == dest)


# Per-hit reads. Never call inferior functions, traverse objects from a remembered
# H, or fetch a raw vector/stack/register dump. Pair-local pointers and private
# order data exist only in the debugger and are discarded on detach.
class Live:
    def __init__(self, inferior):
        self.inf = inferior
        self.frame = gdb.newest_frame()
        self.thread = gdb.selected_thread().global_num

    def reg(self, name):
        return int(self.frame.read_register(name)) & 0xffffffffffffffff

    def xmm(self, i):
        return float(self.frame.read_register('xmm%d' % i)['v2_double'][0])

    def read(self, addr, fmt):
        n = struct.calcsize(fmt)
        self.span(addr, n)
        return struct.unpack(fmt, self.inf.read_memory(addr, n))

    @staticmethod
    def span(addr, n, align=1):
        require(n == 0 or (0x1000 <= addr < addr + n <= 1 << 56 and addr % align == 0))

    def q(self, addr):
        return self.read(addr, '<Q')[0]

    def y(self, live_h):
        return self.read(live_h + 0x88, '<d')[0]


def bucket(i, a, b, c, tail):
    if i < a or b <= i < c:
        return 0
    if a <= i < b:
        return 1
    require(tail and c <= i)
    return 2


def target_relative(before, after, key):
    # Has a common peer crossed a unique target in this bucket? Compare exact
    # private tokens (no hash in the output), ignoring peers only in one frame.
    needle = (6, key)
    if before.count(needle) != 1 or after.count(needle) != 1:
        return 'unknown'
    bi, ai = before.index(needle), after.index(needle)
    left, right = set(before[:bi]), set(before[bi+1:])
    newer_left, newer_right = set(after[:ai]), set(after[ai+1:])
    if not (left | right) & (newer_left | newer_right):
        return 'unknown'
    return 'changed' if (left & newer_right or right & newer_left) else 'same'


class Trace:
    def __init__(self, inferior, base, key, switch_trial=False):
        self.inf, self.base, self.key = inferior, base, key
        self.hits, self.frame = 0, 0
        self.lines, self.reason = [], None
        self.scope, self.pending, self.baseline = None, None, None
        self.voice_seen, self.map_state = False, None
        self.switch_trial = switch_trial
        self.owners = {}  # private map handle -> guild; None marks ambiguous reuse
        self.restores = deque(maxlen=RESTORE_CAP)
        self.h, self.handle_seen = None, False
        self.clamp_left, self.clamp_until = 0, 0.0
        self.clamps_enabled = False
        self.transition = 'unknown'
        self.reset_scroll()

    def reset_scroll(self):
        self.maximum, self.previous_bottom, self.expected_y = None, None, None
        self.first_writer, self.last_writer, self.gap = None, None, False

    def row(self, event, fields=''):
        if len(self.lines) < LINE_CAP:
            self.lines.append('frame=%d event=%s%s' % (self.frame, event, (' ' + fields) if fields else ''))
        if len(self.lines) == LINE_CAP and self.reason is None:
            self.reason = 'output_budget'

    def voice(self, site, live):
        sp = live.reg('rsp')
        guild, view = live.read(sp + 0x38, '<Q8xQ')
        scope = (live.thread, view, guild)
        if self.scope is not None and scope != self.scope:
            return
        require(guild and view)
        if site == VOICE_IN:
            self.pending = None
            snap, n = live.reg('rcx'), live.reg('r8')
            part = live.q(sp + 0x20)
            require(n <= SNAP_CAP and part == sp + 0xd0)
            a, b, c, tail = live.read(part, '<QQQ4xB')
            require(a <= b <= c <= n)
            live.span(snap, n * 0xd8, 8)
            matches = tuple(live.q(snap + i * 0xd8 + 0x90) == self.key for i in range(n))
            if self.scope is None:
                if not any(matches):
                    return  # Do not bind a voice-only run to an unrelated list.
                self.scope = scope
            self.pending = sp, snap, matches, a, b, c, bool(tail)
            return
        if self.scope is None:
            return
        pending, self.pending = self.pending, None
        require(pending is not None and pending[0] == sp)
        _, snap, matches, a, b, c, tail = pending
        cap, desc, length = live.read(sp + 0x240, '<QQQ')
        require(length <= min(DESC_CAP, cap))
        live.span(desc, length * 0x18, 8)
        grouped, all_rows, counts = [[], [], []], [], [0, 0, 0]
        for j in range(length):
            addr = desc + j * 0x18
            tag = live.read(addr, '<B')[0]
            if tag not in (6, 15):
                continue
            index = live.q(addr + 8)
            require(index < len(matches))
            which = bucket(index, a, b, c, tail)
            require(tag != 15 or which == 2)
            # The snapshot is still live at the paired return, in the same
            # thread/scope/stack frame. Read only the identity for exact order.
            key = live.q(snap + index * 0xd8 + 0x90)
            require((key == self.key) == matches[index])
            if tag == 6 and matches[index]:
                counts[which] += 1
            grouped[which].append((tag, key))
            all_rows.append((which, tag, key))
        occupied = [i for i, n in enumerate(counts) if n]
        where = 'absent' if not occupied else (BUCKETS[occupied[0]] if len(occupied) == 1 else 'mixed')
        prior_all, prior_grouped = self.baseline or (None, (None, None, None))
        fields = ['snapshot=' + count(sum(matches)), 'copies=' + count(sum(counts)),
                  'bucket=' + where, 'tail_enabled=' + bool3(tail),
                  'order=' + same(prior_all, all_rows)]
        for label, amount, before, after in zip(BUCKETS, counts, prior_grouped, grouped):
            fields += [label + '=' + count(amount), label + '_order=' + same(before, after),
                       label + '_relative=' + ('unknown' if before is None else
                                               target_relative(before, after, self.key))]
        if self.baseline is None:
            self.baseline = all_rows, grouped
        self.voice_seen = True
        self.row('voice', ' '.join(fields))

    def expire_restores(self, now):
        while self.restores:
            hit, stamp, _, _ = self.restores[0]
            if self.hits - hit <= RESTORE_HITS and now - stamp <= RESTORE_SECS:
                break
            self.restores.popleft()

    def map_status(self, fields, force=False):
        if force or self.map_state != fields:
            self.row('handle', fields)
        self.map_state = fields

    def map_unresolved(self):
        self.h = None
        self.clamp_left = 0
        self.restores.clear()
        self.reset_scroll()
        fields = ('guild=unresolved handle=unresolved restore=unmatched' if self.switch_trial
                  else 'state=unresolved')
        self.map_status(fields)

    def switch_map(self, scope, h):
        guild = scope[2]
        if h not in self.owners and len(self.owners) == HANDLE_CAP:
            self.map_unresolved()
            self.reason = self.reason or 'handle_budget'
            return False
        if self.owners.setdefault(h, guild) != guild:
            # Keep the tombstone: a raw address alone cannot establish ownership.
            self.owners[h] = None
            self.map_unresolved()
            return False
        guild_change = handle_change = 'unresolved'
        matches = []
        self.expire_restores(time.monotonic())
        if self.h is not None:
            guild_change = same(self.scope[2], guild)
            handle_change = same(self.h, h)
            if handle_change == 'changed':
                # Match only to the live map key. No read through cached keys.
                matches = [fields for _, _, candidate, fields in self.restores if candidate == h]
                self.restores.clear()  # do not carry a candidate across bindings
        self.map_status('guild=%s handle=%s restore=%s' %
                        (guild_change, handle_change, 'matched' if matches else 'unmatched'),
                        force=h != self.h)
        for fields in matches:
            self.row('setter', fields + ' timing=pre_map')
        return True

    def map(self, site, live):
        view, guild = live.reg('r13'), live.reg('r14')
        scope = (live.thread, view, guild)
        if self.scope is not None:
            if live.thread != self.scope[0] or (not self.switch_trial and scope != self.scope):
                return
            if view != self.scope[1]:
                self.map_unresolved()
                return
        if site == MAP_MISS:
            self.map_unresolved()
            return
        h = live.reg('rax')
        live.span(h, 8, 8)
        require(view and guild)
        self.frame += 1  # map-hit sample, not a display/compositor frame
        if self.switch_trial:
            if not self.switch_map(scope, h):
                return
        else:
            state = 'retained' if h == self.h else ('new' if self.h is None else 'replaced')
            self.map_status('state=' + state, force=state == 'replaced')
        if h != self.h:
            self.reset_scroll()
            if self.switch_trial and self.h is not None:
                self.clamp_left = CLAMP_HITS
                self.clamp_until = time.monotonic() + CLAMP_SECS
        self.scope, self.h, self.handle_seen = scope, h, True

    def scroll(self, site, live):
        if site in (MAP_HIT, MAP_MISS):
            self.map(site, live)
            return
        if self.h is None or live.thread != self.scope[0]:
            return
        if site == SEEK:
            h = live.q(live.reg('rsi'))
            if h == self.h:
                old, requested = live.y(h), live.xmm(0)
                finite(old, requested)
                direction = 'end' if requested > old else ('start' if requested < old else 'same')
                self.row('seek', 'direction=%s near_last_max=%s' %
                         (direction, bool3(bottom(requested, self.maximum))))
            return
        kind, reg, i = SCROLL_SITES[site]
        h = live.reg(reg)
        active = h == self.h
        if not active and (not self.switch_trial or kind != 'setter' or self.owners.get(h, 0) is None):
            return
        caller, slots = 'na', None
        if kind == 'setter':
            sp = live.reg('rsp')
            caller_ret = live.q(sp + 0x18) - self.base
            caller = RETURN_CLASS.get(caller_ret, 'other')
            slots = HOLDER_STACK.get(caller_ret)
            if not active and slots is None:
                return  # Only buffer allowlisted holder restores before a map match.
        live.span(h, 8, 8)
        old, operand = live.y(h), live.xmm(i)
        finite(old, operand)
        gap = old != self.expected_y if active and self.expected_y is not None else None
        if gap:
            self.first_writer = self.last_writer = None
            self.gap = True
        if kind == 'clamp':
            lower = live.xmm(1)
            finite(lower)
            require(operand >= 0 and lower == max(0.0, old))
            self.clamp(old, min(operand, lower), operand)
            return
        if kind == 'tail':
            require(operand >= 0)
        changed = operand != old
        fields = 'caller=%s dy_px=%s changed=%s at_bottom=%s gap=%s' % (
            caller, delta(operand, old), bool3(changed),
            bool3(bottom(operand, operand if kind == 'tail' else None)), bool3(gap))
        if slots is not None:
            caller_sp = sp + 0x20  # 16 bytes of locals, saved rbx and return address
            saved = live.read(caller_sp + slots[0], '<d')[0]
            tag = live.read(caller_sp + slots[1], '<B')[0]
            finite(saved)
            fields += ' replayed_saved=%s changed_from_saved=%s pending=%s' % (
                bool3(operand == max(saved, 0.0)), bool3(operand != saved),
                'absent' if tag == 2 else 'present')
        if not active:
            now = time.monotonic()
            self.expire_restores(now)
            self.restores.append((self.hits, now, h, fields))
            return
        if changed:
            writer = caller if kind == 'setter' else kind
            if self.first_writer is None:
                self.first_writer = writer
            self.last_writer = writer, old, operand
        self.expected_y = operand
        self.row(kind, fields)

    def clamp(self, old, new, maximum):
        prior = self.maximum
        at_bottom = bottom(new, maximum)
        transition = self.previous_bottom is False and at_bottom
        outside = old < 0 or old > maximum
        changed = old != new
        cause = 'na'
        if transition:
            cause = 'unknown'
            if changed and not self.gap:
                cause = 'clamp_shrink' if prior is not None and maximum < prior and outside else 'clamp'
            elif not changed and not self.gap and self.last_writer is not None:
                writer, start, end = self.last_writer
                if end == new and start < maximum - EPS:
                    cause = writer
            self.transition = 'unknown' if cause == 'unknown' else 'attributed'
            if self.transition == 'attributed':
                self.reason = 'bottom_attributed'
        if changed or (prior is not None and prior != maximum):
            self.row('clamp', 'dy_px=%s dmax_px=%s outside=%s at_bottom=%s '
                     'first_writer=%s gap=%s cause=%s' %
                     (delta(new, old), delta(maximum, prior), bool3(outside), bool3(at_bottom),
                      self.first_writer or 'unknown', bool3(self.gap), cause))
        self.maximum, self.previous_bottom, self.expected_y = maximum, at_bottom, new
        self.first_writer, self.last_writer, self.gap = None, None, False

    def sample(self, group, site):
        self.hits += 1  # Count ignored hits too, not just emitted samples.
        is_clamp = site in CLAMP_PROBES
        try:
            # After an idle expiry, disable at the next probe without sampling
            # a late clamp. This avoids interrupting the target just to disarm.
            if self.clamp_left and time.monotonic() >= self.clamp_until:
                self.clamp_left = 0
            take_sample = not is_clamp or self.clamp_left > 0
            if is_clamp and take_sample:
                self.clamp_left -= 1  # Even hits outside the active handle/thread.
            if self.hits >= HIT_CAP:
                self.reason = 'hit_budget'
            elif take_sample and gdb.selected_inferior() == self.inf:
                live = Live(self.inf)
                require(live.reg('rip') == self.base + site)
                (self.voice if group == 'voice' else self.scroll)(site, live)
        except KeyboardInterrupt:
            self.reason = self.reason or 'interrupted'
        except Exception:
            # Never render an exception, raw gdb.Value, invalid address or object.
            if group == 'voice':
                self.pending = None
            elif site in (MAP_HIT, MAP_MISS):
                self.map_unresolved()
            else:
                self.restores.clear()
                self.reset_scroll()
            if is_clamp:
                self.clamp_left = 0
            else:
                self.row(group, 'state=unknown')
        return self.reason is not None or bool(self.clamp_left) != self.clamps_enabled

    def clear_private(self):
        self.key = self.scope = self.pending = self.baseline = self.h = None
        self.owners.clear()
        self.restores.clear()
        self.reset_scroll()


class Probe(gdb.Breakpoint):
    def __init__(self, trace, group, site):
        # Scroll exceeds x86's four hardware slots. GDB manages and restores
        # software breakpoint bytes; the handler itself never writes the target.
        super().__init__('*%#x' % (trace.base + site), internal=True)
        self.silent = True
        self.trace, self.group, self.site = trace, group, site

    def stop(self):
        return self.trace.sample(self.group, self.site)


def identity(path):
    s = os.stat(path)
    return os.major(s.st_dev), os.minor(s.st_dev), s.st_ino


def group_passes(group, elf, relocs, mapped, inf=None):
    try:
        verify_group(group, elf, relocs, mapped, inf)
        return True
    except (Invalid, OSError, gdb.error, struct.error):
        return False


def private_key():
    # Do not accept the key as a CLI argument or fall back to echoed input.
    with warnings.catch_warnings():
        warnings.simplefilter('error', getpass.GetPassWarning)
        text = getpass.getpass('Test-channel key (hidden): ')
    require(0 < len(text) <= 20 and text.isascii() and text.isdecimal())
    key = int(text)
    require(0 < key < 1 << 64)
    return key


class PinCheck(gdb.Command):
    def __init__(self):
        super().__init__('pin-check', gdb.COMMAND_USER)

    def invoke(self, arg, from_tty):
        self.dont_repeat()
        try:
            paths = gdb.string_to_argv(arg)
            require(len(paths) == 1)
            with open(paths[0], 'rb') as file:
                elf = Elf(file)
                relocs = elf.relocations()
                maps = [synthetic_mapping(elf, base) for base in (0x555500000000, 0x6a3100500000)]
                for group in PROBES:
                    good = all(group_passes(group, elf, relocs, m) for m in maps)
                    emit('offline=%s group=%s' % ('pass' if good else 'rejected', group))
        except (Exception, KeyboardInterrupt):
            emit('offline=rejected reason=image_or_arguments')


class PinRun(gdb.Command):
    def __init__(self):
        super().__init__('pin-run', gdb.COMMAND_USER)

    def invoke(self, arg, from_tty):
        self.dont_repeat()
        trace, timer, owned = None, None, False
        bps, clamp_bps = [], []
        cancel, expired = threading.Event(), threading.Event()
        stage = 'arguments'
        try:
            argv = gdb.string_to_argv(arg)
            require(len(argv) in (2, 3) and argv[0].isascii() and argv[0].isdecimal())
            pid, mode = int(argv[0]), argv[1]
            scroll_switch = mode == 'scroll-switch'
            require(1 < pid < 1 << 31 and (mode in ('voice', 'scroll', 'both') or scroll_switch))
            seconds = int(argv[2]) if len(argv) == 3 else 30
            require(1 <= seconds <= 600)
            groups = tuple(PROBES) if mode == 'both' else ('scroll' if scroll_switch else mode,)
            stage = 'fresh_debugger_required'
            require(len(gdb.inferiors()) == 1 and not gdb.selected_inferior().pid and not gdb.breakpoints())
            require(not gdb.parameter('non-stop') and not gdb.parameter('mi-async'))
            require(hasattr(gdb, 'Thread') and hasattr(gdb, 'interrupt'))
            exe = '/proc/%d/exe' % pid
            with open(exe, 'rb') as file:
                stage = 'image'
                elf = Elf(file)
                relocs = elf.relocations()
                offline = synthetic_mapping(elf, 0x555500000000)
                enabled = []
                for group in groups:
                    if group_passes(group, elf, relocs, offline):
                        enabled.append(group)
                    else:
                        emit('group=%s state=disabled_disk_guard' % group)
                require(enabled)
                stage = 'private_input'
                key = private_key() if 'voice' in enabled else None
                stage = 'mapping'
                require(identity(exe) == elf.identity)
                before = Mapping.from_proc(elf, pid)
                stage = 'attach'
                owned = True
                gdb.execute('attach %d' % pid, to_string=True)
                inf = gdb.selected_inferior()
                stage = 'live_image'
                require(inf.pid == pid and identity(exe) == elf.identity)
                mapping = Mapping.from_proc(elf, pid)
                require(mapping.base == before.base)
                require(bytes(inf.read_memory(mapping.addr(0, 64), 64)) == elf.header)
                require(bytes(inf.read_memory(mapping.addr(elf.note, len(BUILD)), len(BUILD))) == BUILD)
                # Validate all enabled groups before GDB inserts any probe.
                good = [group for group in enabled if group_passes(group, elf, relocs, mapping, inf)]
                for group in enabled:
                    emit('group=%s state=%s' % (group, 'ready' if group in good else 'disabled_live_guard'))
                stage = 'live_guards'
                require(good)
            trace = Trace(inf, mapping.base, key if 'voice' in good else None, scroll_switch)
            key = None
            stage = 'breakpoints'
            for group in good:
                for site in PROBES[group]:
                    bps.append(Probe(trace, group, site))
            if scroll_switch and 'scroll' in good:
                for site in CLAMP_PROBES:
                    bp = Probe(trace, 'scroll', site)
                    bps.append(bp)
                    bp.enabled = False
                    clamp_bps.append(bp)

            def deadline():
                if not cancel.wait(seconds):
                    expired.set()
                    gdb.interrupt()  # The only GDB API called off the main thread.

            stage = 'continue'
            emit('capture=armed')
            gdb.flush()
            timer = gdb.Thread(target=deadline, daemon=True)
            timer.start()
            while True:
                gdb.execute('continue', to_string=True)
                enable_clamps = bool(trace.clamp_left)
                if (trace.reason is not None or expired.is_set() or
                        enable_clamps == trace.clamps_enabled):
                    break
                # Breakpoint.stop requests a stop; change GDB state only here.
                for bp in clamp_bps:
                    bp.enabled = enable_clamps
                trace.clamps_enabled = enable_clamps
        except KeyboardInterrupt:
            if trace is not None and trace.reason is None:
                trace.reason = 'interrupted'
            elif trace is None:
                emit('capture=interrupted')
        except Exception:
            emit('capture=failed stage=' + stage)
        finally:
            cancel.set()
            if timer is not None and timer.ident is not None:
                timer.join()
            for bp in bps:
                if bp.is_valid():
                    bp.delete()
            if owned and gdb.selected_inferior().pid:
                try:
                    gdb.execute('detach', to_string=True)
                except (gdb.error, KeyboardInterrupt):
                    emit('cleanup=detach_required')
            if trace is not None:
                trace.clear_private()
                for line in trace.lines:
                    emit(line)
                end = ('timeout' if expired.is_set() and trace.reason in (None, 'interrupted')
                       else trace.reason or 'stopped')
                emit('capture=%s voice=%s handle=%s bottom_writer=%s' %
                     (end, 'observed' if trace.voice_seen else 'unknown',
                      'observed' if trace.handle_seen else 'unknown', trace.transition))


PinCheck()
PinRun()
end
