"""Matched functions with calls: list what each calls, and find idle `b .` words.  original_calls.py <out.txt>"""
import csv, struct, sys, collections
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from port_paths import DECOMP, GAME_CODE
CONFIG = DECOMP / 'config/v2.2.0'
code = open(GAME_CODE, 'rb').read()
mode = {int(r['address'], 16): r['mode'] for r in csv.DictReader(open(CONFIG / 'functions.csv'))}
word = lambda a: struct.unpack_from('<I', code, a - 0x100000)[0]
def calls(a, n):
    """([direct call or tail-jump targets, bit 0 = Thumb], number of calls through a register)"""
    out, indirect = [], 0
    for i in range(a, a + n, 4):
        w = word(i); c = w >> 28; off = (((w & 0xffffff) ^ 0x800000) - 0x800000) * 4 + i + 8
        if c == 15 and (w >> 25) & 7 == 5: out.append(off + ((w >> 24) & 1) * 2 | 1)
        elif c != 15 and (w >> 24) & 15 == 11: out.append(off)
        elif c != 15 and (w >> 24) & 15 == 10 and not a <= off < a + n: out.append(off)
        elif c != 15 and (w & 0x0ffffff0) == 0x012fff30: indirect += 1
    # armlink makes a jump to the very next function a NOP: it just runs on into it
    if word(a + n - 4) == 0xe1a00000 and a + n in mode: out.append(a + n | (mode[a + n] == 'thumb'))
    return out, indirect
def behind_stub(target):
    """where a stub that only jumps leads (bit 0 = Thumb), or None. Ghidra's C names what is behind it."""
    if target & 1:
        at = target & ~1
        if at % 4 or word(at) != 0x46C04778: return None  # bx pc; nop: goes on as ARM code 4 bytes further
        return behind_stub(at + 4) or at + 4
    w = word(target)
    if w == 0xE51FF004: return word(target + 4)  # ldr pc, [pc, #-4]
    if w == 0xE59FC000 and word(target + 4) == 0xE12FFF1C: return word(target + 8)  # ldr ip, [pc]; bx ip
    if w >> 24 == 0xEA: return (((w & 0xffffff) ^ 0x800000) - 0x800000) * 4 + target + 8
    return None
def references(a, n):
    """addresses the function makes: literals it loads, and pc-relative ADDs and SUBs"""
    out = set()
    for i in range(a, a + n, 4):
        w = word(i)
        if w & 0x0f7f0000 == 0x051f0000:
            at = i + 8 + (w & 0xfff) * (1 if w >> 23 & 1 else -1)
            if 0x100000 <= at <= 0x100000 + len(code) - 4: out.add(word(at))
        elif w & 0x0fff0000 in (0x028f0000, 0x024f0000):
            turn = (w >> 8 & 15) * 2; value = ((w & 255) >> turn | (w & 255) << (32 - turn)) & 0xffffffff
            out.add(i + 8 + (value if w & 0x00800000 else -value))
    return out
if __name__ == '__main__':
    rows = []
    for r in csv.DictReader(open(CONFIG / 'matched.csv')):
        a, n = int(r['address'], 16), int(r['size'], 16)
        if mode.get(a) != 'arm': continue
        t, k = calls(a, n)
        if t or k: rows.append((a, n, t, k, r['source']))
    open(sys.argv[1], 'w').write('\n'.join(f"{a:08X} {n} {','.join('%X' % x for x in t) or '-'} {k} {s}" for a, n, t, k, s in rows))
    print(len(rows), 'matched functions with calls;', len({x for r in rows for x in r[2]}), 'distinct callees')
    print('b . at', [f'{i + 0x100000:X}' for i in range(0, 0x600000 if len(code) > 0x600000 else len(code) // 4 * 4, 4) if code[i:i+4] == b'\xfe\xff\xff\xea'][:12])
