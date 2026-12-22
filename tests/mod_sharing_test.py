"""Avatars, recipes, profiles and save backups with real mods, through the loader's own code (the example mod_library_tool).

Usage: python tests/mod_sharing_test.py <folder of converted packages>
Needs the downloads in References/dbf mods and mod_library_tool.exe (docs/mod-packages.md). Exit 1 when a check fails.
* each package as a recipe, completed again from its original download: must be the same package
* the two kinds of avatar into a save, then the save from save_backups back in its place
* a profile with two mods and a save, exported and imported again
Work goes into <assets>/modpacks/test_sharing, emptied first. Its folders player/ and fusion/ hold saves to load with port_drive.py
(savedata=<folder>/user/savedata).
"""
import io
import json
import shutil
import subprocess
import sys
import zipfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from port_paths import ASSETS, OLD_SAVE, WORK as BUILDS  # noqa: E402

TOOL = BUILDS / 't_zakuro_port/release/examples/mod_library_tool.exe'
DOWNLOADS = Path(__file__).resolve().parents[2] / 'References/dbf mods'
NEW_SAVE = ASSETS / 'saves/past_tutorial/00040000001AA900'      # no free fusion in it; OLD_SAVE has one
WORK = ASSETS / 'modpacks/test_sharing'
SAVE = 'user/savedata/00040000001AA900'
# package name without its version -> how its download's folder starts
ORIGINALS = {'Android_21': 'Android 21', 'Cellin': 'Cellin', 'Tora': 'Tora', 'Future_Warrior': 'Future Warrior',
             'DBS_Ranger_17': 'DBS Ranger', 'Ultra_Ego_Vegeta': 'Ultra Ego', 'Goku_Mastered_UI': 'Mastered UI',
             'Namek_Drip_Krillin': 'Namek Drip', 'Majin_Kuu': 'Majin Kuu', 'Captain_Ginyu_in_Goku_s_Body': 'Captain Ginyu'}


def tool(*arguments, fails=None):
    done = subprocess.run([str(TOOL), *map(str, arguments)], capture_output=True, text=True, encoding='utf-8')
    if fails is None and done.returncode:
        raise AssertionError(f'{arguments[1:]}: {done.stderr.strip()}')
    if fails is not None and (not done.returncode or fails not in done.stderr):
        raise AssertionError(f'{arguments[1:]} should say "{fails}", exit {done.returncode}: {done.stdout}{done.stderr}')
    return done.stdout


def entries(package):
    with zipfile.ZipFile(package) as opened:
        return {name: opened.read(name) for name in opened.namelist() if not name.endswith('/')}


def files(folder):
    return {str(path.relative_to(folder)): path.read_bytes() for path in folder.rglob('*') if path.is_file()}


def newest(packages, name):
    found = [path for path in packages.glob('*.zip') if path.stem.rsplit('-', 1)[0] == name]
    return max(found, key=lambda path: [int(number) for number in path.stem.rsplit('-', 1)[1].split('.')])


def recipe(packages, name, word):
    package = newest(packages, name)
    mod = json.loads(entries(package)['mod.json'])
    data = WORK / 'recipes' / name
    data.mkdir(parents=True)
    tool(data, 'install', package)
    tool(data, 'recipe', mod['id'], data / 'recipe.zip')
    assert set(entries(data / 'recipe.zip')) == {'mod.json', 'recipe.json'}, "a recipe has none of the mod's files"
    folder, = (path for path in DOWNLOADS.iterdir() if path.name.startswith(word))
    errors = []
    for download in (path for path in folder.iterdir() if path.suffix.lower() in ('.zip', '.rar', '.7z')):
        try:
            tool(data, 'complete', data / 'recipe.zip', download, data / 'finished.zip')
            break
        except AssertionError as error:     # a folder may have an older download too
            errors.append(str(error))
    else:
        raise AssertionError('\n'.join(errors))
    assert entries(data / 'finished.zip') == entries(package), 'the completed package differs'
    size = (data / 'recipe.zip').stat().st_size
    return f'{package.name}: the same from its recipe ({size} bytes) and {download.name}'


def avatar_package(name, download):
    source, = (path for path in (DOWNLOADS / download).iterdir() if path.suffix.lower() == '.zip')
    with zipfile.ZipFile(source) as opened:
        avatar = next(opened.read(entry) for entry in opened.namelist() if entry.lower().endswith('.avt'))
    path = WORK / f'{name}.zip'
    identity = f'00000000-0000-4000-8000-{len(name):012}'
    with zipfile.ZipFile(path, 'w') as made:
        made.writestr('files/a.avt', avatar)
        made.writestr('mod.json', json.dumps({
            'format': 1, 'id': identity, 'name': name, 'version': '1.0.0', 'game': '2.2.0', 'author': 'test',
            'items': [{'type': 'avatar', 'key': 'a', 'name': name, 'file': 'files/a.avt'}]}))
    return path, identity, avatar


def avatar(name, download, save):
    path, identity, content = avatar_package(name, download)
    data = WORK / name
    shutil.copytree(save, data / SAVE)
    before = files(data / SAVE)
    tool(data, 'install', path)
    said = tool(data, 'avatar', identity, 'a').splitlines()[0]
    after = files(data / SAVE)
    changed = [file for file in before if before[file] != after[file]]
    assert changed == ['character.jprm'], f'changed: {changed}'
    looks = content[0x110:0x20C]        # LOOKS in loader/avatars.rs
    assert (looks if name == 'player' else content) in after['character.jprm'], 'the avatar is not in the save'
    backup, = (folder for folder in (data / 'save_backups').iterdir() if folder.is_dir())
    back = {file: text for file, text in files(backup).items() if file != 'slots.json'}
    assert back == before, 'the backup is not the save as it was'
    # going back: the files of the backup over those of the save
    restored = WORK / f'{name}_restored'
    shutil.copytree(data / SAVE, restored / SAVE)
    for file in back:
        shutil.copy(backup / file, restored / SAVE)
    assert files(restored / SAVE) == before
    return said


def no_fusion_yet():
    path, identity, _ = avatar_package('early', 'Gogito (KF fusion) Gogeta+Vegito')
    data = WORK / 'early_data'
    shutil.copytree(NEW_SAVE, data / SAVE)
    tool(data, 'install', path)
    tool(data, 'avatar', identity, 'a', fails='no free fusion yet')
    assert files(data / SAVE) == files(NEW_SAVE), 'a refused avatar changed the save'
    return 'an avatar of a fusion is refused while the save has none'


def profile(packages):
    data = WORK / 'profiles'
    shutil.copytree(NEW_SAVE, data / SAVE)
    for name in ('Tora', 'Cellin'):
        tool(data, 'install', newest(packages, name))
    tool(data, 'export', 'mine', data / 'mine.zip')
    other = WORK / 'profiles_other'
    other.mkdir()
    tool(other, 'import', data / 'mine.zip')
    folder, = (path.parent for path in other.rglob('mods') if path.is_dir())
    assert tool(data, 'list') == tool(folder, 'list'), 'the imported profile has other mods'
    assert files(data / SAVE) == files(folder / SAVE), 'the imported profile has another save'
    tool(other, 'import', data / 'mine.zip')        # a second one gets its own name
    assert len([path for path in other.rglob('mods') if path.is_dir()]) == 2, 'the second import'
    return f'a profile of two mods and a save: the same after export and import, {folder.relative_to(other)}'


def main():
    if len(sys.argv) != 2 or not Path(sys.argv[1]).is_dir():
        raise SystemExit(__doc__)
    packages = Path(sys.argv[1])
    shutil.rmtree(WORK, ignore_errors=True)
    WORK.mkdir(parents=True)
    jobs = [(recipe, packages, name, word) for name, word in ORIGINALS.items()]
    jobs += [(avatar, 'player', 'ssj5 goku (avatar mod)', NEW_SAVE),
             (avatar, 'fusion', 'Gogito (KF fusion) Gogeta+Vegito', OLD_SAVE), (no_fusion_yet,), (profile, packages)]
    failed = 0
    with ThreadPoolExecutor(4) as pool:
        for job, running in [(job, pool.submit(*job)) for job in jobs]:
            try:
                print('ok    ', running.result())
            except Exception as error:
                failed += 1
                print('FAILED', job[0].__name__, *map(str, job[1:]), '\n      ', type(error).__name__, error)
    raise SystemExit(1 if failed else 0)


if __name__ == '__main__':
    sys.stdout = io.TextIOWrapper(sys.stdout.buffer, encoding='utf-8')
    main()
