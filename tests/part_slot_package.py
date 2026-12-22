"""Makes a test package with one new hair and one new set of clothes, each with rows and files of its own.

Usage: python tests/part_slot_package.py <out.zip>
For trying out new part rows; the loader needs nothing for it, the package carries a whole pac/root.jarc. Made from the
player's own game files: never publish the result. The new parts are copies of Towane's, so they are easy to see:
    hair_450a <- hair_257a,  body_90_a0_m_a_0 <- body_23_l0_f_a_0,  leg_90_a0_m_a_0 <- leg_23_l0_f_b_0
The new rows come last in every table; the make_ rows are for every race and sex.
"""
import json
import struct
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
sys.path.insert(0, str(ROOT / 'modkit'))
import jarc_pack  # noqa: E402
import part_id  # noqa: E402
from port_paths import ROMS  # noqa: E402

CPKS = ROMS / 'extracted/1.0.0/romfs/DOF.cpk', ROMS / 'extracted/2.2.0/romfs/DOF_patch.cpk'     # the later one wins
PARAM = 'chara/param/'
PART_ROW, SHOWN_ROW, MAKE_ROW = 0x1C, 0xF4, 0x30        # part_*, part_v*, make_*
MODEL_IDS = range(0x18, 0x34, 4)        # of a part_v* row: part_* ids, one per body type (58A818)
FLAGS = slice(0x26, 0x2F)               # of a make_* row: shown for which race and sex (58CB2C)
HAIR, BODY, LEG = 'hair_257a', 'body_23_l0_f_a_0', 'leg_23_l0_f_b_0'
NEW_HAIR, NEW_BODY, NEW_LEG = 'hair_450a', 'body_90_a0_m_a_0', 'leg_90_a0_m_a_0'
HAIR_CHOICE, CLOTHES_CHOICE = 0x5A4B0001, 0x5A4B0002    # ids of the make_ rows, made up


def extract(folder):
    wanted = r'^(pac/root\.jarc|chara/(%s|%s|%s)/.*)$' % (HAIR, BODY, LEG)
    for cpk in CPKS:
        subprocess.run([sys.executable, '-X', 'utf8', str(ROOT / 'modkit/cpk.py'), str(cpk), 'extract', wanted, str(folder)],
                       check=True, capture_output=True)


def rows_of(data, size):
    if len(data) % size:
        raise SystemExit(f'a table of {len(data)} bytes does not hold rows of {size:X}')
    return [data[at:at + size] for at in range(0, len(data), size)]


def first_id(row, at=0):
    return struct.unpack_from('<I', row, at)[0]


class Tables:
    def __init__(self, root):
        self.root, self.data = root, {}

    def rows(self, name, size):
        if name not in self.data:
            self.data[name] = jarc_pack.read_path(self.root, PARAM + name)
        return rows_of(self.data[name], size)

    def add_part(self, old, new):
        """A part_ row like old's and a part_v row that shows it; returns the id of the part_v row."""
        kind, new_part, new_shown = old.split('_')[0], part_id.number(new), part_id.number('v' + new)
        parts, shown = self.rows(f'part_{kind}.bin', PART_ROW), self.rows(f'part_v{kind}.bin', SHOWN_ROW)
        if any(part_id.same(first_id(row), new_part) for row in parts) or any(part_id.same(first_id(row), new_shown) for row in shown):
            raise SystemExit(f'{new} is taken')
        like = [row for row in parts if first_id(row) == part_id.number(old)]
        if len(like) != 1:
            raise SystemExit(f'{old}: {len(like)} rows')
        self.data[f'part_{kind}.bin'] += struct.pack('<I', new_part) + like[0][4:]
        like = [row for row in shown if part_id.number(old) in [first_id(row, at) for at in MODEL_IDS]]
        row = bytearray(like[0] if like else shown[1])      # its colours are used until a player picks others
        struct.pack_into('<I', row, 0, new_shown)
        for at in MODEL_IDS:
            struct.pack_into('<I', row, at, new_part)
        self.data[f'part_v{kind}.bin'] += bytes(row)
        return new_shown

    def add_choice(self, name, choice, first, second):
        row = bytearray(self.rows(name, MAKE_ROW)[0])
        struct.pack_into('<I', row, 0, choice)
        struct.pack_into('<II', row, 0xC, first, second)
        row[FLAGS] = b'\1' * 9
        self.data[name] += bytes(row)


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    with tempfile.TemporaryDirectory() as folder:
        extract(folder)
        files = {path.relative_to(folder).as_posix(): path.read_bytes() for path in Path(folder).rglob('*') if path.is_file()}
    root = files.pop('pac/root.jarc')
    tables = Tables(root)
    tables.add_choice('make_hair_param.bin', HAIR_CHOICE, tables.add_part(HAIR, NEW_HAIR), 0xFFFFFFFF)
    tables.add_choice('make_cloth_param.bin', CLOTHES_CHOICE, tables.add_part(BODY, NEW_BODY), tables.add_part(LEG, NEW_LEG))
    items = [('pac/root.jarc', jarc_pack.rebuild(root, {PARAM + name: data for name, data in tables.data.items()}), 'replace')]
    for path, data in sorted(files.items()):
        for old, new in ((HAIR, NEW_HAIR), (BODY, NEW_BODY), (LEG, NEW_LEG)):
            path = path.replace(old, new)
        items.append((path, data, 'new'))
    instructions = {
        'format': 1, 'id': '7c0e3f5e-31f0-4d0a-9a55-6f1f5c1f4b01', 'name': 'Part slot test', 'version': '1.0.0', 'game': '2.2.0',
        'description': 'Test only', 'items': [
            {'key': f'item_{i}', 'type': 'file', 'path': path, 'file': 'files/' + path, 'place': place}
            for i, (path, _, place) in enumerate(items)]}
    with zipfile.ZipFile(sys.argv[1], 'w', zipfile.ZIP_DEFLATED) as package:
        package.writestr('mod.json', json.dumps(instructions, indent=2))
        for path, data, _ in items:
            package.writestr('files/' + path, data)
    for path, data, place in items:
        print(f'{place:8}{len(data):8} {path}')


if __name__ == '__main__':
    main()
