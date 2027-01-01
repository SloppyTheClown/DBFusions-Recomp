"""Makes the zip of a public release from _Releases/public/DragonBallFusions, without ROMs, and checks it.

    python scripts/release/make_public_zip.py          after scripts/update_release.sh --public; docs/releasing.md has the whole way

Only the files listed here go in, so nothing else that lies in the folder can slip along. Stops when a file is missing, is
older than VERSION, or names a user of this PC.
"""
import hashlib
import os
import re
import sys
import time
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
import port_paths

# the versions of the game the program has the code of, OTHER_VERSIONS in scripts/test_env.sh
VERSIONS = {'2.2.0', '1.0.0', 'eu-1.0.0', 'eu-2.2.0', 'jp-1.0.0', 'jp-2.2.0'}
FILES = ('DragonBallFusions.exe', 'readme.txt', 'version.txt', 'recomplauncher.json', 'roms/place your roms here.txt', 'tools/DBFusions Mod Loader.exe',
         'tools/Add_To_Steam.bat', 'tools/Add_To_Steam.sh', 'tools/icon.png',
         '3ds/DBFusions_Updater.cia')
TOP = 'DragonBallFusions'       # the folder in the zip; the updater takes a zip with or without it
DEVELOPER = b'Fusions developer build'   # MARK in loader/save_slots.rs, only in programs built without --public
LARGEST = 400 << 20             # of one file: the program has about 200 MB; the smallest dump of the game has 1 GB
VERSION = (port_paths.PORT / 'VERSION').read_text(encoding='utf-8').strip()


def stop(message):
    raise SystemExit(f'error: {message}')


release = port_paths.PUBLIC_RELEASE
files = [*FILES, 'licenses/LICENSE.txt', 'licenses/THIRD_PARTY.md',
         *(f'licenses/{path.name}' for path in sorted((port_paths.PORT / 'licenses').iterdir()) if path.is_file())]
source = {'recomplauncher.json': port_paths.PORT / 'recomplauncher.json', 'licenses/LICENSE.txt': port_paths.PORT / 'LICENSE', 'licenses/THIRD_PARTY.md': port_paths.PORT / 'THIRD_PARTY.md'}
# whatever says who built it: the user's folder, and the user name as part of a path
private = re.compile(rb'[\\/]users[\\/]|' + re.escape(os.environ.get('USERNAME', 'no user name')).encode(), re.IGNORECASE)
contents = {}
for name in files:
    path = source.get(name, release / name)
    if not path.is_file():
        stop(f'{path} is missing, run scripts/update_release.sh --public')
    contents[name] = path.read_bytes()
    # licence texts name people on purpose
    if not name.startswith('licenses/') and (found := private.search(contents[name])):
        stop(f'{name} holds a path of this PC: {contents[name][found.start():found.start() + 80]!r}')
for name, data in contents.items():
    if DEVELOPER in data:
        stop(f'{name} is our own build, with the save slots: run scripts/update_release.sh --public')
    if name.endswith('.exe') and b'VCRUNTIME140.dll' in data:
        stop(f'{name} needs the Visual C++ runtime, which players may not have (release_flags in scripts/test_env.sh)')
# 0.1.0-alpha is also the start of 0.1.0-alpha.1, and 0.1.0-dev-1 of 0.1.0-dev-10
exact = re.compile(re.escape(VERSION).encode() + rb'(?![.]?[0-9])')
if not exact.search(contents['version.txt']) or not exact.search(contents['DragonBallFusions.exe']):
    stop(f'the program is not version {VERSION}, run scripts/update_release.sh --public')
# scripts/port.sh leaves a version out when its files are not there
built = {line.split('\t')[0] for line in (port_paths.WORK / 'port/versions.tsv').read_text(encoding='utf-8').splitlines()}
if VERSIONS - built:
    stop(f'the program lacks the code of {", ".join(sorted(VERSIONS - built))}, see scripts/port.sh')
# the 3DS program has 160 KB; the game's build for the 3DS, 80 MB, contains the game
if len(contents['3ds/DBFusions_Updater.cia']) > 1 << 20:
    stop('3ds/DBFusions_Updater.cia is too large to be the updater, is it the game?')
for name, data in contents.items():
    if len(data) > LARGEST:
        stop(f'{name} is too large, is it a ROM?')
folder = port_paths.WORKSPACE / '_Releases/public'
folder.mkdir(parents=True, exist_ok=True)
target = folder / f'DragonBallFusions-{VERSION}-windows-x64.zip'
with zipfile.ZipFile(target, 'w', zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
    for name, data in contents.items():
        entry = zipfile.ZipInfo(f'{TOP}/{name}', time.localtime()[:6])
        entry.compress_type = archive.compression
        entry.create_system = 3   # Unix, whose file modes these are: Linux may run the scripts
        entry.external_attr = (0o100755 if name.endswith('.sh') else 0o100644) << 16
        archive.writestr(entry, data)
print(f'{target}: {len(contents)} files, {target.stat().st_size >> 20} MB\nsha256 {hashlib.sha256(target.read_bytes()).hexdigest()}')
