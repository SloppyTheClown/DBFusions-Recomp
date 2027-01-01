"""06: the real program is offered updates by a stand-in for GitHub, and the test presses its buttons."""
import hashlib
import io
import os
import re
import shutil
import subprocess
import time
import zipfile
from pathlib import Path

from behave import given, then, when

import port_paths
import stand_in
import support
import updater_build
import versions
import window

PLAYERS = {'roms/game.3ds': b'my game', 'documents/saves/slot 1.sav': b'my save' * 999, 'documents/save_backups/one.zip': b'a backup', 'documents/mods/mine/mod.json': b'{"name": "mine"}',
           'logs/old.log': b'a log', 'documents/notes of mine.txt': b'notes'}
FAKE = '99.0.0'     # higher than any of ours


def last_release():
    """The newest published zip that is older than the one under test."""
    tested = versions.order(support.version_of(support.file_under_test('.zip')))
    found = {}
    for file in (port_paths.WORKSPACE / '_Releases/public').glob('*-windows-x64.zip'):
        version = support.version_of(file)
        if re.fullmatch(r'\d+\.\d+\.\d+', version) and versions.order(version) < tested:       # only public releases
            found[version] = file
    assert found, 'no older release is in _Releases/public'
    return found[max(found, key=versions.order)]


def unpack(context, file, program=None):
    """program: another one than the release's own to put in its place."""
    support.unpack_zip(file, context.folder)
    context.game = context.folder / 'DragonBallFusions'
    context.own_program = program
    if program:
        shutil.copyfile(program, context.game / 'DragonBallFusions.exe')
    context.version = (port_paths.PORT / 'VERSION').read_text(encoding='utf-8').strip() if program else support.version_of(file)
    for name, data in PLAYERS.items():
        (context.game / name).parent.mkdir(parents=True, exist_ok=True)
        (context.game / name).write_bytes(data)
    context.before = contents(context.game)
    context.game_file = file


def programs(name):
    """No file of the player's and none an update leaves till the next start."""
    return name.split('/')[0].lower() not in ('roms', 'documents', 'logs', 'save_backups', 'update.old', 'update.new', 'update.zip')


def contents(folder):
    """{name: SHA-256} of the program's own files."""
    found = {}
    for path in folder.rglob('*'):
        name = path.relative_to(folder).as_posix()
        if path.is_file() and programs(name):
            found[name] = hashlib.sha256(path.read_bytes()).hexdigest()
    return found


def in_zip(data):
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        return {name.split('/', 1)[1]: hashlib.sha256(archive.read(name)).hexdigest() for name in archive.namelist() if not name.endswith('/') and programs(name.split('/', 1)[1])}


def changed_zip(file, change=lambda name, data: (name, data), extra=None):
    """The release again with other files in it."""
    out = io.BytesIO()
    with zipfile.ZipFile(file) as old, zipfile.ZipFile(out, 'w', zipfile.ZIP_STORED) as new:
        for name in old.namelist():
            if not name.endswith('/') and (pair := change(name, old.read(name))):
                new.writestr(*pair)
        for name, data in (extra or {}).items():
            new.writestr(name, data)
    return out.getvalue()


def as_other_version(file):
    """An update that can be told from the program under test: the same with another text beside it."""
    return changed_zip(file, lambda name, data: (name, data + b'\nanother one') if name.endswith('/readme.txt') else (name, data), {'DragonBallFusions/tools/new in the update.txt': b'new'})


def start(context, seconds=60):
    program = window.Program(context.game / 'DragonBallFusions.exe', window.environment(context.folder, FUSIONS_UPDATE_URL=context.github.address), '--mute')
    context.add_cleanup(program.end)
    program.see('Add your copy', 'Quit', seconds=seconds)
    return program


def still_starts(context, version):
    """The program starts, says its version, and nothing of the player's changed."""
    program = start(context)
    program.see(f'Recompiled {version}', 'Settings')
    program.end()
    assert 'panicked' not in program.said(), program.said()[-1500:]
    for name, data in PLAYERS.items():
        assert (context.game / name).read_bytes() == data, f"the player's {name} was changed"


@given('a stand-in for GitHub on this PC')
def _(context):
    context.github = stand_in.GitHub()
    context.add_cleanup(context.github.close)


@given('the last published version in a folder of its own')
def _(context):
    unpack(context, last_release())


@given('the finished program of this version')
def _(context):
    unpack(context, support.file_under_test('.zip'))


@given('this version, built to take updates signed with a key for tests')
def _(context):
    unpack(context, support.file_under_test('.zip'), updater_build.program())


def offer_signed(context, version, data, digest='right'):
    context.github.offer(version, data, digest, updater_build.signature(version, data))


@when('it is offered an update with that signature')
def _(context):
    context.version, context.offered = FAKE, as_other_version(context.game_file)
    offer_signed(context, FAKE, context.offered)
    context.program = start(context)
    context.program.click('Download')
    context.program.see('is ready', seconds=90)
    context.program.click('Install and restart')


@then('it installs it')
def _(context):
    installed(context)


@when('the player accepts the update')
def _(context):
    new = support.file_under_test('.zip')
    signature = new.with_name(new.name + '.sig')
    context.version = support.version_of(new)
    context.offered = new.read_bytes()
    context.github.offer(context.version, context.offered, signature=signature.read_text() if signature.is_file() else None)
    context.program = start(context)
    context.program.click('Download')
    context.program.see('is ready', seconds=90)
    context.program.click('Install and restart')


@then('the new version starts')
def _(context):
    installed(context)
    assert (context.game / 'version.txt').read_text(encoding='utf-8').find(context.version) >= 0
    still_starts(context, context.version)


def installed(context):
    end = time.monotonic() + 60
    while 'is installed' not in context.program.said() or not context.program.window():
        assert time.monotonic() < end, context.program.said()[-1500:]
        time.sleep(.3)
    context.program.see('Quit', seconds=60)
    time.sleep(1)       # it has deleted what the update left by then, or never does
    context.program.end()
    assert contents(context.game) == {**context.before, **in_zip(context.offered)}, 'the folder does not have what is in the release'


@then('ROMs, saves, backups, mods and settings are unchanged')
def _(context):
    for name, data in PLAYERS.items():
        assert (context.game / name).read_bytes() == data, f'{name} was changed'
    if (context.game / 'update.old').exists():      # the first start can't delete it while the old program is still ending
        context.github.release = None
        start(context).end()
    assert not (context.game / 'update.old').exists() and not (context.game / 'update.zip').exists(), 'the update left its files behind'


BAD = {
    'has another SHA-256': lambda good, file: (FAKE, good, '0' * 64),
    'has no SHA-256': lambda good, file: (FAKE, good, None),
    'is cut off': lambda good, file: (FAKE, good[:len(good) // 2], hashlib.sha256(good).hexdigest()),
    'has a file that would leave the folder': lambda good, file: (FAKE, changed_zip(file, extra={'../left the folder.txt': b'bad', 'DragonBallFusions/../../left the folder.txt': b'bad'}), 'right'),
    'does not hold our program': lambda good, file: (FAKE, changed_zip(file, lambda name, data: None if name.endswith('/DragonBallFusions.exe') else (name, data)), 'right'),
    'is older than the installed version': lambda good, file: ('0.0.9', good, 'right'),
}


def try_update(context, seconds=60):
    """Takes the update as far as the program lets it: gives the program after it."""
    program = start(context)
    end = time.monotonic() + 15
    while 'is available' not in program.said():
        if time.monotonic() > end:
            return program      # it isn't even offered
        time.sleep(.3)
    program.click('Download')
    time.sleep(.5)
    what = program.see('is ready', 'Download it again', 'try it again', 'is available', "didn't work", seconds=seconds)
    if what == 'is ready':
        program.click('Install and restart')
        program.see("couldn't be", 'nothing was changed', 'Quit', seconds=seconds)
        time.sleep(2)
    return program


@when('the offered update {bad}')
def _(context, bad):
    version, data, digest = BAD[bad](as_other_version(context.game_file), context.game_file)
    offer_signed(context, version, data, digest)
    context.program = try_update(context)


@then('it is not installed')
def _(context):
    context.program.end()
    assert any(path == '/' for path in context.github.asked), 'the program never asked, so this says nothing'
    assert 'is installed' not in context.program.said(), context.program.said()[-1500:]
    assert contents(context.game) == context.before, 'files of the program were changed'
    assert not list(context.folder.rglob('left the folder.txt')) and not list(context.folder.parent.glob('left the folder.txt')), 'a file was written outside the folder'


@then('the old version still starts')
def _(context):
    context.github.release = None
    still_starts(context, context.version)


def offer_new(context):
    context.new = as_other_version(context.game_file)
    offer_signed(context, FAKE, context.new)
    context.results = []


# "the disk is full" has no script: a small disk to fill can only be made as an administrator

@when('the connection breaks during the update')
def _(context):
    offer_new(context)
    context.github.behaviour = 'breaks'
    try_update(context).end()


@when('a file is in use during the update')
def _(context):
    offer_new(context)
    # opened without letting others rename it, as a virus scanner or an editor may do
    window.kernel.CreateFileW.restype = window.wintypes.HANDLE
    handle = window.kernel.CreateFileW(str(context.game / 'licenses/rust-crates.txt'), 0x80000000, 1, None, 3, 0, None)      # GENERIC_READ, FILE_SHARE_READ, OPEN_EXISTING
    try:
        try_update(context).end()
    finally:
        window.kernel.CloseHandle(window.wintypes.HANDLE(handle))


@when('the program is killed during the update')
def _(context):
    """Ends it while it downloads, while it unpacks and at several moments of putting the files in place."""
    offer_new(context)
    with zipfile.ZipFile(context.game_file) as archive:     # the installer goes through the files in this order
        names = [name.split('/', 1)[1] for name in archive.namelist() if not name.endswith('/') and programs(name.split('/', 1)[1]) and not name.endswith('/DragonBallFusions.exe')]
    moments = {'downloading': context.game / 'update.zip', 'unpacking': context.game / 'update.new'}
    moments.update({f'when {names[at]} was put aside': context.game / 'update.old' / names[at] for at in (0, 1, len(names) // 2, len(names) - 2, len(names) - 1)})
    # not when the program itself was: it is the last, and until the new one has its name, microseconds later, there is none to start
    for name, sign in moments.items():
        context.github.behaviour = 'slow' if name == 'downloading' else None
        program = start(context)
        program.click('Download')
        if name != 'downloading':
            program.see('is ready', seconds=90)
            kill_now = program.ready_to_kill()
            program.click_soon('Install and restart')
        else:
            kill_now = program.ready_to_kill()
        began, path, again = time.monotonic(), str(sign), name != 'downloading'
        while not os.path.exists(path):
            if again and time.monotonic() > began + 5 and not (context.game / 'update.new').exists():
                again = False       # a click can come while the window is drawn anew
                program.click_soon('Install and restart')
            assert time.monotonic() < began + 60, f'{name} was never seen: {program.said()[-800:]}'
        kill_now()
        program.end()
        context.github.release, offered = None, context.github.release
        context.results.append((name, whole(context)))
        context.github.release = offered
        delete(context.game)
        unpack(context, context.game_file, context.own_program)


def delete(folder):
    """The curl of a program that was killed goes on writing its file for a while."""
    end = time.monotonic() + 90
    while folder.exists():
        try:
            shutil.rmtree(folder)
        except OSError:
            assert time.monotonic() < end, f'something still uses {folder}'
            time.sleep(.5)


def whole(context):
    """Starts what is there. '' when it is one version and works, or what is wrong."""
    if not (context.game / 'DragonBallFusions.exe').is_file():
        return 'the program itself is gone'
    program = start(context)
    program.see('Quit')
    time.sleep(1)
    program.end()
    now = contents(context.game)
    if now in (context.before, {**context.before, **in_zip(context.new)}):
        return ''
    both = [{**context.before, **in_zip(context.new)}, context.before]
    return 'a mix: ' + ' or '.join(', '.join(sorted(name for name in now.keys() | one.keys() if now.get(name) != one.get(name))[:6]) for one in both) + ' are not as they should be'


@then('the old or the new version starts, never a mix of both')
def _(context):
    results = context.results or [('after it', whole(context))]
    assert not any(wrong for _, wrong in results), '; '.join(f'{name}: {wrong or "fine"}' for name, wrong in results)
    context.github.release = None
    if not context.results:
        still_starts(context, context.version)


# Windows' own; the one that comes with an old Git can't sign files
SSH_KEYGEN = Path(os.environ['SystemRoot']) / 'System32/OpenSSH/ssh-keygen.exe'

def signed_by_somebody(context, version, data):
    key = context.folder / 'somebody'
    if not key.is_file():
        code, text = support.run(SSH_KEYGEN, '-q', '-t', 'ed25519', '-N', '', '-C', 'somebody', '-f', key)
        assert code == 0, text
    message = context.folder / 'message.txt'
    message.write_bytes(f'DragonBallFusions {version} {hashlib.sha256(data).hexdigest()}\n'.encode())
    message.with_name('message.txt.sig').unlink(missing_ok=True)
    code, text = support.run(SSH_KEYGEN, '-Y', 'sign', '-f', key, '-n', 'dbfusions-update', message)
    assert code == 0, text
    return message.with_name('message.txt.sig').read_text()


@given('an update with a right SHA-256 but {signature}')
def _(context, signature):
    data = as_other_version(context.game_file)
    text = {'without a signature': lambda: None, 'signed by somebody else': lambda: signed_by_somebody(context, FAKE, data), 'with a broken signature': lambda: 'not a signature'}[signature]()
    context.github.offer(FAKE, data, signature=text)


@when('it is offered')
def _(context):
    context.program = try_update(context)


@then('the game does not install it and says why')
def _(context):
    text = context.program.text() if context.program.running() else ''
    context.program.end()
    assert contents(context.game) == context.before and 'is installed' not in context.program.said(), 'it was installed'
    assert 'signed' in text.lower() or 'signed' in context.program.said().lower(), f'it does not say why:\n{text}'


@given("GitHub can't be reached")
def _(context):
    context.github.behaviour = 'silent'     # worse than none: takes the question and never answers


@when('the game starts')
def _(context):
    began = time.monotonic()
    context.program = start(context)
    context.took = time.monotonic() - began


@then('it starts as fast as always and the game can be played')
def _(context):
    program = context.program
    assert context.github.asked, 'the program never asked, so this says nothing'
    program.click('Settings')       # its buttons work while the question is still open
    program.see('Graphics', 'Sound', 'Controls')
    program.end()
    context.github.behaviour = None
    began = time.monotonic()
    start(context).end()
    usual = time.monotonic() - began
    assert context.took < usual + 3, f'{context.took:.1f} s without an answer, {usual:.1f} s with one'
