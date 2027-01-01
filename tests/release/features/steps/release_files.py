"""03: the finished zip and AppImage. The lists are written down here a second time on purpose: a file that slips into the packing scripts is noticed."""
import hashlib
import json
import os
import re
import sys
import urllib.request
from pathlib import Path

from behave import given, then, when

import port_paths
import support
from versions import order

IN_ZIP = {'DragonBallFusions.exe', 'readme.txt', 'version.txt', 'recomplauncher.json', 'roms/place your roms here.txt', 'tools/DBFusions Mod Loader.exe',
          'tools/Add_To_Steam.bat', 'tools/Add_To_Steam.sh', 'tools/icon.png', '3ds/DBFusions_Updater.cia', 'licenses/LICENSE.txt', 'licenses/THIRD_PARTY.md'}
IN_APPIMAGE = {'.DirIcon -> dragonballfusions.png', 'AppRun -> usr/bin/DragonBallFusions', 'DragonBallFusions.desktop', 'dragonballfusions.png', 'recomplauncher.json',
               'usr/bin/DBFusions Mod Loader', 'usr/bin/DragonBallFusions', 'usr/share/DragonBallFusions/3ds/DBFusions_Updater.cia',
               'usr/share/DragonBallFusions/tools/Add_To_Steam.sh', 'usr/share/DragonBallFusions/tools/icon.png', 'usr/share/doc/DragonBallFusions/readme.txt',
               'usr/share/doc/DragonBallFusions/licenses/LICENSE', 'usr/share/doc/DragonBallFusions/licenses/THIRD_PARTY.md'}
LICENCES = {path.name for path in (port_paths.PORT / 'licenses').iterdir() if path.is_file()}
DEVELOPER = b'Fusions developer build'      # MARK in loader/save_slots.rs, only in programs built without --public
LARGEST_CIA = 1 << 20                       # the updater has 160 KB, the game's own build for the 3DS 80 MB
LARGEST_FILE = 400 << 20                    # the program has about 240 MB, the smallest dump of the game 1 GB
RELEASES = 'https://api.github.com/repos/SloppyTheClown/DBFusions-Recomp/releases?per_page=20'


@given('the finished Windows zip')
def _(context):
    context.file = support.file_under_test('.zip')


@given('the finished Linux AppImage')
def _(context):
    context.file = support.file_under_test('.AppImage')


@when('it is unpacked into an empty folder')
def _(context):
    context.release = context.folder / 'release'
    unpack = support.unpack_zip if context.file.suffix == '.zip' else support.unpack_appimage
    context.names = unpack(context.file, context.release)


def same(found, wanted):
    assert found == wanted, f'too much: {sorted(found - wanted)}\nmissing: {sorted(wanted - found)}'


@then('it has every file on the release list and no other')
def _(context):
    same(set(context.names), {f'DragonBallFusions/{name}' for name in IN_ZIP | {f'licenses/{name}' for name in LICENCES}})


@then('it has every file on its own release list and no other')
def _(context):
    same(set(context.names), IN_APPIMAGE | {f'usr/share/doc/DragonBallFusions/licenses/{name}' for name in LICENCES})


@when('every file in the {kind} is searched')
def _(context, kind):
    context.file = support.file_under_test('.zip' if kind == 'zip' else '.AppImage')
    context.execute_steps('When it is unpacked into an empty folder')
    context.files = [path for path in context.release.rglob('*') if path.is_file()]
    assert context.files


@then('there is no ROM and no 3DS build of the game')
def _(context):
    for path in context.files:
        size = path.stat().st_size
        with open(path, 'rb') as file:
            head = file.read(0x104)
        assert head[0x100:] not in (b'NCSD', b'NCCH') and size <= LARGEST_FILE, f'{path.name} is a game file'
        assert path.suffix.lower() not in ('.3ds', '.cci', '.cxi', '.app'), f'{path.name} is a game file'
        assert path.suffix.lower() != '.cia' or size <= LARGEST_CIA, f'{path.name} is too large to be the updater'


@then('there is no user name or folder of this PC')
def _(context):
    private = re.compile(rb'[\\/]users[\\/]|' + re.escape(os.environ['USERNAME']).encode(), re.IGNORECASE)
    for path in context.files:
        # licence texts name people on purpose
        if 'licenses' not in path.parts and (found := private.search(data := path.read_bytes())):
            raise AssertionError(f'{path.name}: {data[max(0, found.start() - 30):found.start() + 60]!r}')


@then('it is not our own developer build')
def _(context):
    assert not [path.name for path in context.files if DEVELOPER in path.read_bytes()], 'it has the save slots of our own build'


@when('the version is read from the program, version.txt, the file names and the tag')
def _(context):
    files = [support.file_under_test('.zip'), support.file_under_test('.AppImage')]
    context.versions = {file.name: support.version_of(file) for file in files}
    support.unpack_zip(files[0], context.folder / 'zip')
    support.unpack_appimage(files[1], context.folder / 'appimage')
    context.version = context.versions[files[0].name]
    context.places = {'the Windows program': context.folder / 'zip/DragonBallFusions/DragonBallFusions.exe', 'version.txt': context.folder / 'zip/DragonBallFusions/version.txt',
                      'the Linux program': context.folder / 'appimage/usr/bin/DragonBallFusions', 'the readme for Linux': context.folder / 'appimage/usr/share/doc/DragonBallFusions/readme.txt'}


@then('all of them are the same')
def _(context):
    assert set(context.versions.values()) == {context.version}, context.versions
    # 0.3.2 is also the start of 0.3.2.2
    exact = re.compile(rb'(?<![0-9.])' + re.escape(context.version).encode() + rb'(?![.]?[0-9])')
    missing = [place for place, path in context.places.items() if not exact.search(path.read_bytes())]
    assert not missing, f'{context.version} is not in {missing}'


@then('it is higher than the last release')
def _(context):
    request = urllib.request.Request(RELEASES, headers={'User-Agent': 'release-test'})
    with urllib.request.urlopen(request, timeout=30) as answer:
        published = [release['tag_name'].lstrip('v') for release in json.load(answer) if not release['draft']]

    newest = max(published, key=order)
    assert order(context.version) > order(newest), f'{context.version} is not higher than {newest}, which is published'


@when('the finished zip is scanned on this PC')
def _(context):
    scanner = Path(os.environ['ProgramFiles']) / 'Windows Defender/MpCmdRun.exe'
    # -DisableRemediation: only tell, change nothing
    context.scan = support.run(scanner, '-Scan', '-ScanType', '3', '-File', support.file_under_test('.zip'), '-DisableRemediation', seconds=900)


@then('nothing is reported')
def _(context):
    code, text = context.scan
    assert code == 0 and 'found no threats' in text, text[-1500:]


@when('the finished program is asked which versions it has the code of')
def _(context):
    support.unpack_zip(support.file_under_test('.zip'), context.folder / 'zip')
    support.unpack_appimage(support.file_under_test('.AppImage'), context.folder / 'appimage')
    context.programs = [context.folder / 'zip/DragonBallFusions/DragonBallFusions.exe', context.folder / 'appimage/usr/bin/DragonBallFusions']


@then('none of the six is missing')
def _(context):
    # the generator writes a name and an address map into the program for each version besides 2.2.0, whose addresses it is written in
    for program in context.programs:
        data = program.read_bytes()
        missing = [name for name in ('eu-2.2.0', 'jp-2.2.0', '1.0.0', 'eu-1.0.0', 'jp-1.0.0') if name.encode() not in data]
        maps = data.replace(b'\r\n', b'\n').count(b'v2.2.0\tother\tbytes\tkind\thow sure\n')
        assert not missing and maps == 5, f'{program.name}: {maps} address maps of 5, no {missing}'


@given('a test report that names the SHA-256 of each file')
def _(context):
    context.version = support.version_of(support.file_under_test('.zip'))
    context.tested = json.loads((port_paths.WORKSPACE / f'_Releases/reports/{context.version}/report.json').read_text(encoding='utf-8'))['files']


@when('the files are downloaded again from GitHub after publishing')
def _(context):
    request = urllib.request.Request(RELEASES.split('?')[0] + f'/tags/v{context.version}', headers={'User-Agent': 'release-test'})
    with urllib.request.urlopen(request, timeout=30) as answer:
        assets = json.load(answer)['assets']
    context.published = {}
    for asset in assets:
        with urllib.request.urlopen(urllib.request.Request(asset['browser_download_url'], headers={'User-Agent': 'release-test'}), timeout=600) as file:
            context.published[asset['name']] = hashlib.file_digest(file, 'sha256').hexdigest()


@then('their SHA-256 is the same as in the report')
def _(context):
    wrong = {name for name, sha in context.tested.items() if context.published.get(name) != sha}
    assert not wrong, f'not what was tested: {wrong}'


@given('the finished zip and its signature')
def _(context):
    context.zip = support.file_under_test('.zip')
    context.signature = context.zip.with_name(context.zip.name + '.sig')


@when('the updater of this version checks them')
def _(context):
    pass        # the check itself is in the next step, it says what is missing


@then('the signature is right and made with a key that this version knows')
def _(context):
    sys.path.insert(0, str(port_paths.PORT / 'scripts/release'))
    import sign
    lines = [line for line in sign.KEYS.read_text(encoding='utf-8').splitlines() if line.strip() and not line.startswith('#')]
    assert lines, 'there is no key to sign with yet, only the maintainer can make one: docs/releasing.md, "The key for updates"'
    assert context.signature.is_file(), f'{context.signature.name} is missing: scripts/release/sign.py makes it'
    wrong = sign.verify(context.zip, support.version_of(context.zip), context.signature)
    assert not wrong, wrong
