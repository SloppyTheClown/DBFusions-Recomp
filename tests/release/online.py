"""Two copies of the game that meet over a relay of their own on 127.0.0.1. The players' relay is never used: each copy gets this one's address before it starts."""
import shutil
import subprocess
import time
from pathlib import Path

import play
import port_paths
import support
import watch
import window

WEAK_TEAM = Path(__file__).with_name('weak_team.lua')
PAD = {'left': 0x4A, 'up': 0x49, 'right': 0x4C, 'down': 0x4B}       # J, I, L, K: the circle pad


class Relay:
    def __init__(self, program, folder):
        self.process = subprocess.Popen([str(program), '--listen', '127.0.0.1:0', '--data', str(folder)], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
                                        creationflags=support.NO_WINDOW)
        self.port = int(self.process.stdout.readline().split(',')[0].rsplit(':', 1)[1])

    def running(self):
        return self.process.poll() is None

    def end(self):
        self.process.kill()
        self.process.wait(10)
        self.process.stdout.close()


def relay_program():
    """The relay of these sources, built apart so that no folder of anyone else's build is used."""
    copy, target = port_paths.WORK / 'release_tests/build/relay', port_paths.WORK / 'release_tests/build/t_relay'
    copy.mkdir(parents=True, exist_ok=True)
    shutil.copytree(port_paths.PORT / 'relay/src', copy / 'src', dirs_exist_ok=True)        # keeps the times, so cargo only builds what changed
    for name in ('Cargo.toml', 'Cargo.lock'):
        shutil.copy2(port_paths.PORT / 'relay' / name, copy)
    code, text = support.run('cargo', 'build', '--locked', '--release', '-j', '8', '--target-dir', target, seconds=600, folder=copy)
    assert code == 0, text[-2000:]
    return target / 'release/fusions-relay.exe'


def player(context, name, port, place=0, release=None, save=None, more=''):
    """A copy with a save past the tutorial and a team weak enough for a multiplayer battle, its relay at a port here. Gives (folder of the game, running program)."""
    folder = context.folder / name
    folder.mkdir()
    game = play.install(folder, save=save or port_paths.OLD_SAVE, release=release)
    file = game / 'documents/settings.toml'
    file.write_text(f'{window.CAMERA_OFF}relay_address = "ws://127.0.0.1:{port}"\nnickname = "{name}"\n{more}', encoding='utf-8')
    cheats = game / 'documents/cheats' / play.TITLES['us']
    cheats.mkdir(parents=True, exist_ok=True)
    shutil.copy(WEAK_TEAM, cheats)
    (cheats / 'on.txt').write_text('Test / weak team\n', encoding='utf-8')
    return game, start(context, folder, game, place)


def start(context, folder, game, place=0, **more):
    screen = watch.test_screen()
    own = type('Own', (), {'folder': folder, 'add_cleanup': context.add_cleanup})
    program = play.start(own, game, FUSIONS_TEST_WINDOW=f'{screen[0] + 40 + 860 * place},{screen[1] + 40}', **more)
    play.play(program)
    return program


def to_battle_menu(program):
    play.press_until(program, 'Choose a mode', seconds=90)
    time.sleep(1)
    play.tap(program, play.DOWN)
    program.key(play.A)
    program.see('Multiplayer Room', 'Online Multiplayer', seconds=30)
    time.sleep(2)
    program.key(play.A)
    program.see('Trade Special Moves', seconds=20)
    time.sleep(1)


def open_room(program):
    to_battle_menu(program)
    program.key(play.A)
    program.see('Wait for opponent', seconds=30)
    time.sleep(1)
    program.key(play.A)
    program.see('Waiting for opponent', seconds=30)


def challenge(program):
    """Finds the one who waits and challenges them."""
    to_battle_menu(program)
    program.key(play.A)
    program.see('Wait for opponent', seconds=30)
    time.sleep(8)       # until the other's beacon was heard
    play.tap(program, play.DOWN)
    program.see('Challenge this player', seconds=20)
    program.key(play.A)


def accept(program):
    program.see('An opponent appeared', seconds=40)
    program.key(play.A)
    program.see('West City', 'Earth Desert', seconds=40)
    time.sleep(1)
    program.key(play.A)


def choose_teams(programs):
    """Team E for both; the first four are for the adventure only."""
    for program in programs:
        program.see('Team E', 'Multiplayer Mode Only', 'Select team', seconds=40)
    time.sleep(1)
    for program in programs:
        play.tap(program, play.DOWN, 2, wait=.5)
        program.key(play.A)


def asks_to_flee(program):
    text = program.text()
    return 'want' in text and 'flee' in text


def flee(program):
    """Out of the menu and Yes. False when it isn't this player's turn."""
    for _ in range(4):
        play.tap(program, play.B, wait=.9)
        if asks_to_flee(program):
            play.tap(program, play.UP, wait=.5)
            program.key(play.A)
            return True
    return False


def fight_a_round(program, turn):
    """Out of any menu, up to Melee, confirm, walk to somebody, confirm. A press that comes at the wrong moment does nothing."""
    play.tap(program, play.B, 2, wait=.4)
    if asks_to_flee(program):       # one B too many: the presses below would say yes
        play.tap(program, play.B, wait=.6)
    play.tap(program, play.UP, 2, wait=.2)
    play.tap(program, play.A, wait=2)
    play.tap(program, play.A, wait=2)
    program.key(PAD[('left', 'up', 'right', 'down')[turn % 4]], 1.2)
    time.sleep(.3)
    play.tap(program, play.A, wait=1.5)
