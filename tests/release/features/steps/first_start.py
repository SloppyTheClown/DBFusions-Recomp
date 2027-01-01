"""04: the unpacked release in an empty folder, started as a player does."""
import os
import shutil
import struct
import time

from behave import given, then, when

import play
import support

SAVE = play.SAVES / 'past_tutorial/00040000001AA900'


def game_folder(context):
    if not hasattr(context, 'game'):
        support.unpack_zip(support.file_under_test('.zip'), context.folder)
        context.game = context.folder / 'DragonBallFusions'
        (context.game / 'documents').mkdir()        # makes it portable (release.rs, portable_dir): nothing goes to Documents or AppData
    return context.game


@when('the program starts')
def _(context):
    context.program = play.start(context, game_folder(context))


@then('the setup window says which files are missing')
def _(context):
    for word in ('missing', 'Add files', 'Try again'):
        context.program.see(word)


@then('nothing crashes')
def _(context):
    time.sleep(5)
    assert context.program.running() and not play.troubles(context.program), play.log(context.program)[-1500:]


def damaged(context, wrong):
    """Gives (the file to put into the roms folder, what the program has to say about it)."""
    folder, (rom, _) = context.folder / 'made', play.game_files('us')
    folder.mkdir()
    file = folder / 'mine.3ds'
    if wrong == 'empty':
        file.write_bytes(b'')
        return file, 'The file is empty'
    if wrong == 'not a 3DS game':
        file.write_bytes(b'This is a text and no game. ' * 40000)
        return file, "can't be read"
    if wrong == 'cut off':
        with open(rom, 'rb') as whole, open(file, 'wb') as part:
            for _ in range(300):
                part.write(whole.read(1 << 20))
        return file, 'cut short'
    if wrong == 'encrypted':
        shutil.copyfile(rom, file)
        with open(file, 'r+b') as data:     # the NCCH of the first partition is at 0x4000, its flags at +0x188; bit 2 of the last says "not encrypted"
            data.seek(0x4100)
            assert data.read(4) == b'NCCH'
            data.seek(0x418F)
            flags = data.read(1)[0]
            assert flags & 4
            data.seek(0x418F)
            data.write(bytes([flags & ~4]))
            for place in range(0x4200, 0x4200 + (64 << 20), 1 << 20):      # and nothing behind that header can be read
                data.seek(place)
                data.write(os.urandom(1 << 20))
        return file, 'encrypted'
    raise AssertionError(f'nobody wrote how a file is {wrong}')


@given('a file that is {wrong} in the roms folder')
def _(context, wrong):
    roms = game_folder(context) / 'roms'
    if wrong == 'the update of another region':
        play.link(play.game_files('us')[0], roms / 'game.3ds')
        play.link(play.game_files('jp')[1], roms / 'update.cia')
        context.words = 'missing'
        return
    file, context.words = damaged(context, wrong)
    os.replace(file, roms / file.name)


def red_points(picture):
    """How many points of the window are as red as the lines about files that are wrong."""
    data = picture.read_bytes()
    points = data[struct.unpack_from('<I', data, 10)[0]:]       # blue, green, red and one more for each
    return sum(1 for blue, green, red in zip(points[0::4], points[1::4], points[2::4]) if red > 170 and green < 120 and blue < 120)


@then('the line for that file is red and says why')
def _(context):
    context.program.see(context.words)
    assert red_points(context.program.picture()[0]) > 60, 'nothing in the window is red'


@then('the game does not start with it')
def _(context):
    text = context.program.text()
    assert 'Try again' in text and 'Play the' not in text, text
    assert context.program.running() and not play.troubles(context.program), play.troubles(context.program)


@given('the {region} game, version {version}')
def _(context, region, version):
    context.region, context.version = {'American': 'us', 'European': 'eu', 'Japanese': 'jp'}[region], version
    context.game = play.install(context.folder, context.region, update=version == '2.2.0')


@when('it starts with a save of that version')
def _(context):
    play.put_save(context.game, SAVE, context.region, old=context.version == '1.0.0')
    context.before = play.read_save(play.save_folder(context.game, context.region))
    context.program = play.start(context, context.game)
    if context.version == '1.0.0':
        context.program.click('Play without the update', seconds=60)
    else:
        play.play(context.program, context.region)


@then('the player stands in the first room')
def _(context):
    save = play.save_in_game(context, context.program, context.game, context.region)       # the menu with Save only opens where he can walk
    log = play.log(context.program)
    assert not play.troubles(context.program), play.troubles(context.program)
    assert 'recompiled code linked in' in log, 'it is not our code that ran'
    assert ('the update to' in log) == (context.version == '2.2.0'), 'it ran as another version'
    if context.version == '1.0.0':
        # the save was made by 2.2.0 and only got the old numbers: the characters from 1024 on and three clothes came with the update, the old game can't have them
        old, new = play.owned(context.before), play.owned(save)
        assert {number for number in old if number < 1024} <= new, sorted(old - new)
        lost = [line for line in play.lost(context.before, save) if not line.startswith(('character.jprm 5A8012E7', 'character.jprm 622B6251'))]
    else:
        lost = play.lost(context.before, save)
    assert not lost, lost


@when('a new game is started with the mods that are on by default')
def _(context):
    context.game = play.install(context.folder)
    context.program = play.start(context, context.game)
    play.play(context.program)


@then('character creation opens and 3000 pictures later the game still runs')
def _(context):
    end = time.monotonic() + 240
    while not any(word in context.program.text() for word in ('Earthling', 'Saiyan', 'Namekian')):
        assert time.monotonic() < end and context.program.running(), f'not seen, the window says:\n{context.program.text()}'
        play.tap(context.program, play.A, 3)
    time.sleep(52)      # 60 pictures a second
    assert context.program.running() and 'fps' in context.program.text() and not play.troubles(context.program), play.troubles(context.program)


CREATED = "new hero's row"          # mods/pose_options/pose_options.c with FUSIONS_POSE_LOG, when creation ends
ASKS_NAME = 'a title asks for text'


@given('a new game with {screens}')
def _(context, screens):
    context.game = play.install(context.folder)
    play.settings(context.game, f'layout = "{"top_only" if screens == "One Screen" else "stacked"}"\n')


def create_character(program, word, times):
    """Goes through the creation of a character until `word` is in the log so many times. The game stood still right after the name in 0.3.2 with
    One Screen, and with Reset while a name was asked for the next one couldn't be given (2026-12-31)."""
    end, names, turn = time.monotonic() + 240, play.log(program).count(ASKS_NAME), 0
    while play.log(program).count(word) < times:
        assert time.monotonic() < end, f'not {times} times "{word}", the window says:\n{program.text()}'
        assert program.running() and not play.troubles(program), play.troubles(program) or play.log(program)[-1500:]
        asked, turn = play.log(program).count(ASKS_NAME), turn + 1
        text = program.text()
        # Start is OK on the page with the parts, and Enter for the name that is there; every sixth time in case the name's window wasn't up yet
        if 'Yes' in text.split('\n'):       # "Use this character?" begins at No
            play.tap(program, play.UP, wait=.3)
            play.tap(program, play.A, wait=.8)
        else:
            play.tap(program, play.START if asked > names or turn % 6 == 0 or 'Auto Set' in text else play.A, wait=.8)
        names = asked


def reset(context):
    """What Reset in the pause menu does (loader/mod_session.rs)."""
    (context.game / 'documents/restart_game').touch()
    time.sleep(3)


def pictures_go_on(program):
    """A game that stands still takes its window with it."""
    seen = set()
    for _ in range(8):
        play.tap(program, play.A, wait=1.5)
        if not program.running() or not program.answers():
            return False
        path, _inside = program.picture()
        seen.add(path.read_bytes() if path else b'')
    return len(seen) > 3


@when('a character is created, the game is reset and another one is created')
def _(context):
    context.program = play.start(context, context.game, FUSIONS_POSE_LOG='1')
    play.play(context.program)
    context.went_on = []
    for number in (1, 2):
        if number == 2:     # and once more in the middle, while the name is asked for
            create_character(context.program, ASKS_NAME, play.log(context.program).count(ASKS_NAME) + 1)
            reset(context)
        create_character(context.program, CREATED, number)
        time.sleep(4)       # it stood still when the menu was cleared away, a moment later
        context.went_on.append(pictures_go_on(context.program))
        if number == 1 and context.went_on[0]:
            reset(context)


@then('the story began both times')
def _(context):
    assert context.went_on == [True, True] and not play.troubles(context.program), (context.went_on, play.troubles(context.program))


@given('the American and the Japanese game')
def _(context):
    context.game = play.install(context.folder)
    for file in play.game_files('jp'):
        play.link(file, context.game / 'roms' / file.name)


@when('the player chooses the American one and starts again later')
def _(context):
    program = play.start(context, context.game)
    program.see('Which game do you want to play', seconds=60)
    program.click('Play the American game')
    program.see('fps', 'F5 Save', seconds=60)
    program.end()
    context.program = play.start(context, context.game)


@then('the American game starts without asking')
def _(context):
    assert context.program.see('Which game', 'fps', 'F5 Save', seconds=60) != 'Which game'
    assert '00040000001AA900' in play.log(context.program), play.log(context.program)[-800:]


FOLDERS = {'a folder with spaces and umlauts': 'Spiele für später (Ä Ö Ü ß)', 'a folder with Japanese characters': 'ドラゴンボール フュージョンズ',
           'a very long path': '/'.join(['a folder whose name goes on and on'] * 3)}


@given('the program lies in {place}')
def _(context, place):
    if place == 'a read-only folder':
        context.game = play.install(context.folder)
        context.inner = context.folder
        user = os.environ['USERNAME']
        code, text = support.run('icacls', context.game, '/deny', f'{user}:(OI)(CI)(WD,AD,DC,DE)')
        assert code == 0, text
        context.add_cleanup(lambda: support.run('icacls', context.game, '/remove:d', user, '/T', '/C', '/Q'))
        return
    context.inner = context.folder / FOLDERS[place]
    context.inner.mkdir(parents=True)
    context.game = play.install(context.inner, save=SAVE)


@when('the game is played')
def _(context):
    context.program = play.start(context, context.game)
    play.play(context.program)


@then('it plays and writes its saves')
def _(context):
    play.save_in_game(context, context.program, context.game)
    assert not play.troubles(context.program), play.troubles(context.program)


@when('it starts')
def _(context):
    context.program = play.start(context, context.game)
    context.program.see("can't", 'Play the American game', seconds=60)
    if context.program.find('Play the American game'):
        context.program.click('Play the American game')


@then("it says that it can't save there instead of losing progress")
def _(context):
    context.program.see("can't be written", "can't save", 'read-only', "can't write", "can't be saved", seconds=30)


@given('the American game and a save')
def _(context):
    context.game = play.install(context.folder, save=SAVE)


@when('Options is opened and left before the adventure, four times')
def _(context):
    """0.3.2 ended with "branch to unmapped 0xFF860000" here in half of all tries (2026-12-31), 0.3.1 did not."""
    context.ended = []
    for number in range(4):
        program = play.start(context, context.game)
        play.play(program)
        play.press_until(program, 'Choose a mode', seconds=120, pause=.8)
        time.sleep(2)
        play.tap(program, play.DOWN, 3, wait=1)
        program.key(play.A)
        program.see('You can change', 'Vertical Camera', seconds=15)
        time.sleep(1)
        program.key(play.B)
        program.see('Choose a mode', seconds=15)
        time.sleep(2)
        play.tap(program, play.UP, 3, wait=1)
        try:
            play.to_field(program)
        except AssertionError as error:
            context.ended.append(f'try {number + 1}: {str(error)[:300]}')
        program.end()


@then('the player stands in the first room each time')
def _(context):
    assert not context.ended, context.ended
