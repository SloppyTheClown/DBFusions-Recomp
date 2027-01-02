"""Checks the mod packages' characters, fusions and transformations without playing: what the port makes of root.jarc, system.jarc and the CPKs
must be what this script works out itself, and new characters and fusions must keep their places.

Usage: python tests/modpack_fusions_test.py       under a minute
Needs what modpack_test.py needs. Works in <assets>/modpacks/test_fusions, which it empties.
"""
import json
import re
import shutil
import struct
import zlib

import modpack_test as common
from modpack_parts_test import mod_id, shown_parts, title, with_items
from modpack_test import PATCH, data_folder, dump, same_as_packed, verdict
import jarc_pack
import modpack
import part_id
from cpk import Cpk
from grown_files import DEFAULT_LIMIT, NEW_IDS

ROOT, SYSTEM = 'pac/root.jarc', 'pac/system.jarc'
BASE, SORT, SCOUT = 'chara/param/base_param.bin', 'ui/param/name_sort/name_sort_en.bin', 'battle/pac/scout_param.bin'
MEMBER, LEARN = 'chara/param/chara_member_init_param.bin', 'battle/pac/chara_ex_skill_learn_param.bin'
FUSIONS, LOOKS = 'battle/pac/ex_fusion_chara_no_param.bin', 'chara/param/configure.jarc'
SHOWN = 'chara/param/part_v{}.bin'
TEXTS = [f'message/msg_{language}.jmsg' for language in ('en', 'es', 'fr')]
SIZES = {BASE: 0x54, SORT: 8, SCOUT: 0x48, MEMBER: 0x14, LEARN: 0x88, FUSIONS: 0x4C}
KRILLIN, YAMCHA, RAPPA = 0x250, 0x260, 0x4040
FIRST_PLACE, SECOND_PLACE, NEVER_USED = 0x4580, 0x4590, 0x5110      # base_param's fillers
FIRST_INDEX = 1034
MIXED = 'battle/pac/ex_skill_fusion_param.bin'     # rows of a move and the two that make it, loader/move_fusions.rs
SHIP, SHIP_TABLE = 'pac/cap_comm.jarc', 'camp/comm/campchara.bin'   # rows of a look and its message, loader/ship_lines.rs
ROOM = 344          # fusions of a character other than the hero, loader/character_limit.rs


def crc(text):
    return zlib.crc32(text.encode())


def rows_of(table, size):
    return [bytearray(table[at:at + size]) for at in range(0, len(table), size)]


def texts_of(data):
    """{hash: text} of a jMSG file, after checks of its order and size."""
    magic, size, count = struct.unpack_from('<4sII', data)
    pairs = list(struct.iter_unpack('<II', data[0x18:0x18 + count * 8]))
    if magic != b'jMSG' or size != len(data) or pairs != sorted(pairs) or len(dict(pairs)) != count:
        raise ValueError('not a right message file')
    found = {}
    for number, at in pairs:
        end = at + 0x18
        while data[end:end + 2] != b'\0\0':
            end += 2
        found[number] = data[at + 0x18:end].decode('utf-16-le')
    return found


def looks_of(data):
    """{hash of the look's name: (hash of the file's name, look)}, after checks of what the game's binary search needs."""
    rows, _ = jarc_pack.read_rows(data)
    order = [row[4] for row in rows]
    if order != sorted(set(order)) or any(row[0] % 4 for row in rows):
        raise ValueError('the looks are out of order')
    return {row[4]: (row[3], data[row[0]:row[0] + row[1]]) for row in rows}


class Game:
    """The tables as the mods should make them. Simple, and written apart from characters.rs."""
    def __init__(self):
        self.root, self.system = (common.game_file(path) for path in (ROOT, SYSTEM))
        self.tables = {path: rows_of(jarc_pack.read_path(self.root, path), size) for path, size in SIZES.items()}
        self.looks = looks_of(jarc_pack.read_path(self.root, LOOKS))
        self.shown = {kind: bytearray(jarc_pack.read_path(self.root, SHOWN.format(kind))) for kind in ('body', 'leg', 'hair', 'face')}
        self.texts = {path: texts_of(jarc_pack.read_path(self.system, path)) for path in TEXTS}
        english = self.texts[TEXTS[0]]
        ranks = {struct.unpack_from('<I', row)[0]: struct.unpack_from('<I', row, 4)[0] for row in self.tables[SORT]}
        self.names = [(english[name].lower(), ranks[number]) for number, name in
                      (struct.unpack_from('<I20xI', row) for row in self.tables[BASE][:FIRST_INDEX]) if name in english and number in ranks]

    def row(self, path, number, at=0):
        return next(row for row in self.tables[path] if struct.unpack_from('<I', row, at)[0] == number)

    def index(self, number):
        return self.tables[BASE].index(self.row(BASE, number))

    def rank(self, name):
        return max(rank for other, rank in self.names if other <= name.lower())

    def new_character(self, number, like, listed=True):
        place = self.index(number)
        row = bytearray(self.row(BASE, like))
        struct.pack_into('<I', row, 0, number)
        struct.pack_into('<H', row, 0x4C, place - 10 if listed else 0xFFFF)
        self.tables[BASE][place] = row
        for path in (MEMBER, LEARN):
            copied = [bytearray(row) for row in self.tables[path] if struct.unpack_from('<I', row)[0] == like]
            for row in copied:
                struct.pack_into('<I', row, 0, number)
                self.put(path, row)
        # here the first word is a number of the row's own; the game's fillers have rows, those of a raised limit don't
        copied, highest = bytearray(self.row(SCOUT, like, 4)), max(struct.unpack_from('<I', row)[0] for row in self.tables[SCOUT])
        own = [struct.unpack_from('<I', row)[0] for row in self.tables[SCOUT] if struct.unpack_from('<I', row, 4)[0] == number]
        struct.pack_into('<II', copied, 0, own[0] if own else highest + 1, number)
        self.put(SCOUT, copied)

    def put(self, path, row):
        places = [place for place, other in enumerate(self.tables[path]) if other[:4] == row[:4]]
        if places:
            self.tables[path][places[0]] = row
        else:
            self.tables[path].append(row)

    def name(self, number, owner, key, name, full_name=None, description=None):
        row, text = self.row(BASE, number), f'mod:{mod_id(owner)}:{key}'
        struct.pack_into('<I', row, 0x18, crc(text))
        said = {text: name, text + '_forEX': full_name or name}
        if description:
            struct.pack_into('<I', row, 0x1C, crc(text + '_description'))
            said[text + '_description'] = description
        for texts in self.texts.values():
            texts.update({crc(text): value for text, value in said.items()})
        try:
            struct.pack_into('<I', self.row(SORT, number), 4, self.rank(name))
        except StopIteration:
            self.tables[SORT].append(bytearray(struct.pack('<II', number, self.rank(name))))

    def look(self, number, owner, key, content=None, **parts):
        row, name = self.row(BASE, number), f'mod_{crc(f"mod:{mod_id(owner)}:{key}"):08x}'
        look = bytearray(content or self.looks[struct.unpack_from('<I', row, 0x10)[0]][1])
        for kind, value in parts.items():
            struct.pack_into('<I', look, 0xF8 + 4 * modpack.LOOK_PARTS.index(kind), value)
        shown_parts(look, self.shown)
        struct.pack_into('<I', row, 0x10, crc(name))
        self.looks[crc(name)] = crc(f'{name}.bin'), bytes(look)

    def fusion(self, first, second):
        return next(row for row in self.tables[FUSIONS] if {first, second} == set(struct.unpack_from('<II', row, 4)))

    def check(self, folder, name, files=None):
        """The archives the port made against these, then both CPKs byte for byte. files: what else the mods bring"""
        made = Cpk(folder / 'out' / PATCH.name)
        root, system = made.read(ROOT), made.read(SYSTEM)
        for path in SIZES:
            verdict(f'{name}: {path}', jarc_pack.read_path(root, path) == b''.join(self.tables[path]))
        looks, texts = jarc_pack.read_path(root, LOOKS), {path: jarc_pack.read_path(system, path) for path in TEXTS}
        verdict(f'{name}: the looks', looks_of(looks) == self.looks)
        verdict(f'{name}: the texts in three languages', all(texts_of(texts[path]) == self.texts[path] for path in TEXTS))
        # the rest of both archives is as it was
        tables = {path: b''.join(rows) for path, rows in self.tables.items()} | {SHOWN.format(kind): bytes(table) for kind, table in self.shown.items()}
        verdict(f'{name}: nothing else in root.jarc', jarc_pack.rebuild(self.root, tables | {LOOKS: looks}) == root)
        verdict(f'{name}: nothing else in system.jarc', jarc_pack.rebuild(self.system, texts) == system)
        same_as_packed(folder, name, (files or {}) | {ROOT: (root, 'replace'), SYSTEM: (system, 'replace')})

    def hero_fusion(self, number, like):
        """what a new character without a fusion of the hero gets: the row of the character it is like, but it needs nothing"""
        row = bytearray(next(row for row in self.tables[FUSIONS] if struct.unpack_from('<2I', row, 4) == (0, like)))
        struct.pack_into('<I', row, 8, number)
        row[0x1C:] = struct.pack('<2I', 1, 1).ljust(48, b'\0')
        return row


def ship_lines(game, **own):
    """cap_comm.jarc with the lines of the characters the mods made or changed. own: {name: (id, whose line it has, text key or None)}"""
    archive = common.game_file(SHIP)
    table = rows_of(jarc_pack.read_path(archive, SHIP_TABLE), 0x20)
    said = {bytes(row[:4]): row for row in reversed(table)}
    new = []
    for number, like_look, key in own.values():
        look = bytes(game.row(BASE, number)[0x10:0x14])
        message = struct.pack('<I', crc(key)) if key else said[like_look][4:8]
        if look in said:
            said[look][4:8] = message
        else:
            new.append(bytearray(look + message + struct.pack('<6I', 0, 0x30, 0, 0, 0, 0)))
    table += sorted(new, key=lambda row: struct.unpack_from('<I', row))
    return jarc_pack.rebuild(archive, {SHIP_TABLE: b''.join(table)})


def fusion_row(result, first, second, skill, energy, rank, *conditions):
    values = [value for condition in conditions for value in condition]
    return bytearray(struct.pack('<4I6xH', result, first, second, skill, 0)[:0x10] + struct.pack('<6H', *energy, rank)
                     + struct.pack('<12I', *values, *[0] * (12 - len(values))))


def set_order(folder, *numbers, off=()):
    modpack.write_text(folder / 'mods/mods.json', json.dumps({'format': 1, 'mods': [
        {'id': mod_id(number), 'enabled': number not in off} for number in numbers]}))


def slots_of(folder):
    slots = json.loads((folder / 'slots.json').read_text(encoding='utf-8'))
    return [(slot['mod'], slot['key'], slot['id']) for slot in slots.get('characters', [])], \
        [(slot['mod'], slot['key'], slot['hero']) for slot in slots.get('fusions', [])]


def fusion(key, result, first, second, **more):
    return {'key': key, 'type': 'ex_fusion', 'result': result, 'first': first, 'second': second} | more


def broken_items(game):
    """{mod number: (an item with a mistake, what the log says of it)}"""
    new = {'key': 'bad', 'type': 'character', 'like': '0x250', 'name': 'Bad'}
    full = {'skill': 0, 'rank': 'C', 'energy': {}}
    return {
        10: (new | {'like': '0x7FFF0'}, 'no character'),
        11: (new | {'like': hex(FIRST_PLACE)}, 'no character'),
        12: (new | {'replace': '0x250'}, ''),
        13: ({'key': 'bad', 'type': 'character', 'like': '0x250'}, 'needs a name'),
        14: (fusion('bad', '@fine', '0x250', '0x250', **full), 'two different'),
        15: (fusion('bad', '0x250', 0, '0x260', **full), 'created hero'),
        16: (fusion('bad', '0x250', '0x260', hex(NEVER_USED), **full), 'no character'),
        17: (fusion('bad', '@nobody', '0x250', '0x260'), 'nobody'),
        18: (fusion('bad', '@fine', '0x250', '0x260', rank='S', energy={}), ''),
        19: (fusion('bad', '@fine', '0x250', '0x260', **full, conditions=[]), 'conditions'),
        20: (new | {'fields': [{'at': 0x52, 'type': 'u32', 'value': 1}]}, ''),
        21: (new | {'look': {'parts': {'tail': 'none'}}}, ''),
    }


def made_up():
    folder = data_folder('made_up')
    mods, game = folder / 'mods', Game()
    krillins, rappas = (bytes(game.row(BASE, number)[0x10:0x14]) for number in (KRILLIN, RAPPA))
    old_look = game.looks[struct.unpack_from('<I', game.row(BASE, RAPPA), 0x10)[0]][1]
    vegetas = next(row for row in game.tables[FUSIONS] if struct.unpack_from('<I', row, 4)[0] not in (0, KRILLIN, YAMCHA))
    result, first, second = struct.unpack_from('<III', vegetas)
    free = next(struct.unpack_from('<I', row)[0] for row in game.tables[BASE][2:]
                if not any({KRILLIN, struct.unpack_from('<I', row)[0]} == set(struct.unpack_from('<II', other, 4)) for other in game.tables[FUSIONS])
                and struct.unpack_from('<I', row)[0] not in (KRILLIN, YAMCHA, result))
    with_items(mods / 'a.zip', 1, [
        {'key': 'fighter', 'type': 'character', 'like': '0x250', 'name': 'Krillcha', 'full_name': 'Krillcha the Té\u2605st', 'description': 'One.\nTwo.',
         'icon': 'icon', 'look': {'parts': {'hair': 'none', 'face': 'face_001a'}}, 'fields': [{'at': 0x24, 'type': 'u32', 'value': 4321}]},
        {'key': 'friend', 'type': 'character', 'like': RAPPA, 'name': 'zzz Last', 'listed': False, 'look': {'file': 'look'}},
        fusion('both', '@fighter', '0x250', '0x260', skill=77, rank='S', energy={'red': 100, 'green': 7},
               conditions=[{'type': 'second_level', 'value': 3}, {'type': 'has_ally', 'value': '@friend'}]),
        fusion('hero', 0, 0, '@friend', skill=5, rank='G', energy={'blue': 1}),
        fusion('old_pair', result, second, first, rank='B')], {'icon': b'an icon', 'look': old_look[::-1]})
    # changes a character and, w/ the two the other way round, the first mod's fusion; the last takes the rest from the game's
    with_items(mods / 'b.zip', 2, [
        {'key': 'who', 'type': 'character', 'replace': '0x260', 'name': 'Wolf', 'icon': 'icon'},
        fusion('again', '0x4040', '0x260', '0x250', rank='A', skill=8, energy={}),
        fusion('like_the_games', result, '0x250', hex(free))], {'icon': b'a wolf'})
    broken = broken_items(game)
    for number, (item, _) in broken.items():
        with_items(mods / f'{number}.zip', number, [{'key': 'fine', 'type': 'character', 'like': '0x250', 'name': 'Never'}, item])
    set_order(folder, *broken, 1, 2)
    log = dump(folder)
    for number, (item, reason) in broken.items():
        line = next((line for line in log.splitlines() if f'{title(number)} is left out' in line or f'{number}.zip is left out' in line), '')
        verdict(f'mod {number} with a mistake is left out', line and reason in line, line or json.dumps(item))
    # the Save Editor's lists have them from here (user 2026-12-23: a mod's character wasn't found)
    named = [line for line in log.splitlines() if line.startswith('name 0x')]
    verdict('the port knows the names the mods give', named == [f'name {YAMCHA:#x} Wolf', f'name {FIRST_PLACE:#x} Krillcha', f'name {SECOND_PLACE:#x} zzz Last'], str(named))
    characters = [(mod_id(1), 'fighter', hex(FIRST_PLACE)), (mod_id(1), 'friend', hex(SECOND_PLACE))]
    fusions = [(mod_id(1), 'both', False), (mod_id(1), 'hero', True), (mod_id(1), 'hero:fighter', True), (mod_id(2), 'like_the_games', False)]
    verdict('places go to what is new, and not to the broken ones', slots_of(folder) == (characters, fusions), str(slots_of(folder)))

    def first_mod(game):
        game.new_character(FIRST_PLACE, KRILLIN)
        game.new_character(SECOND_PLACE, RAPPA, listed=False)
        game.name(FIRST_PLACE, 1, 'fighter', 'Krillcha', 'Krillcha the Té\u2605st', 'One.\nTwo.')
        game.name(SECOND_PLACE, 1, 'friend', 'zzz Last')
        game.look(FIRST_PLACE, 1, 'fighter', hair=0xFFFFFFFF, face=part_id.number('face_001a'))
        game.look(SECOND_PLACE, 1, 'friend', old_look[::-1])
        struct.pack_into('<I', game.row(BASE, FIRST_PLACE), 0x24, 4321)
        struct.pack_into('<H', game.fusion(first, second), 0x1A, 1)

    def second_mod(game):
        game.name(YAMCHA, 2, 'who', 'Wolf')

    def taken_from_games(game):
        row = bytearray(game.row(FUSIONS, result))
        struct.pack_into('<2I', row, 4, KRILLIN, free)
        row[0x1C:] = struct.pack('<2I', 1, 1) + bytes(40)
        return row
    icon = 'ui/picture/char_icon_{:04}.jtex'
    icons = {icon.format(FIRST_INDEX): (b'an icon', 'new'),
             icon.format(FIRST_INDEX + 1): (common.game_file(icon.format(game.index(RAPPA))), 'new')}
    wolf = {icon.format(game.index(YAMCHA)): (b'a wolf', 'new')}
    for change in (first_mod, second_mod):
        change(game)
    model, hero = taken_from_games(game), fusion_row(0, 0, SECOND_PLACE, 5, (0, 1, 0, 0, 0), 4, (1, 1))
    game.tables[FUSIONS] += [fusion_row(RAPPA, KRILLIN, YAMCHA, 8, (0,) * 5, 2, (2, 3), (13, SECOND_PLACE)), hero, game.hero_fusion(FIRST_PLACE, KRILLIN), model]
    # nobody gave them a line: as Krillin and Rappa
    ship = {SHIP: (ship_lines(game, one=(FIRST_PLACE, krillins, None), two=(SECOND_PLACE, rappas, None)), 'replace')}
    game.check(folder, 'two mods', icons | wolf | ship)
    again = game.tables

    # without the first mod, the places of its fusions stay, dead, and the second's own fusion is new
    set_order(folder, *broken, 1, 2, off=(1,))
    dump(folder)
    fusions.append((mod_id(2), 'again', False))
    verdict('places stay when a mod is off', slots_of(folder) == (characters, fusions), str(slots_of(folder)))
    game = Game()
    second_mod(game)
    game.tables[FUSIONS] += [fusion_row(NEVER_USED, NEVER_USED, NEVER_USED, 0, (0,) * 5, 0),
                             *[fusion_row(0, 0, NEVER_USED, 0, (0,) * 5, 0, (6, NEVER_USED))] * 2,
                             taken_from_games(game), fusion_row(RAPPA, YAMCHA, KRILLIN, 8, (0,) * 5, 2, (1, 1))]
    game.check(folder, 'the first one off', wolf)

    # on again, in the same places; the slot "again" got above isn't used then
    set_order(folder, *broken, 1, 2)
    dump(folder)
    root = Cpk(folder / 'out' / PATCH.name).read(ROOT)
    verdict('on again, all is as before', slots_of(folder) == (characters, fusions)
            and all(jarc_pack.read_path(root, path) == b''.join(again[path]) for path in SIZES))

    slots = (folder / 'slots.json').read_bytes()
    set_order(folder, *broken, 1, 2, off=(1, 2))
    dump(folder)
    same_as_packed(folder, 'all off, the CPKs are the game\'s', {})
    verdict('all off, the places stay', (folder / 'slots.json').read_bytes() == slots)
    shutil.rmtree(folder / 'out')


def on_the_ship():
    """A line of a new character, of one who shares the look of the one it is like, and of two of the game's"""
    folder, game = data_folder('on_the_ship'), Game()
    with_items(folder / 'mods/a.zip', 1, [
        {'key': 'dressed', 'type': 'character', 'like': hex(KRILLIN), 'name': 'Dressed', 'look': {'parts': {'hair': 'none'}}, 'ship_line': 'Mine!'},
        {'key': 'plain', 'type': 'character', 'like': hex(KRILLIN), 'name': 'Plain', 'ship_line': 'Two\nlines.'},
        {'key': 'wolf', 'type': 'ship_line', 'character': hex(YAMCHA), 'text': 'I have been waiting here for somebody to talk to.'},
        {'key': 'other', 'type': 'character', 'replace': hex(RAPPA), 'ship_line': 'Hm.'}])
    line = {'key': 'bad', 'type': 'ship_line', 'character': hex(YAMCHA), 'text': 'x'}
    broken = {2: (line | {'text': ' '}, "can't be empty"), 3: (line | {'text': '<b>'}, '<'), 4: (line | {'character': '0x0'}, 'roams'), 5: (line | {'character': '@nobody'}, 'nobody')}
    for number, (item, _) in broken.items():
        with_items(folder / f'mods/{number}.zip', number, [item])
    set_order(folder, *broken, 1)
    log = dump(folder)
    for number, (_, reason) in broken.items():
        said = next((line for line in log.splitlines() if f'{title(number)} is left out' in line or f'{number}.zip is left out' in line), '')
        verdict(f'on the ship: mod {number} with a mistake is left out', said and reason in said, said or str(folder / 'log.txt'))
    game.new_character(FIRST_PLACE, KRILLIN)
    game.new_character(SECOND_PLACE, KRILLIN)
    game.name(FIRST_PLACE, 1, 'dressed', 'Dressed')
    game.name(SECOND_PLACE, 1, 'plain', 'Plain')
    game.look(FIRST_PLACE, 1, 'dressed', hair=0xFFFFFFFF)
    # a copy of the look, as Krillin keeps his line
    row, copy = game.row(BASE, SECOND_PLACE), f'mod_ship_{SECOND_PLACE:08x}'
    look = bytearray(game.looks[struct.unpack_from('<I', row, 0x10)[0]][1])
    shown_parts(look, game.shown)
    struct.pack_into('<I', row, 0x10, crc(copy))
    game.looks[crc(copy)] = crc(f'{copy}.bin'), bytes(look)
    said = {'dressed': 'Mine!', 'plain': 'Two\nlines.', 'wolf': 'I have been waiting here for\nsomebody to talk to.', 'other': 'Hm.'}
    keys = {key: f'mod:{mod_id(1)}:{key}:ship' for key in said}
    for texts in game.texts.values():
        texts.update({crc(keys[key]): text for key, text in said.items()})
    game.tables[FUSIONS] += [game.hero_fusion(FIRST_PLACE, KRILLIN), game.hero_fusion(SECOND_PLACE, KRILLIN)]
    people = {'dressed': FIRST_PLACE, 'plain': SECOND_PLACE, 'wolf': YAMCHA, 'other': RAPPA}
    ship = ship_lines(game, **{key: (number, None, keys[key]) for key, number in people.items()})
    icon = 'ui/picture/char_icon_{:04}.jtex'
    krillin = common.game_file(icon.format(game.index(KRILLIN)))
    made = Cpk(folder / 'out' / PATCH.name).read(SHIP)
    verdict('on the ship: the lines', made == ship, str(folder))
    game.check(folder, 'on the ship', {icon.format(FIRST_INDEX + at): (krillin, 'new') for at in range(2)} | {SHIP: (ship, 'replace')})
    shutil.rmtree(folder / 'out')


def fused_twice():
    """A fusion of somebody who is a fusion already is fine, in any order, also of one of the game's. One that needs its own result is left out."""
    folder, game = data_folder('fused_twice'), Game()
    new = {'type': 'character', 'like': '0x250'}
    full = {'skill': 1, 'rank': 'C', 'energy': {}}
    with_items(folder / 'mods/a.zip', 1, [
        new | {'key': 'plain', 'name': 'Plain'}, new | {'key': 'once', 'name': 'Once'}, new | {'key': 'twice', 'name': 'Twice'},
        fusion('second', '@twice', '0x250', '@once', **full), fusion('first', '@once', '0x250', '@plain', **full)])
    with_items(folder / 'mods/c.zip', 3, [new | {'key': 'hen', 'name': 'Hen'}, new | {'key': 'egg', 'name': 'Egg'},
                                          fusion('laid', '@egg', '0x250', '@hen', **full), fusion('hatched', '@hen', '0x250', '@egg', **full)])
    of_game = next(row for row in game.tables[FUSIONS] if struct.unpack_from('<I', row)[0] and struct.unpack_from('<I', row, 4)[0] != KRILLIN)
    with_items(folder / 'mods/b.zip', 2, [new | {'key': 'more', 'name': 'More'},
                                          fusion('games', '@more', '0x250', hex(struct.unpack_from('<I', of_game)[0]), **full)])
    set_order(folder, 1, 2, 3)
    log = dump(folder)
    rows = [struct.unpack_from('<3I', row) for row in rows_of(jarc_pack.read_path(Cpk(folder / 'out' / PATCH.name).read(ROOT), FUSIONS), SIZES[FUSIONS])]
    rows = rows[len(game.tables[FUSIONS]):]
    plain, once, twice, more, hen, egg = 0x4580, 0x4590, 0x4600, 0x4610, 0x4620, 0x4630     # the first fillers of base_param, there is a gap in them
    made = {row for row in rows if row[1] and NEVER_USED not in row}
    chain = {(twice, KRILLIN, once), (once, KRILLIN, plain), (more, KRILLIN, struct.unpack_from('<I', of_game)[0])}
    verdict('the fusions of fusions are there', chain <= made, str([[hex(number) for number in row] for row in rows]))
    verdict('a circle is broken', len(made - chain) < 2 and made - chain <= {(egg, KRILLIN, hen), (hen, KRILLIN, egg)}, str(made - chain))
    verdict('the log names what is left out', 'is needed for it' in log, str(folder / 'log.txt'))
    shutil.rmtree(folder / 'out')


def limits():
    """As many new characters as there are places, each with a fusion with the hero, and as many fusions of one character as there is room for."""
    folder = data_folder('limits')
    game = Game()
    count = len(game.tables[BASE]) - FIRST_INDEX - 1        # the last filler is never used
    everyone = [{'key': f'c{number}', 'type': 'character', 'like': '0x250', 'name': f'No {number}'} for number in range(count)]
    with_items(folder / 'mods/full.zip', 1, everyone)
    with_items(folder / 'mods/more.zip', 2, [everyone[0]])
    mine = sum(KRILLIN in struct.unpack_from('<II', row, 4) for row in game.tables[FUSIONS])
    for number, extra in ((3, ROOM - mine), (4, 1)):
        with_items(folder / f'mods/fusions{number}.zip', number, [
            fusion(f'f{place}', RAPPA, KRILLIN, NEW_IDS[place if number == 3 else ROOM],
                   skill=1, rank='C', energy={}) for place in range(extra)])
    set_order(folder, 1, 2, 3, 4)
    log = dump(folder)
    characters, fusions = slots_of(folder)
    verdict(f'{count} new characters', len({number for _, _, number in characters}) == count and hex(NEVER_USED) not in {number for _, _, number in characters})
    verdict('one more is left out', f'{title(2)} is left out' in log and 'no place is left' in log, str(folder / 'log.txt'))
    of_hero = [key for _, key, hero in fusions if hero]
    fusions = [place for place in fusions if not place[2]]
    room = DEFAULT_LIMIT - sum(struct.unpack_from('<II', row, 0) == (0, 0) for row in game.tables[FUSIONS])
    verdict('each new character has a fusion with the hero, as far as there is room', len(of_hero) == min(count, room), f'{len(of_hero)} of {count}, {room}')
    verdict(f'{ROOM - mine} more fusions for a character that has {mine}', len(fusions) == ROOM - mine and f'{title(3)} is left out' not in log, str(fusions))
    verdict('one more fusion is left out', f'{title(4)} is left out' in log and f'room for {ROOM}' in log, str(folder / 'log.txt'))
    shutil.rmtree(folder / 'out')


PAIRS, MOVES, EFFECTS = 'chara/param/fusion_chara_no_param.bin', 'battle/pac/ex_skill_param.bin', 'battle/pac/ailment_param.bin'
EQUIPS, SCENES = 'battle/pac/ex_skill_equip_param.bin', 'special/cut_scene_param.bin'
BATTLE_SIZES = {PAIRS: 0x8C, MOVES: 0x158, EFFECTS: 0x70}
PICCOLO, GOHAN, FUSION_MOVE = 0x241, 0x100, 0x28BEE6B1
SUPER_SAIYAN_2, SUPER_SAIYAN_2_EFFECT = 0x3C3B6FF1, 0x13      # the first of the four the loader hands out
BEAM, STRONGER_BEAM, KAMEHAMEHA, RUSH = 0x0BE37364, 0xD7ADBD15, 0x9D52F93F, 0x5C60C7A0
# versions of moves by their own ids, as the game's pairs name them (user 2026-12-23: the example was refused)
VERSIONS = [0x6D1E39E1, 0x7902869C, 0xB3C719A3]


def battle_table(path):
    return rows_of(jarc_pack.read_path(common.game_file(ROOT), path), BATTLE_SIZES[path])


def in_battles():
    """An in-battle fusion is one row more; a transformation changes the rows of one the game never uses."""
    folder = data_folder('in_battles')
    wanted = {path: battle_table(path) for path in BATTLE_SIZES}
    form = {'key': 'form', 'type': 'transformation', 'name': 'Form', 'boost': 120, 'turns': 4, 'energy': 6, 'aura': '#FFFFFF',
            'hair': 'vhair_039a', 'characters': [{'character': 0}]}
    pair = {'key': 'pair', 'type': 'battle_fusion', 'result': '@new', 'first': hex(PICCOLO), 'second': hex(GOHAN),
            'moves': [[BEAM, KAMEHAMEHA, RUSH], VERSIONS]}
    new = {'key': 'new', 'type': 'character', 'like': '0x250', 'name': 'New'}
    with_items(folder / 'mods/good.zip', 1, [new, pair, form])
    with_items(folder / 'mods/five.zip', 2, [form | {'key': f'form{number}'} for number in range(4)])
    with_items(folder / 'mods/move.zip', 3, [new, pair | {'moves': [[BEAM, KAMEHAMEHA, 1]]}])
    with_items(folder / 'mods/hair.zip', 4, [form | {'hair': 'vhair_999a'}])
    # the fields for parts, colours and aura: each mistake leaves the whole mod out
    more = {'part_changes': {'body': {'*': 'vbody_999z'}}}
    with_items(folder / 'mods/part.zip', 5, [form | more])
    with_items(folder / 'mods/naked.zip', 6, [form | {'part_changes': {'body': {'*': 'none'}}}])
    with_items(folder / 'mods/colour.zip', 7, [form | {'colors': {'top': 'red'}}])
    with_items(folder / 'mods/slot.zip', 8, [form | {'part_changes': {'cape': {'*': 'none'}}}])
    # what has to be done first
    for number, need in ((9, {'type': 'story_event', 'value': 1}), (10, {'type': 'hp_below', 'value': 100}), (11, {'type': 'knows', 'value': '@nobody'}),
                         (12, {'type': 'in_form', 'value': '@form'}), (13, {'type': 'count', 'value': {'of': 'nothing', 'at_least': 1}})):
        with_items(folder / f'mods/need{number}.zip', number, [form | {'needs': [need]}])
    with_items(folder / 'mods/join.zip', 14, [new | {'needs': [{'type': 'allies_over', 'value': 9}]}])
    set_order(folder, *range(1, 15))
    log = dump(folder)
    for number, reason in ((2, 'room for 4'), (3, 'no move'), (4, ''), (5, ''), (6, 'without a body'), (7, 'no colour'), (8, 'nothing a character wears'), *((number, '') for number in range(9, 15))):
        line = next((line for line in log.splitlines() if f'{title(number)} is left out' in line or number > 8 and re.search(rf'(need{number}|join)\.zip is left out', line)), '')
        verdict(f'in battles: mod {number} with a mistake is left out', line and reason in line, line or str(folder / 'log.txt'))
    root = Cpk(folder / 'out' / PATCH.name).read(ROOT)
    found = {path: rows_of(jarc_pack.read_path(root, path), size) for path, size in BATTLE_SIZES.items()}

    moves = [BEAM, KAMEHAMEHA, RUSH] + VERSIONS * 9
    wanted[PAIRS].append(bytearray(struct.pack('<35I', PICCOLO, GOHAN, FIRST_PLACE, FIRST_PLACE, FUSION_MOVE, *moves)))
    verdict('in battles: the pair is one row more', found[PAIRS] == wanted[PAIRS])
    key = f'mod:{mod_id(1)}:form'
    for row in wanted[MOVES]:
        if SUPER_SAIYAN_2 in struct.unpack_from('<2I', row, 0xA0):
            struct.pack_into('<2I', row, 0xAC, crc(key), crc(key + '_description'))
            struct.pack_into('<I', row, 0xCC, 6)
    verdict('in battles: the move has the new texts and Ki, no other changed', found[MOVES] == wanted[MOVES])
    effects = {struct.unpack_from('<I', row)[0]: row for row in found[EFFECTS]}
    effect = effects.pop(SUPER_SAIYAN_2_EFFECT)
    verdict('in battles: the effect has a label of its own', struct.unpack_from('<I', effect, 8)[0] == crc(key + '_label'), effect.hex())
    verdict('in battles: the effect has the boost and the turns',
            struct.unpack_from('<2I', effect, 0x34) + struct.unpack_from('<2I', effect, 0x40) == (120, 0, 2, 4), effect.hex())
    verdict('in battles: no other effect changed', all(effects.get(struct.unpack_from('<I', row)[0], row) == row for row in wanted[EFFECTS]))
    shutil.rmtree(folder / 'out')


def own_moves():
    """A new move is a row more in both tables; a changed one stays where it is; each scene is a file and a row of its own."""
    folder = data_folder('own_moves')
    scene = common.game_file('special/spc_as_0300.jarc')      # com and all five enemies
    new = {'key': 'new', 'type': 'move', 'like': hex(KAMEHAMEHA), 'name': 'New one', 'description': 'What it does', 'energy': 4, 'power': 700,
           'scene': 'files/a.jarc', 'sounds_of': 'spc_as_0380', 'characters': [{'character': hex(GOHAN), 'level': 5}]}
    changed = {'key': 'old', 'type': 'move', 'replace': hex(KAMEHAMEHA), 'power': 1}
    with_items(folder / 'mods/good.zip', 1, [new, changed], {'files/a.jarc': scene})
    with_items(folder / 'mods/no_move.zip', 2, [new | {'like': '0x1'}], {'files/a.jarc': scene})
    with_items(folder / 'mods/no_scene.zip', 3, [new], {'files/a.jarc': b'nothing'})
    with_items(folder / 'mods/no_sounds.zip', 4, [new | {'sounds_of': 'nothing'}], {'files/a.jarc': scene})
    set_order(folder, 1, 2, 3, 4)
    log = dump(folder)
    for number, reason in ((2, 'no move'), (3, 'no scene'), (4, 'no scene')):
        line = next((line for line in log.splitlines() if f'{title(number)} is left out' in line), '')
        verdict(f'moves: mod {number} with a mistake is left out', line and reason in line, line or str(folder / 'log.txt'))
    archive = Cpk(folder / 'out' / PATCH.name)
    root, before = archive.read(ROOT), common.game_file(ROOT)
    tables = {path: [rows_of(jarc_pack.read_path(data, path), size) for data in (before, root)] for path, size in ((MOVES, 0x158), (EQUIPS, 0x3C), (SCENES, 0x54))}
    (old, now), (old_versions, versions), (old_scenes, scenes) = tables.values()
    name, number = f'ms_{zlib.crc32(scene):08x}', crc(f'mod:{mod_id(1)}:new')
    first = next(row for row in old if struct.unpack_from('<I', row, 0xA0)[0] == KAMEHAMEHA)
    row = bytearray(first)
    row[:0x20] = f'{name}.jarc'.encode().ljust(0x20, b'\0')
    struct.pack_into('<2I', row, 0xA0, number, number)
    struct.pack_into('<2I', row, 0xAC, crc(f'mod:{mod_id(1)}:new'), crc(f'mod:{mod_id(1)}:new_description'))
    struct.pack_into('<I', row, 0xCC, 4)
    struct.pack_into('<I', row, 0xE0, 700)
    verdict('moves: the new one is one row more', len(now) == len(old) + 1 and now[-1] == row, now[-1].hex())
    struct.pack_into('<I', first, 0xE0, 1)
    verdict('moves: the changed one is changed, no other', now[:-1] == old)
    version = versions[-1]
    numbers = [struct.unpack_from('<H', row)[0] for row in versions]
    verdict('moves: it has one version with a number of its own', versions[:-1] == old_versions and numbers.count(numbers[-1]) == 1
            and struct.unpack_from('<2I', version, 8) == (number, number) and version[3] == 1, version.hex())
    cast = struct.unpack_from('<11I', scenes[-1], 0x28)
    verdict('moves: its scene is known with its sounds and who is in it', scenes[:-1] == old_scenes and struct.unpack_from('<I', scenes[-1])[0] == crc(name)
            and scenes[-1][4:0x24].rstrip(b'\0') == b'spc_as_0380' and {crc(who) for who in ('com', *(f'enemy{at}' for at in range(1, 6)))} <= set(cast), scenes[-1].hex())
    verdict('moves: the scene is in the game files', archive.read(f'special/{name}.jarc') == scene)
    del archive     # it holds the file open
    shutil.rmtree(folder / 'out')



def mixed_moves():
    """What two moves make: a pair of the game's stays where it is, a new one comes last, and the move they make has versions for a slot."""
    folder = data_folder('mixed_moves')
    before = rows_of(jarc_pack.read_path(common.game_file(ROOT), MIXED), 0xC)
    made, first, second = struct.unpack('<3I', before[3])
    gone = struct.unpack('<3I', before[5])
    new = {'key': 'new', 'type': 'move', 'like': hex(KAMEHAMEHA), 'name': 'New one', 'learned': 'fusion'}
    always = new | {'learned': 'always', 'characters': [{'character': hex(GOHAN)}]}
    pair = {'key': 'pair', 'type': 'move_fusion', 'result': '@new', 'first': hex(second), 'second': hex(first)}
    with_items(folder / 'mods/good.zip', 1, [pair, pair | {'key': 'other', 'result': hex(made), 'first': '@new', 'second': '@new'},
                                             pair | {'key': 'gone', 'result': 'none', 'first': hex(gone[1]), 'second': hex(gone[2])}, new])
    with_items(folder / 'mods/always.zip', 2, [always, pair])
    with_items(folder / 'mods/no_move.zip', 3, [pair | {'result': '0x1'}])
    set_order(folder, 1, 2, 3)
    log = dump(folder)
    for number, reason in ((2, 'never in a slot'), (3, 'no move')):
        line = next((line for line in log.splitlines() if f'{title(number)} is left out' in line), '')
        verdict(f'two moves make one: mod {number} with a mistake is left out', line and reason in line, line or str(folder / 'log.txt'))
    archive = Cpk(folder / 'out' / PATCH.name)
    root, number = archive.read(ROOT), crc(f'mod:{mod_id(1)}:new')
    wanted = [bytes(row) for row in before]
    wanted[3] = struct.pack('<3I', number, first, second)
    wanted[5] = struct.pack('<3I', 0, *gone[1:])
    wanted.append(struct.pack('<3I', made, number, number))
    now = [bytes(row) for row in rows_of(jarc_pack.read_path(root, MIXED), 0xC)]
    verdict('two moves make one: the pairs are changed, added and gone', now == wanted, str([row.hex() for row in now if row not in wanted]))
    versions = [row for row in rows_of(jarc_pack.read_path(root, EQUIPS), 0x3C) if struct.unpack_from('<I', row, 8)[0] == number]
    verdict('two moves make one: the new move has versions from grade C on', versions and versions[0][0x10] == 1 and all(row[3] == 0 for row in versions), len(versions))
    del archive     # it holds the file open
    shutil.rmtree(folder / 'out')


def main():
    common.WORK = common.ASSETS / 'modpacks/test_fusions'
    if common.WORK.exists():
        shutil.rmtree(common.WORK)
    made_up()
    on_the_ship()
    fused_twice()
    limits()
    in_battles()
    own_moves()
    mixed_moves()
    print(f'{len(common.failures)} failed' if common.failures else 'all passed')
    raise SystemExit(bool(common.failures))


if __name__ == '__main__':
    main()
