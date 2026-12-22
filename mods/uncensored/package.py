"""Makes the mod package with the files the American version censored, from your own dump of the Japanese version.

Usage: python mods/uncensored/package.py <folder for the zip> [<DOF.cpk> [<DOF_patch.cpk>]]
The two are the Japanese version's, from the RomFS of the game and of its update 2.2.0; default Roms/extracted/jp-1.0.0 and
jp-2.2.0. Without an update's CPK only the game's files are used. Then: python modkit/modpack.py install <data> <zip>.
The package holds game data: never share or commit it. The files: packaged_files in uncensored.c, README.md says what they are.
"""
import re
import sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(REPO), str(REPO / 'modkit')]
import modpack  # noqa: E402
from cpk import Cpk  # noqa: E402
from port_paths import ROMS  # noqa: E402

SOURCE = Path(__file__).with_name('uncensored.c')
PACKAGE = {
    'format': modpack.FORMAT,
    'id': '0b6c1c5e-6f0e-4b0a-9d55-5c1f0f6a2d7e',  # made once for this mod
    'version': '1.0.0',
    'game': modpack.GAME,
    'name': 'Uncensored content',
    'author': 'the game, Japanese version',
    'description': 'Signs, a poster and sword sounds as in the Japanese version. Used while Content is Uncensored in the game\'s settings.',
}


def wanted():
    """(folder in the package, the files) as the mod looks for them"""
    text = SOURCE.read_text('utf-8')
    folder = re.search(r'#define PACKAGE_FOLDER "([^"]+)"', text)
    files = re.search(r'packaged_files\[\] = \{(.*?)\};', text, re.S)
    if not folder or not files:
        sys.exit(f'package.py: no PACKAGE_FOLDER or packaged_files in {SOURCE}')
    return folder[1], re.findall(r'^\s*"([^"]+)",', files[1], re.M)


def read(job):
    path, name = job
    return Cpk(path).read(name)


def main():
    if not 2 <= len(sys.argv) <= 4 or sys.argv[1].startswith('-'):
        sys.exit(__doc__)
    out = Path(sys.argv[1])
    given = [Path(path) for path in sys.argv[2:]]
    cpks = given or [ROMS / 'extracted/jp-1.0.0/romfs/DOF.cpk', ROMS / 'extracted/jp-2.2.0/romfs/DOF_patch.cpk']
    for path in cpks:
        if not path.is_file():
            sys.exit(f'package.py: {path} not found')
    folder, names = wanted()
    holders = {}
    for path in cpks:  # the update's files win
        there = {name.upper(): name for name in Cpk(path).files}
        holders.update({name: (path, there[name.upper()]) for name in names if name.upper() in there})
    if missing := [name for name in names if name not in holders]:
        sys.exit(f'package.py: not in there, is it the Japanese version? {", ".join(missing)}')
    with ProcessPoolExecutor(4) as pool:  # cpk.py unpacks in plain Python, some seconds a file
        contents = dict(zip(names, pool.map(read, [holders[name] for name in names])))
    items = [{'key': name, 'type': 'file', 'path': folder + name, 'file': 'files/' + name, 'place': 'new'} for name in names]
    project = {**PACKAGE, 'items': items}
    modpack.validate(project, {item['file'] for item in items})
    out.mkdir(parents=True, exist_ok=True)
    target = out / modpack.file_name(project)
    modpack.write_package(project, lambda file: contents[file.removeprefix('files/')], target)
    print(f'{target}: {len(items)} files, {target.stat().st_size} bytes')


if __name__ == '__main__':
    try:
        main()
    except (modpack.PackError, OSError, ValueError) as error:
        sys.exit(f'package.py: {error}')
