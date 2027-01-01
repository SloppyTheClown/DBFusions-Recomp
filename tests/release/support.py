"""What several steps need: programs without a window of their own, the files under test."""
import json
import os
import re
import shutil
import struct
import subprocess
import sys
import zipfile
from pathlib import Path

import port_paths

NO_WINDOW = 0x08000000
VERSION_IN_NAME = re.compile(r'DragonBallFusions-(.+?)-(?:windows-x64\.zip|Linux-x86_64\.AppImage)$')


def own_setting(name):
    value = str(port_paths.setting(name, ''))
    assert value != '.', f'{name} is not set in local_settings.txt'
    return Path(value)


def run(*command, seconds=300, folder=None, **more):
    """Runs a program to its end. Gives (exit code, everything it said)."""
    done = subprocess.run([str(part) for part in command], cwd=folder, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                          timeout=seconds, creationflags=NO_WINDOW, **more)
    return done.returncode, done.stdout.decode('utf-8', 'replace')


def script(path, *arguments, seconds=300):
    """Runs one of the port's Python tests with the Python this environment was made from, which has the packages those need."""
    python = Path(sys.base_prefix) / 'python.exe'
    environment = {name: value for name, value in os.environ.items() if name != 'PYTHONPATH'}
    code, text = run(python, '-X', 'utf8', path, *arguments, seconds=seconds, folder=port_paths.PORT, env=environment)
    assert code == 0, f'{Path(path).name} ended with {code}:\n{text[-2500:]}'
    return text


def file_under_test(ending):
    for file in map(Path, json.loads(os.environ['FUSIONS_FILES'])):
        if file.name.endswith(ending):
            return file
    raise AssertionError(f'no {ending} was given to this run')


def version_of(file):
    match = VERSION_IN_NAME.fullmatch(file.name)
    assert match, f'{file.name} is not named as a release'
    return match[1]


def unpack_zip(file, folder):
    with zipfile.ZipFile(file) as archive:
        archive.extractall(folder)
        return sorted(name for name in archive.namelist() if not name.endswith('/'))


def seven_zip():
    program = shutil.which('7z') or next((path for drive in 'CDEF' if (path := Path(f'{drive}:/Program Files/7-Zip/7z.exe')).is_file()), None)
    assert program, '7-Zip is needed to look into an AppImage'
    return program


def unpack_appimage(file, folder):
    """An AppImage is a small program with a squashfs image behind it. Gives the names in it, links with " -> target"."""
    data = file.read_bytes()
    assert data[:4] == b'\x7fELF' and data[8:11] == b'AI\x02', f'{file.name} is no AppImage'
    start = struct.unpack_from('<Q', data, 40)[0] + struct.unpack_from('<H', data, 58)[0] * struct.unpack_from('<H', data, 60)[0]     # behind the section table
    assert data[start:start + 4] == b'hsqs', 'the image is not right behind the start program'
    image = folder.with_suffix('.squashfs')
    image.write_bytes(data[start:])
    code, text = run(seven_zip(), 'l', '-slt', image)
    assert code == 0, text[-1500:]
    names, links = [], []
    for block in text.split('\n----------', 1)[1].replace('\r', '').split('\n\n'):
        about = dict(line.split(' = ', 1) for line in block.splitlines() if ' = ' in line)
        if about.get('Mode', '').startswith('-'):
            names.append(about['Path'].replace('\\', '/'))
        elif about.get('Mode', '').startswith('l'):
            links.append(about['Path'])
    for link in links:      # their content is the target; as real links Windows may refuse them
        names.append(f'{link} -> {run(seven_zip(), "e", "-so", image, link)[1]}')
    code, text = run(seven_zip(), 'x', '-y', f'-o{folder}', image, *(f'-x!{link}' for link in links))
    assert code == 0, text[-1500:]
    image.unlink()
    return sorted(names)
