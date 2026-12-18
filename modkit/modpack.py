"""Mod packages for the Dragon Ball Fusions port: one zip per mod, read by the game as it is. No CPK is repacked.

Make a package (a "project" is a folder of yours with project.json and the mod's files):
  python modkit/modpack.py new <project> --name <name> [--author <who made the mod>] [--source <page>] [--credits <text>]
                                        [--description <text>] [--packed-by <you>] [--version 1.0.0]
                                        [--from <earlier package.zip>]     go on with that mod's id
  python modkit/modpack.py convert <download: zip, rar, 7z or folder> <project> [--variant <folder in it>] [--allow-new]
                                        [same options as new]              a project from a mod as it is on the web;
                                        into an existing project: its files are replaced, its id stays, --version must be higher
  python modkit/modpack.py pack <project> <folder for the zip>
  python modkit/modpack.py check <package.zip>

Use packages (<data> is the port's data folder, the one given with --data; normally Documents/DbFusions):
  python modkit/modpack.py install <data> <package.zip> [--older]           also updates; --older allows going back
  python modkit/modpack.py remove <data> <mod>                              <mod>: its name, or the start of its id
  python modkit/modpack.py enable|disable <data> <mod>
  python modkit/modpack.py move <data> <mod> up|down|top|bottom             a mod further down wins
  python modkit/modpack.py list <data>                                      order, versions, conflicts

A mod's id is made once, with its project, and stays the same in every version: that is how an update is known.
Keep the project folder, or start again from your last package with --from. The format: docs/mod-packages.md.
Packages hold other people's work or game data: never commit one.
"""
import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import uuid
import zipfile
from pathlib import Path, PurePosixPath

sys.path.insert(0, str(Path(__file__).resolve().parent))
from cpk import Cpk  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from port_paths import ROMS  # noqa: E402

# the CPKs the game reads: the cartridge's and the update's (read only)
GAME_CPKS = [ROMS / 'extracted/1.0.0/romfs/DOF.cpk', ROMS / 'extracted/2.2.0/romfs/DOF_patch.cpk']
CPK_FOLDERS = ('DOF', 'DOF_patch')      # how mods on the web name the folder that stands for a CPK
FORMAT = 1                              # same as in loader/packages.rs
GAME = '2.2.0'
TEXTS = ('name', 'author', 'packed_by', 'source', 'credits', 'description')
MAX_FILE = 256 << 20                    # same as MAX_FILE in loader/packages.rs
MAX_DOWNLOAD = 2 << 30                  # unpacked size of a download; the largest seen, a texture pack, has less
TAR = Path(os.environ.get('SystemRoot', 'C:/Windows')) / 'System32' / 'tar.exe'     # bsdtar: opens zip, rar and 7z
IGNORED = {'thumbs.db', 'desktop.ini', '.ds_store'}


class PackError(Exception):
    pass


# ---- the format --------------------------------------------------------------------------------------------------------

def version_of(text):
    if not isinstance(text, str) or not re.fullmatch(r'\d{1,9}\.\d{1,9}\.\d{1,9}', text):
        raise PackError(f'version {text!r}: must be three whole numbers with dots, like 1.0.0')
    return tuple(int(part) for part in text.split('.'))


def game_path(path):
    """The rule of is_game_path in packages.rs."""
    parts = path.split('/')
    return bool(re.fullmatch(r'[!-~]+', path)) and not re.search(r'[\\:*?"<>|]', path) \
        and all(part not in ('', '.', '..') for part in parts)


def validate(instructions, files):
    """Stops on anything the game would refuse. files: names in the zip."""
    known = {'format', 'id', 'version', 'game', 'items', *TEXTS}
    if instructions.get('format') != FORMAT:
        raise PackError(f'format {instructions.get("format")!r}, this tool knows {FORMAT}')
    if unknown := set(instructions) - known:
        raise PackError(f'mod.json has fields this tool does not know: {", ".join(sorted(unknown))}')
    for field in ('id', 'name'):
        if not isinstance(instructions.get(field), str) or not instructions[field].strip():
            raise PackError(f'mod.json has no {field}')
    if any(not isinstance(instructions.get(field, ''), str) for field in TEXTS):
        raise PackError('a text in mod.json is not a text')
    version_of(instructions.get('version'))
    if instructions.get('game') != GAME:
        raise PackError(f'it is for version {instructions.get("game")!r} of the game, not {GAME}')
    if not isinstance(instructions.get('items'), list):
        raise PackError('mod.json has no items')
    keys, paths = set(), set()
    for item in instructions['items']:
        if not isinstance(item, dict) or set(item) != {'key', 'type', 'path', 'file', 'place'} \
                or item['type'] != 'file' or item['place'] not in ('replace', 'new') \
                or not all(isinstance(value, str) for value in item.values()):
            raise PackError(f'an item of a kind this tool does not know: {json.dumps(item)[:200]}')
        if not game_path(item['path']):
            raise PackError(f'{item["path"]!r} is not a path in the game\'s files')
        if item['file'] not in files:
            raise PackError(f'{item["file"]} is not in the package')
        if item['key'] in keys or item['path'].upper() in paths:
            raise PackError(f'{item["key"]} ({item["path"]}) is in mod.json twice')
        keys.add(item['key'])
        paths.add(item['path'].upper())


class Package:
    def __init__(self, path):
        self.path = Path(path)
        try:
            with zipfile.ZipFile(self.path) as archive:
                sizes = {entry.filename: entry.file_size for entry in archive.infolist()}
                if 'mod.json' not in sizes:
                    raise PackError('it has no mod.json, so it is not a mod package')
                if sizes['mod.json'] > 16 << 20:
                    raise PackError('its mod.json is too large')
                self.instructions = json.loads(archive.read('mod.json').decode('utf-8-sig'))
                if not isinstance(self.instructions, dict):
                    raise PackError('its mod.json is not an object')
                validate(self.instructions, sizes)
                self.crcs = {entry.filename: entry.CRC for entry in archive.infolist()}
                for item in self.instructions['items']:
                    if sizes[item['file']] > MAX_FILE:
                        raise PackError(f'{item["file"]} is too large')
        except (zipfile.BadZipFile, ValueError, OSError, NotImplementedError) as error:
            raise PackError(f'{self.path}: {error}') from error
        except PackError as error:
            raise PackError(f'{self.path}: {error}') from error
        self.id = self.instructions['id']
        self.name = self.instructions['name']
        self.version = version_of(self.instructions['version'])
        self.title = f'{self.name} {self.instructions["version"]}'
        self.items = self.instructions['items']

    def check_contents(self):
        with zipfile.ZipFile(self.path) as archive:
            if bad := archive.testzip():
                raise PackError(f'{self.path}: {bad} is damaged')

    def read(self, item):
        with zipfile.ZipFile(self.path) as archive:
            return archive.read(item['file'])

    def content(self):
        """What makes two packages the same: the instructions and what is in the files."""
        listed = [(item['key'], item['path'].upper(), item['place'], self.crcs[item['file']]) for item in self.items]
        return sorted(listed), {name: self.instructions.get(name, '') for name in TEXTS}


# ---- the game's files --------------------------------------------------------------------------------------------------

def game_files():
    """{path in capitals: path as the game has it}"""
    files = {}
    for cpk in GAME_CPKS:
        if not cpk.is_file():
            raise PackError(f'{cpk} not found: needed to know the game\'s files')
        files.update({path.upper(): path for path in Cpk(cpk).files})
    return files


# ---- projects ----------------------------------------------------------------------------------------------------------

def load_project(folder):
    path = folder / 'project.json'
    if not path.is_file():
        raise PackError(f'{path} not found: not a mod project (make one with "new" or "convert")')
    try:
        project = json.loads(path.read_text(encoding='utf-8-sig'))
    except ValueError as error:
        raise PackError(f'{path}: {error}') from error
    if not isinstance(project, dict):
        raise PackError(f'{path} is not an object')
    return project


def write_text(path, text):
    """All or nothing, so a full disk or a crash can't leave half a file."""
    temporary = path.with_name(path.name + '.tmp')
    temporary.write_text(text, encoding='utf-8', newline='\n')
    os.replace(temporary, path)


def save_project(folder, project):
    write_text(folder / 'project.json', json.dumps(project, indent=2, ensure_ascii=False) + '\n')


def start_project(folder, options):
    """The project in folder w/ the options put in; a new one, with a new id, when there is none."""
    if (folder / 'project.json').is_file():
        project = load_project(folder)
        if options.from_package:
            raise PackError(f'{folder} is already a project, --from is for a new one')
    else:
        if folder.exists() and any(folder.iterdir()):
            raise PackError(f'{folder} is not empty and not a mod project')
        project = {'format': FORMAT, 'id': str(uuid.uuid4()), 'version': '1.0.0', 'game': GAME, 'items': []}
        if options.from_package:
            earlier = Package(options.from_package)
            project = dict(earlier.instructions)
            print(f'goes on with {earlier.title}, id {earlier.id}')
    for field in (*TEXTS, 'version'):
        if (value := getattr(options, field)) is not None:
            project[field] = value
    if not project.get('name'):
        raise PackError('a new mod needs a name: --name')
    version_of(project['version'])
    return project


def new(options):
    folder = options.project
    if (folder / 'project.json').is_file():
        raise PackError(f'{folder} is already a project')
    project = start_project(folder, options)
    if options.from_package:
        earlier = Package(options.from_package)
        for item in earlier.items:
            if not game_path(item['file']):
                raise PackError(f'{item["file"]}: not a plain path')
            target = folder / item['file']
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(earlier.read(item))
    folder.mkdir(parents=True, exist_ok=True)
    save_project(folder, project)
    print(f'{folder}: {project["name"]}, id {project["id"]}, {len(project["items"])} files')


# ---- converting a download ---------------------------------------------------------------------------------------------

def unpack(source, target):
    """Unpacks a download. tar.exe keeps paths inside the target; links are refused when the files are gathered."""
    if not TAR.is_file():
        raise PackError(f'{TAR} not found: unpack the download yourself and give the folder')
    done = subprocess.run([str(TAR), '-xf', str(source.resolve()), '-C', str(target)], capture_output=True, text=True, errors='replace')
    if done.returncode:
        raise PackError(f'{source} can\'t be unpacked: {done.stderr.strip()[:300]}')


def gather(folder):
    """{path below folder, / separated: file}"""
    files, total = {}, 0
    for path in sorted(folder.rglob('*')):
        if path.is_symlink() or folder.resolve() not in path.resolve().parents:
            raise PackError(f'{path} is a link')
        if path.is_file() and path.name.lower() not in IGNORED:
            total += path.stat().st_size
            if total > MAX_DOWNLOAD:
                raise PackError(f'{folder} holds more than {MAX_DOWNLOAD >> 30} GB')
            files[path.relative_to(folder).as_posix()] = path
    return files


def roots(files):
    """{folder the mod's DOF folders are in: {(path in the game's files): file}}"""
    found = {}
    names = {name.upper() for name in CPK_FOLDERS}
    for path, file in files.items():
        parts = PurePosixPath(path).parts
        at = next((index for index, part in enumerate(parts[:-1]) if part.upper() in names), None)
        if at is not None:
            found.setdefault('/'.join(parts[:at]) or '.', {}).setdefault('/'.join(parts[at + 1:]), []).append(file)
    return found


def inside(folder, path):
    return folder == '.' or path.upper().startswith(folder.strip('/').upper() + '/')


def choose(files, variant):
    """(files with a path in the game, the rest). A download with several versions of the mod needs --variant."""
    if variant is not None:
        variant = variant.replace('\\', '/').strip('/') or '.'
        files = {path: file for path, file in files.items() if inside(variant, path)}
        if not files:
            raise PackError(f'no folder {variant} in the download')
    found = roots(files)
    if len(found) > 1:
        listed = '\n'.join(f'  --variant "{root}"   {len(paths)} files' for root, paths in sorted(found.items()))
        raise PackError(f'the download has several versions of the mod, choose one:\n{listed}')
    if not found:
        return {}, files
    (root, placed), = found.items()
    used = {}
    for path, sources in placed.items():
        if len(sources) > 1 and len({source.read_bytes() for source in sources}) > 1:
            raise PackError(f'{path} is in both DOF and DOF_patch with different content')
        used[path] = sources[0]
    taken = {file for sources in placed.values() for file in sources}
    return used, {path: file for path, file in files.items() if file not in taken}


def key_for(path, taken):
    """A key from the file's name, the whole path when another file has that name."""
    short = PurePosixPath(path).stem
    key = short if short not in taken else path
    if key in taken:
        raise PackError(f'{path}: no key left for it')
    return key


def convert(options):
    folder = options.project
    if not options.download.exists():
        raise PackError(f'{options.download} not found')
    existing = load_project(folder) if (folder / 'project.json').is_file() else None
    if existing and (options.version is None or version_of(options.version) <= version_of(existing['version'])):
        raise PackError(f'the project has version {existing["version"]}, give the new one a higher --version')
    project = start_project(folder, options)
    game = game_files()
    with tempfile.TemporaryDirectory(prefix='modpack_') as temporary:
        download = options.download
        if download.is_file():
            unpack(download, Path(temporary))
            download = Path(temporary)
        placed, rest = choose(gather(download), options.variant)
        result, left_out = {}, []
        for path, file in placed.items():
            if path.upper() in game:
                result[game[path.upper()]] = (file, 'replace')
            elif options.allow_new and game_path(path):
                result[path] = (file, 'new')
            else:
                left_out.append(f'{path}: not a file of the game' + ('' if options.allow_new else ' (--allow-new takes it as a new one)'))
        # files without a folder: the game has most names once
        by_name = {}
        for path in game.values():
            by_name.setdefault(PurePosixPath(path).name.upper(), []).append(path)
        for path, file in rest.items():
            places = by_name.get(file.name.upper(), [])
            if placed or len(places) != 1 or places[0] in result:
                left_out.append(f'{path}: ' + (f'the game has {len(places)} files of this name' if len(places) > 1 else
                                               'in the download twice, see --variant' if places and places[0] in result else
                                               'outside the mod\'s DOF folder' if placed else 'not a file of the game'))
            else:
                result[places[0]] = (file, 'replace')
        if not result:
            raise PackError('nothing in the download is a file of the game:\n  ' + '\n  '.join(left_out[:20]))

        # an item keeps its key as long as its path stays
        old_keys = {item['path'].upper(): item['key'] for item in project['items']}
        items, taken = [], {old_keys[path.upper()] for path in result if path.upper() in old_keys}
        for path in sorted(result):
            key = old_keys.get(path.upper())
            if key is None:
                key = key_for(path, taken)
                taken.add(key)
            items.append({'key': key, 'type': 'file', 'path': path, 'file': f'files/{path}', 'place': result[path][1]})
        fresh = folder / 'files.new'
        if fresh.exists():
            shutil.rmtree(fresh)        # ours, left by a run that was stopped
        for path, (file, _) in result.items():
            target = fresh / path
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(file, target)
    if (folder / 'files').exists():
        previous = folder / 'files.previous'
        if previous.exists():
            shutil.rmtree(previous)
        (folder / 'files').rename(previous)
    fresh.rename(folder / 'files')
    project['items'] = items
    save_project(folder, project)
    print(f'{folder}: {project["name"]} {project["version"]}, id {project["id"]}')
    for item in items:
        print(f'  {item["place"]:8}{item["path"]}')
    if left_out:
        print('left out:\n  ' + '\n  '.join(left_out))


# ---- packing -----------------------------------------------------------------------------------------------------------

def packages_in(folder):
    """The packages in a folder; zips that are none are told about."""
    found = []
    for path in sorted(folder.glob('*.zip')) if folder.is_dir() else []:
        try:
            found.append(Package(path))
        except PackError as error:
            print(f'warning: {error}')
    return found


def file_name(project):
    name = re.sub(r'[^A-Za-z0-9]+', '_', project['name']).strip('_') or project['id'][:8]
    return f'{name}-{project["version"]}.zip'


def write_package(project, read, path):
    """The zip, the same bytes for the same content."""
    with zipfile.ZipFile(path, 'w', zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        def add(name, data):
            entry = zipfile.ZipInfo(name, (1980, 1, 1, 0, 0, 0))
            entry.compress_type = zipfile.ZIP_DEFLATED
            archive.writestr(entry, data)
        add('mod.json', json.dumps(project, indent=2, ensure_ascii=False) + '\n')
        for item in project['items']:
            add(item['file'], read(item))


def pack(options):
    folder, out = options.project, options.out
    project = load_project(folder)
    for item in project.get('items', []):
        if isinstance(item, dict) and isinstance(item.get('file'), str) and not game_path(item['file']):
            raise PackError(f'{item["file"]!r}: must be a plain path in the project')
    present = {path for path, file in gather(folder).items() if file.stat().st_size <= MAX_FILE}
    validate(project, present)
    if not project['items']:
        raise PackError('the project has no items')
    game = game_files()
    for item in project['items']:
        if item['place'] == 'replace' and item['path'].upper() not in game:
            raise PackError(f'{item["path"]} is not a file of the game: "place" must be "new", or the path is wrong')
        if item['place'] == 'new' and item['path'].upper() in game:
            raise PackError(f'{item["path"]} is a file of the game: "place" must be "replace"')
    listed = {item['file'] for item in project['items']}
    for path in sorted(present - listed):
        if path.startswith('files/'):
            print(f'warning: {path} is in no item, it is not packed')
    out.mkdir(parents=True, exist_ok=True)
    target = out / file_name(project)
    earlier = [package for package in packages_in(out) if package.id == project['id']]
    if target.exists() and all(package.path != target for package in earlier):
        raise PackError(f'{target} exists and is not a package of this mod')
    temporary = target.with_suffix('.tmp')
    try:
        write_package(project, lambda item: (folder / item['file']).read_bytes(), temporary)
        made = Package(temporary)
        for other in earlier:
            if other.version == made.version and other.content() != made.content():
                raise PackError(f'{other.path} has the same version and other content: raise "version" in {folder / "project.json"}')
        if older := [package for package in earlier if package.version < made.version]:
            last = max(older, key=lambda package: package.version)
            if gone := {item['key'] for item in last.items} - {item['key'] for item in made.items}:
                print(f'warning: in {last.title} but no longer here (renamed?): {", ".join(sorted(gone))}')
        os.replace(temporary, target)
    finally:
        temporary.unlink(missing_ok=True)
    digest = hashlib.sha256(target.read_bytes()).hexdigest()
    print(f'{target}: {made.title}, {len(made.items)} files, {target.stat().st_size} bytes\n  id {made.id}\n  SHA-256 {digest}')


def check(options):
    package = Package(options.package)
    package.check_contents()
    print(f'{package.title}, id {package.id}, for game {package.instructions["game"]}')
    for item in package.items:
        print(f'  {item["place"]:8}{item["path"]}')


# ---- a data folder's mods ----------------------------------------------------------------------------------------------

class Library:
    """<data>/mods: the packages and mods.json, read the way packages.rs does."""

    def __init__(self, data):
        if not data.is_dir():
            raise PackError(f'{data} is not a folder')
        self.folder = data / 'mods'
        self.order_file = self.folder / 'mods.json'
        self.versions = {}
        for package in packages_in(self.folder):
            self.versions.setdefault(package.id, []).append(package)
        # the game uses the highest version, the first file when there are two of it
        self.packages = {key: max(found, key=lambda package: package.version) for key, found in self.versions.items()}
        self.entries = self.read_order()
        for key in self.packages:
            if key not in {entry['id'] for entry in self.entries}:
                self.entries.append({'id': key, 'enabled': True})

    def read_order(self):
        if not self.order_file.is_file():
            return []
        try:
            order = json.loads(self.order_file.read_text(encoding='utf-8-sig'))
            if order['format'] != FORMAT:
                raise PackError(f'{self.order_file} has format {order["format"]}, this tool knows {FORMAT}')
            return [{'id': str(entry['id']), 'enabled': bool(entry.get('enabled', True))} for entry in order['mods']]
        except (ValueError, KeyError, TypeError, AttributeError) as error:
            raise PackError(f'{self.order_file} can\'t be read ({error}): correct or delete it') from error

    def save(self):
        self.folder.mkdir(exist_ok=True)
        write_text(self.order_file, json.dumps({'format': FORMAT, 'mods': self.entries}, indent=2) + '\n')

    def find(self, text):
        """The place in the order of the mod with this name or start of id."""
        found = [index for index, entry in enumerate(self.entries) if entry['id'] in self.packages
                 and (self.packages[entry['id']].name.lower() == text.lower() or entry['id'].startswith(text.lower()))]
        if len(found) != 1:
            raise PackError(f'{"several mods are" if found else "no mod is"} called {text!r}, see "list"')
        return found[0]

    def show(self):
        shown = [entry for entry in self.entries if entry['id'] in self.packages]
        if not shown:
            print(f'no mods in {self.folder}')
            return
        winners, conflicts = {}, []
        for number, entry in enumerate(shown, 1):
            package = self.packages[entry['id']]
            print(f'{number:3} {"on " if entry["enabled"] else "off"} {package.title:40} {package.id[:8]}  {len(package.items)} files  {package.path.name}')
            for other in self.versions[entry['id']]:
                if other is not package:
                    print(f'        not used, the same mod: {other.path.name}')
            if entry['enabled']:
                for item in package.items:
                    if before := winners.get(item['path'].upper()):
                        conflicts.append((item['path'], before.title, package.title))
                    winners[item['path'].upper()] = package
        for path, loser, winner in conflicts:
            print(f'conflict: {path} is in {loser} and {winner}, {winner} wins')


def install(options):
    library = Library(options.data)
    package = Package(options.package)
    package.check_contents()
    installed = library.versions.get(package.id, [])
    newest = library.packages.get(package.id)
    if newest and package.version < newest.version and not options.older:
        raise PackError(f'{newest.title} is installed, this is older: {package.title} (--older puts it in anyway)')
    if newest and package.version == newest.version and package.content() != newest.content():
        print(f'warning: {newest.title} is installed with other content under the same version, it is replaced')
    library.folder.mkdir(exist_ok=True)
    target = library.folder / file_name(package.instructions)
    if target.exists() and all(other.path != target for other in installed):
        target = target.with_stem(f'{target.stem}-{package.id[:8]}')
    if package.path.resolve() != target.resolve():
        temporary = target.with_suffix('.tmp')
        shutil.copyfile(package.path, temporary)
        os.replace(temporary, target)
    for other in installed:
        if other.path.resolve() != target.resolve():
            other.path.unlink()
    if not any(entry['id'] == package.id for entry in library.entries):
        library.entries.append({'id': package.id, 'enabled': True})
    library.save()
    print(f'{"updated from " + newest.title + " to" if newest else "installed"} {package.title}')
    Library(options.data).show()


def change_order(options):
    library = Library(options.data)
    index = library.find(options.mod)
    entry = library.entries[index]
    package = library.packages[entry['id']]
    if options.command == 'remove':
        for version in library.versions[entry['id']]:
            version.path.unlink()
        del library.entries[index]
        print(f'removed {package.title}')
    elif options.command in ('enable', 'disable'):
        entry['enabled'] = options.command == 'enable'
    else:
        # past the neighbour that is there, entries of mods that are gone don't count
        present = [place for place, other in enumerate(library.entries) if other['id'] in library.packages]
        at = present.index(index)
        to = {'up': max(at - 1, 0), 'down': min(at + 1, len(present) - 1), 'top': 0, 'bottom': len(present) - 1}[options.where]
        library.entries.insert(present[to], library.entries.pop(index))
    library.save()
    Library(options.data).show()


def show_list(options):
    Library(options.data).show()


def main():
    parser = argparse.ArgumentParser(usage=__doc__, add_help=False)
    parser.error = lambda message: (_ for _ in ()).throw(PackError(f'{message}\n(python modkit/modpack.py without arguments shows the help)'))
    commands = parser.add_subparsers(dest='command', required=True)

    def command(name, action, *arguments):
        made = commands.add_parser(name, add_help=False)
        made.error = parser.error
        made.set_defaults(action=action)
        for argument, kind in arguments:
            made.add_argument(argument, type=kind)
        return made

    making = command('new', new, ('project', Path)), command('convert', convert, ('download', Path), ('project', Path))
    for made in making:
        for field in (*TEXTS, 'version'):
            made.add_argument('--' + field.replace('_', '-'))
        made.add_argument('--from', dest='from_package', type=Path)
    making[1].add_argument('--variant')
    making[1].add_argument('--allow-new', action='store_true')
    command('pack', pack, ('project', Path), ('out', Path))
    command('check', check, ('package', Path))
    command('install', install, ('data', Path), ('package', Path)).add_argument('--older', action='store_true')
    command('list', show_list, ('data', Path))
    for name in ('remove', 'enable', 'disable'):
        command(name, change_order, ('data', Path), ('mod', str))
    command('move', change_order, ('data', Path), ('mod', str)).add_argument('where', choices=('up', 'down', 'top', 'bottom'))
    options = parser.parse_args()
    options.action(options)


if __name__ == '__main__':
    if len(sys.argv) < 2:
        raise SystemExit(__doc__)
    try:
        main()
    except (PackError, OSError) as problem:
        raise SystemExit(f'error: {problem}')
