"""The real program with a real game and a save: what the scenarios about saves, mods and first starts have in common."""
import os
import re
import shutil
import struct
import time
import zlib
from pathlib import Path

import port_paths
import support
import window

GAMES = support.own_setting('FUSIONS_TEST_GAMES')       # game.3ds, game_eu.3ds, game_jp.3ds, update.cia, update_eu.cia, update_jp.cia
TITLES = {'us': '00040000001AA900', 'eu': '00040000001AAA00', 'jp': '0004000000196D00'}
SAVES = port_paths.ASSETS / 'saves'
FILES = ('character', 'game', 'network', 'system')      # .jprm
A, B, START, UP, DOWN, LEFT, RIGHT = 0x58, 0x5A, 0x0D, 0x26, 0x28, 0x25, 0x27       # the keys that are these buttons unless the settings say otherwise
# version numbers in the saves of the 1.0.0 games, as in tests/boot_versions.py
OLD_NUMBERS = {'character': 10003, 'game': 10003, 'network': 10001, 'system': 10002}
OLD_NUMBERS_EU = {**OLD_NUMBERS, 'game': 10004, 'network': 10003}


def game_files(region):
    end = '' if region == 'us' else f'_{region}'
    return GAMES / f'game{end}.3ds', GAMES / f'update{end}.cia'


def install(folder, region='us', update=True, save=None, program=None, release=None):
    """The unpacked release with a game in its roms folder. Gives the folder of the program."""
    if not (folder / 'DragonBallFusions').is_dir():
        support.unpack_zip(release or support.file_under_test('.zip'), folder)
    game = folder / 'DragonBallFusions'
    (game / 'documents').mkdir(exist_ok=True)       # makes it portable: nothing goes to Documents or AppData
    if program:
        shutil.copyfile(program, game / 'DragonBallFusions.exe')
    rom, cia = game_files(region)
    for file in (rom, cia) if update else (rom,):
        assert file.is_file(), f'{file} is not there'
        link(file, game / 'roms' / file.name)
    settings(game, window.CAMERA_OFF + 'relay_address = "ws://127.0.0.1:9"\n')      # nothing listens there: a test doesn't show up at the players' relay
    if save:
        put_save(game, save, region)
    return game


def link(file, target):
    """The game is 1 GB and only read: the same file under a second name, a copy only on another disk."""
    target.parent.mkdir(parents=True, exist_ok=True)
    target.unlink(missing_ok=True)
    try:
        os.link(file, target)
    except OSError:
        shutil.copyfile(file, target)


def settings(game, text):
    file = game / 'documents/settings.toml'
    file.write_text((file.read_text(encoding='utf-8') if file.is_file() else '') + text, encoding='utf-8')


def save_folder(game, region='us'):
    return game / 'documents/user/savedata' / TITLES[region]


def put_save(game, save, region='us', old=False):
    """save: a folder with the four .jprm files in it somewhere."""
    target = save_folder(game, region)
    if target.exists():
        shutil.rmtree(target)
    shutil.copytree(save, target)
    form = save.with_name(save.name + '.format')
    if form.is_file():
        shutil.copyfile(form, target.with_name(target.name + '.format'))
    if old:
        for name, number in (OLD_NUMBERS_EU if region == 'eu' else OLD_NUMBERS).items():
            for file in target.rglob(f'{name}.jprm'):
                write_number(file, number)


def write_number(file, number):
    data = bytearray(file.read_bytes())
    struct.pack_into('<I', data, 0x24, number)
    struct.pack_into('<I', data, len(data) - 4, zlib.crc32(data[:-4]))
    file.write_bytes(data)


def read_save(folder):
    """{name: bytes} of a save's files, each with a right checksum: the game itself throws away one without."""
    found = {}
    for name in FILES:
        files = list(folder.rglob(f'{name}.jprm'))
        assert len(files) == 1, f'{len(files)} {name}.jprm in {folder}'
        data = files[0].read_bytes()
        assert len(data) > 0x28 and struct.unpack('<I', data[-4:])[0] == zlib.crc32(data[:-4]), f'{name}.jprm is damaged'
        found[name] = data
    return found


def start(context, game, *arguments, **more):
    program = window.Program(game / 'DragonBallFusions.exe', window.environment(context.folder, **more), '--mute', *arguments)
    context.add_cleanup(program.end)
    return program


def log(program):
    logs = [path.read_text(encoding='utf-8', errors='replace') for path in program.folder.rglob('zakuro.log')]
    return re.sub(r'\x1b\[[0-9;]*m', '', '\n'.join([program.said(), *logs]))


def troubles(program):
    return [line[:250] for line in dict.fromkeys(log(program).splitlines()) if re.search(r'panicked|fatal error|undefined instruction|abort| mismatch|not one of', line, re.I)]


def tap(program, key, times=1, wait=.9):
    for _ in range(times):
        program.key(key)
        time.sleep(wait)


def play(program, region='us'):
    """Presses Play in the first window."""
    name = {'us': 'American', 'eu': 'European', 'jp': 'Japanese'}[region]
    if program.see(f'Play the {name} game', 'F5 Save', '60 fps', seconds=60).startswith('Play'):       # only the first time, later it goes straight into the game
        program.click(f'Play the {name} game')


def press_until(program, words, key=A, seconds=60, pause=1.5):
    """Presses a button until words are there. Gives which."""
    end = time.monotonic() + seconds
    words = (words,) if isinstance(words, str) else words
    while True:
        text = program.text().lower()
        for one in words:
            if one.lower() in text:
                return one
        assert time.monotonic() < end, f'none of {words} after {seconds} s, the window says:\n{text}'
        assert program.running(), f'the program ended by itself: {log(program)[-1500:]}'
        if key:
            program.key(key)
        time.sleep(pause)


def written(game, region):
    return {path.name: path.stat().st_mtime_ns for path in save_folder(game, region).glob('*.jprm')}


def to_field(program):
    """From the start of an English game to the menu of the first place where the player can walk."""
    press_until(program, 'Choose a mode', seconds=120, pause=.8)        # past characters that join, training that is done, the title
    time.sleep(1.5)
    program.key(A)
    time.sleep(6)
    end = time.monotonic() + 60
    while True:
        assert program.running() and not troubles(program), troubles(program) or log(program)[-1500:]
        tap(program, START, wait=1.5)
        text = program.text()
        if 'Current Energy' in text or 'Team Member' in text:
            return
        assert time.monotonic() < end, f'the menu does not open: {text}'
        tap(program, B, 2, wait=.5)


def ask_to_save(program):
    """Up to "Save and continue", which is the first choice."""
    to_field(program)
    tap(program, RIGHT, wait=.6)
    for _ in range(8):
        if 'current progress' in program.text():
            break
        tap(program, DOWN, wait=.7)
    program.key(A)
    program.see('Save and continue', seconds=15)
    time.sleep(.5)


def save_in_game(context, program, game, region='us', seconds=170):
    """From the title to the first place where the player can walk, then Save in the menu. The files the game writes are the proof that it got there.
    Gives the save as read_save does."""
    before, end = written(game, region), time.monotonic() + seconds
    if region != 'jp':
        ask_to_save(program)
        program.key(A)
        while written(game, region) == before:
            assert program.running() and time.monotonic() < end, f'the game never saved: {program.text()}'
            time.sleep(.2)
        time.sleep(3)                   # the game writes its files one after another
        tap(program, A, 2)
        return read_save(save_folder(game, region))
    # nothing here reads Japanese: the same presses without looking
    tap(program, A, 40)
    while True:
        assert program.running() and not troubles(program), troubles(program) or log(program)[-1500:]
        tap(program, START, wait=1.3)
        tap(program, RIGHT, wait=.35)
        tap(program, DOWN, 3, wait=.35)
        tap(program, A, 2, wait=1)
        until = time.monotonic() + 6
        while time.monotonic() < until:
            if written(game, region) != before:
                time.sleep(3)
                tap(program, A, 2)
                return read_save(save_folder(game, region))
            time.sleep(.2)
        assert time.monotonic() < end, f'the game never saved; {troubles(program)}'
        tap(program, B, 4, wait=.5)             # out of whatever was open
        tap(program, UP, 3, wait=.3)            # in the main menu the presses above chose another line than the adventure
        tap(program, A, 6)


# What the game itself changes each time it is played: checked with a save that was loaded and saved twice (2026-12-31)
CHANGES_ANYWAY = {('system', '72EC1764')}       # the time played
# at its first start with the mods that are on by default: characters join, and two fields with them that nobody has named yet
CHANGES_WITH_NEW_CHARACTERS = {('game', '768A76B7'), ('game', 'E1CD9953')}
OWNED = ('character', '622B6251')
CLOTHES = ('character', '5A8012E7')     # a bit for each the player owns; our own QR codes give three


def fields(save):
    """{(file, field): bytes} of a save as read_save gives it."""
    import ex_save
    found = {}
    for name, data in save.items():
        file = ex_save.Jprm(f'{name}.jprm', data)
        for field in file.rows:
            block = file.row(field)[1] == ex_save.JPRM_BLOCK
            found[name, f'{field:08X}'] = file.block(field) if block else struct.pack('<Q', file.value(field))
    return found


def differences(one, other):
    one, other = fields(one), fields(other)
    return {key: [at for at in range(max(len(one.get(key, b'')), len(other.get(key, b'')))) if one.get(key, b'')[at:at + 1] != other.get(key, b'')[at:at + 1]]
            for key in one.keys() | other.keys() if one.get(key) != other.get(key) and key not in CHANGES_ANYWAY}


def lost(before, after):
    """What a player had in the first save and has not in the second, or has differently. Characters may have joined."""
    found = differences(before, after)
    for key in CHANGES_WITH_NEW_CHARACTERS:
        found.pop(key, None)
    if CLOTHES in found and all(new & old == old for old, new in zip(fields(before)[CLOTHES], fields(after)[CLOTHES])):
        del found[CLOTHES]
    old, new = fields(before)[OWNED], fields(after)[OWNED]
    if OWNED in found:
        # 16 bytes for a character, bit 0 of the one at 12: owned
        changed = [at // 16 for at in range(0, len(old), 16) if old[at + 12] & 1 and old[at:at + 16] != new[at:at + 16]]
        if changed:
            found[OWNED] = changed
        else:
            del found[OWNED]
    return [f'{name}.jprm {field}: {len(places)} places, first {places[:6]}' for (name, field), places in sorted(found.items())]


def owned(save):
    data = fields(save)[OWNED]
    return {at // 16 for at in range(0, len(data), 16) if data[at + 12] & 1}


def owned_with_mods(folder):
    """The same for a save that is split: the characters over the game's own limit are in ex.jprm."""
    import ex_save
    from grown_files import DEFAULT_LIMIT
    save = ex_save.Save(folder)
    ex_save.join(save, ex_save.read_extra(folder), DEFAULT_LIMIT, say=lambda *_: None)
    return {number for number, entry in enumerate(save.entries) if entry[12] & 1}


ADDED, ADDED_ID = 1034, 0x4580      # the first number and id a mod's character gets (loader/recipes.rs); 1088 are in the original save
TEAMS, FIRST_MEMBERS = ('character', 'AA0BF71B'), 0xAC


def put_in_team(save_folder):
    """Makes the mod's character one the player has, and the second of the first team."""
    import ex_save
    path = next(save_folder.rglob('character.jprm'))
    file = ex_save.Jprm(path.name, path.read_bytes())
    entries = bytearray(file.block(int(OWNED[1], 16)))
    at = ADDED * 16
    struct.pack_into('<IIHHB', entries, at, 0, 0, 0, 0xffff, 1)
    file.set_block(int(OWNED[1], 16), bytes(entries))
    teams = bytearray(file.block(int(TEAMS[1], 16)))
    struct.pack_into('<I', teams, FIRST_MEMBERS + 4, ADDED_ID)
    file.set_block(int(TEAMS[1], 16), bytes(teams))
    path.write_bytes(file.bytes())
