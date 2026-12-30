"""Checks modkit/ex_save.py: round trips on copies of real saves, and made-up saves with characters from mods. No game run.

Usage: python tests/ex_save_test.py [save folder ...]
Without folders: the Azahar backups, the limit_800 set's save and the player's own. All are only read.
"""
import shutil
import struct
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import port_paths  # noqa: E402
import ex_save  # noqa: E402
from ex_save import (BLANK, EX_NAME, FUSED_AT, HERO_ALONE, PARENTS_AT, PLAYTIME, RETAIL_LIMIT, RETAIL_SIZES,  # noqa: E402
                     UNIT_CREATED, UNIT_PARTNER, UNIT_TEAM, Extra, Save)

TITLE = '00040000001AA900'
SAVES = [*sorted((port_paths.WORKSPACE / 'Tools/azahar/save_backups').glob('*/data/00000001')),
         port_paths.ASSETS / 'mods/limit_800/user/savedata' / TITLE,
         Path.home() / 'Documents/DbFusions/user/savedata' / TITLE]
TOOL = Path(__file__).resolve().parents[1] / 'modkit/ex_save.py'
MOD_A, MOD_B, MOD_FILLER = 1088, 2495, 1040         # character numbers: first and last new one, a filler of retail
ID_A, ID_FILLER = 0x5200, 0x4640                    # ids of MOD_A and MOD_FILLER in base_param.bin
failures = []


def run(*arguments):
    done = subprocess.run([sys.executable, '-X', 'utf8', str(TOOL), *map(str, arguments)], capture_output=True, text=True,
                          encoding='utf-8')
    return done.returncode, done.stdout + done.stderr


def verdict(name, good, text=''):
    print(f'{"ok  " if good else "FAIL"} {name}' + ('' if good else f'\n{text}'))
    if not good:
        failures.append(name)


def works(name, *arguments, says=''):
    code, text = run(*arguments)
    verdict(name, code == 0 and says in text and 'Traceback' not in text, text)
    return text


def refused(name, *arguments, says):
    code, text = run(*arguments)
    verdict(name, code != 0 and says in text and text.startswith('error: '), text)


def contents(folder):
    return {file.name: file.read_bytes() for file in sorted(Path(folder).glob('*.jprm'))}


def write(save, folder):
    folder.mkdir(parents=True)
    for name, file in save.files.items():
        (folder / name).write_bytes(file.bytes())
    return folder


def entry(order, level=5):
    """An obtained character."""
    return struct.pack('<I3HHI', level, 0xFFFF, 0xFFFF, 0xFFFF, order, 1)


def team(*ids):
    return struct.pack('<B5I5I', len(ids), *ids, *[ex_save.NO_ID] * (5 - len(ids)), *[ex_save.NO_ID] * 5)


def marks(folder, limit):
    """(section, number) of every seen mark, counted bit by bit without ex_save's own reader."""
    block, found, at = Save(folder).game.block(ex_save.SEEN), set(), 0
    for section, size in enumerate([limit] * 3 + [0x10, 0x40, 0x28, 0x82, 0x96, 0x96, 0x40]):
        found |= {(section, i) for i in range(size) if block[at + i >> 3] >> (at + i & 7) & 1}
        at += size
    return found


def not_owned(save):
    return next(n for n in range(1, ex_save.FIRST_FILLER) if n not in save.orders())


def unmodded_files(name, folder):
    """Sizes, checksums and field table of the four files, read without ex_save's own classes."""
    bad = []
    for file, size in RETAIL_SIZES.items():
        data = (folder / file).read_bytes()
        if len(data) != size or zlib.crc32(data[:-4]) != struct.unpack('<I', data[-4:])[0] or struct.unpack_from('<I', data, 4)[0] != size - 4:
            bad.append(file)
    data, template = (folder / 'character.jprm').read_bytes(), (port_paths.OLD_SAVE / 'character.jprm').read_bytes()
    if data[:172] != template[:172]:                # 12 + 10 rows of 16: the same for every unmodded save
        bad.append('table of character.jprm')
    verdict(name, not bad, f'wrong: {bad}')


def real_saves(work, saves):
    for number, original in enumerate(saves):
        label = f'save {number + 1}'
        print(f'-- {label}: {original}')
        if not original.is_dir():
            verdict(f'{label} exists', False)
            continue
        copy, split, back, big, again = (work / f'real{number}{part}' for part in ('', '_split', '_back', '_big', '_again'))
        untouched = contents(original)
        if (original / ex_save.EX_NAME).exists():   # the port keeps a save with added characters split: start from it joined
            works(f'{label}: join, it is split already', 'join', original, copy, '--limit', '0x9C0')
        else:
            shutil.copytree(original, copy)
        before, limit = contents(copy), len(Save(copy).entries)
        # one with room for more may have something for ex.jprm without having one yet
        needed = 'ex.jprm with' if (original / ex_save.EX_NAME).exists() else 'no ex.jprm needed' if limit == RETAIL_LIMIT else ''
        works(f'{label}: split', 'split', copy, split, says=needed)
        unmodded_files(f'{label}: four files as the unmodded game writes them', split)
        works(f'{label}: check says safe', 'check', split)
        works(f'{label}: join', 'join', split, back, '--limit', hex(limit))
        verdict(f'{label}: byte for byte the same again', contents(back) == before)
        works(f'{label}: join for 2496', 'join', split, big, '--limit', '0x9C0')
        # besides characters from mods, which ex.jprm has
        seen = {(section, thing) for section, thing in marks(big, 0x9C0) if section > 2 or thing < ex_save.FIRST_FILLER}
        verdict(f'{label}: the same things are seen at 2496', seen == marks(split, RETAIL_LIMIT))
        works(f'{label}: split from 2496', 'split', big, again)
        verdict(f'{label}: the same four files again', contents(again) == contents(split))
        if limit == RETAIL_LIMIT:
            verdict(f'{label}: an unmodded save comes out unchanged', contents(split) == before)
        verdict(f'{label}: the original was not touched', contents(original) == untouched)


def layout(folder):
    """(where it starts, size) of every block of character.jprm in the order of the file, and the size of all of it."""
    data = (folder / 'character.jprm').read_bytes()
    rows = [struct.unpack_from('<IHHII', data, 12 + 16 * i) for i in range(struct.unpack_from('<H', data, 10)[0])]
    return sorted((value, size) for _, kind, size, value, _ in rows if kind == ex_save.JPRM_BLOCK and size), len(data) - 4 - 12 - 16 * len(rows)


def raised_layouts(work):
    """The game starts each block at a multiple of 8, which the moves' 0x1F84 isn't. The port before 0.3.2 didn't, and couldn't split
    what the game had written (22532 bytes instead of 22528)."""
    works('room for 4000 moves', 'join', port_paths.OLD_SAVE, work / 'raised', '--limit', '0x9C0')
    blocks, total = layout(work / 'raised')
    follows = [at + size + 7 & ~7 for at, size in blocks]
    verdict('the blocks lie where the game puts them', [at for at, _ in blocks] == [0, *follows[:-1]] and total == follows[-1], f'{blocks} {total:X}')
    # the layout of before: without what is free behind the moves
    save = Save(work / 'raised')
    moves = save.character.row(ex_save.MOVES)
    end = save.character.base + moves[3] + moves[2]
    data = bytearray(save.character.data[:end] + save.character.data[end + 4:])
    for at, kind, _, value, _ in save.character.rows.values():
        if kind == ex_save.JPRM_BLOCK and value > moves[3]:
            struct.pack_into('<I', data, at + 8, value - 4)
    struct.pack_into('<I', data, 4, len(data))
    save.character.data = data
    tight = write(save, work / 'tight')
    for name, folder in (('as the game writes it', work / 'raised'), ('in the layout of before 0.3.2', tight)):
        works(f'a raised save {name}: split', 'split', folder, work / f'{folder.name}_split')
        unmodded_files(f'a raised save {name}: the unmodded files', work / f'{folder.name}_split')


def play_unmodded(source, target, change):
    """Copy a split save with `change(save)` as the unmodded game's work, and a minute more playtime."""
    save = Save(source)
    save.system.set_value(PLAYTIME, save.playtime + 60000)
    change(save)
    save.store_entries()
    write(save, target)
    shutil.copy(source / EX_NAME, target)
    return target


def made_up(work):
    old = Save(port_paths.OLD_SAVE)
    works('old save with room for 2496', 'join', port_paths.OLD_SAVE, work / 'room', '--limit', '0x9C0')
    save = Save(work / 'room')
    last_order = max(save.orders().values())
    look = save.unit(UNIT_CREATED, 1)
    save.entries[MOD_A] = entry(last_order + 1)
    save.entries[MOD_B] = entry(last_order + 2)
    save.entries[MOD_FILLER] = entry(last_order + 3)
    save.entries[not_owned(save)] = entry(last_order + 4)       # an unmodded character obtained after the modded ones
    save.set_unit(UNIT_TEAM, 0, team(0, 0x4270, ID_A, 0x3970))
    save.set_unit(UNIT_TEAM, 1, team(0, ID_FILLER))
    # 0x02000000: bits the game ignores in an id
    save.set_unit(UNIT_CREATED, 1, look[:PARENTS_AT] + struct.pack('<II', 0x02000000 | ID_A, 0x3740) + look[PARENTS_AT + 8:])
    save.set_unit(UNIT_PARTNER, 0, struct.pack('<I', ID_A))
    fused = next(n for n in save.orders() if n)
    save.entries[fused] = save.entries[fused][:FUSED_AT] + b'\3' + save.entries[fused][FUSED_AT + 1:]
    save.store_entries()
    for section, number in ((0, MOD_A), (0, MOD_FILLER), (1, MOD_B)):
        save.seen[section] |= 1 << number
    save.store_seen()
    modded = write(save, work / 'modded')
    refused('a modded save is not safe', 'check', modded, says='character 2495 is not in the unmodded game')

    works('split a modded save', 'split', modded, work / 'plain', says='10 values')
    unmodded_files('modded: four files as the unmodded game writes them', work / 'plain')
    works('modded: check says safe', 'check', work / 'plain')
    plain = Save(work / 'plain')
    verdict('modded characters are not in the four files', not any(ex_save.is_added(n, e) for n, e in enumerate(plain.entries)))
    old_marks = marks(port_paths.OLD_SAVE, RETAIL_LIMIT)
    verdict('the test save has marks behind the characters', any(section > 2 for section, _ in old_marks))
    verdict('no fusion marks of mods', not any(entry[FUSED_AT] for entry in plain.entries))
    verdict('only unmodded seen marks, in their unmodded places', marks(work / 'plain', RETAIL_LIMIT) == old_marks)
    verdict('no gap in the orders', sorted(plain.orders().values()) == sorted([*old.orders().values(), last_order + 1]))
    verdict('a team with a modded member has the hero alone', plain.unit(UNIT_TEAM, 0) == HERO_ALONE)
    verdict('other teams are kept', plain.unit(UNIT_TEAM, 2) == save.unit(UNIT_TEAM, 2))
    works('join it again', 'join', work / 'plain', work / 'joined')
    verdict('modded: byte for byte the same again', contents(work / 'joined') == contents(modded))

    works('split with the save before', 'split', modded, work / 'kept', '--previous', port_paths.OLD_SAVE)
    kept = Save(work / 'kept')
    verdict('last unmodded team is kept', kept.unit(UNIT_TEAM, 0) == old.unit(UNIT_TEAM, 0))
    verdict('last unmodded look is kept', kept.unit(UNIT_CREATED, 1) == look)
    verdict('last unmodded partner is kept', kept.unit(UNIT_PARTNER, 0) == old.unit(UNIT_PARTNER, 0))
    works('join that one', 'join', work / 'kept', work / 'kept_joined')
    verdict('with the save before: the same again', contents(work / 'kept_joined') == contents(modded))

    # Played in the unmodded game in between: a new character and another team 1.
    found = not_owned(kept)

    def progress(now):
        now.entries[found] = entry(len(now.orders()), level=9)      # 42D678: the order is the number of characters
        now.set_unit(UNIT_TEAM, 0, team(0, 0x3740))
        now.seen[3] |= 1 << 15
        now.store_seen()
    played = play_unmodded(work / 'kept', work / 'played', progress)
    text = works('join after playing unmodded', 'join', played, work / 'played_joined', says='team 1 was changed')
    verdict('only the changed value is reported', text.count('note:') == 1, text)
    after = Save(work / 'played_joined')
    orders = after.orders()
    verdict('the team made in the unmodded game wins', after.unit(UNIT_TEAM, 0) == team(0, 0x3740))
    verdict('the other modded team is back', after.unit(UNIT_TEAM, 1) == save.unit(UNIT_TEAM, 1))
    verdict('the modded characters are back', all(after.entries[n] == save.entries[n] for n in (MOD_A, MOD_B, MOD_FILLER)))
    verdict('the new character is there, as the newest', after.entries[found][0] == 9 and max(orders, key=orders.get) == found
            and list(orders.values()).count(orders[found]) == 1)
    verdict('the fusion marks are back', after.entries[fused][FUSED_AT] == 3)
    verdict('seen marks of both games are there', marks(work / 'played_joined', 0x9C0)
            == old_marks | {(3, 15), (0, MOD_A), (0, MOD_FILLER), (1, MOD_B)})
    verdict('the playtime is kept', after.playtime == Save(played).playtime)
    works('split again', 'split', work / 'played_joined', work / 'played_split', '--previous', played)
    works('safe again', 'check', work / 'played_split')

    def give_away(now):
        gone = next(n for n in now.orders() if n)
        order = now.orders()[gone]
        now.entries[gone] = BLANK
        for n, other in now.orders().items():
            if other > order:
                now.set_order(n, other - 1)
    lost = play_unmodded(work / 'plain', work / 'lost', give_away)
    works('join after a character left', 'join', lost, work / 'lost_joined', says='team 1 keeps its unmodded value')
    left = sorted(Save(work / 'lost_joined').orders().values())
    verdict('orders have no gap afterwards', left == list(range(len(left))), str(left[-5:]))

    # ex.jprm missing, of another save, damaged, from a newer version
    shutil.copytree(work / 'plain', work / 'alone')
    (work / 'alone' / EX_NAME).unlink()
    works('without ex.jprm the save still joins', 'join', work / 'alone', work / 'alone_joined', says='not used')
    other = next(s for s in SAVES if s.is_dir() and s != port_paths.OLD_SAVE and len(Save(s).entries) == RETAIL_LIMIT)
    foreign = work / 'foreign'
    shutil.copytree(other, foreign)
    shutil.copy(work / 'plain' / EX_NAME, foreign)
    works('ex.jprm of another save is not used', 'join', foreign, work / 'foreign_joined', says='belongs to another save')
    verdict('and no modded character gets in', not any(map(ex_save.is_added, range(2496), Save(work / 'foreign_joined').entries)))
    longer = Save(foreign)
    longer.system.set_value(PLAYTIME, 10 ** 12)
    write(longer, work / 'longer')
    shutil.copy(work / 'plain' / EX_NAME, work / 'longer')
    works('nor when that save has more playtime', 'join', work / 'longer', work / 'longer_joined', says='belongs to another save')
    refused('--previous of another save', 'split', modded, work / 'x', '--previous', work / 'longer', says='--previous is another save')

    shutil.copytree(work / 'plain', work / 'damaged')
    data = bytearray((work / 'damaged' / EX_NAME).read_bytes())
    data[60] ^= 1
    (work / 'damaged' / EX_NAME).write_bytes(data)
    refused('a damaged ex.jprm', 'join', work / 'damaged', work / 'x', says='is damaged')
    shutil.copytree(port_paths.OLD_SAVE, work / 'damaged_game')
    data = bytearray((work / 'damaged_game/game.jprm').read_bytes())
    data[300] ^= 1
    (work / 'damaged_game/game.jprm').write_bytes(data)
    refused('a damaged save file', 'split', work / 'damaged_game', work / 'x', says='checksum is wrong')

    extra = Extra.read(work / 'plain' / EX_NAME)
    later = (99, 7, b'', b'later')
    extra.records.append(later)
    shutil.copytree(work / 'plain', work / 'newer')
    (work / 'newer' / EX_NAME).write_bytes(extra.bytes())
    works('an unknown record is reported', 'join', work / 'newer', work / 'newer_joined', says='unknown kind 99')
    works('the next split', 'split', work / 'newer_joined', work / 'newer_split', '--previous', work / 'newer')
    verdict('keeps it in ex.jprm', later in Extra.read(work / 'newer_split' / EX_NAME).records)

    refused('a folder with files is not overwritten', 'split', modded, work / 'plain', says='already has files')
    refused('joining a save that is not split', 'join', modded, work / 'x', says='is not split')
    refused('splitting a split save', 'split', work / 'plain', work / 'x', says='already has an ex.jprm')
    refused('a limit too small for the characters', 'join', work / 'plain', work / 'x', '--limit', '0x440', says='needs a limit above')
    (work / 'empty').mkdir()
    refused('a folder without a save', 'split', work / 'empty', work / 'x', says='has no system.jprm')
    verdict('refusals leave nothing behind', not (work / 'x').exists() and not list(work.glob('ex_save_*')))


def main():
    saves = [Path(argument) for argument in sys.argv[1:]] or SAVES
    work = Path(tempfile.mkdtemp(prefix='test_ex_save_'))
    try:
        real_saves(work, saves)
        made_up(work)
        raised_layouts(work)
    finally:
        shutil.rmtree(work, ignore_errors=True)
    print(f'{len(failures)} failed' if failures else 'all passed')
    sys.exit(bool(failures))


if __name__ == '__main__':
    main()
