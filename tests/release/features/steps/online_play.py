"""10: two copies of the game over a relay of their own on 127.0.0.1. No script: the 3DS build and the AppImage as opponents, those need an emulator and Linux."""
import os
import re
import socket
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor

from behave import given, then, when

import bad_player
import old_saves
import online
import play
import port_paths
import support
import unit_tests

ENDED = ('transmission error', 'has been lost', 'connection', 'Not everyone in the room', 'Multiplayer Battle', 'Wait for opponent')


def relay(context):
    if not hasattr(context, 'relay'):
        context.relay = online.Relay(online.relay_program(), context.folder / 'relay')
        context.add_cleanup(context.relay.end)
    return context.relay


def two_players(context, first_port=None, second_port=None, release=None, more=('', '')):
    port = relay(context).port
    context.games, context.players = [], []
    for place, (name, to, zip_file) in enumerate((('one', first_port or port, None), ('two', second_port or port, release))):
        game, program = online.player(context, name, to, place, release=zip_file, more=more[place])
        context.games.append(game)
        context.players.append(program)
    context.saves = [play.read_save(play.save_folder(game)) for game in context.games]


def meet(context):
    """Both up to the battle: the first waits, the second challenges."""
    one, two = context.players
    online.open_room(one)
    online.challenge(two)
    online.accept(one)
    online.choose_teams(context.players)


def fight(context, rounds):
    with ThreadPoolExecutor(2) as pool:
        for turn in range(rounds):
            list(pool.map(lambda program: online.fight_a_round(program, turn) if program.running() else None, context.players))


def fine(context, *players):
    for number in players or (0, 1):
        program = context.players[number]
        assert program.running(), f'the program of player {number + 1} ended: {play.log(program)[-1500:]}'
        assert not play.troubles(program), (number + 1, play.troubles(program))


def in_step(program):
    return 'enemies' in program.text() or 'opponent' in program.text() or 'Ultra Gauge' in program.text()


# a battle to its end

@given('the Windows zip and the Windows zip on a relay of their own')
def _(context):
    two_players(context)


@given('the Windows zip and the last release on a relay of their own')
def _(context):
    tested = support.version_of(support.file_under_test('.zip'))
    older = [file for version, file in old_saves.versions().items() if version != tested]
    assert older, f'no older release in {old_saves.PUBLISHED}'
    two_players(context, release=older[-1])


@when('they meet and fight until one gives up')
def _(context):
    meet(context)
    fight(context, 3)
    fine(context)
    end = time.monotonic() + 90
    while True:     # whose turn it is can flee: back out of the menu, then Yes
        for loser, program in enumerate(context.players):
            if online.flee(program):
                context.loser = loser
                return
        assert time.monotonic() < end, [program.text() for program in context.players]


@then('both see the same result and can play again')
def _(context):
    winner, loser = context.players[1 - context.loser], context.players[context.loser]
    play.press_until(winner, 'Victory!', key=None, seconds=60)
    play.press_until(loser, 'Power Level', key=None, seconds=60)
    assert 'Victory!' not in loser.text(), 'both have won'
    for program in context.players:
        play.press_until(program, ('Trade Special Moves', 'Online Multiplayer', 'Wait for opponent', 'Choose a mode', 'Select a stage', 'Rematch'), seconds=90)
    fine(context)


# somebody with a changed game

@given('an opponent whose game sends {what}')
def _(context, what):
    context.attack = what
    if what == 'a StreetPass pass with impossible values':
        return
    context.bad = bad_player.BadPlayer(relay(context).port)
    context.add_cleanup(context.bad.end)
    context.bad.attack = what
    # who hosts the match sends the network block
    context.bad_place = 0 if what == 'a network block of the wrong size' else 1
    two_players(context, **{('first_port', 'second_port')[context.bad_place]: context.bad.port})


@when('an honest player meets them')
def _(context):
    if context.attack == 'a StreetPass pass with impossible values':
        meet_in_passing(context)
        return
    honest = context.players[1 - context.bad_place]
    try:
        meet(context)
        fight(context, 9)
    except AssertionError:
        # the match may end before the battle, but then the honest player has to be told; a program that ended is found below
        if honest.running():
            context.text = honest.text()
            assert any(word.lower() in context.text.lower() for word in ENDED), f'nothing tells the honest player what happened:\n{context.text}'
    assert context.bad.done, 'nothing bad was sent, so this says nothing'


@then("the honest player's game goes on")
def _(context):
    if context.attack == 'a StreetPass pass with impossible values':
        assert context.players[0].running() and not play.troubles(context.players[0]), play.troubles(context.players[0])
        return
    fine(context, 1 - context.bad_place)
    assert 'fps' in context.players[1 - context.bad_place].text()


@then('its save is unchanged')
def _(context):
    number = 1 - getattr(context, 'bad_place', 1)
    lost = play.lost(context.saves[number], play.read_save(play.save_folder(context.games[number])))
    assert not lost, lost


# StreetPass (runtime/street_pass.rs and mods/street_pass): a pass is 0x408 bytes
PASS_SIZE = 0x408


def bad_passes(good):
    """Passes as a changed game could make them: all of one kind of number at its largest, and rubbish behind a right beginning."""
    chance = bad_player.random.Random(2)
    yield b'\xff' * PASS_SIZE
    yield bytes(PASS_SIZE)
    for start in range(0, PASS_SIZE, 0x60):
        yield good[:start] + b'\xff' * len(good[start:start + 0x60]) + good[start + 0x60:]
    for _ in range(12):
        changed = bytearray(good)
        for _ in range(40):
            changed[chance.randrange(PASS_SIZE)] = chance.randrange(256)
        yield bytes(changed)
    yield good[:-1]
    yield good + good


def leave_pass(port, player, message, game):
    """What the program sends for its own pass (wire.rs: Ask with Want::Passes)."""
    number, blob = bad_player.number, bad_player.blob
    ask = number(1) + blob(game.encode()) + b'\2' + player + b'\1' + blob(message) + number(0)
    with socket.create_connection(('127.0.0.1', port), 10) as end:
        end.sendall(b'GET /fusions HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\n'
                    b'Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n')
        stream = bad_player.Stream(end)
        stream.head()
        end.sendall(bad_player.frame(2, ask, True))
        return stream.frame()[2]


def meet_in_passing(context):
    """An honest player makes a pass by saving, then gets one after another that is made from it with impossible values."""
    port = relay(context).port
    game, program = online.player(context, 'one', port)
    context.games, context.players = [game], [program]
    play.save_in_game(context, program, game)
    folder = game / 'documents/streetpass' / play.TITLES['us']
    end = time.monotonic() + 60
    while not (folder / 'own.pass').is_file():
        assert time.monotonic() < end, f'the game made no pass: {play.log(program)[-1500:]}'
        time.sleep(1)
    good = (folder / 'own.pass').read_bytes()
    assert len(good) == PASS_SIZE
    program.end()
    context.saves = [play.read_save(play.save_folder(game))]
    passes = [one for one in bad_passes(good)]
    # those of the right size are put where the program puts what the relay gives it, five at a time as it does; one more goes over the relay itself
    said = leave_pass(port, b'somebody else 16', passes[2], '00040000001AA900-2.2.0')
    assert said[:1] == b'\1', f'the relay did not take the pass: {said[:60]}'
    context.read = 0
    fitting = [one for one in passes if len(one) == PASS_SIZE]
    for start in range(0, len(fitting), 5):
        for number, one in enumerate(fitting[start:start + 5]):
            (folder / f'in/{number}.pass').write_bytes(one)
        context.players[0] = program = online.start(context, context.folder / 'one', game, FUSIONS_STREETPASS_LOG='1')
        play.save_in_game(context, program, game)
        open_street_pass(program)
        said = play.log(program)
        context.read += len(re.findall(r'is no pass for this game|\d passes', said))
        assert program.running() and not play.troubles(program), (start, play.troubles(program))
        if start + 5 < len(fitting):
            program.end()
    assert context.read, 'the game never looked at the passes, so this says nothing'


def open_street_pass(program):
    """The machine for it stands ahead of the place where the save of the tests begins; the page can't be opened from the menu."""
    play.tap(program, play.B, 4, wait=.7)
    program.key(online.PAD['up'], .7)
    time.sleep(.5)
    program.key(play.A)
    time.sleep(4)
    play.tap(program, play.A, 4, wait=1.5)


# the relay

@when('the relay is flooded, stalled, filled up and sent garbage')
def _(context):
    script = port_paths.WORKSPACE / 'Tools/online_test/relay_attack.py'
    assert script.is_file(), f'{script} is not there: it stays out of the public sources'
    context.said = support.script(script, online.relay_program(), seconds=400)      # starts relays of its own on 127.0.0.1, it can't be given another address


@then('it keeps running within its memory')
def _(context):
    assert context.said.rstrip().endswith('0 weak'), context.said[-2500:]


@then('honest players still meet')
def _(context):
    assert 'players still meet' in context.said


# a bad connection

LINES = {'slow and uneven': ('--delay', '80', '--jitter', '120'), 'stuck for ten seconds': ('--freeze', '10', '--every', '110'), 'cut in the middle': ('--cut', '110')}


@given('a connection that is {bad}')
def _(context, bad):
    context.line = bad
    with socket.create_server(('127.0.0.1', 0)) as free:
        port = free.getsockname()[1]
    process = subprocess.Popen([sys.executable, '-X', 'utf8', str(port_paths.PORT / 'tests/bad_connection.py'), '--to', f'127.0.0.1:{relay(context).port}', '--listen', str(port), *LINES[bad]],
                               stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, creationflags=support.NO_WINDOW)
    assert process.stdout.readline().strip() == b'ready'
    context.add_cleanup(process.kill)
    two_players(context, second_port=port)


@when('two players fight')
def _(context):
    try:
        meet(context)
        fight(context, 14)
    except AssertionError:
        fine(context)       # it may end on the way, both have to say so below


@then('the battle goes on or both are told that it ended')
def _(context):
    end = time.monotonic() + 60
    while True:
        states = ['on' if in_step(program) else 'told' if any(word.lower() in program.text().lower() for word in ENDED) else '' for program in context.players]
        fine(context)
        if states in (['on', 'on'], ['told', 'told']):
            break
        assert time.monotonic() < end, (states, [program.text() for program in context.players])
        time.sleep(2)
    assert context.line != 'cut in the middle' or states == ['told', 'told'], 'the connection was never cut'


# what the other one gets to know

@when('everything one player receives in a match is recorded')
def _(context):
    context.ear = bad_player.BadPlayer(relay(context).port)        # changes nothing, only listens
    context.add_cleanup(context.ear.end)
    two_players(context, second_port=context.ear.port)
    meet(context)
    fight(context, 2)
    fine(context)


@then("the other's internet address, user name and folders are not in it")
def _(context):
    got = b'\0'.join(message for way, message in context.ear.seen if way == 'to player')
    assert len(got) > 20000, 'too little was recorded'
    private = {os.environ['USERNAME'], os.environ['COMPUTERNAME'], str(context.folder), 'Users\\', 'Users/', *socket.gethostbyname_ex(socket.gethostname())[2]}
    found = [word for word in private if any(word.lower().encode(code) in got.lower() for code in ('utf-8', 'utf-16-le'))]
    # an address may also stand there as four bytes; 127.0.0.1 would, if the relay passed on where somebody comes from
    found += [address for address in (*socket.gethostbyname_ex(socket.gethostname())[2], '127.0.0.1') if socket.inet_aton(address) in got]
    assert not found, f'{len(found)} private things reach the other player'      # not which: this goes into a report


# mods

@given('two players whose battle mods differ')
def _(context):
    two_players(context)
    for program in context.players:
        program.end()
    mods = context.games[0] / 'documents/mods'
    mods.mkdir(exist_ok=True)
    play.shutil.copyfile(port_paths.ASSETS / 'modpacks/packages/Android_21-1.1.0.zip', mods / 'Android_21-1.1.0.zip')
    context.players = [online.start(context, context.folder / name, game, place) for place, (name, game) in enumerate(zip(('one', 'two'), context.games))]


@when('they choose their teams')
def _(context):
    one, two = context.players
    online.open_room(one)
    online.challenge(two)
    one.see('An opponent appeared', seconds=40)
    time.sleep(3)


@then("what the other does not have can't be used, and the game says so")
def _(context):
    said = play.log(context.players[0])
    counts = [int(count) for count in re.findall(r"room: (\d+) things aren't the same for everyone", said)]
    assert counts and counts[-1] > 0, f'the difference was not noticed: {counts}'
    # which team is refused and what the player reads is loader/shared_content.rs, with teams made for it
    assert 'the_game_gets_teams_rules_and_moves' in unit_tests.run('zakuro-core', 'shared_content')
    fine(context)
