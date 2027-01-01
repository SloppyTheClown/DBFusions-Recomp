"""05: saves made and loaded by the real program. "the disk is full" has no script: a small disk to fill can only be made as an administrator."""
import re
import shutil
import struct
import time
from concurrent.futures import ThreadPoolExecutor
from types import SimpleNamespace

from behave import given, then, when

import old_saves
import play
import port_paths
import support
import window


def loads(context, name, save):
    """What a player would have lost after loading a save here and saving again."""
    part = SimpleNamespace(folder=context.folder / name, add_cleanup=context.add_cleanup)
    part.folder.mkdir()
    game = play.install(part.folder, save=save)
    before = play.read_save(play.save_folder(game))
    return [f'{name}: {line}' for line in play_and_save(part, game, before)]


def play_and_save(context, game, before):
    program = play.start(context, game)
    try:
        play.play(program)
        context.after = play.save_in_game(context, program, game)
        return [*play.troubles(program), *play.lost(before, context.after)]
    finally:
        program.end()


@given('saves made with each published version')
def _(context):
    tested = support.version_of(support.file_under_test('.zip'))
    versions = [version for version in old_saves.versions() if version != tested]
    missing = [version for version in versions if not (old_saves.PLACE / version).is_dir()]
    assert versions and not missing, f'no save of {missing}: run tests/release/old_saves.py'
    context.versions = versions


@when('the new version loads them')
def _(context):
    with ThreadPoolExecutor(3) as pool:
        context.lost = [line for lines in pool.map(lambda version: loads(context, version, old_saves.PLACE / version), context.versions) for line in lines]


@then('money, team, characters, moves and story progress are the same')
def _(context):
    assert not context.lost, '\n'.join(context.lost)


@given('a save far into the game')
def _(context):
    context.game = play.install(context.folder, save=port_paths.OLD_SAVE)
    lost = play_and_save(context, context.game, play.read_save(port_paths.OLD_SAVE))
    assert not lost, lost


@when('it is loaded, saved in the game and loaded again')
def _(context):
    context.first = context.after
    context.lost = play_and_save(context, context.game, context.first)


@then('team, items, moves and story progress are the same')
def _(context):
    # characters that join did so in the first run, so nothing at all may be different now but the time played
    assert not context.lost and not play.differences(context.first, context.after), (context.lost, play.differences(context.first, context.after))


@given('a game that is saving')
def _(context):
    context.game = play.install(context.folder, save=port_paths.OLD_SAVE)
    lost = play_and_save(context, context.game, play.read_save(port_paths.OLD_SAVE))
    assert not lost, lost
    context.first = context.after


def begin_to_save(context):
    """Everything up to the last button. Gives the program with "Save and continue" chosen."""
    program = play.start(context, context.game)
    play.play(program)
    play.ask_to_save(program)
    return program


@when('the program is killed')
def _(context):
    context.results = []
    work = context.game / 'documents/user/savedata_work' / play.TITLES['us']
    save = play.save_folder(context.game)
    # the first file the game writes, the last one it writes, and the moment when they are put in the place of the real save
    for name, file in (('at the first file', work / 'system.jprm'), ('at the last file', work / 'character.jprm'), ('while the save is put in place', save / 'system.jprm')):
        program = begin_to_save(context)
        kill, before, end = program.ready_to_kill(), file.stat().st_mtime_ns, time.monotonic() + 30
        program.key(play.A)
        while True:
            try:
                if file.stat().st_mtime_ns != before:
                    break
            except FileNotFoundError:       # it is just being replaced
                break
            assert time.monotonic() < end, f'{file} was never written'
        kill()
        program.end()
        context.results += [f'killed {name}: {line}' for line in play_and_save(context, context.game, context.first)]


@when('the save file is locked')
def _(context):
    program = begin_to_save(context)
    window.kernel.CreateFileW.restype = window.wintypes.HANDLE
    handle = window.kernel.CreateFileW(str(play.save_folder(context.game) / 'character.jprm'), 0x80000000, 1, None, 3, 0, None)     # others may read it, not write or replace it
    program.key(play.A)
    time.sleep(8)
    context.said = play.log(program)
    assert program.running(), context.said[-1500:]
    program.end()
    window.kernel.CloseHandle(window.wintypes.HANDLE(handle))
    context.results = play_and_save(context, context.game, context.first)


@then('the save or its newest backup still loads')
def _(context):
    assert not context.results, '\n'.join(context.results)


@given('ten automatic backups and a limit of ten')
def _(context):
    context.game = play.install(context.folder, save=port_paths.OLD_SAVE)
    context.backups = context.game / 'documents/save_backups'
    for number in range(1, 11):
        shutil.copytree(port_paths.OLD_SAVE, context.backups / f'automatic/2026-01-{number:02}_10-00-00')
        # each another one: a copy of the save there is already isn't made again
        play.write_number(context.backups / f'automatic/2026-01-{number:02}_10-00-00/network.jprm', 20000 + number)
    for name in ('2025-01-01_10-00-00', 'before the last boss'):
        shutil.copytree(port_paths.OLD_SAVE, context.backups / name)
    (context.backups / 'automatic/my own copy').mkdir()
    (context.backups / 'automatic/my own copy/character.jprm').write_bytes(b'mine')


@when('the game saves again')
def _(context):
    lost = play_and_save(context, context.game, play.read_save(port_paths.OLD_SAVE))
    assert not lost, lost


@then('the oldest automatic backup is gone')
def _(context):
    left = sorted(path.name for path in (context.backups / 'automatic').iterdir() if re.match(r'\d{4}-', path.name))
    assert len(left) == 10 and '2026-01-01_10-00-00' not in left and '2026-01-10_10-00-00' in left, left


@then('backups the player made by hand are all still there')
def _(context):
    for name in ('2025-01-01_10-00-00', 'before the last boss'):
        assert play.read_save(context.backups / name) == play.read_save(port_paths.OLD_SAVE), name
    assert (context.backups / 'automatic/my own copy/character.jprm').read_bytes() == b'mine'


MOD = 'Android_21-1.1.0.zip'


def has_added(context):
    """(owned, in the team) as the game had it: savedata_work is what it wrote itself, with the characters of mods."""
    save = play.read_save(context.game / 'documents/user/savedata_work' / play.TITLES['us'])
    return play.ADDED in play.owned(save), struct.unpack_from('<I', play.fields(save)[play.TEAMS], play.FIRST_MEMBERS + 4)[0] == play.ADDED_ID


@given('a save with a character from a mod in the team')
def _(context):
    context.game = play.install(context.folder, save=port_paths.OLD_SAVE)
    mods = context.game / 'documents/mods'
    mods.mkdir()
    shutil.copyfile(port_paths.ASSETS / 'modpacks/packages' / MOD, mods / MOD)
    play.put_in_team(play.save_folder(context.game))
    play_and_save(context, context.game, context_save := play.read_save(play.save_folder(context.game)))
    assert context_save and has_added(context) == (True, True), f'the mod\'s character is not there: {has_added(context)}'


@when('the mod is switched off and the save is loaded')
def _(context):
    (context.game / 'documents/mods' / MOD).rename(context.folder / MOD)
    program = play.start(context, context.game)
    play.play(program)
    play.save_in_game(context, program, context.game)
    context.program = program


@then('the game says what is missing or replaces it, and does not crash')
def _(context):
    assert context.program.running() and not play.troubles(context.program), play.troubles(context.program)
    context.program.end()
    assert has_added(context) == (False, False), 'the game still has a character it has no data for'


@then('with the mod back on the character is there again')
def _(context):
    (context.folder / MOD).rename(context.game / 'documents/mods' / MOD)
    program = play.start(context, context.game)
    play.play(program)
    play.save_in_game(context, program, context.game)
    program.end()
    assert has_added(context)[0], 'the character is gone'


@given('a save from the updated game and no update in the roms folder')
def _(context):
    context.game = play.install(context.folder, update=False, save=port_paths.OLD_SAVE)


@then('it warns and offers a backup before a new save is made')
def _(context):
    program, before = context.program, play.read_save(port_paths.OLD_SAVE)
    if program.see('Your save needs', 'Play without the update', seconds=60) != 'Your save needs':
        program.click('Play without the update')
        program.see('Your save needs', seconds=30)
    assert play.read_save(play.save_folder(context.game)) == before, 'the save was changed before the player said anything'
    program.click('Back up the save and start a new one')
    end = time.monotonic() + 30
    while not (copies := [path.parent for path in (context.game / 'documents/save_backups').rglob('character.jprm')]):
        assert time.monotonic() < end, 'no backup was made'
        time.sleep(.3)
    assert any(play.read_save(copy) == before for copy in copies), 'the backup is not the save'


@when('the Save Editor changes a save')
def _(context):
    # by the program's own code, without its window (loader/save_backups.rs)
    import unit_tests
    context.tests = unit_tests.run('zakuro-core', 'save_backups')


@then('a copy from before the change is in the backups')
def _(context):
    assert 'the_save_editor_gets_a_copy_of_its_own' in context.tests, context.tests

