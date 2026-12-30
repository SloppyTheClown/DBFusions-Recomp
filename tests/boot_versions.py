"""Starts the one program with each of the game's six versions, loads a save, and says what it did.

Usage: python boot_versions.py <folder> [--exe <program>] [--seconds 60] [--mods <mods folder>] [version ...]

<folder>  has eu\\ and jp\\, each with game.3ds and that region's update beside it; the American pair is <RECOMP_WORK>/play/game.
          Each version gets its data folder there, data_<version>, made new every time.
The windows open on the last screen without the focus, muted; three run at a time. Buttons are pressed by window messages
(window_test.ps1). Pictures and logs: <RECOMP_WORK>/one_<version>_*.png, .log.
A 2.2.0 save works in every region; for a 1.0.0 the version numbers in it are changed (Notes, save-layout).
"""
import argparse
import os
import re
import shutil
import struct
import subprocess
import sys
import zlib
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import port_paths

TITLES = {'us': '00040000001AA900', 'eu': '00040000001AAA00', 'jp': '0004000000196D00'}
VERSIONS = ('2.2.0', 'eu-2.2.0', 'jp-2.2.0', '1.0.0', 'eu-1.0.0', 'jp-1.0.0')
# where the windows go: the third screen; FUSIONS_TEST_WINDOW=x,y when the screens are set up differently (off screen nothing is painted)
LEFT, TOP = map(int, os.environ.get('FUSIONS_TEST_WINDOW', '-1900,40').split(','))
STEP = 550   # three windows of 816 pixels lie within 1920
OLD_NUMBERS = {'character': 10003, 'game': 10003, 'network': 10001, 'system': 10002}     # of the saves of US and JP 1.0.0 ...
OLD_NUMBERS_EU = {**OLD_NUMBERS, 'game': 10004, 'network': 10003}                          # ... and of EU 1.0.0
VERSION_AT = 0x24   # the file offset of the version number; the last 4 bytes are the crc32 of the rest

parser = argparse.ArgumentParser()
parser.add_argument('folder', type=Path)
parser.add_argument('--exe', default=str(port_paths.WORK / 'port/target/release/dragon-ball-fusions.exe'))
parser.add_argument('--seconds', type=int, default=60)
parser.add_argument('--mods', type=Path)
parser.add_argument('versions', nargs='*')
options = parser.parse_args()


def boot(item):
    place, version = item
    region = version[:2] if '-' in version else 'us'
    data = options.folder / f'data_{version}'
    if data.exists():
        shutil.rmtree(data)
    save = data / 'user/savedata' / TITLES[region]
    shutil.copytree(port_paths.ASSETS / 'saves/past_tutorial/00040000001AA900', save)
    shutil.copyfile(port_paths.ASSETS / 'saves/past_tutorial/00040000001AA900.format', f'{save}.format')
    if version.endswith('1.0.0'):
        for name, number in (OLD_NUMBERS_EU if region == 'eu' else OLD_NUMBERS).items():
            for file in save.rglob(f'{name}.jprm'):
                content = bytearray(file.read_bytes())
                struct.pack_into('<I', content, VERSION_AT, number)
                struct.pack_into('<I', content, len(content) - 4, zlib.crc32(content[:-4]))
                file.write_bytes(content)
    # settings of its own, the player's are in the real APPDATA
    settings = data / 'appdata/zakuro/settings.toml'
    settings.parent.mkdir(parents=True)
    name = {'us': 'American', 'eu': 'European', 'jp': 'Japanese'}[region]
    # nothing listens there: a test doesn't show up at the players' relay
    settings.write_text('relay_address = "ws://127.0.0.1:9"\n' + (f'without_update = ["{name}"]\n' if version.endswith('1.0.0') else ''))
    if options.mods:
        shutil.copytree(options.mods, data / 'mods')
    rom = next((port_paths.WORK / 'play/game').glob('*.3ds')) if region == 'us' else options.folder / region / 'game.3ds'
    if version.endswith('1.0.0'):   # an update beside the ROM would be used, so the base game gets a folder with only a link to the ROM
        alone = options.folder / 'base' / region / 'game.3ds'
        alone.parent.mkdir(parents=True, exist_ok=True)
        if not alone.exists():
            os.link(rom, alone)
        rom = alone
    tag = f'one_{version}'
    # A every second and a half: through the title, "continue" and the loading into the field
    taps = ','.join(['x', 'wait:1200'] * int(options.seconds / 1.55))
    done = subprocess.run(['powershell', '-ExecutionPolicy', 'Bypass', '-File', str(Path(__file__).with_name('window_test.ps1')),
                           '-exe', options.exe, '-data', str(data), '-tag', tag, '-rom', str(rom),
                           '-steps', f'{taps},shot:end,wait:3000,shot:later'],
                          capture_output=True, text=True, errors='replace', creationflags=0x08000000 if os.name == 'nt' else 0,
                          env={**os.environ, 'APPDATA': str(data / 'appdata'), 'FUSIONS_TEST_WINDOW': f'{LEFT + place * STEP},{TOP}'})
    log = (port_paths.WORK / f'{tag}.log').read_text('utf-8', 'replace') + (port_paths.WORK / f'{tag}_out.log').read_text('utf-8', 'replace')
    if (data / 'zakuro.log').exists():
        log += (data / 'zakuro.log').read_text('utf-8', 'replace')
    troubles = [line[:180] for line in dict.fromkeys(log.splitlines()) if re.search(r'panicked|ERROR|abort|mismatch|not one of', line)]
    ours = [line[:180] for line in dict.fromkeys(log.splitlines()) if re.search(r'recompiled|own code|version', line)][:4]
    if ('the update to' in log) == version.endswith('1.0.0'):
        troubles.insert(0, 'WRONG VERSION: the update was ' + ('used' if version.endswith('1.0.0') else 'not used'))
    if 'recompiled code linked in' not in log:
        troubles.insert(0, 'NOT OUR CODE: ran in the interpreter')
    return version, done.returncode, done.stdout.strip()[:300], ours, troubles[:6]


chosen = options.versions or VERSIONS
failed = False
with ThreadPoolExecutor(3) as pool:
    for version, code, said, ours, troubles in pool.map(boot, ((i % 3, v) for i, v in enumerate(chosen))):
        print(f'== {version}: exit {code}; {said}')
        for line in [*ours, *troubles]:
            print('   ', line)
        failed |= bool(code or troubles)
sys.exit(failed)
