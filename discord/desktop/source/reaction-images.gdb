set confirm off
set pagination off
set debuginfod enabled off
set startup-with-shell off
set disable-randomization off
set environment LD_PRELOAD=/libphoenix.so
starti
python
import gdb, os, struct

def reg(name):
    return int(gdb.parse_and_eval(f'${name}'))

def set_regs(**regs):
    for name, value in regs.items():
        gdb.execute(f'set ${name} = {value:#x}')

def run_to(addr):
    stop = gdb.Breakpoint(f'*{addr:#x}', temporary=True, internal=True)
    stop.silent = True
    gdb.execute('continue', to_string=True)
    assert reg('pc') == addr, f'Expected to stop at {addr:#x}'

entry = 0x9648000
aux = next(line for line in gdb.execute('info auxv', to_string=True).splitlines() if 'AT_ENTRY' in line)
base = int(aux.split()[-1], 16) - entry
run_to(base + entry)
proc = gdb.selected_inferior()
sp = (reg('rsp') & -16) - 0x2000
emoji = sp + 0x300
out = sp + 0x400
origin = b'https://cdn.example.invalid'
stock = 'SLEEPY_NO_EMOJI_STATIC' in os.environ

def read(addr, length):
    return bytes(proc.read_memory(addr, length))

def fixture(ident, custom, animated):
    data = bytearray(0x480)
    data[0x200:0x200 + len(origin)] = origin
    data[0x300] = custom
    struct.pack_into('<Q', data, 0x308, ident)
    data[0x348] = animated
    return data

def preview(site, ident, custom, animated, allow, png):
    proc.write_memory(sp, fixture(ident, custom, animated))
    set_regs(rsp=sp, rdi=out, rsi=emoji, rdx=allow, rcx=0, pc=base + site)
    if custom:
        # Enter through the real caller and prologue. Replace only the CDN
        # config getter with an inert String; stop before its destructor.
        run_to(base + 0xee168b4)
        frame = reg('rsp')
        assert frame == sp - 0xd0
        assert struct.unpack('<Q', read(frame + 0xc8, 8))[0] == base + site + 6
        config = bytearray(0x70)
        struct.pack_into('<QQQ', config, 0, len(origin), sp + 0x200, len(origin))
        proc.write_memory(reg('r12'), config)
        set_regs(pc=base + 0xee168ba)
        run_to(base + (0x18c50953 if png else 0x18c4d5fb))
        assert reg('rsp') == frame - 8
        assert struct.unpack('<Q', read(reg('rsp'), 8))[0] == base + 0xee168e9
        run_to(base + 0xee168e9)
        capacity, ptr, length = struct.unpack('<QQQ', read(frame + 0x18, 24))
        asset = b'.png' if png else b'.webp'
        want = origin + f'/emojis/{ident}'.encode() + asset + b'?size=48'
        if animated and allow and not png:
            want += b'&animated=true'
        assert length == len(want) and length <= capacity
        assert read(ptr, length) == want
        run_to(base + 0xee16906)
    else:
        # A Unicode record with no sprite takes the stock absent-source path.
        run_to(base + site + 6)
        shared = read(out, 24)
        assert shared[0] == 0xff
        return shared
    shared = read(out, 24)
    tag, ptr, length = struct.unpack('<B7xQQ', shared)
    assert tag == 0x19 and length == len(want)
    assert read(ptr + 16, length) == want
    return shared

def render(site, ident, custom, animated, allow, still, shared):
    data = fixture(ident, custom, animated)
    data[0x200] = allow ^ 1  # Reduced-motion input to the two Add Reaction callers.
    proc.write_memory(sp, data)
    set_regs(rsp=sp, rax=sp + 0x200, rbx=emoji + 0x68, rcx=emoji, rdi=out,
             rsi=out, rdx=0, r8=allow, r9=0, r13=out, r14=out, r15=emoji, pc=base + site)
    run_to(base + 0xee14bb2)
    assert reg('r15') == emoji
    want_allow = 0 if still else allow
    assert reg('ebp') == want_allow
    # Supply an image containing the preview source, then let the stock flag
    # logic and native setter build the new props.
    image = bytearray(0x1f8)
    struct.pack_into('<Q', image, 0, 2)
    image[0x70:0x88] = shared
    image[0x1de] = 0xff
    proc.write_memory(reg('r12'), image)
    set_regs(pc=base + 0xee14bb8)
    run_to(base + 0xee14bd3)
    built = reg('rsp') + 0x58
    assert read(built + 0x70, 24) == shared
    assert read(built + 0x1de, 1) == bytes([custom & animated & want_allow])

routes = (
    ('quick strip', 0xcb53c69, [0xcb53e3f]),
    ('Add Reaction', 0xcb600e2, [0xcb54ac8, 0xcb54d3e]),
    ('non-menu', 0xe93accd, [0xe93d5a9]),
)
for name, source_site, render_sites in routes:
    still = not stock and name != 'non-menu'
    for custom, ident, animated, allow in [(1, 123, 0, 1), (1, 987654321012345678, 1, 1),
                                            (1, 987654321012345678, 1, 0), (0, 0, 1, 1)]:
        if not allow and name == 'quick strip':
            continue  # This caller's stock animation-enable bit is always 1.
        shared = preview(source_site, ident, custom, animated, allow, still)
        for render_site in render_sites:
            render(render_site, ident, custom, animated, allow, still, shared)
    print(f'{"stock opt-out" if stock else "scoped fix"}: {name} source and native image mode passed')
gdb.execute('kill')
end
