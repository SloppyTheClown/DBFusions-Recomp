"""Play with a prepared save for a while, then get your own back. No save is ever deleted, its files are only moved.

Usage: python scripts/test_save.py use [--data <folder>] [save]      your save is set aside, a copy of the prepared one is put in
       python scripts/test_save.py back [--data <folder>]            the test save is set aside, yours is put back
       python scripts/test_save.py list

<folder>  the game's data folder; default Documents/DbFusions. The character limit test set: <assets>/mods/limit_800
[save]    a folder in <assets>/saves; default past_tutorial

In <folder>/user: savedata is the one the game uses, savedata_own is yours while a test save is in, savedata_test_<time>
are test saves that were set aside. The prepared saves are game data: never commit them.
"""
import argparse
import datetime
import os
import shutil
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import port_paths

SAVES = port_paths.ASSETS / 'saves'
TITLE = os.environ.get('DBF_TITLE_ID') or '00040000001AA900'     # the American game; Europe 00040000001AAA00, Japan 0004000000196D00
FILES = ('system.jprm', 'game.jprm', 'character.jprm', 'network.jprm')
NO_SAVE = 'no_save.txt'         # in savedata_own when there was nothing to set aside
PLAYER = Path(os.environ.get('DBF_PLAYER_DATA') or Path.home() / 'Documents' / 'DbFusions')     # as in mod_files.py


def stop(message):
    raise SystemExit(f'error: {message}')


def refuse_while_playing():
    """The game writes its save when it likes, also into a folder that was put there meanwhile."""
    if os.name != 'nt':
        return
    running = subprocess.run(['tasklist', '/fo', 'csv', '/nh'], capture_output=True, text=True, errors='replace').stdout
    if '"dragonballfusions' in running.lower():
        stop('close the game first')


def files_in(folder):
    return sorted(p for p in folder.rglob('*') if p.is_file()) if folder.is_dir() else []


def move_files(source, target):
    """All files or none. The folders stay: Windows refuses to rename one while Explorer has it, or one in it, open."""
    if files_in(target):
        stop(f'{target} already has files in it')
    moved = []
    try:
        for path in files_in(source):
            there = target / path.relative_to(source)
            there.parent.mkdir(parents=True, exist_ok=True)
            path.rename(there)
            moved.append((path, there))
    except OSError:
        for path, there in reversed(moved):
            there.rename(path)
        raise


def remove_empty(folder):
    """Only for tidiness: rmdir refuses folders with something in them, and one that stays does no harm."""
    for path in sorted((p for p in folder.rglob('*') if p.is_dir()), reverse=True) + [folder]:
        try:
            path.rmdir()
        except OSError:
            pass


def set_aside_test(user):
    target = user / ('savedata_test_' + datetime.datetime.now().strftime('%Y-%m-%d_%H%M%S'))
    move_files(user / 'savedata', target)
    print(f'test save kept as {target}')


def use(data, name):
    source, user = SAVES / name, data / 'user'
    missing = [f for f in FILES if not (source / TITLE / f).is_file()]
    if missing:
        stop(f'{source} is not a complete save, missing: {", ".join(missing)}')
    if not data.is_dir():
        stop(f'{data} not found')
    current, own = user / 'savedata', user / 'savedata_own'
    if files_in(own):               # a test save is in already: start it over, yours stays where it is
        if files_in(current):
            set_aside_test(user)
    elif files_in(current):
        move_files(current, own)
        print(f'your save is safe in {own}')
    else:
        own.mkdir(parents=True, exist_ok=True)
        (own / NO_SAVE).write_text('There was no save when the test save was put in.\n', encoding='utf-8')
    shutil.copytree(source, current, dirs_exist_ok=True)
    print(f'{data} now has the save "{name}"; get yours back with "back"')


def back(data):
    user = data / 'user'
    own = user / 'savedata_own'
    if not files_in(own):
        stop(f'no test save in use in {data}')
    if files_in(user / 'savedata'):
        set_aside_test(user)
    if (own / NO_SAVE).is_file():
        (own / NO_SAVE).unlink()
        print('there was no save before, so there is none now')
    else:
        move_files(own, user / 'savedata')
        print('your own save is back')
    remove_empty(own)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('command', choices=('use', 'back', 'list'))
    parser.add_argument('save', nargs='?', default='past_tutorial')
    parser.add_argument('--data', type=Path, default=PLAYER)
    options = parser.parse_args()
    if options.command == 'list':
        print('\n'.join(sorted(p.name for p in SAVES.glob('*') if p.is_dir())) or f'none in {SAVES}')
        return
    refuse_while_playing()
    use(options.data, options.save) if options.command == 'use' else back(options.data)


if __name__ == '__main__':
    try:
        main()
    except OSError as error:
        stop(error)
