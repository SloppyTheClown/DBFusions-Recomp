"""Checks the Linux program and packs it: DragonBallFusions-<VERSION>-Linux-x86_64.AppImage

    . scripts/test_env.sh; python scripts/linux/pack.py [--check]       after build.py; --check only looks at the programs

An AppImage is a small start program (the AppImage project's type2-runtime) with a SquashFS image of the files behind it (squashfs.py).
It goes to _Releases/public, beside the zip for Windows.
"""
import hashlib
import json
import os
import re
import struct
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1]))
import port_paths
import squashfs
from squashfs import File, Link

OUT = Path(port_paths.WORK) / 'linux'
RELEASE = OUT / 'port/target/x86_64-unknown-linux-gnu/release/dragon-ball-fusions'
LOADER = OUT / 't_loader/x86_64-unknown-linux-gnu/release/mod_loader'
VERSION = (port_paths.PORT / 'VERSION').read_text(encoding='utf-8').strip()
RUNTIME = OUT / 'appimage_runtime/runtime-x86_64'
RUNTIME_ADDRESS = 'https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64'
RUNTIME_SHA256 = '2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d'
DESKTOP = """[Desktop Entry]
Type=Application
Name=Dragon Ball Fusions Recompiled
Exec=DragonBallFusions
Icon=dragonballfusions
Terminal=false
Categories=Game;
"""
ALSA_NEWER_VERSION = 'ALSA_0.9.0rc4'     # as in build.py
GLIBC = (2, 31)     # as in ZIG_TARGET of build.py
# what every desktop has: glibc's own parts, ALSA and udev. The windows, Vulkan and OpenGL are looked for while it runs
SYSTEM = {'libc.so.6', 'libm.so.6', 'libpthread.so.0', 'libdl.so.2', 'librt.so.1', 'libutil.so.1', 'ld-linux-x86-64.so.2', 'libasound.so.2', 'libudev.so.1'}
DEVELOPER = b'Fusions developer build'   # MARK in loader/save_slots.rs, only in programs built without --public


def stop(message):
    raise SystemExit(f'error: {message}')


def needs(data, name):
    """The libraries an ELF program names and the versions of glibc's functions it asks for."""
    if data[:6] != b'\x7fELF\x02\x01' or struct.unpack_from('<H', data, 18)[0] != 62:    # 64 bit, little endian, EM_X86_64
        stop(f'{name} is no 64-bit Linux program')
    table, size, count = struct.unpack_from('<Q', data, 40)[0], *struct.unpack_from('<HH', data, 58)
    sections = [struct.unpack_from('<IIQQQQIIQQ', data, table + size * i) for i in range(count)]
    dynamic = next((s for s in sections if s[1] == 6), None) or stop(f'{name} has no dynamic section')     # SHT_DYNAMIC
    texts = sections[dynamic[6]][4]

    def text(at):
        return data[texts + at:data.index(b'\0', texts + at)].decode()
    libraries = set()
    for at in range(dynamic[4], dynamic[4] + dynamic[5], 16):
        tag, value = struct.unpack_from('<QQ', data, at)
        if tag == 1:        # DT_NEEDED
            libraries.add(text(value))
    versions = set()
    for section in sections:
        if section[1] != 0x6FFFFFFE:        # SHT_GNU_verneed
            continue
        at = section[4]
        while True:
            _, parts, _, first, following = struct.unpack_from('<HHIII', data, at)
            part = at + first
            for _ in range(parts):
                *_, word, after = struct.unpack_from('<IHHII', data, part)
                versions.add(text(word))
                part += after
            if not following:
                break
            at += following
    return libraries, versions


def checked(path, name):
    if not path.is_file():
        stop(f'{path} is missing, run scripts/linux/build.py')
    data = path.read_bytes()
    libraries, versions = needs(data, name)
    newest = max((tuple(map(int, v[6:].split('.'))) for v in versions if re.fullmatch(r'GLIBC_[\d.]+', v)), default=(0,))
    print(f'{name}: {len(data) >> 20} MB, glibc {".".join(map(str, newest))}, {" ".join(sorted(libraries))}')
    if libraries - SYSTEM:
        stop(f'{name} needs {libraries - SYSTEM}, which players may not have')
    if newest > GLIBC:
        stop(f'{name} needs a newer glibc than {GLIBC}')
    if ALSA_NEWER_VERSION not in versions:
        stop(f'{name} would get the old functions of ALSA and play no sound, see ALSA_NEWER in build.py')
    private = re.compile(rb'[\\/]users[\\/]|' + re.escape(os.environ.get('USERNAME', 'no user name')).encode(), re.IGNORECASE)
    if found := private.search(data):
        stop(f'{name} holds a path of this PC: {data[found.start() - 20:found.start() + 80]!r}')
    if DEVELOPER in data:
        stop(f'{name} is our own build, with the save slots')
    return data


game, loader = checked(RELEASE, 'the game'), checked(LOADER, 'the mod loader')
if not re.search(re.escape(VERSION).encode() + rb'(?![.]?[0-9])', game):
    stop(f'the program is not version {VERSION}')
if '--check' in sys.argv:
    raise SystemExit

files = {'usr/bin/DragonBallFusions': File(game, 0o755), 'usr/bin/DBFusions Mod Loader': File(loader, 0o755), 'AppRun': Link('usr/bin/DragonBallFusions'),
         'DragonBallFusions.desktop': File(DESKTOP.encode()), '.DirIcon': Link('dragonballfusions.png'),
         'dragonballfusions.png': File((Path(port_paths.PUBLIC_RELEASE) / 'tools/icon.png').read_bytes())}
# what the program looks for in release.rs, shared()
shared = 'usr/share/DragonBallFusions/'
files[shared + 'tools/Add_To_Steam.sh'] = File((port_paths.PORT / 'scripts/release/Add_To_Steam.sh').read_bytes().replace(b'\r\n', b'\n'), 0o755)
for path in ('tools/icon.png', '3ds/DBFusions_Updater.cia'):
    files[shared + path] = File((Path(port_paths.PUBLIC_RELEASE) / path).read_bytes())
notes = 'usr/share/doc/DragonBallFusions/'
readme = (HERE / 'readme.txt').read_text(encoding='utf-8').replace('@VERSION@', VERSION)
files[notes + 'readme.txt'] = File(readme.encode())
for path in (port_paths.PORT / 'LICENSE', port_paths.PORT / 'THIRD_PARTY.md', *sorted((port_paths.PORT / 'licenses').iterdir())):
    if path.is_file():
        # the Linux program has other Rust libraries than the Windows one
        files[f'{notes}licenses/{path.name}'] = File((HERE / path.name if path.name == 'rust-crates.txt' else path).read_bytes())
name = f'DragonBallFusions-{VERSION}-Linux-x86_64.AppImage'
# how RecompLauncher starts it: the same file with the Linux program. It reads it in the image's top folder
manifest = json.loads((port_paths.PORT / 'recomplauncher.json').read_text(encoding='utf-8'))
manifest['start']['program'] = [name]
manifest['system'] = {'linux': {'glibc': '.'.join(map(str, GLIBC)), 'graphics': {'vulkan': '1.3'}},
                      'notes': 'Without Vulkan 1.3 the game draws with OpenGL or the processor, which is slower.'}
files['recomplauncher.json'] = File(json.dumps(manifest, indent=2, ensure_ascii=False).encode())

runtime = RUNTIME.read_bytes() if RUNTIME.is_file() else stop(f'{RUNTIME} is missing, it is {RUNTIME_ADDRESS}')
if hashlib.sha256(runtime).hexdigest() != RUNTIME_SHA256 or runtime[8:11] != b'AI\x02':
    stop(f'{RUNTIME} is not the file it should be')
target = port_paths.WORKSPACE / '_Releases/public' / name
squashfs.write(target, runtime, files)
data = target.read_bytes()
if data[len(runtime):len(runtime) + 4] != b'hsqs':
    stop('the image is not right behind the start program')
print(f'{target}: {len(files)} files, {len(data) >> 20} MB\nsha256 {hashlib.sha256(data).hexdigest()}')
