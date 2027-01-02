"""What build_code.py needs to know about the installed mod packages: the characters that join and the transformations.

    python -X utf8 from_packages.py [--root <root.jarc>] <slots.json> <package.zip> [<package.zip> ...]     in the loader's order

Prints three lines, the texts for --join, --forms and --moves. --root is the root.jarc the loader made (the one that is built in), needed
when a package has moves. The loader makes the same at every start (loader/parts.rs and form_text in
loader/battle.rs, move_text in loader/moves.rs); on the console they are built in. The slots.json has to be the one the game files were made with.
"""
import json
import struct
import sys
import zipfile
import zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'modkit'))
import jarc_pack  # noqa: E402
import part_id  # noqa: E402

UNUSED_FORMS = (0x3C3B6FF1, 0x84870894, 0x1950302D, 0x2F4AE9F7)     # as in loader/battle.rs
LOOK_SLOTS = ('body', 'leg', 'head', 'hair', 'face', 'exfp', 'item')
FORM_COLOURS = {'skin': 0, 'gloves': 1, 'top': 4, 'top_2': 5, 'bottom': 6, 'bottom_2': 7, 'boots': 8, 'boots_2': 9, 'tail': 10}


def changes_text(item, number):
    """changes_text of loader/battle.rs: what a form does to the parts and colours of a look, and its aura"""
    entries = []
    for learner in item['characters']:
        for slot, to in sorted(learner.get('parts', {}).items()):
            entries.append(f'{LOOK_SLOTS.index(slot)}@{number(learner["character"]):X}>{number(to, part=True):X}')
    for slot, changes in sorted(item.get('part_changes', {}).items()):
        at = LOOK_SLOTS.index(slot)
        entries += [f'{at}={number(old, part=True):X}>{number(to, part=True):X}' for old, to in sorted(changes.items()) if old != '*']
        if '*' in changes:
            entries.append(f'{at}=*>{number(changes["*"], part=True):X}')
    entries += [f'c{FORM_COLOURS[name]}={colour(text)}' for name, text in sorted(item.get('colors', {}).items())]
    if item.get('aura_effect') is not None:
        entries.append('e=0' if item['aura_effect'] == 'none' else f'e={number(item["aura_effect"]):X}')
    if item.get('gradient'):
        entries.append(gradient_text(item['gradient']))
    return '|' + ','.join(entries) if entries else ''


def gradient_text(gradient):
    """gradient_text of loader/battle.rs"""
    stops = sorted((stop['at'], colour(stop['color'])) for stop in gradient['stops'])
    numbers = (round(gradient.get('seconds', 3) * 100), gradient.get('spread', 0), int(gradient.get('aura', True)), gradient.get('body', 30))
    return 'g=' + '/'.join([*map(str, numbers), *(f'{at}-{code}' for at, code in stops)])


def colour(text):
    return '-' if text is None else f'{int(text.lstrip("#"), 16):06X}'


EQUIPS, EQUIP_ROW, EQUIP_MOVE = 'battle/pac/ex_skill_equip_param.bin', 0x3C, 8


def move_text(item, mod, root, number):
    """move_text of loader/moves.rs"""
    move = number(item['replace']) if 'replace' in item else zlib.crc32(f'mod:{mod}:{item["key"]}'.encode())
    equips = jarc_pack.read_path(root, EQUIPS)
    row = next((at // EQUIP_ROW for at in range(0, len(equips), EQUIP_ROW) if struct.unpack_from('<I', equips, at + EQUIP_MOVE)[0] == move), None)
    if row is None:
        sys.exit(f'from_packages: {item["key"]} is not in the root.jarc, it was made with other packages')
    return f'{move:X},{row}:' + ','.join(f'{number(c["character"]):X}@{c.get("level", 1)}' for c in item['characters'])


def main():
    root = None
    if '--root' in sys.argv[1:-1]:
        at = sys.argv.index('--root')
        root = Path(sys.argv[at + 1]).read_bytes()
        del sys.argv[at:at + 2]
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    slots = json.loads(Path(sys.argv[1]).read_text('utf-8'))
    ids = {(row['mod'], row['key']): int(row['id'], 16) for row in slots.get('characters', [])}
    # looks have the part_v* id of these kinds, which the loader made a row for (shown in loader/parts.rs)
    shown = {part_id.number(f'{kind}_001a' if kind in ('hair', 'face') else f'{kind}_01_a0_m_a_0') & 15 for kind in ('body', 'leg', 'hair', 'face')}
    for row in slots['parts']:
        number_of = part_id.number(row['part'])
        ids[row['mod'], row['key']] = number_of + 7 if number_of & 15 in shown else number_of
    joining, forms, moves = [], [], []
    for path in sys.argv[2:]:
        with zipfile.ZipFile(path) as package:
            mod = json.loads(package.read('mod.json'))

        def number(text, part=False):
            if isinstance(text, int):
                return text
            if part and text == 'none':
                return 0xFFFFFFFF
            if text.startswith('@'):
                key = text[1:].split('/')
                return ids[tuple(key) if len(key) == 2 else (mod['id'], key[0])]
            return int(text, 16) if text.startswith('0x') else part_id.number(text) if part else int(text)
        for item in mod['items']:
            if item.get('needs'):
                # ignored it would give away what has to be earned
                sys.exit(f'from_packages: {item["key"]} of {mod["id"]} has "needs", which the console does not know yet')
            if item['type'] == 'move_fusion' and str(item['result']).startswith('@'):
                # it would be in a slot and so in the retail save
                sys.exit(f'from_packages: {item["key"]} of {mod["id"]} makes a move of a mod, which the console can not keep in a save')
            if item['type'] == 'character' and item.get('join') == 'automatic' and not item.get('replace'):
                joining.append(ids[mod['id'], item['key']])
            if item['type'] == 'move' and item.get('characters'):
                if root is None:
                    sys.exit('from_packages: there are moves, say --root')
                if item.get('learned') in ('slot', 'fusion'):
                    # the console has no ex.jprm, a move in a slot would be in the retail save
                    print(f'from_packages: {item["key"]} of {mod["id"]} is "always" on the console, it is not learned into a slot',
                          file=sys.stderr)
                moves.append(move_text(item, mod['id'], root, number))
            if item['type'] == 'transformation':
                level = len(forms) + 1
                if level > len(UNUSED_FORMS):
                    sys.exit('from_packages: more transformations than the game has room for')
                hair = item.get('hair', 'own')
                hair = {'own': 'own', 'super_saiyan': 'super'}.get(hair) or f'{number(hair, part=True):X}'
                first = item.get('hair_color')
                colours = [colour(c) for c in (first, item.get('hair_color_2') or first, item.get('eyes'), item['aura'], item.get('glow') or item['aura'])]
                learners = ','.join(f'{number(c["character"]):X}@{c.get("level", 1)}' for c in item['characters'])
                forms.append(f'{level},{UNUSED_FORMS[level - 1]:X},{hair},{",".join(colours)},{int(bool(item.get("rainbow") or item.get("gradient")))}:{learners}{changes_text(item, number)}')
    print(','.join(f'{i:X}' for i in joining))
    print(';'.join(forms))
    print(';'.join(moves))


main()
