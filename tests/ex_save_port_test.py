"""Checks that the port splits and joins saves like modkit/ex_save.py, and what it does with the save folder. No game run.

Usage: python tests/ex_save_port_test.py [number of random saves, default 200]
Needs ex_save_tool.exe: cargo build --release -p zakuro-core --example ex_save_tool, in the copy runtime/fix_zakuro.py makes.
"""
import random
import shutil
import struct
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from ex_save_test import (ID_A, ID_FILLER, MOD_A, MOD_FILLER, SAVES, TITLE, contents, entry, failures, team,  # noqa: E402
                          verdict, write)
import ex_save  # noqa: E402
import port_paths  # noqa: E402
from ex_save import (BLANK, EX_NAME, FUSED_AT, PLAYTIME, RETAIL_LIMIT, UNIT_CREATED, UNIT_PARTNER, UNIT_TEAM, Save,  # noqa: E402
                     SaveError)

TOOL = port_paths.WORK / 't_zakuro_port/release/examples/ex_save_tool.exe'
RAISED = 0x9C0
results = {'refused': 0, 'compared': 0}              # by Python, in the random saves


def port(*arguments):
    done = subprocess.run([str(TOOL), *map(str, arguments)], capture_output=True, text=True, encoding='utf-8')
    return done.returncode, done.stdout + done.stderr


def quiet(text):
    pass


def python_split(source, previous):
    save = Save(source)
    extra = ex_save.split(save, Save(previous) if previous else None, ex_save.read_extra(previous) if previous else None, say=quiet)
    if ex_save.problems(save):
        raise SaveError('not safe')
    files = {name: file.bytes() for name, file in save.files.items()}
    return files | ({EX_NAME: extra.bytes()} if extra else {})


def python_join(source, limit):
    save = Save(source)
    ex_save.join(save, ex_save.read_extra(source), limit, say=quiet)
    return {name: file.bytes() for name, file in save.files.items()}


def same(expected, *arguments, output):
    """'' when the port's tool gives what `expected()` does, files or a refusal."""
    try:
        files = expected()
    except SaveError as error:
        files, reason = None, error
    code, text = port(*arguments)
    if code not in (0, 1) or 'panicked' in text:
        return f'{arguments[0]}: {text}'
    results['refused' if files is None else 'compared'] += 1
    if files is None:
        return '' if code else f'{arguments[0]}: Python refuses ({reason}), the port does not'
    if code:
        return f'{arguments[0]}: the port refuses: {text}'
    written = contents(output)
    different = [name for name in files.keys() | written.keys() if files.get(name) != written.get(name)]
    return f'{arguments[0]}: different {different}' if different else ''


def random_changes(save, chance, limit):
    """What playing with mods may do to a save."""
    ids = [0, ex_save.NO_ID, ID_A, ID_FILLER, 0x8DF0, 0x6BF8, 0x100, ID_A | 0x03000000]
    for _ in range(chance.randrange(8)):
        number = chance.choice([chance.randrange(1, limit), chance.randrange(ex_save.FIRST_FILLER, limit)])
        owned = save.orders()
        if number not in owned:
            save.entries[number] = entry(max(owned.values(), default=-1) + 1, chance.randrange(1, 100))
    owned = sorted(save.orders())
    if chance.random() < .25:
        for number in chance.sample(owned, min(len(owned), chance.randrange(1, 4))):
            save.entries[number] = BLANK
    if chance.random() < .5:            # fusions of mods; seldom, somebody who isn't owned has marks
        fused = chance.choices(sorted(save.orders()) or [1], k=3) + ([chance.randrange(limit)] if chance.random() < .1 else [])
        for number in fused:
            save.entries[number] = save.entries[number][:FUSED_AT] + bytes([chance.randrange(1, 4)]) + save.entries[number][FUSED_AT + 1:]
    for position in range(8):
        if chance.random() < .3:
            save.set_unit(UNIT_TEAM, position, team(*chance.choices(ids, k=chance.randrange(1, 6))))
    for position in range(3):
        if chance.random() < .3:
            content = bytearray(save.unit(UNIT_CREATED, position))
            struct.pack_into('<II', content, 4, *chance.choices(ids, k=2))
            save.set_unit(UNIT_CREATED, position, bytes(content))
    if chance.random() < .4:
        save.set_unit(UNIT_PARTNER, 0, struct.pack('<I', chance.choice(ids)))
    for section in range(3):
        for _ in range(chance.randrange(5)):
            save.seen[section] |= 1 << chance.randrange(limit)
    if chance.random() < .5:
        block = save.character.block(ex_save.MOVES)
        room = (len(block) - ex_save.MOVES_AT) // 2
        ids = [chance.randrange(3658) for _ in range(chance.choice([0, 7, 30, 31, 200, 4000, 4001]))][:room]
        block = block[:ex_save.MOVES_COUNT_AT] + struct.pack(f'<I{len(ids)}H', len(ids), *ids)
        save.character.set_block(ex_save.MOVES, block.ljust(ex_save.MOVES_AT + room * 2, b'\0'))
    save.system.set_value(PLAYTIME, save.playtime + chance.choice([0, 1, 60000, 1 << 33]))
    save.store_entries()
    save.store_seen()


def random_save(number, work, saves):
    """A save played with mods, split, played again on either side, split and joined: the same as Python at every step."""
    chance, at = random.Random(number), work / f'r{number}'
    limit = chance.choice([RETAIL_LIMIT, RAISED, RAISED, 0x500, 0x7FF])
    save = Save(chance.choice(saves))
    if len(save.entries) != RETAIL_LIMIT:
        ex_save.split(save, say=quiet)
    ex_save.join(save, None, limit, say=quiet)
    random_changes(save, chance, limit)
    first = write(save, at / 'first')
    split = at / 'split'
    wrong = [same(lambda: python_split(first, None), 'split', first, split, output=split)]
    if wrong[0] or not split.is_dir():
        return wrong[0] and f'save {number}: {wrong}'
    wrong.append(same(lambda: python_join(split, limit), 'join', split, at / 'back', limit, output=at / 'back'))
    other = chance.choice([RETAIL_LIMIT, 0x500, RAISED])
    wrong.append(same(lambda: python_join(split, other), 'join', split, at / 'other', other, output=at / 'other'))
    random_changes(save, chance, limit)
    later = write(save, at / 'later')
    wrong.append(same(lambda: python_split(later, split), 'split', later, at / 'again', split, output=at / 'again'))
    unmodded = Save(split)
    random_changes(unmodded, chance, RETAIL_LIMIT)
    played = write(unmodded, at / 'played')
    if (split / EX_NAME).exists():
        shutil.copy(split / EX_NAME, played)
    wrong.append(same(lambda: python_join(played, limit), 'join', played, at / 'joined', limit, output=at / 'joined'))
    return f'save {number}: {[text for text in wrong if text]}' if any(wrong) else ''


class Player:
    """A user folder and the runs of the game in it."""

    def __init__(self, folder, save=None):
        self.user, self.visible = folder, folder / 'savedata' / TITLE
        if save:
            shutil.copytree(save, self.visible)

    def run(self, limit, modded, *writes):
        shutil.rmtree(self.user / 'opened', ignore_errors=True)
        code, text = port('session', self.user, limit, int(modded), *writes)
        return text if code == 0 else 'FAILED ' + text

    def files(self):
        return contents(self.visible)

    def opened(self):
        return contents(self.user / 'opened')


def folders(work, saves):
    """What is in the save folder after the game ran."""
    plain = max((save for save in saves if len(Save(save).entries) == RETAIL_LIMIT), key=lambda save: len(Save(save).orders()))
    vanilla = contents(plain)
    numbers = iter(range(1000))

    def make(limit, change, base=plain, minutes=1):
        save = Save(base)
        if len(save.entries) != limit:
            ex_save.join(save, ex_save.read_extra(base), limit, say=quiet)
        change(save)
        save.system.set_value(PLAYTIME, save.playtime + 60000 * minutes)
        save.store_entries()
        save.store_seen()
        return write(save, work / f'made{next(numbers)}')

    def with_mod(save):
        save.entries[MOD_A] = entry(max(save.orders().values()) + 1)
        save.set_unit(UNIT_TEAM, 2, team(0, ID_A))
        save.seen[0] |= 1 << MOD_A

    def with_filler(save):
        save.entries[MOD_FILLER] = entry(max(save.orders().values()) + 1)

    def with_both(save):
        with_mod(save)
        with_filler(save)

    def unchanged(save):
        pass

    def safe(name, player, ex):
        files = player.files()
        good = not ex_save.problems(Save(player.visible)) and (EX_NAME in files) == ex
        verdict(name + ': four unmodded files' + (' and ex.jprm' if ex else ', no ex.jprm'), good, f'{sorted(files)}')

    def finds_four(name, player):
        verdict(name, player.opened() == {n: data for n, data in player.files().items() if n in vanilla})

    modded, later = make(RAISED, with_mod), make(RAISED, with_both, minutes=2)
    later_plain = make(RETAIL_LIMIT, unchanged, minutes=3)

    player = Player(work / 'unmodded', plain)
    player.run(RETAIL_LIMIT, False)
    verdict('unmodded game: finds the save as it is, changes nothing', player.opened() == vanilla == player.files())
    player.run(RETAIL_LIMIT, False, later_plain)
    verdict('unmodded game: its save arrives as it wrote it', player.files() == contents(later_plain))

    player = Player(work / 'modded', plain)
    text = player.run(RAISED, True, modded, later)
    safe('modded game saves twice', player, True)
    verdict('modded game: no message, nothing else in the folder', not text and len(list(player.visible.iterdir())) == 5, text)
    split = player.files()
    player.run(RAISED, True)
    verdict('modded game: finds again what it wrote', player.opened() == contents(later))
    verdict('modded game: opening a save changes nothing', player.files() == split)
    for file in (player.user / 'savedata_work' / TITLE).glob('*.jprm'):
        file.write_bytes(b'left from a crash')
    player.run(RAISED, True)
    verdict('rests in the work folder are not used', player.opened() == contents(later) and player.files() == split)

    player.run(RETAIL_LIMIT, False)
    finds_four('modded save in the game without mods: finds the four files', player)
    player.run(RETAIL_LIMIT, False, make(RETAIL_LIMIT, unchanged, base=only_four(player.visible, work / 'four1')))
    verdict('then saved without mods: ex.jprm stays as it was', player.files()[EX_NAME] == split[EX_NAME]
            and player.files()['system.jprm'] != split['system.jprm'])
    safe('then saved without mods', player, True)
    player.run(RAISED, True)
    verdict('and back with mods: the characters are there again',
            Save(player.user / 'opened').entries[MOD_A] == Save(later).entries[MOD_A])
    player.run(RETAIL_LIMIT, True)
    finds_four('mods with too little room: the game finds the four files', player)
    verdict('mods with too little room: ex.jprm stays as it was', player.files()[EX_NAME] == split[EX_NAME])
    player.run(RETAIL_LIMIT, True, make(RETAIL_LIMIT, with_filler, base=only_four(player.visible, work / 'four2')))
    aside = player.visible / 'ex_unused.jprm'
    verdict('mods with too little room that need an ex.jprm: the other one is kept under another name',
            aside.is_file() and aside.read_bytes() == split[EX_NAME] and EX_NAME in player.files())

    def hoarder(save):
        ids = list(range(1, 101))
        block = save.character.block(ex_save.MOVES)
        block = block[:ex_save.MOVES_COUNT_AT] + struct.pack(f'<I{len(ids)}H', len(ids), *ids)
        save.character.set_block(ex_save.MOVES, block.ljust(ex_save.moves_size(RAISED), b'\0'))

    def stored(folder):
        block = Save(folder).character.block(ex_save.MOVES)
        count, = struct.unpack_from('<I', block, ex_save.MOVES_COUNT_AT)
        return list(struct.unpack_from(f'<{count}H', block, ex_save.MOVES_AT))

    player = Player(work / 'moves', plain)
    player.run(RAISED, True, later)
    before = ex_save.read_extra(player.visible)
    four = make(RAISED, hoarder, base=only_four(player.visible, work / 'four3'), minutes=3)
    player.run(RAISED, False, four)
    safe('100 moves without mods, but with an ex.jprm of mods', player, True)
    verdict('100 moves: the four files have 30', stored(player.visible) == list(range(1, 31)))
    after = ex_save.read_extra(player.visible)
    verdict('100 moves: everything of the mods stayed', (after.records[:-1], after.orders, after.limit, after.playtime)
            == (before.records, before.orders, before.limit, before.playtime))
    for with_mods in (False, True):
        player.run(RAISED, with_mods)
        found = Save(player.user / 'opened')
        verdict(f'100 moves: all there again, mods {"on" if with_mods else "off"}', stored(player.user / 'opened') == list(range(1, 101))
                and (found.entries[MOD_A] != BLANK) == with_mods)
    player.run(RETAIL_LIMIT, False)
    finds_four('100 moves: a game with room for 30 finds the four files', player)

    def removed(save):
        save.entries[MOD_A] = save.entries[MOD_FILLER] = BLANK
        save.set_unit(UNIT_TEAM, 2, team(0))
        for section in range(3):
            save.seen[section] &= (1 << ex_save.FIRST_FILLER) - 1
    player = Player(work / 'removed', plain)
    player.run(RAISED, True, later, make(RAISED, removed, base=later))
    safe('all characters from mods are gone', player, False)

    player = Player(work / 'old', later)
    player.run(RAISED, True)
    verdict('old modded save: the game finds it as it was', player.opened() == contents(later))
    safe('old modded save', player, True)
    backup = player.visible.with_name(TITLE + '.before_split')
    verdict('old modded save: a copy of it is kept', contents(backup) == contents(later))
    player.run(RAISED, True)
    verdict('old modded save: the same the second time, and only one copy', player.opened() == contents(later)
            and len(list(player.visible.parent.iterdir())) == 2)
    player = Player(work / 'old_plain', later)
    player.run(RETAIL_LIMIT, False)
    finds_four('old modded save in the game without mods: finds the four files', player)
    safe('old modded save in the game without mods', player, True)

    player = Player(work / 'new')
    text = player.run(RAISED, True)
    verdict('no save: the game finds none', not player.opened() and not player.visible.exists(), text)
    player.run(RAISED, True, '-', modded)
    safe('no save: the game makes one', player, True)
    part = work / 'part'
    part.mkdir()
    shutil.copy(modded / 'system.jprm', part)
    player = Player(work / 'new2')
    player.run(RETAIL_LIMIT, False, '-', part)
    verdict('no save: the first file alone arrives too', list(player.files()) == ['system.jprm'])

    player = Player(work / 'formatted', plain)
    player.run(RAISED, True, modded)
    before = player.files()
    text = player.run(RAISED, True, '-', part)
    verdict('formatted, but not all files written yet: the old save stays', player.files() == before and 'stays' in text, text)
    bad = work / 'bad'
    shutil.copytree(modded, bad)
    (bad / 'game.jprm').write_bytes((bad / 'game.jprm').read_bytes()[:-1] + b'?')
    text = player.run(RAISED, True, bad)
    verdict('a damaged file from the game: the old save stays', player.files() == before and 'stays' in text, text)

    def fresh(save):
        for number in save.orders():
            save.entries[number] = BLANK
        for order, number in enumerate((900, 3, 500)):
            save.entries[number] = entry(order)
    player.run(RAISED, True, '-', make(RAISED, fresh, minutes=0))
    safe('a new game over the old one', player, False)
    aside = player.visible / 'ex_unused.jprm'
    verdict('a new game over the old one: the old ex.jprm is kept under another name',
            aside.is_file() and aside.read_bytes() == before[EX_NAME])

    player = Player(work / 'state', plain)
    player.run(RAISED, True, later, modded)
    safe('taken back by a save state', player, True)
    verdict('taken back by a save state: no second ex.jprm', len(player.files()) == 5)
    player.run(RAISED, True)
    verdict('taken back by a save state: finds that', player.opened() == contents(modded))

    for what, change in (('damaged', lambda data: data[:-1] + bytes([data[-1] ^ 1])), ('newer', newer)):
        player = Player(work / what, plain)
        player.run(RAISED, True, modded)
        ex = change(player.files()[EX_NAME])
        (player.visible / EX_NAME).write_bytes(ex)
        player.run(RAISED, True)
        verdict(f'{what} ex.jprm: the game starts with the four files', Save(player.user / 'opened').entries[MOD_A] == BLANK)
        verdict(f'{what} ex.jprm: stays as it was', player.files()[EX_NAME] == ex)
        player.run(RAISED, True, later)
        safe(f'{what} ex.jprm, then saved', player, True)
        aside = player.visible / 'ex_unused.jprm'
        verdict(f'{what} ex.jprm: is kept under another name', aside.is_file() and aside.read_bytes() == ex)

    player = Player(work / 'broken', plain)
    (player.visible / 'game.jprm').write_bytes(b'nonsense')
    player.run(RETAIL_LIMIT, False)
    verdict('damaged save: the game gets it as it is', player.opened() == player.files())
    player = Player(work / 'format', plain)
    (player.visible.parent / (TITLE + '.format')).write_bytes(bytes(range(16)))
    player.run(RETAIL_LIMIT, False)
    verdict('the format goes along',
            (player.user / 'savedata_work' / (TITLE + '.format')).read_bytes() == bytes(range(16)))


def only_four(folder, target):
    target.mkdir()
    for name in ex_save.RETAIL_SIZES:
        shutil.copy(folder / name, target)
    return target


def newer(data):
    changed = bytearray(data[:-4])
    struct.pack_into('<H', changed, 4, 2)           # the version
    return bytes(changed) + struct.pack('<I', ex_save.zlib.crc32(changed))


def main():
    count = int(sys.argv[1]) if len(sys.argv) > 1 else 200
    if not TOOL.is_file():
        sys.exit(f'error: no {TOOL}, build it first (see the top of this file)')
    with tempfile.TemporaryDirectory(prefix='ex_save_port_') as folder:
        work, saves = Path(folder), []
        for number, original in enumerate(save for save in SAVES if save.is_dir()):     # the originals are only read
            copy, split = only_four(original, work / f'real{number}'), work / f'real{number}_split'
            saves.append(copy)
            wrong = same(lambda: python_split(copy, None), 'split', copy, split, output=split)
            verdict(f'{original}: the port splits it the same', not wrong, wrong)
        with ThreadPoolExecutor(8) as pool:
            wrong = [text for text in pool.map(lambda number: random_save(number, work, saves), range(count)) if text]
        verdict(f'{count} random saves: the port gives the same bytes as ex_save.py {results}', not wrong,
                f'{len(wrong)} differ\n' + '\n'.join(wrong[:5]))
        folders(work, saves)
    print(f'{len(failures)} failed' if failures else 'all ok')
    sys.exit(bool(failures))


if __name__ == '__main__':
    main()
