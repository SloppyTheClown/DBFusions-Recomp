"""Plays a battle in the FINISHED program, in its window: forms_in_battle.py uses a test program with only some of the mods in it.

    python -X utf8 tests/battle_in_window.py <DragonBallFusions.exe> <empty folder> <mod.zip> [<mod.zip> ...]      4 minutes, all mods at the same time

Each mod's first move or transformation has to be one of the created hero's (0x0): DBFusions-Studio.exe --check films <game> <data> <folder> makes such.
The battle goes the same way each time. When the hero's turn comes they use their third special move, which is the mod's.
The windows lie on the test screen behind all others and never get the focus (release/window.py); the buttons are played back as a recording.
Pictures: <folder>/<mod>.jpg, one a second from the hero's turn on, with about the frame. Exit 1 when the program crashed or the mods' code said nothing.
"""
import os
import re
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE / 'release'), str(HERE), str(HERE.parent)]
from PIL import Image, ImageDraw  # noqa: E402

import forms_in_battle  # noqa: E402
import play  # noqa: E402
import port_paths  # noqa: E402
import window  # noqa: E402

FRAMES = 14100
BATTLE_AT = 6100        # frame
# back to the first menu, Special Move, the third one, whoever it aims at. The others have no special moves and do something else then
EVERY = 300
HERO_AT = 10900         # nothing is pressed from here on until the hero's menu is open, else a press for somebody else chooses in it
HERO_TURNS = (12000, 13400)
TURN = ((0, 'B'), (24, 'B'), (60, 'DOWN'), (90, 'DOWN'), (120, 'A'), (165, 'DOWN'), (195, 'DOWN'), (225, 'A'), (255, 'A'), (280, 'A'))
CLOCK = 3944678400000   # as in port_drive.py
# zakuro-core, services/hid.rs
BUTTONS = {'A': 1, 'B': 1 << 1, 'SELECT': 1 << 2, 'START': 1 << 3, 'RIGHT': 1 << 4, 'LEFT': 1 << 5, 'UP': 1 << 6, 'DOWN': 1 << 7, 'R': 1 << 8, 'L': 1 << 9,
           'X': 1 << 10, 'Y': 1 << 11, 'CUP': 1 << 30, 'CDOWN': 1 << 31}
MASHED = ('A', 'B', 'START', 'SELECT', 'X', 'Y', 'UP', 'DOWN')


def recording(script):
    """What zakuro-core's example boot makes of ZAKURO_INPUT with ZAKURO_MASH_UNTIL, as a file for ZAKURO_REPLAY."""
    held = {}
    for press in script.split(','):
        frame, buttons = press.split(':')
        for at in range(int(frame), int(frame) + 6):
            held[at] = held.get(at, set()) | set(buttons.split('+'))
    lines, before = [f'clock {CLOCK}'], None
    for frame in range(FRAMES):
        touch = (-1, -1)
        if frame < forms_in_battle.MASH_UNTIL:
            tap, down = frame // 40, set()
            if frame % 40 < 4:
                down, touch = {MASHED[tap % len(MASHED)]}, (40 + tap % 5 * 60, 30 + tap // 5 % 6 * 35)
        else:
            down = held.get(frame, set())
        now = f'{sum(BUTTONS[name] for name in down):x} 0.0 {float(("CUP" in down) - ("CDOWN" in down))} {touch[0]} {touch[1]}'
        if now != before:
            lines.append(f'{frame} {now}')
        before = now
    return '\n'.join(lines) + '\n'


def one(asked):
    number, exe, folder, mod = asked
    game = folder / mod.stem / 'DragonBallFusions'
    (game / 'documents/mods').mkdir(parents=True)
    play.install(game.parent, save=port_paths.ASSETS / 'saves/past_tutorial' / play.TITLES['us'], program=exe)
    play.shutil.copyfile(mod, game / 'documents/mods' / mod.name)
    cheats = game / 'documents/cheats' / play.TITLES['us']
    cheats.mkdir(parents=True)
    (cheats / 'battle_test.lua').write_text(forms_in_battle.TEAM, encoding='utf-8')
    (cheats / 'on.txt').write_text('battle test\n', encoding='utf-8')
    script = game.parent / 'buttons.txt'
    script.write_text(recording(','.join([forms_in_battle.held(forms_in_battle.TO_BATTLE), *(f'{begin + at}:{button}' for begin in (*range(BATTLE_AT, HERO_AT, EVERY), *HERO_TURNS) for at, button in TURN)])), encoding='utf-8')
    screen = window.watch.test_screen()
    environment = window.environment(game.parent, ZAKURO_REPLAY=str(script), FUSIONS_FORMS_LOG='1', RUST_LOG='info',
                                     **({'FUSIONS_TEST_WINDOW': f'{screen[0] + 40 + number * 500},{screen[1] + 40}'} if screen else {}))
    pictures = []
    with window.Program(game / 'DragonBallFusions.exe', environment, '--mute', f'--game={game / "roms/game.3ds"}', f'--update={game / "roms/update.cia"}') as program:
        begin = time.monotonic()
        while time.monotonic() - begin < FRAMES / 60 + 15 and program.running():
            time.sleep(1)
            path, _ = program.picture(game.parent / 'window.bmp') if time.monotonic() - begin > HERO_AT / 60 or not pictures else (None, None)
            if path:
                picture = Image.open(path).convert('RGB')
                pictures.append(picture.resize((400, 400 * picture.height // picture.width)))
                ImageDraw.Draw(pictures[-1]).text((4, 14), f'{(time.monotonic() - begin) * 60:.0f}', fill='red')
        ended = not program.running()
        log, troubles = play.log(program), play.troubles(program)
    if pictures:
        width, height = pictures[-1].size
        sheet = Image.new('RGB', (width * 10, height * ((len(pictures) + 9) // 10)))
        for at, picture in enumerate(pictures):
            sheet.paste(picture, (at % 10 * width, at // 10 * height))
        sheet.save(folder / f'{mod.stem}.jpg', quality=88)
    (folder / f'{mod.stem}.log').write_text(log, encoding='utf-8')
    said = [line[:260] for line in dict.fromkeys(log.splitlines()) if re.search('battle forms|mods: ', line)]
    good = not ended and not troubles and any('battle forms' in line for line in said)
    return good, '\n'.join([f'{mod.name}: {"ok" if good else "BAD"}{", the program ended by itself" if ended else ""}', *troubles, *said[:40]])


def main():
    if len(sys.argv) < 4:
        raise SystemExit(__doc__)
    exe, folder, *mods = map(Path, sys.argv[1:])
    for file in (exe, *mods):
        if not file.is_file():
            raise SystemExit(f'error: {file} is not there')
    if folder.exists() and any(folder.iterdir()):
        raise SystemExit(f'error: {folder} is not empty')
    with ThreadPoolExecutor(3) as pool:
        results = list(pool.map(one, [(number, exe.resolve(), folder.resolve(), mod.resolve()) for number, mod in enumerate(mods)]))
    print('\n'.join(text for _, text in results))
    sys.exit(not all(good for good, _ in results))


if __name__ == '__main__':
    os.environ.setdefault('PYTHONUTF8', '1')
    main()
