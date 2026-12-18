"""Rewrite the port's cheat file for the game with 2048 characters, where the save data lies elsewhere.

Usage: python mods/character_limit/limit_cheats.py <output .txt>      (mod_files.py build calls convert() itself)
       python mods/character_limit/limit_cheats.py --check            test the rewritten file against the original, exit 1 on a difference

The cheats of cheats/ write to fixed heap addresses. With the raised limit the owned array (one entry per
character) is 0x3C00 bytes bigger, so everything behind it moved; and the whole save manager moves with the size of
DOF_patch.cpk's file table. Fixed addresses would therefore go stale with every build. The rewritten cheats read the
game's own pointer to the save manager and count from there.
"""
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from port_paths import PORT  # noqa: E402

SOURCE = PORT / 'cheats/00040000001AA900.txt'    # made by convert_cheats.py, all off
MANAGER_POINTER = 0x6FD854      # global of the game that points to the save manager, same address in both code.bins
RETAIL_MANAGER = 0x30754620     # its value in the retail game (memory dump, 2026-12-18)
ARRAY_GROWTH = (0x800 - 0x440) * 0x10       # owned array: entries added * entry size = 0x3C00

# (retail start, retail end, bytes it moved relative to the save manager). Measured with two dumps of the same new game,
# retail and limit_800, 2026-12-18. The owned array is at 30764AC0..30768EC0.
REGIONS = (
    (0x30754620, 0x30768EC0, 0),                    # settings, game.jprm, created characters, owned array
    (0x30768EC0, 0x30769BB8, ARRAY_GROWTH),         # teams, clothing, special move storage
    (0x3076F3D8, 0x3076FA50, 2 * ARRAY_GROWTH),     # 2nd file buffer of character.jprm, up to the owned array in it (+678)
    (0x30789C00, 0x3078B600, 3 * ARRAY_GROWTH),     # colours and parts of the created character's models
)
# No usable address: 30704xxx is the EU game's owned array, left as it was in the author's US list (cheats "Other
# Characters' Moves"; convert_cheats.py has the pair EU 307046D0 = US 30764AD0), so those are wrong in retail too.
# The rest are objects of single screens, not at a fixed distance from the save manager.
UNKNOWN = ((0x30704000, 0x30709000), (0x31550000, 0x31551000), (0x315B0000, 0x315B1000), (0x31D73000, 0x31D74000))
OFF_NOTE = '*Switched off: its right address is not known in the game with 2048 characters.'
NOTHING = 'D2000000 00000000'       # "end": a cheat needs a line of code, and this one does nothing


class CheatError(Exception):
    pass


def parse(text):
    """[(name, [note lines], [(first word, second word)])]"""
    cheats = []
    for line in text.splitlines():
        if line.startswith('['):
            cheats.append((line[1:-1], [], []))
        elif line.startswith('*'):
            cheats[-1][1].append(line)
        elif line.strip():
            first, second = line.split()
            cheats[-1][2].append((int(first, 16), int(second, 16)))
    return cheats


def kind_of(first):
    """Code type as in Zakuro's cheats.rs: one digit, or two for C and D."""
    return first >> 24 if first >> 28 in (0xC, 0xD) else first >> 28


def is_unknown(address):
    return any(start <= address < end for start, end in UNKNOWN)


def moved_by(address):
    for start, end, moved in REGIONS:
        if start <= address < end:
            return moved
    raise CheatError(f'{address:08X} is in no known region')


def targets(lines, start):
    """Addresses used with the offset that lines[start], a D3 code, sets; without what loops add."""
    base, found = lines[start][1], []
    for first, second in lines[start + 1:]:
        kind = kind_of(first)
        if kind in (0xD2, 0xD3, 0xB):
            break
        if kind <= 0xA:
            found.append(base + (first & 0x0FFFFFFF))
        elif 0xD6 <= kind <= 0xDB:
            found.append(base + second)
    return found


def convert_cheat(lines):
    """The cheat's lines counted from the save manager; None if one of its addresses is unknown."""
    result = []
    for n, (first, second) in enumerate(lines):
        if kind_of(first) != 0xD3:
            result.append((first, second))
            continue
        used = targets(lines, n)
        if not used:            # a stray offset at the end of a cheat
            continue
        if any(map(is_unknown, used)):
            return None
        moves = {moved_by(address) for address in used}
        if len(moves) != 1:
            raise CheatError(f'one offset for regions that moved differently: {first:08X} {second:08X}')
        result += [(0xD3000000, 0),                             # a B code adds the current offset to its address
                   (0xB0000000 | MANAGER_POINTER, 0),
                   (0xDC000000, (second - RETAIL_MANAGER + moves.pop()) & 0xFFFFFFFF)]
    return result


def convert():
    """(text of the cheat file, how many were switched off). Every cheat keeps its name: the port adds its own copy,
    with the retail addresses, of each one that the player's file does not have."""
    blocks, off = [], 0
    for name, notes, lines in parse(SOURCE.read_text(encoding='utf-8')):
        try:
            new = convert_cheat(lines)
        except CheatError as error:
            raise CheatError(f'{name}: {error}') from None
        if new is None:
            off += 1
            blocks.append('\n'.join([f'[{name}]', OFF_NOTE, *notes, NOTHING]))
        else:
            blocks.append('\n'.join([f'[{name}]', *notes, *(f'{a:08X} {b:08X}' for a, b in new)]))
    return '\n\n'.join(blocks) + '\n\n', off


def accesses(lines, memory, most=20000):
    """Every (write or read, address, size) of a cheat, run as Zakuro does with all conditions true."""
    found, offset, count, back, looping, n, steps = [], 0, 0, 0, False, 0, 0
    sizes = {0: 4, 1: 2, 2: 1, 3: 4, 4: 4, 5: 4, 6: 4, 7: 2, 8: 2, 9: 2, 0xA: 2}
    while n < len(lines) and steps < most:
        steps += 1
        first, second = lines[n]
        kind, address = kind_of(first), ((first & 0x0FFFFFFF) + offset) & 0xFFFFFFFF
        if kind in sizes:
            found.append((kind, address, sizes[kind]))
        elif kind == 0xB:
            offset = memory.get(address, 0)
        elif 0xD6 <= kind <= 0xDB:
            size = (4, 2, 1)[(kind - 0xD6) % 3]
            found.append((kind, (second + offset) & 0xFFFFFFFF, size))
            offset += size if kind <= 0xD8 else 0
        elif kind == 0xC0:
            looping, back, count = count < second, n, count + 1
        elif kind in (0xD1, 0xD2) and looping:
            n = back
            continue
        elif kind == 0xD1:
            count = 0
        elif kind == 0xD2:
            offset = count = 0
        elif kind == 0xD3:
            offset = second
        elif kind == 0xDC:
            offset = (offset + second) & 0xFFFFFFFF
        elif kind not in (0xD0, 0xD4, 0xD5, 0xDD):
            raise CheatError(f'code type {kind:X} is not known here')
        n += 1
    if steps >= most:
        raise CheatError('never ends')
    return found


def check(text):
    """Problems: accesses of a rewritten cheat, loops included, that are not the moved ones of the original."""
    manager = 0x30800000        # any other place will do: the result may not depend on it
    problems = []
    old, new = parse(SOURCE.read_text(encoding='utf-8')), parse(text)
    if [cheat[0] for cheat in old] != [cheat[0] for cheat in new]:
        return ['not the same cheats']
    for (name, _, before), (_, notes, after) in zip(old, new):
        if OFF_NOTE in notes:
            if accesses(after, {}):
                problems.append(f'{name}: switched off but still writes')
            continue
        try:
            wanted = [(kind, a - RETAIL_MANAGER + moved_by(a) + manager if a >= 0x30000000 else a, size)
                      for kind, a, size in accesses(before, {})]
            if accesses(after, {MANAGER_POINTER: manager}) != wanted:
                problems.append(f'{name}: other addresses than the original')
        except CheatError as error:
            problems.append(f'{name}: {error}')
    return problems


def main():
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    text, off = convert()
    problems = check(text)
    if problems:
        raise CheatError(f'{len(problems)} cheats are wrong:\n  ' + '\n  '.join(problems[:20]))
    print(f'{text.count("[")} cheats, {off} of them switched off, every other address checked')
    if sys.argv[1] != '--check':
        Path(sys.argv[1]).write_text(text, encoding='utf-8', newline='\n')


if __name__ == '__main__':
    try:
        main()
    except (CheatError, OSError) as error:
        raise SystemExit(f'error: {error}')
