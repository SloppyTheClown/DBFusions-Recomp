"""Checks the moves of mods that are learned into a slot (ex.jprm records 8 to 10): modkit/ex_save.py, and that the port
(loader/ex_save.rs) gives the same bytes and keeps them over runs of the game. No game run.

Usage: python tests/ex_save_learned_test.py [number of random saves, default 100]
The port's part needs ex_save_tool.exe, as tests/ex_save_port_test.py; without it only Python is checked and that is said.
The made-up saves start from port_paths.OLD_SAVE, which is only read.
"""
import random
import shutil
import struct
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from ex_save_test import MOD_A, SAVES, TITLE, contents, entry, failures, verdict, write  # noqa: E402
import ex_save_port_test as port_test  # noqa: E402
import ex_save  # noqa: E402
import port_paths  # noqa: E402
from ex_save import (EX_NAME, NO_MOVE, PLAYTIME, RETAIL_LIMIT, UNIT_GIFTS, UNIT_LEARNED, UNIT_STORED, Extra, Save,  # noqa: E402
                     Version)

RAISED = 0x9C0
CREATED_SLOT = ex_save.CREATED_PLACES + 1 * 6 + 3 + 2      # second created character, second set, third slot


def table(*moves, first_number=3660, first_position=3658):
    """The versions of these moves (names) in this order of mods: five grades each, numbered and placed as the loader does."""
    versions = []
    for move in moves:
        for grade in range(5):
            identity = (sum(move.encode()) << 8 | grade) + 0x40000000
            versions.append(Version(identity, first_number + len(versions), first_position + len(versions), grade == 0))
    return versions


def of(versions, move, grade=0):
    identity = (sum(move.encode()) << 8 | grade) + 0x40000000
    return next(v for v in versions if v.id == identity)


A = table('wave', 'beam')
B = table('beam', 'wave')                      # the mods in the other order: the same ids, other numbers and places
ONLY_BEAM = table('beam')


def quiet(text):
    pass


def split(save, previous=None, extra=None, versions=(), kept=()):
    result = ex_save.split(save, previous, extra, say=quiet, versions=versions, kept=kept)
    return save, result


def join(save, extra, limit, versions):
    kept = []
    ex_save.join(save, extra, limit, say=quiet, versions=versions, kept=kept)
    return save, kept


def modded_save(folder, work, versions=A, limit=RAISED, stored_before=3):
    """A save that has learned moves: on an owned, an added and a created character, and in the storage behind retail ones."""
    save = Save(port_paths.OLD_SAVE)
    ex_save.join(save, None, limit, say=quiet)
    owned = sorted(save.orders())
    first, second = owned[1], owned[2]
    save.entries[MOD_A] = entry(max(save.orders().values()) + 1)
    save.set_slot(first * 3, of(versions, 'wave').number)
    save.set_slot(second * 3 + 2, of(versions, 'beam', 2).number)
    save.set_slot(MOD_A * 3 + 1, of(versions, 'wave', 4).number)
    save.set_slot(CREATED_SLOT, of(versions, 'beam').number)
    save.set_stored([*range(1, stored_before + 1), of(versions, 'wave', 1).position, of(versions, 'beam', 3).position])
    save.store_entries()
    return write(save, work / folder), (first, second)


def above_retail(folder):
    """Numbers and positions above the game's anywhere in the four files, read without what split uses."""
    save = Save(folder)
    found = []
    owned = save.character.block(ex_save.OWNED)
    for number in range(len(owned) // 16):
        for slot in range(3):
            value, = struct.unpack_from('<H', owned, number * 16 + 4 + slot * 2)
            if 3659 < value != NO_MOVE:
                found.append((number, slot, value))
    created = save.character.block(ex_save.CREATED)
    for record in range(3):
        for at in (0xA4, 0x104):
            found += [('created', record, value) for value in struct.unpack_from('<3H', created, record * 0x228 + at)
                      if 3659 < value != NO_MOVE]
    block = save.character.block(ex_save.MOVES)
    count, = struct.unpack_from('<I', block, 0x40)
    found += [('stored', value) for value in struct.unpack_from(f'<{count}H', block, 0x44) if value > 3657]
    return found


def python_cases(work):
    modded, (first, second) = modded_save('modded', work)
    save = Save(modded)
    plain, extra = split(Save(modded), versions=A)
    plain = write(plain, work / 'plain')
    (plain / EX_NAME).write_bytes(extra.bytes())
    verdict('split: nothing of a mod is in the four files', not above_retail(plain) and not ex_save.problems(Save(plain), A),
            f'{above_retail(plain)} {ex_save.problems(Save(plain), A)}')
    kinds = [record[0] for record in extra.records]
    verdict('split: four learned records and one of stored ones', kinds.count(UNIT_LEARNED) == 4 and kinds.count(UNIT_STORED) == 1, str(kinds))

    back, kept = join(Save(plain), extra, RAISED, A)
    # the gifts were not given before, so the storage gets them behind the others
    back.set_stored(back.stored()[:len(save.stored())])
    back.store_entries()
    verdict('split and join: the same bytes again', contents(write(back, work / 'back')) == contents(modded),
            str([n for n, data in contents(modded).items() if data != contents(work / 'back')[n]]))

    other, _ = join(Save(plain), extra, RAISED, B)
    verdict('the mods in the other order: the slots follow', other.slot(first * 3) == of(B, 'wave').number
            and other.slot(second * 3 + 2) == of(B, 'beam', 2).number and other.slot(MOD_A * 3 + 1) == of(B, 'wave', 4).number
            and other.slot(CREATED_SLOT) == of(B, 'beam').number)
    verdict('and the storage too', other.stored()[:5] == [1, 2, 3, of(B, 'wave', 1).position, of(B, 'beam', 3).position], str(other.stored()))

    # the mod of "wave" is off, the game is played, then it is on again
    off, kept = join(Save(plain), extra, RAISED, ONLY_BEAM)
    verdict('mod off: its slot is empty, the other stays', off.slot(first * 3) == NO_MOVE
            and off.slot(second * 3 + 2) == of(ONLY_BEAM, 'beam', 2).number)
    off.system.set_value(PLAYTIME, off.playtime + 60000)
    played = write(off, work / 'off')
    again, extra_off = split(Save(played), Save(plain), extra, ONLY_BEAM, kept)
    verdict('mod off: nothing of a mod in the four files', not above_retail(write(again, work / 'off_plain')))
    on, _ = join(Save(work / 'off_plain'), extra_off, RAISED, A)
    verdict('mod on again: the moves are back', on.slot(first * 3) == of(A, 'wave').number
            and on.slot(MOD_A * 3 + 1) == of(A, 'wave', 4).number and of(A, 'wave', 1).position in on.stored(),
            f'{on.slot(first * 3)} {on.stored()}')

    filled = Save(plain)
    filled.set_slot(first * 3, 100)
    filled.store_entries()
    full, kept = join(filled, extra, RAISED, A)
    verdict('slot filled meanwhile: that stays, the move goes into the storage', full.slot(first * 3) == 100
            and of(A, 'wave').position in full.stored() and not [r for r in kept if r[0] == UNIT_LEARNED])

    # the game has room for 30: what doesn't fit stays in ex.jprm
    crowded, _ = modded_save('crowded', work, stored_before=30)
    plain_crowded, extra_crowded = split(Save(crowded), versions=A)
    write(plain_crowded, work / 'plain_crowded')
    # as a game without characters from mods takes it: the added character's move waits too
    extra_crowded.records = [record for record in extra_crowded.records if record[0] != ex_save.UNIT_ADDED]
    small, kept = join(Save(work / 'plain_crowded'), extra_crowded, RETAIL_LIMIT, A)
    waiting = [ex_save.ids_of(r[3]) for r in kept if r[0] == UNIT_STORED]
    verdict('storage full at 30: nothing over 30, the moves wait, no gift yet', len(small.stored()) == 30
            and waiting == [[of(A, 'wave', 1).id, of(A, 'beam', 3).id]] and not [r for r in kept if r[0] == UNIT_GIFTS], str(kept))
    held, later = split(small, versions=A, kept=kept)
    waiting = [ex_save.ids_of(r[3]) for r in later.records if r[0] == UNIT_STORED]
    verdict('and ex.jprm keeps them', waiting == [[of(A, 'wave', 1).id, of(A, 'beam', 3).id]], str(later.records))
    verdict('the move of a character who is not there waits', [r[1] for r in kept if r[0] == UNIT_LEARNED] == [MOD_A * 3 + 1], str(kept))
    many, _ = join(Save(work / 'plain_crowded'), extra_crowded, RAISED, A)
    verdict('more than 30 with room for them', len(many.stored()) == 34, str(len(many.stored())))

    clean = Save(port_paths.OLD_SAVE)
    gifted, kept = join(clean, None, RAISED, A)
    positions = [of(A, 'wave').position, of(A, 'beam').position]
    verdict('a gift for each move, grade C only', gifted.stored()[-2:] == positions, str(gifted.stored()[-4:]))
    gifted.system.set_value(PLAYTIME, gifted.playtime + 60000)
    state, extra_gifts = split(gifted, versions=A, kept=kept)
    state = write(state, work / 'gifted')
    twice, kept = join(Save(state), extra_gifts, RAISED, A)
    verdict('the gift only once', twice.stored()[-3:].count(positions[0]) == 1 and twice.stored().count(positions[0]) == 1, str(twice.stored()))
    taken = Save(state)
    ex_save.join(taken, extra_gifts, RAISED, say=quiet, versions=A)
    taken.set_stored([p for p in taken.stored() if p not in positions])
    taken.store_entries()
    taken, extra_taken = split(taken, versions=A, kept=kept)
    none, _ = join(Save(write(taken, work / 'taken')), extra_taken, RAISED, A)
    verdict('a gift that was thrown away does not come back', not set(positions) & set(none.stored()))

    unknown = Save(modded)
    plain_unknown, _ = split(unknown, versions=[])
    verdict('a number no mod has stays where it is', plain_unknown.slot(first * 3) == of(A, 'wave').number
            and of(A, 'wave', 1).position in plain_unknown.stored())

    old = Save(port_paths.OLD_SAVE)
    before = contents(port_paths.OLD_SAVE)
    old_split, none = split(old, versions=A)
    verdict('a save without learned moves is split to the same bytes', contents(write(old_split, work / 'same')) == before and none is None)


def random_moves(save, chance, versions, limit):
    """Moves of mods and of the game in slots and storage."""
    numbers = [NO_MOVE, 5, 3000, *[v.number for v in versions]]
    positions = [1, 2, 3000, *[v.position for v in versions]]
    owned = sorted(save.orders())
    for _ in range(chance.randrange(6)):
        place = chance.choice([chance.choice(owned or [1]) * 3 + chance.randrange(3), ex_save.CREATED_PLACES + chance.randrange(18)])
        save.set_slot(place, chance.choice(numbers))
    if chance.random() < .6:
        room = 30 if len(save.character.block(ex_save.MOVES)) == ex_save.moves_size(RETAIL_LIMIT) else 4000
        save.set_stored(chance.choices(positions, k=min(room, chance.choice([0, 5, 29, 30, 45]))))
    save.store_entries()


def random_save(number, work, saves):
    """A save played with mods that change, through split and join, the same as Python at every step."""
    chance, at = random.Random(number + 1000), work / f'r{number}'
    limit = chance.choice([RETAIL_LIMIT, RAISED, RAISED, 0x7FF])
    save = Save(chance.choice(saves))
    if len(save.entries) != RETAIL_LIMIT:
        ex_save.split(save, say=quiet)
    ex_save.join(save, None, limit, say=quiet)
    port_test.random_changes(save, chance, limit)
    one, two = chance.choice([A, B]), chance.choice([A, B, ONLY_BEAM, []])
    random_moves(save, chance, one, limit)
    first = write(save, at / 'first')
    files = {'one': at / 'one.txt', 'two': at / 'two.txt'}
    for name, versions in (('one', one), ('two', two)):
        files[name].write_text(''.join(f'{v.id:08X} {v.number} {v.position} {int(v.first)}\n' for v in versions))

    def python_split(source, previous, versions):
        now = Save(source)
        earlier = Save(previous) if previous else None
        extra_before = ex_save.read_extra(previous) if previous else None
        kept = ex_save.left_out(Save(previous), extra_before, len(now.entries), versions) if previous else []
        extra = ex_save.split(now, earlier, extra_before, say=quiet, versions=versions, kept=kept)
        if ex_save.problems(now, versions):
            raise ex_save.SaveError('not safe')
        result = {name: file.bytes() for name, file in now.files.items()}
        return result | ({EX_NAME: extra.bytes()} if extra else {})

    def python_join(source, limit, versions):
        now = Save(source)
        ex_save.join(now, ex_save.read_extra(source), limit, say=quiet, versions=versions)
        return {name: file.bytes() for name, file in now.files.items()}

    def same(expected, which, *arguments, output):
        return port_test.same(expected, '--versions', files[which], *arguments, output=output)

    split_folder = at / 'split'
    wrong = [same(lambda: python_split(first, None, one), 'one', 'split', first, split_folder, output=split_folder)]
    if wrong[0] or not (split_folder / EX_NAME).exists():
        return wrong[0] and f'save {number}: {wrong}'
    joined = at / 'joined'
    wrong.append(same(lambda: python_join(split_folder, limit, two), 'two', 'join', split_folder, joined, limit, output=joined))
    if wrong[-1] or not joined.is_dir():
        return f'save {number}: {wrong}' if any(wrong) else ''
    later = Save(joined)
    later.system.set_value(PLAYTIME, later.playtime + 60000)
    random_moves(later, chance, two, limit)
    later = write(later, at / 'later')
    again = at / 'again'
    wrong.append(same(lambda: python_split(later, split_folder, two), 'two', 'split', later, again, split_folder, output=again))
    end = at / 'end'
    if (again / EX_NAME).exists():
        wrong.append(same(lambda: python_join(again, limit, one), 'one', 'join', again, end, limit, output=end))
    return f'save {number}: {[text for text in wrong if text]}' if any(wrong) else ''


def sessions(work):
    """Runs of the game: the port's Active with a table of versions."""
    def text(name, versions):
        path = work / f'{name}.txt'
        path.write_text(''.join(f'{v.id:08X} {v.number} {v.position} {int(v.first)}\n' for v in versions))
        return path

    table_a, table_b, off = text('a', A), text('b', B), text('off', [])

    def run(player, versions, limit, modded, *writes):
        shutil.rmtree(player.user / 'opened', ignore_errors=True)
        code, said = port_test.port('--versions', versions, 'session', player.user, limit, int(modded), *writes)
        return said if code == 0 else 'FAILED ' + said

    def opened(player):
        return Save(player.user / 'opened')

    def played(player, change, name):
        """What the game writes after opening `player`'s save and doing `change`."""
        now = opened(player)
        change(now)
        now.system.set_value(PLAYTIME, now.playtime + 60000)
        now.store_entries()
        return write(now, work / name)

    player = port_test.Player(work / 'gift', port_paths.OLD_SAVE)
    run(player, table_a, RAISED, False)
    positions = [of(A, 'wave').position, of(A, 'beam').position]
    verdict('port: the gift is in the storage', opened(player).stored()[-2:] == positions, str(opened(player).stored()[-4:]))
    verdict('port: opening alone writes no ex.jprm', EX_NAME not in player.files())
    first = sorted(opened(player).orders())[1]

    def learn(now):
        now.set_slot(first * 3, of(A, 'wave', 2).number)
        now.set_stored(now.stored()[:-2])                     # the gift taught or thrown away

    taught = played(player, learn, 'taught')
    run(player, table_a, RAISED, False, taught)
    verdict('port: nothing of a mod in the four files', not above_retail(player.visible), str(above_retail(player.visible)))
    run(player, table_a, RAISED, False)
    verdict('port: the move is in the slot again, no second gift', opened(player).slot(first * 3) == of(A, 'wave', 2).number
            and not set(positions) & set(opened(player).stored()), str(opened(player).stored()))
    run(player, table_b, RAISED, False)
    verdict('port: other order of mods, the slot follows', opened(player).slot(first * 3) == of(B, 'wave', 2).number)
    run(player, off, RAISED, False)
    verdict('port: mod off, the slot is empty', opened(player).slot(first * 3) == NO_MOVE)
    run(player, off, RAISED, False, played(player, lambda now: None, 'off_saved'))
    verdict('port: saved without the mod, four files stay clean', not above_retail(player.visible))
    run(player, table_a, RAISED, False)
    verdict('port: mod on again, the move is back', opened(player).slot(first * 3) == of(A, 'wave', 2).number)
    forgot = played(player, lambda now: now.set_slot(first * 3, NO_MOVE), 'forgot')
    run(player, table_a, RAISED, False, forgot)
    run(player, table_a, RAISED, False)
    verdict('port: a forgotten move stays forgotten', opened(player).slot(first * 3) == NO_MOVE)

    # the files the game wrote reached the folder unsplit (a crash, or a split that failed), the next start has other numbers
    player = port_test.Player(work / 'crash', port_paths.OLD_SAVE)
    run(player, table_a, RAISED, False)
    now = opened(player)
    first = sorted(now.orders())[1]
    now.set_slot(first * 3, of(A, 'beam', 1).number)
    now.store_entries()
    for name, file in now.files.items():
        (player.visible / name).write_bytes(file.bytes())
    run(player, table_b, RAISED, False)
    verdict('port: unsplit save of the start before: split with that start\'s numbers', opened(player).slot(first * 3) == of(B, 'beam', 1).number
            and not above_retail(player.visible), f'{opened(player).slot(first * 3)} {above_retail(player.visible)}')

    player = port_test.Player(work / 'damaged', port_paths.OLD_SAVE)
    (player.visible / EX_NAME).write_bytes(b'nonsense')
    run(player, table_a, RAISED, False)
    verdict('port: beside an ex.jprm that is not used, no gift', opened(player).stored() == Save(port_paths.OLD_SAVE).stored())


def main():
    count = int(sys.argv[1]) if len(sys.argv) > 1 else 100
    with tempfile.TemporaryDirectory(prefix='ex_save_learned_') as folder:
        work = Path(folder)
        (work / 'python').mkdir()
        python_cases(work / 'python')
        if not port_test.TOOL.is_file():
            print(f'note: no {port_test.TOOL}, the port was not checked')
        else:
            saves = []
            for number, original in enumerate(save for save in SAVES if save.is_dir()):
                saves.append(port_test.only_four(original, work / f'real{number}'))
            with ThreadPoolExecutor(8) as pool:
                wrong = [said for said in pool.map(lambda n: random_save(n, work, saves), range(count)) if said]
            verdict(f'{count} random saves with moves of mods: the port gives the same bytes {port_test.results}', not wrong,
                    f'{len(wrong)} differ\n' + '\n'.join(wrong[:5]))
            sessions(work)
    print(f'{len(failures)} failed' if failures else 'all passed')
    sys.exit(bool(failures))


if __name__ == '__main__':
    main()
