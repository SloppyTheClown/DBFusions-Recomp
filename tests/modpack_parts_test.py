"""Checks the mod packages' new parts, looks and rows without playing: what the port makes of root.jarc and the CPKs must be,
byte for byte, what this script works out itself, and new parts must keep their numbers.

Usage: python tests/modpack_parts_test.py [package.zip ...]      about a minute; packages with parts that are new to the game
The packages go in together, then one of them is updated, the order is turned around and another mod with parts comes first.
Needs what modpack_test.py needs. Works in <assets>/modpacks/test_parts, which it empties.
"""
import json
import shutil
import struct
import sys
import zipfile
import zlib
from pathlib import Path

import modpack_test as common
from modpack_test import PATCH, data_folder, dump, package, same_as_packed, verdict
import jarc_pack
import modpack
import part_id
from cpk import Cpk

common.WORK = modpack_root = common.ASSETS / 'modpacks/test_parts'
ROOT = 'pac/root.jarc'
PARAM = 'chara/param/'
ROW_SIZES = {f'{PARAM}part_{kind}.bin': 0x1C for kind in modpack.PART_KINDS} | {
    f'{PARAM}part_vhair.bin': 0xF4, f'{PARAM}make_hair_param.bin': 0x30, f'{PARAM}base_param.bin': 0x54}


game_file = common.game_file


def look_path(character):
    return f'{PARAM}configure.jarc/{zlib.crc32(f"{character}.bin".encode()):08X}'


class Reference:
    """root.jarc as the mods should change it. Simple, and written apart from parts.rs."""
    def __init__(self, root):
        self.root, self.changed = root, {}

    def get(self, path):
        return self.changed.setdefault(path, bytearray(jarc_pack.read_path(self.root, path)))

    def row(self, path, number):
        table, size = self.get(path), ROW_SIZES[path]
        at = [at for at in range(0, len(table), size) if struct.unpack_from('<I', table, at)[0] == number]
        return at[0] if at else None

    def put(self, path, row):
        at, table = self.row(path, struct.unpack_from('<I', row)[0]), self.get(path)
        at = len(table) if at is None else at
        table[at:at + len(row)] = row

    def finish(self):
        return jarc_pack.rebuild(self.root, {path: bytes(content) for path, content in self.changed.items()})


def numbers(folder):
    return {(slot['mod'], slot['key']): slot['part'] for slot in json.loads((folder / 'slots.json').read_text(encoding='utf-8'))['parts']}


def all_expected(folder, left_out=()):
    files, root = common.expected(folder), Reference(game_file(ROOT))
    library, slots, others = modpack.Library(folder), numbers(folder), {}
    for entry in library.entries:
        mod = library.packages[entry['id']]
        if not entry['enabled'] or mod.title in left_out:
            continue
        ids = others[mod.id] = {}

        def resolve(value):
            if isinstance(value, int):
                return value
            if '/' in value:    # a part of a mod that this one needs, which was put in before it
                owner, key = value[1:].split('/')
                return others[owner][key]
            return ids[value[1:]] if value.startswith('@') else int(value, 16) if value.startswith('0x') else part_id.number(value)
        for item in mod.items:
            if item['type'] != 'part':
                continue
            replaces = entry.get('place', {}).get(item['key'], item.get('place', 'new')) == 'replace'
            name = item['replace'] if replaces else slots[mod.id, item['key']]
            ids[item['key']] = number = part_id.number(name)
            for field, ending in modpack.FACE_FILES.items():
                if field in item:
                    files[f'chara/{"face" if item["kind"] == "face" else name}/{name}{ending}{".jtex" if item["kind"] == "face" else ".jmdl"}'] = (mod.read(item, field), 'new')
            if replaces:
                continue
            usual = modpack.USUAL_FIELDS[item['kind']]
            if 'replace' in item:   # made from a part of the game: its row, and the textures of its face
                table = jarc_pack.read_path(root.root, f'{PARAM}part_{item["kind"]}.bin')
                usual = next(table[at + 4:at + 0x1C].hex() for at in range(0, len(table), 0x1C)
                             if struct.unpack_from('<I', table, at)[0] == part_id.number(item['replace']))
                for ending in ('_em.jtex', '_mm.jtex') if item['kind'] == 'face' else ():
                    if f'chara/face/{name}{ending}' not in files:
                        files[f'chara/face/{name}{ending}'] = (game_file(f'chara/face/{item["replace"]}{ending}'), 'new')
            fields = item.get('fields', usual)
            root.put(f'{PARAM}part_{item["kind"]}.bin', struct.pack('<I', number) + bytes.fromhex(fields))
            if 'creation' in item:      # only hair is tried here
                shown, make = f'{PARAM}part_vhair.bin', f'{PARAM}make_hair_param.bin'
                table = root.get(shown)
                like = part_id.number(item['creation']['like'])
                row = next(table[at:at + 0xF4] for at in range(0, len(table), 0xF4) if like in struct.unpack_from('<7I', table, at + 0x18))
                struct.pack_into('<I', row, 0, number + 7)
                struct.pack_into('<7I', row, 0x18, *[number] * 7)
                root.put(shown, row)
                row = root.get(make)[:0x30]
                struct.pack_into('<I', row, 0, zlib.crc32(name.encode()))
                struct.pack_into('<I', row, 0xC, number + 7)
                row[0x26:0x2F] = b'\1' * 9
                root.put(make, row)
        for item in mod.items:
            if item['type'] == 'look':
                look = root.get(look_path(item['character']))
                if 'file' in item:
                    look[:] = mod.read(item)
                for kind, value in item.get('parts', {}).items():
                    struct.pack_into('<I', look, 0xF8 + 4 * modpack.LOOK_PARTS.index(kind), 0xFFFFFFFF if value == 'none' else resolve(value))
                shown_parts(look, {kind: root.get(f'{PARAM}part_v{kind}.bin') for kind in ('body', 'leg', 'hair', 'face')})
        for item in mod.items:
            for row in item['rows'] if item['type'] == 'rows' else ():
                at = root.row(item['table'], resolve(row['id']))
                for field in row['fields']:
                    value = field['value'] if field['type'] == 'f32' else resolve(field['value'])
                    code = {'u8': 'B', 'u16': 'H', 'u32': 'I', 'f32': 'f'}[field['type']]
                    struct.pack_into('<' + (code.lower() if value < 0 else code), root.get(item['table']), at + field['at'], value)
    if root.changed:
        files[ROOT] = (root.finish(), 'replace')
    return files


def shown_parts(look, tables):
    """A look with its body, legs, hair and face as part_v* ids: only those have a priority when the created hero does an EX fusion.
    tables: {kind: bytearray of part_v<kind>.bin}, a part without a row there gets one. Written apart from parts.rs."""
    for kind in ('body', 'leg', 'hair', 'face'):
        at, table = 0xF8 + 4 * modpack.LOOK_PARTS.index(kind), tables[kind]
        part, = struct.unpack_from('<I', look, at)
        if part == 0xFFFFFFFF or part & 15 != modpack.LOOK_PARTS.index(kind) + 1:
            continue
        row = next((table[row:row + 0xF4] for row in range(0, len(table), 0xF4) if struct.unpack_from('<I', table, row)[0] == part + 7), None)
        if row is None:
            seventh = part if kind == 'hair' else 0xFFFFFFFF
            row = struct.pack('<6I', part + 7, 0, 0x01010100, 0x01010101, 0x00010101, 0) + struct.pack('<7I', *[part] * 6, seventh)
            row += struct.pack('<I', 6 if kind == 'body' else 0xFFFFFFFF) + bytes(0x18) + struct.pack('<II', kind != 'face', 0)
            table += row + struct.pack('<39f', *[-1.0] * 39)
        if set(struct.unpack_from('<6I', row, 0x18)) == {part}:
            struct.pack_into('<I', look, at, part + 7)


def with_items(path, number, items, files=None, **changes):
    """A package with items as they are, and {name in the zip: content}."""
    package(path, number, {}, items=items, **changes)
    with zipfile.ZipFile(path, 'a') as archive:
        for name, content in (files or {}).items():
            archive.writestr(name, content)


def set_order(folder, ids, **places):
    modpack.write_text(folder / 'mods/mods.json', json.dumps({'format': 1, 'mods': [
        {'id': mod, 'enabled': True} | ({'place': places['place']} if mod == places.get('mod') else {}) for mod in ids]}))


def mod_id(number):
    return f'{number:08}-0000-4000-8000-000000000000'


def title(number):
    return f'Test {number} 1.0.0'


def given(paths):
    folder = data_folder('given')
    packages = [modpack.Package(path) for path in paths]
    for path in paths:
        shutil.copy(path, folder / 'mods')
    ids = [mod.id for mod in packages]
    set_order(folder, ids)
    log = dump(folder)
    same_as_packed(folder, 'the given packages together', all_expected(folder))
    verdict('no warnings about them', 'WARN' not in log and 'ERROR' not in log, str(folder / 'log.txt'))
    first = numbers(folder)
    wanted = {(mod.id, item['key']) for mod in packages for item in mod.items if item['type'] == 'part'}
    verdict('every part has a number', set(first) == wanted and len(set(first.values())) == len(wanted), str(first))

    # an update with one part more at the front, the order turned around, and another mod's parts before all
    mod = packages[0]
    with zipfile.ZipFile(mod.path) as archive:
        content = {name: archive.read(name) for name in archive.namelist()}
    made = json.loads(content.pop('mod.json'))
    made['version'] = '99.0.0'
    part = next(item for item in made['items'] if item['type'] == 'part')
    made['items'].insert(0, part | {'key': 'one_more'})
    (folder / 'mods' / mod.path.name).unlink()
    with zipfile.ZipFile(folder / 'mods/updated.zip', 'w') as archive:
        archive.writestr('mod.json', json.dumps(made))
        for name, data in content.items():
            archive.writestr(name, data)
    with_items(folder / 'mods/stranger.zip', 9, [{'key': kind, 'type': 'part', 'kind': kind, 'file': 'model'} for kind in modpack.PART_KINDS
                                                 if kind != 'face'], {'model': b'a model'})
    set_order(folder, [mod_id(9), *reversed(ids)])
    log = dump(folder)
    now = numbers(folder)
    verdict('numbers stay after an update and a new order', first.items() <= now.items() and len(set(now.values())) == len(now) > len(first), str(now))
    same_as_packed(folder, 'the same after it', all_expected(folder))
    for (owner, key), name in first.items():
        print(f'     {next(mod.title for mod in packages if mod.id == owner)}: {key} is {name}')
    shutil.rmtree(folder / 'out')


def made_up():
    folder = data_folder('made_up')
    mods = folder / 'mods'
    root = game_file(ROOT)
    base = struct.unpack_from('<I', jarc_pack.read_path(root, f'{PARAM}base_param.bin'), 0x54)[0]
    vhair = jarc_pack.read_path(root, f'{PARAM}part_vhair.bin')
    like = part_id.name(struct.unpack_from('<I', vhair, 0xF4 * 3 + 0x18)[0])
    hairs = [row[0] for row in struct.iter_unpack('<I24x', jarc_pack.read_path(root, f'{PARAM}part_hair.bin'))]
    old_hair = next(part_id.name(number) for number in hairs if part_id.valid(number) and not part_id.wildcard(number))
    # one whose row isn't the usual one
    odd_hair = next(part_id.name(row[0]) for row in struct.iter_unpack('<I24s', jarc_pack.read_path(root, f'{PARAM}part_hair.bin'))
                    if part_id.valid(row[0]) and not part_id.wildcard(row[0]) and row[1].hex() != modpack.USUAL_FIELDS['hair'].lower())

    def base_row(*fields):
        return {'key': 'base', 'type': 'rows', 'table': f'{PARAM}base_param.bin', 'rows': [{'id': base, 'fields': [
            {'at': at, 'type': kind, 'value': value} for at, kind, value in fields]}]}
    hair = {'key': 'hair', 'type': 'part', 'kind': 'hair', 'file': 'hair'}
    with_items(mods / 'a.zip', 1, [hair | {'creation': {'like': like}, 'name': 'hair_424a'}, base_row((4, 'u32', '@hair'), (8, 'u16', 7), (10, 'u8', -1)),
                                   {'key': 'look', 'type': 'look', 'character': '074a', 'parts': {'hair': '@hair', 'item': 'none'}}], {'hair': b'one'})
    # two mods change other fields of a row, and one the same
    with_items(mods / 'b.zip', 2, [hair | {'replace': old_hair}, base_row((8, 'u16', 9), (12, 'f32', 1.5)),
                                   {'key': 'look', 'type': 'look', 'character': '074a', 'parts': {'face': 'face_001a', 'hair': '0x1234'}}], {'hair': b'two'})
    # parts made from the game's, and a look with the hair of another mod
    with_items(mods / 'c.zip', 3, [hair | {'replace': odd_hair}, {'key': 'face', 'type': 'part', 'kind': 'face', 'file': 'hair', 'replace': 'face_001a'},
                                   {'key': 'look', 'type': 'look', 'character': '075a', 'parts': {'hair': f'@{mod_id(1)}/hair', 'face': '@face'}}],
               {'hair': b'three'}, needs=[{'id': mod_id(1), 'name': 'Test 1'}])
    # mods with a mistake change nothing at all, though their first items are right
    broken = {5: {'key': 'bad', 'type': 'look', 'character': 'nobody', 'parts': {'hair': '@hair'}},
              6: {'key': 'bad', 'type': 'rows', 'table': f'{PARAM}base_param.bin', 'rows': [{'id': 0x7FFFFFF1, 'fields': []}]},
              7: {'key': 'bad', 'type': 'part', 'kind': 'hair', 'file': 'hair', 'place': 'replace', 'replace': 'hair_499a'},
              8: {'key': 'bad', 'type': 'rows', 'table': f'{PARAM}capture_param.bin', 'rows': []},
              9: base_row((0x52, 'u32', 1)) | {'key': 'bad'}}
    for number, item in broken.items():
        with_items(mods / f'{number}.zip', number, [hair, item], {'hair': b'never'})
    set_order(folder, [mod_id(number) for number in (1, 2, 3, *broken)], mod=mod_id(2), place={'hair': 'replace'})
    log = dump(folder)
    for number in broken:
        verdict(f'mod {number} with a mistake is left out', f'{title(number)} is left out' in log, str(folder / 'log.txt'))
    verdict('they got no numbers', set(numbers(folder)) == {(mod_id(1), 'hair'), (mod_id(3), 'hair'), (mod_id(3), 'face')}, str(numbers(folder)))
    same_as_packed(folder, 'rows, looks, a replacement, the creation screen', all_expected(folder, [title(number) for number in broken]))

    # a damaged slots.json is left as it is, and new parts with it
    (folder / 'slots.json').write_text('{"format": 1, "parts": [', encoding='utf-8')
    log = dump(folder)
    verdict('a damaged slots.json stays', (folder / 'slots.json').read_text(encoding='utf-8') == '{"format": 1, "parts": [' and 'slots.json' in log)
    verdict('a mod without new parts still works with it', Cpk(folder / 'out' / PATCH.name).read(f'chara/{old_hair}/{old_hair}.jmdl') == b'two')
    shutil.rmtree(folder / 'out')


def main():
    if modpack_root.exists():
        shutil.rmtree(modpack_root)
    made_up()
    if sys.argv[1:]:
        given([Path(path) for path in sys.argv[1:]])
    print(f'{len(common.failures)} failed' if common.failures else 'all passed')
    raise SystemExit(bool(common.failures))


if __name__ == '__main__':
    main()
