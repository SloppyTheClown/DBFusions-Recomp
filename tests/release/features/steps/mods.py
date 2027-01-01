"""09: mods and cheats made to do harm, in the real program, and the scripts that check the good ones."""
import ctypes
import json
import re
import shutil
import struct
import time
import zipfile
import zlib
from ctypes import wintypes

from behave import given, then, when

import play
import port_paths
import support
import unit_tests
import window

TESTS = port_paths.PORT / 'tests'
PACKAGES = port_paths.ASSETS / 'modpacks/packages'
GAME_FILE = 'chara/param/level_param.bin'       # one the game reads while it starts
MOST_MEMORY = 1 << 30       # more than the same program without the bad mod


# good packages

@given('our test packages')
def _(context):
    context.packages = sorted(PACKAGES.glob('*.zip'))
    assert len(context.packages) > 10, f'{len(context.packages)} packages in {PACKAGES}'


@when('they are installed')
def _(context):
    context.said = support.script(TESTS / 'modpack_rules_test.py')


@then('the game files made from them are right, byte for byte')
def _(context):
    for name in ('modpack_test.py', 'modpack_parts_test.py', 'modpack_fusions_test.py'):
        support.script(TESTS / name, seconds=900)


@then('the game starts with them on a new and on an old save')
def _(context):
    newest = {}     # one version of each mod, as a player has them
    for package in context.packages:
        with zipfile.ZipFile(package) as file:
            about = json.loads(file.read('mod.json'))       # a mod can have got another name since
        version = tuple(map(int, about['version'].split('.')))
        if about['id'] not in newest or version > newest[about['id']][0]:
            newest[about['id']] = version, package
    support.unpack_zip(support.file_under_test('.zip'), context.folder)
    # this script starts the program it is given without a window
    support.script(TESTS / 'modpack_boot.py', context.folder / 'DragonBallFusions/DragonBallFusions.exe', *(package for _, package in newest.values()), seconds=400)


# harmful ones

def package(path, items, files=(), text=None):
    """A mod's zip. text: what is in mod.json instead of a right one."""
    about = {'format': 1, 'id': 'aaaaaaaa-0000-4000-8000-000000000001', 'name': 'Harmful', 'version': '1.0.0', 'game': '2.2.0', 'items': items}
    with zipfile.ZipFile(path, 'w', zipfile.ZIP_DEFLATED) as out:
        out.writestr('mod.json', json.dumps(about) if text is None else text)
        for name, data in files:
            out.writestr(name, data)


def file_item(path, file='files/evil.txt'):
    return {'type': 'file', 'key': path, 'path': path, 'file': file, 'place': 'replace'}


def lying_zip(path, name, size, says):
    """A zip with `size` zeros in a file whose header says that there are only `says`."""
    packer, packed, check, zeros = zlib.compressobj(9, zlib.DEFLATED, -15), bytearray(), 0, bytes(1 << 24)
    for _ in range(size >> 24):
        packed += packer.compress(zeros)
    packed += packer.flush()
    check = zlib.crc32(bytes(says))
    text = json.dumps({'format': 1, 'id': 'aaaaaaaa-0000-4000-8000-000000000002', 'name': 'Harmful', 'version': '1.0.0', 'game': '2.2.0', 'items': [file_item(GAME_FILE, name)]}).encode()
    out, middle = bytearray(), bytearray()
    for file, data, method, whole, crc in (('mod.json', text, 0, len(text), zlib.crc32(text)), (name, bytes(packed), 8, says, check)):
        head = struct.pack('<HHHHHIIIHH', 20, 0, method, 0, 0x21, crc, len(data), whole, len(file), 0)
        middle += b'PK\x01\x02' + struct.pack('<H', 20) + head + struct.pack('<HHHII', 0, 0, 0, 0, len(out)) + file.encode()
        out += b'PK\x03\x04' + head + file.encode() + data
    end = struct.pack('<4sHHHHIIH', b'PK\x05\x06', 0, 0, 2, 2, len(middle), len(out), 0)
    path.write_bytes(out + middle + end)


def harmful(context, attack):
    """Makes the zips of an attack in the mods folder."""
    mods, evil = context.mods, [('files/evil.txt', b'evil')]
    if attack == 'has a file name that climbs out of the folder':
        package(mods / 'climbs_in_the_game.zip', [file_item('../../../evil.txt')], evil)
        package(mods / 'climbs_in_the_zip.zip', [file_item('/evil.txt', '../../../../evil.txt')], [('../../../../evil.txt', b'evil'), ('..\\..\\..\\evil.txt', b'evil')])
    elif attack == 'has an absolute path or a link in it':
        package(mods / 'absolute.zip', [file_item(f'{context.folder.as_posix()}/evil.txt')], evil)
        link = zipfile.ZipInfo('files/link')
        link.create_system, link.external_attr = 3, 0o120777 << 16
        # the path is no name of a file in the game either, so that the zip has to be refused
        package(mods / 'link.zip', [file_item('C:\\evil.txt', 'files/link')], [(link, '../../../../evil.txt')])
    elif attack == 'unpacks to hundreds of gigabytes':
        lying_zip(mods / 'lies_about_its_size.zip', 'files/level_param.bin', 4 << 30, 5000)
        # a hundred names for the same four gigabytes
        big = mods / 'says_its_size.zip'
        items = [file_item(f'chara/param/evil_{number}.bin', f'files/{number}') for number in range(100)]
        package(big, items)
        packer, zeros, size = zlib.compressobj(9, zlib.DEFLATED, -15), bytes(1 << 24), 255 << 24
        packed = b''.join(packer.compress(zeros) for _ in range(size >> 24)) + packer.flush()
        with zipfile.ZipFile(big, 'a') as out:
            at = out.start_dir
            out.fp.seek(at)
            out.fp.write(b'PK\x03\x04' + struct.pack('<HHHHHIIIHH', 20, 0, 8, 0, 0x21, 0, len(packed), size, 7, 0) + b'files/0' + packed)
            out.start_dir = out.fp.tell()
            for number in range(100):
                one = zipfile.ZipInfo(f'files/{number}')
                one.compress_type, one.compress_size, one.file_size, one.header_offset, one.CRC = zipfile.ZIP_DEFLATED, len(packed), size, at, 0
                out.filelist.append(one)
                out.NameToInfo[one.filename] = one
            out._didModify = True
    elif attack == 'has a mod.json with five million brackets':
        package(mods / 'brackets.zip', [], text='{"format": 1, "items": ' + '[' * 5_000_000)
        package(mods / 'short_brackets.zip', [], text='{"format": 1, "items": ' + '[' * 100_000)
    elif attack == 'has a program in it':
        package(mods / 'program.zip', [{'type': 'texture', 'key': 'evil', 'file': 'files/evil.exe'}], [('files/evil.exe', b'MZ' + bytes(5000)), ('autorun.bat', b'echo evil')])
    else:
        raise AssertionError(f'nobody wrote a mod that {attack}')


class Memory(ctypes.Structure):     # PROCESS_MEMORY_COUNTERS
    _fields_ = [('size', wintypes.DWORD), ('faults', wintypes.DWORD), *[(name, ctypes.c_size_t) for name in ('peak', 'now', 'a', 'b', 'c', 'd', 'committed', 'peak_committed')]]


def most_memory(program):
    """The most the program has asked for so far."""
    kernel, counters = window.kernel, Memory()
    counters.size = ctypes.sizeof(counters)
    handle = kernel.OpenProcess(0x1000, False, program.running()[0])
    assert kernel.K32GetProcessMemoryInfo(wintypes.HANDLE(handle), ctypes.byref(counters), counters.size)
    kernel.CloseHandle(wintypes.HANDLE(handle))
    return counters.peak_committed


def files_outside(context):
    """Everything there but what the program writes for itself."""
    own = context.game / 'documents'
    return {path.relative_to(context.folder).as_posix(): path.stat().st_mtime_ns for path in context.folder.rglob('*')
            if path.is_file() and own not in path.parents and (context.game / 'logs') not in path.parents and path.name not in ('said.txt', 'window.bmp') and 'appdata' not in path.parts}


def with_a_game(context):
    context.game = play.install(context.folder, save=port_paths.OLD_SAVE)
    context.mods = context.game / 'documents/mods'
    context.mods.mkdir(exist_ok=True)


def run_a_while(context, seconds=12):
    """Starts the game, past the point where it has read all its mods and scripts."""
    program = play.start(context, context.game)
    play.play(program)
    end = time.monotonic() + 60
    while 'running the recompiled code' not in play.log(program):
        assert program.running() and time.monotonic() < end, f'the game did not start: {play.log(program)[-1500:]}'
        time.sleep(.3)
    time.sleep(seconds)
    assert program.running(), f'the program ended by itself: {play.log(program)[-1500:]}'
    return program


@given('a mod package that {attack}')
def _(context, attack):
    with_a_game(context)
    program = run_a_while(context)
    context.usual_memory = most_memory(program)
    program.end()
    harmful(context, attack)
    context.zips = sorted(path.name for path in context.mods.glob('*.zip'))
    context.before = files_outside(context)


@when('it is installed and the game starts')
def _(context):
    context.program = run_a_while(context)
    context.memory = most_memory(context.program)


@then('it is refused with a message')
def _(context):
    lines = [line for line in play.log(context.program).splitlines() if re.search(r'WARN|ERROR', line)]
    silent = [name for name in context.zips if not any(name in line or name.removesuffix('.zip') in line for line in lines)]
    assert not silent, f'nothing is said about {silent}; the warnings are {lines[-12:]}'
    assert not play.troubles(context.program), play.troubles(context.program)
    assert context.memory < context.usual_memory + MOST_MEMORY, f'{context.memory >> 20} MB instead of {context.usual_memory >> 20} MB'


@then('no file outside the mod folder was made or changed')
def _(context):
    after = files_outside(context)
    context.program.end()
    changed = sorted(name for name in after.keys() | context.before.keys() if after.get(name) != context.before.get(name))
    assert not changed, f'made or changed: {changed}'
    stray = [path for path in [*context.folder.rglob('*evil*'), *context.folder.parent.glob('*evil*'), *context.folder.parents[2].glob('*evil*')] if path.is_file()]
    assert not stray, stray


@given('a mod whose pictures and models are rubbish')
def _(context):
    with_a_game(context)
    source = PACKAGES / 'Android_21-1.1.0.zip'
    with zipfile.ZipFile(source) as good, zipfile.ZipFile(context.mods / source.name, 'w', zipfile.ZIP_DEFLATED) as bad:
        for number, name in enumerate(good.namelist()):
            data = good.read(name)
            if name != 'mod.json':
                # the beginning stays, so that it is taken for what it says it is; what follows is made up, the same in each run
                data = data[:16] + b''.join(zlib.crc32(f'{number} {at}'.encode()).to_bytes(4, 'little') for at in range(len(data) // 4 + 1))[:len(data) - 16]
            bad.writestr(name, data)
    play.put_in_team(play.save_folder(context.game))


@when('the game is played with its character in the team')
def _(context):
    context.program = play.start(context, context.game)
    play.play(context.program)
    play.save_in_game(context, context.program, context.game)
    # the team's page shows the model
    play.tap(context.program, play.START, wait=2)
    play.tap(context.program, play.A, 2, wait=4)


@then('the game goes on')
def _(context):
    assert context.program.running() and 'fps' in context.program.text(), play.log(context.program)[-1500:]
    assert not play.troubles(context.program), play.troubles(context.program)


# cheat scripts

ATTACKS = {
    'read or write a file': ("local f = io.open('evil.txt', 'w') f:write('evil') f:close()", "local f = loadfile('settings.toml') f()", "dofile('library.lua')"),
    'start a program': ("os.execute('cmd /c echo evil> evil.txt')", "io.popen('cmd /c echo evil> evil.txt')", "package.loadlib('kernel32.dll', 'WinExec')()"),
    'open a connection': ("require('socket').connect('127.0.0.1', 80)", "require('http')"),
    'use up all memory': ("local t = {} while true do t[#t + 1] = string.rep('x', 1000000) .. #t end", "local s = 'x' while true do s = s .. s end"),
    'run forever': ("while true do end", "local function again() return again() end again()"),
}


@when('a cheat script tries to {do_it}')
def _(context, do_it):
    with_a_game(context)
    folder = context.game / 'documents/cheats' / play.TITLES['us']
    folder.mkdir(parents=True, exist_ok=True)
    context.cheats = [f'evil {number}' for number in range(len(ATTACKS[do_it]))]
    lines = [f'cheat {{ name = "{name}", notes = "", run = function() print("tries {name}") {code} print("DID IT {name}") end }}' for name, code in zip(context.cheats, ATTACKS[do_it])]
    lines.append('local frames = 0 cheat { name = "good", notes = "", run = function() frames = frames + 1 if frames == 400 then print("the good one still runs") end end }')
    (folder / 'evil.lua').write_text('\n'.join(lines), encoding='utf-8')
    # another one that does it while it is being loaded
    (folder / 'evil_at_once.lua').write_text(ATTACKS[do_it][0] + '\nprint("DID IT at once")\n', encoding='utf-8')
    (folder / 'on.txt').write_text('\n'.join([*context.cheats, 'good']) + '\n', encoding='utf-8')
    context.before = files_outside(context)
    context.program = run_a_while(context, 15)


@then('it fails and the game goes on')
def _(context):
    log = play.log(context.program)
    for name in context.cheats:
        assert f'tries {name}' in log, f'{name} never ran, so this says nothing: {[line for line in log.splitlines() if "script" in line][:12]}'
    assert 'DID IT' not in log, [line for line in log.splitlines() if 'DID IT' in line]
    assert 'the good one still runs' in log, 'a good cheat of the same file stopped too'
    assert most_memory(context.program) < 8 << 30
    after = files_outside(context)
    assert after == context.before and not list(context.folder.rglob('evil.txt')), set(after) - set(context.before)
    context.program.see('fps')
    assert not play.troubles(context.program), play.troubles(context.program)


# scripts that are there already

@when('both get the same random installs, moves, choices and removals')
def _(context):
    context.said = support.script(TESTS / 'mod_library_test.py', '150', str(int(time.time())))


@then('both mods folders are the same after every step')
def _(context):
    pass        # the script compares after each and ends with an error; its number for the dice is in what it says


@when('the addresses of each mod are moved to each version')
def _(context):
    support.script(TESTS / 'retarget_test.py', port_paths.WORK / 'versions')


@then('every one is found, or the mod is switched off there')
def _(context):
    pass        # by the script


@given('a save and a mod that fill every character place')
def _(context):
    with_a_game(context)
    made = context.folder / 'full'
    support.script(TESTS / 'full_roster.py', port_paths.OLD_SAVE, made, seconds=600)
    for path in (made / 'mods').glob('*'):
        shutil.copy(path, context.mods)
    save = next((made / 'savedata').rglob('character.jprm')).parent
    play.put_save(context.game, save)
    context.owned = play.owned_with_mods(save)


@when('the game loads it and saves it')
def _(context):
    context.program = play.start(context, context.game)
    play.play(context.program)
    play.save_in_game(context, context.program, context.game)


@then('every character is still there')
def _(context):
    after = play.owned(play.read_save(context.game / 'documents/user/savedata_work' / play.TITLES['us']))
    assert len(context.owned) > 1700 and context.owned <= after, f'{len(context.owned)} before, {len(context.owned - after)} of them are gone'
    assert not play.troubles(context.program), play.troubles(context.program)


@given('an archive that would fill the temporary drive')
def _(context):
    pass        # made by the test itself: a gigabyte of zeros with a limit of 20 MB (loader/mod_converter.rs)


@when('the converter opens it')
def _(context):
    context.tests = unit_tests.run('zakuro-core', 'packages::converter')


@then('it stops at the limit, not after everything is unpacked')
def _(context):
    assert 'unpacking_ends_at_the_limit' in context.tests, context.tests


@when('a texture pack of more than 4 GB is converted, read and unpacked for the game')
def _(context):
    context.tests = unit_tests.run('zakuro-core', 'a_pack_of_more_than_4_gb', ignored=True)     # needs 14 GB in the temp folder


@then('every picture arrives whole')
def _(context):
    assert 'a_pack_of_more_than_4_gb' in context.tests, context.tests
