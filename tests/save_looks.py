"""Copies a save and gives the created character other parts, to test new or missing part ids in the game.

Usage: python tests/save_looks.py <save folder with character.jprm> <out folder> [--clothes <row>] <slot>=<part> ...
  slot: body, leg, head, hair, face      part: name with a v (vhair_450a, vbody_90_a0_m_a_0) or #<id in hex>;
                                        the save holds part_v* ids, not those of the model files
  --clothes <row>: also marks that row of make_cloth_param as owned and seen
The result is <out>/00040000001AA900/, the form port_drive.py wants for savedata=<out>.

Offsets (v2.2.0): field data of character.jprm starts at 12 + rows * 16 = 0xAC. Record 0 of the created characters (field
04B8EA06, offset 0) has three looks at +110, +164, +1B8, each body, leg, head, hair, extra, face as part_v* ids.
Owned clothing (field 5A8012E7, offset 4D10): 4 bitsets of 5 u32. The last 4 bytes of the file are the CRC32 of the rest;
with a wrong one the game silently starts as if there were no save.
"""
import argparse
import shutil
import struct
import sys
import zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'modkit'))
from part_id import number  # noqa: E402

DATA = 0xAC
LOOKS = [DATA + offset for offset in (0x110, 0x164, 0x1B8)]
SLOTS = {'body': 0, 'leg': 1, 'head': 2, 'hair': 3, 'face': 5}
CLOTHES, BITSETS, BITSET_BYTES = DATA + 0x4D10, 4, 0x14


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('save', type=Path)
    parser.add_argument('out', type=Path)
    parser.add_argument('--clothes', type=int)
    parser.add_argument('parts', nargs='*')
    options = parser.parse_args()

    source = options.save / 'character.jprm'
    if not source.is_file():
        sys.exit(f'error: {source} not found')
    data = bytearray(source.read_bytes())
    if zlib.crc32(data[:-4]) != struct.unpack_from('<I', data, len(data) - 4)[0]:
        sys.exit(f'error: {source}: wrong checksum, not a retail v2.2.0 save')
    for text in options.parts:
        slot, _, part = text.partition('=')
        if slot not in SLOTS or not part:
            sys.exit(f'error: {text}: expected <slot>=<part>, slots: {", ".join(SLOTS)}')
        value = int(part[1:], 16) if part.startswith('#') else number(part)
        if not part.startswith('#') and not part.startswith(f'v{slot}_'):
            sys.exit(f'error: {text}: the part must be a v{slot}_... (the save holds part_v* ids)')
        for look in LOOKS:
            struct.pack_into('<I', data, look + 4 * SLOTS[slot], value)
    if options.clothes is not None:
        if not 0 <= options.clothes < BITSET_BYTES * 8:
            sys.exit('error: the save has room for clothing rows 0 to 159')
        for bitset in range(BITSETS):
            data[CLOTHES + bitset * BITSET_BYTES + options.clothes // 8] |= 1 << options.clothes % 8
    struct.pack_into('<I', data, len(data) - 4, zlib.crc32(data[:-4]))

    target = options.out / '00040000001AA900'
    shutil.copytree(options.save, target, dirs_exist_ok=True)
    (target / 'character.jprm').write_bytes(data)
    print(f'{target}: written')


if __name__ == '__main__':
    main()
