"""Makes a save with each published version, by its own program: a late save is loaded in it and saved in the game. Only what is missing is made.

    python -X utf8 tests/release/old_saves.py          into <FUSIONS_ASSETS>/saves/releases/<version>; run it once after each release
"""
import re
import shutil
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path[:0] = [str(Path(__file__).resolve().parent), str(Path(__file__).resolve().parents[2])]
import port_paths  # noqa: E402

PLACE = port_paths.ASSETS / 'saves/releases'
PUBLISHED = port_paths.WORKSPACE / '_Releases/public'


def versions():
    """{version: zip} of what players got; a fourth number is a build of ours to try."""
    found = {re.fullmatch(r'DragonBallFusions-(.+)-windows-x64\.zip', file.name)[1]: file for file in PUBLISHED.glob('DragonBallFusions-*-windows-x64.zip')}
    return {version: file for version, file in sorted(found.items()) if re.fullmatch(r'\d+\.\d+\.\d+(-\w+)?', version)}


def make(item):
    import play
    version, file = item

    class Context:
        folder = port_paths.WORK / 'release_tests/old_saves' / version
        add_cleanup = staticmethod(lambda _: None)
    shutil.rmtree(Context.folder, ignore_errors=True)
    Context.folder.mkdir(parents=True)
    game = play.install(Context.folder, save=port_paths.OLD_SAVE, release=file)
    program = play.start(Context, game)
    try:
        play.play(program)
        save = play.save_in_game(Context, program, game)
    except AssertionError as error:
        return f'{version}: FAILED, {str(error)[:900]}'
    finally:
        program.end()
    folder = PLACE / version
    folder.mkdir(parents=True)
    for name, data in save.items():
        (folder / f'{name}.jprm').write_bytes(data)
    shutil.rmtree(Context.folder, ignore_errors=True)
    return f'{version}: made, {len(play.owned(save))} characters'


if __name__ == '__main__':
    import window
    missing = [item for item in versions().items() if not (PLACE / item[0]).is_dir()]
    with ThreadPoolExecutor(3) as pool:
        lines = list(pool.map(make, missing))
    window.Reader.end()
    print('\n'.join(lines) or 'all there')
    raise SystemExit(any('FAILED' in line for line in lines))
