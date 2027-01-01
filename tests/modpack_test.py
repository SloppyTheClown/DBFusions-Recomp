"""Checks that the port reads mod packages right, without playing: what it makes up as the game's CPKs must be, byte for
byte, what modkit/cpk_pack.py writes for the same files.

Usage: python tests/modpack_test.py [package.zip ...]     about a minute; the packages are tested together, in this order
Needs the example dump_romfs_file (cargo build --release -p zakuro-core --example dump_romfs_file --target-dir
<RECOMP_WORK>/t_zakuro_port in the Zakuro copy). Works in <assets>/modpacks/test, which it empties.
"""
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from port_paths import ASSETS, GAME, GAME_UPDATE as UPDATE, WORK as BUILDS  # noqa: E402
import modpack  # noqa: E402
from cpk import Cpk  # noqa: E402
from cpk_pack import replace  # noqa: E402
from grown_files import grown  # noqa: E402

DUMP = BUILDS / 't_zakuro_port/release/examples/dump_romfs_file.exe'
WORK = ASSETS / 'modpacks/test'
# the copy scripts/port.sh plays from: next to a Japanese game the port would add that one's uncensored files
ROM = next((BUILDS / 'play/game').glob('*.3ds'), BUILDS / 'play/game' / GAME.name)
BASE, PATCH = modpack.GAME_CPKS
failures = []
_raised = {}


def raised():
    """{path: (content, place)}: what the port itself puts in, room for more characters in the American game with its update."""
    if not _raised:
        _raised.update({path: (content, 'new' if 'char_icon' in path else 'replace') for path, content in grown(BASE, PATCH).items()})
    return _raised


def game_file(path):
    """A file of the game before the mods."""
    if path in raised():
        return raised()[path][0]
    return next(cpk.read(path) for cpk in (Cpk(PATCH), Cpk(BASE)) if path in cpk.files)


def verdict(name, good, detail=''):
    print(f'{"ok  " if good else "FAIL"} {name}{"  " + detail if detail and not good else ""}', flush=True)
    if not good:
        failures.append(name)


def data_folder(name):
    folder = WORK / name
    (folder / 'mods').mkdir(parents=True)
    (folder / 'out').mkdir()
    return folder


def package(path, number, contents, stored=False, version='1.0.0', **changes):
    """A package of {game path: (content, place)}; changes go into mod.json."""
    made = {'format': 1, 'id': f'{number:08}-0000-4000-8000-000000000000', 'name': f'Test {number}', 'version': version, 'game': '2.2.0',
            'items': [{'key': place, 'type': 'file', 'path': place, 'file': f'files/{place}', 'place': how} for place, (_, how) in contents.items()]}
    made.update(changes)
    with zipfile.ZipFile(path, 'w', zipfile.ZIP_STORED if stored else zipfile.ZIP_DEFLATED) as archive:
        archive.writestr('mod.json', json.dumps(made))
        for place, (content, _) in contents.items():
            archive.writestr(f'files/{place}', content)


def dump(folder, update=UPDATE):
    """What the port makes of a data folder: its log. The two CPKs go into folder/out."""
    done = subprocess.run([str(DUMP), str(ROM), str(update), str(folder), str(folder / 'out')], capture_output=True, text=True,
                          encoding='utf-8', errors='replace', timeout=120, env={**os.environ, 'RUST_LOG': 'info'})
    log = re.sub(r'\x1b\[[0-9;]*m', '', done.stdout + done.stderr)
    (folder / 'log.txt').write_text(log, encoding='utf-8')
    if done.returncode:
        raise SystemExit(f'error: {DUMP.name} failed, see {folder / "log.txt"}')
    return log


def expected(folder):
    """{path: (content, place)} by the Python side's idea of order, versions and conflicts."""
    library = modpack.Library(folder)
    files, names = {}, {}
    for entry in library.entries:
        if entry['enabled'] and entry['id'] in library.packages:
            mod = library.packages[entry['id']]
            for item in (item for item in mod.items if item['type'] == 'file'):
                name = names.setdefault(item['path'].upper(), item['path'])
                files[name] = (mod.read(item), item['place'])
    return files


def digest(path):
    with open(path, 'rb') as file:
        return hashlib.file_digest(file, 'sha256').digest()


def same_as_packed(folder, name, files=None, cpks=((BASE, False), (PATCH, True))):
    """Byte for byte against cpk_pack.py. files: as expected() gives them; cpks: (the CPK, whether it gets the new files)"""
    files = expected(folder) if files is None else files
    if len(cpks) > 1:       # without the update it is another version
        files = files | {path: file for path, file in raised().items() if path not in files}     # behind the mods' own, as the port does
    for source, takes_new in cpks:
        has = {path.upper(): path for path in Cpk(source).files}
        replaced = {has[path.upper()]: content for path, (content, _) in files.items() if path.upper() in has}
        added = {path: content for path, (content, how) in files.items() if takes_new and how == 'new' and path.upper() not in has}
        want = hashlib.sha256(replace(str(source), replaced, added)).digest() if replaced or added else digest(source)
        verdict(f'{name}: {source.name}, {len(replaced)} replaced, {len(added)} added', digest(folder / 'out' / source.name) == want)


def main():
    for needed in (DUMP, ROM, UPDATE, BASE, PATCH, *map(Path, sys.argv[1:])):
        if not needed.is_file():
            raise SystemExit(f'error: {needed} not found\n{__doc__}')
    for path in sys.argv[1:]:
        if any(item['type'] != 'file' for item in modpack.Package(path).items):
            raise SystemExit(f'error: {path} has more than files, use modpack_parts_test.py for it')
    if WORK.exists():
        shutil.rmtree(WORK)
    in_base, in_patch = set(Cpk(BASE).files), set(Cpk(PATCH).files)
    base_only, patch_only, both = (sorted(paths) for paths in (in_base - in_patch, in_patch - in_base, in_base & in_patch))

    # the given packages
    folder = data_folder('given')
    for path in sys.argv[1:]:
        shutil.copy(path, folder / 'mods')
    modpack.write_text(folder / 'mods' / 'mods.json', json.dumps({'format': 1, 'mods': [
        {'id': modpack.Package(path).id, 'enabled': True} for path in sys.argv[1:]]}))
    log = dump(folder)
    same_as_packed(folder, f'{len(sys.argv) - 1} given packages')
    verdict('no warnings about them', 'WARN' not in log, str(folder / 'log.txt'))

    # made-up ones: every place a path can be in, new files, odd sizes, two mods with the same file
    folder = data_folder('made_up')
    mods = folder / 'mods'
    shared = base_only[5]
    first, last = (sorted(in_patch, key=str.upper)[end].rsplit('/', 1)[0] + name for end, name in ((0, '/!.bin'), (-1, '/zzz.bin')))
    package(mods / 'a.zip', 1, {shared: (b'from 1' * 999, 'replace'), both[0]: (b'x' * 100001, 'replace'), patch_only[3]: (b'', 'replace'),
                                'chara/face/face_zz9.jtex': (b'new file' * 77, 'new')})
    package(mods / 'b.zip', 2, {shared.upper(): (b'from 2' * 1234 + b'.', 'replace'), both[1]: (os.urandom(300000), 'replace'),
                                first: (b'1', 'new'), last: (b'22', 'new')}, stored=True)
    package(mods / 'b_old.zip', 2, {both[2]: (b'old version', 'replace')}, version='0.9.10')
    package(mods / 'c.zip', 3, {both[3]: (b'is off', 'replace')})
    package(mods / 'd.zip', 4, {'chara/nothing_here.bin': (b'?', 'replace'), patch_only[-1]: (b'last' * 5, 'replace')})
    order = [{'id': f'{number:08}-0000-4000-8000-000000000000', 'enabled': number != 3} for number in (2, 1, 3, 4)]
    modpack.write_text(mods / 'mods.json', json.dumps({'format': 1, 'mods': order}))
    log = dump(folder)
    same_as_packed(folder, 'made-up packages')
    read = {name: Cpk(folder / 'out' / name) for name in (BASE.name, PATCH.name)}
    verdict('the lower mod wins', read[BASE.name].read(shared) == b'from 1' * 999)
    verdict('a replaced file is the same in both CPKs', read[BASE.name].read(both[0]) == read[PATCH.name].read(both[0]) == b'x' * 100001)
    verdict('a missing file is reported', 'has no chara/nothing_here.bin to replace' in log)
    verdict('the old version is reported', 'b_old.zip is left out' in log)

    # without the update the new files go into the game's own CPK
    log = dump(folder, update='-')
    same_as_packed(folder, 'without the update', cpks=((BASE, True),))
    verdict('without the update new files are in the game', 'chara/face/face_zz9.jtex to replace' not in log)

    # the other one wins when the first is off
    order[1]['enabled'] = False
    modpack.write_text(mods / 'mods.json', json.dumps({'format': 1, 'mods': order}))
    dump(folder)
    verdict('switching a mod off brings the other back', Cpk(folder / 'out' / BASE.name).read(shared) == b'from 2' * 1234 + b'.')
    same_as_packed(folder, 'one switched off')

    # a new folder: not in cpk_pack.py, so every file is compared instead
    folder = data_folder('new_folder')
    package(folder / 'mods' / 'a.zip', 1, {'mods/mine/one.bin': (b'one', 'new'), 'mods/mine/two.bin': (b'two' * 50, 'new')})
    dump(folder)
    changed, retail = Cpk(folder / 'out' / PATCH.name), Cpk(PATCH)
    verdict('files in a new folder', changed.read('mods/mine/one.bin') == b'one' and changed.read('mods/mine/two.bin') == b'two' * 50)

    def stored(cpk, path):
        offset, size, _ = cpk.files[path]
        cpk.file.seek(offset)
        return cpk.file.read(size)
    verdict('everything else is as it was', all(stored(changed, path) == stored(retail, path) for path in retail.files if path not in raised())
            and len(changed.files) == len(retail.files) + 2 + len([path for path in raised() if path not in retail.files]))

    # packages that must be left out, w/ the game as it was
    folder = data_folder('refused')
    mods = folder / 'mods'
    fine = {both[0]: (b'x', 'replace')}
    package(mods / 'format.zip', 1, fine, format=2, something_new=[])
    package(mods / 'field.zip', 2, fine, slots=[])
    package(mods / 'kind.zip', 3, fine, items=[{'key': 'a', 'type': 'part', 'file': 'x', 'path': 'x', 'place': 'new'}])
    package(mods / 'path.zip', 4, {'../../evil.bin': (b'x', 'new')})
    package(mods / 'game.zip', 5, fine, game='1.0.0')
    package(mods / 'lost.zip', 6, fine, items=[{'key': 'a', 'type': 'file', 'file': 'files/no', 'path': both[0], 'place': 'replace'}])
    (mods / 'broken.zip').write_bytes(b'PK\3\4 not a zip')
    with zipfile.ZipFile(mods / 'ordinary.zip', 'w') as archive:
        archive.writestr('DOF/readme.txt', 'a download as it is on the web')
    log = dump(folder)
    names = sorted(path.name for path in mods.glob('*.zip'))
    verdict('bad packages are left out, each with its reason', all(f'{name} is left out' in log for name in names), str(folder / 'log.txt'))
    for name in names:
        try:
            modpack.Package(mods / name)
            verdict(f'modpack.py refuses {name} too', False)
        except modpack.PackError:
            pass
    same_as_packed(folder, 'the game stays as it is', {})

    # a damaged file inside: the log says so and the game goes on
    folder = data_folder('damaged')
    content = os.urandom(5000)
    package(folder / 'mods' / 'a.zip', 1, {both[0]: (content, 'replace')}, stored=True)
    data = bytearray((folder / 'mods' / 'a.zip').read_bytes())
    data[data.index(content) + 100] ^= 1
    (folder / 'mods' / 'a.zip').write_bytes(data)
    log = dump(folder)
    verdict('a damaged file is reported', "can't be read: it is damaged" in log)

    for cpk in read.values():
        cpk.file.close()
    changed.file.close()
    retail.file.close()
    for out in WORK.glob('*/out'):      # 660 MB each
        shutil.rmtree(out)
    print(f'{len(failures)} failed' if failures else 'all passed')
    raise SystemExit(bool(failures))


if __name__ == '__main__':
    main()
