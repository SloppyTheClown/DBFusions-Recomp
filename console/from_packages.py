"""What build_code.py needs to know about the installed mod packages: the characters that join and the transformations.

    python -X utf8 from_packages.py <slots.json> <package.zip> [<package.zip> ...]     in the loader's order

Prints two lines, the texts for --join and for --forms. The loader makes the same at every start (loader/parts.rs and form_text in
loader/battle.rs); on the console they are built in. The slots.json has to be the one the game files were made with.
"""
import json
import sys
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'modkit'))
import part_id  # noqa: E402

UNUSED_FORMS = (0x3C3B6FF1, 0x84870894, 0x1950302D, 0x2F4AE9F7)     # as in loader/battle.rs


def colour(text):
    return '-' if text is None else f'{int(text.lstrip("#"), 16):06X}'


def main():
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    ids = {(row['mod'], row['key']): int(row['id'], 16) for row in json.loads(Path(sys.argv[1]).read_text('utf-8'))['characters']}
    joining, forms = [], []
    for path in sys.argv[2:]:
        with zipfile.ZipFile(path) as package:
            mod = json.loads(package.read('mod.json'))

        def number(text, part=False):
            if text.startswith('@'):
                key = text[1:].split('/')
                return ids[tuple(key) if len(key) == 2 else (mod['id'], key[0])]
            return int(text, 16) if text.startswith('0x') else part_id.number(text) if part else int(text)
        for item in mod['items']:
            if item['type'] == 'character' and item.get('join') == 'automatic' and not item.get('replace'):
                joining.append(ids[mod['id'], item['key']])
            if item['type'] == 'transformation':
                level = len(forms) + 1
                if level > len(UNUSED_FORMS):
                    sys.exit('from_packages: more transformations than the game has room for')
                hair = item.get('hair', 'own')
                hair = {'own': 'own', 'super_saiyan': 'super'}.get(hair) or f'{number(hair, part=True):X}'
                first = item.get('hair_color')
                colours = [colour(c) for c in (first, item.get('hair_color_2') or first, item.get('eyes'), item['aura'], item.get('glow') or item['aura'])]
                learners = ','.join(f'{number(c["character"]):X}@{c["level"]}' for c in item['characters'])
                forms.append(f'{level},{UNUSED_FORMS[level - 1]:X},{hair},{",".join(colours)},{int(bool(item.get("rainbow")))}:{learners}')
    print(','.join(f'{i:X}' for i in joining))
    print(';'.join(forms))


main()
