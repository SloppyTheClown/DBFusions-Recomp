"""Builds the updater for the 3DS: python -X utf8 build.py [--loopback] [--version <a.b.c>]

--loopback: for tests in an emulator, listens on 127.0.0.1 only, so the PC's firewall has nothing to ask.
--version: by default the one in the file VERSION. It becomes the title version, by which the PC sees that its .cia is newer.
Needs, by default in <parent>/Tools/toolchains (environment variables for other places):
  ARM_GCC_BIN   bin folder of an arm-none-eabi gcc
  LIBCTRU_TAR   source archive of libctru 2.7.1 (github.com/devkitPro/libctru)
  MAKEROM       makerom 0.19.0 (github.com/3DSGuy/Project_CTR)
  BANNERTOOL    bannertool 1.2.3 (github.com/carstene1ns/3ds-bannertool)
  UPDATER_BUILD work folder on a local disk, <RECOMP_WORK>/3ds_updater; local_settings.txt can have it too
devkitPro is not needed: shim/ holds the little that libctru takes from its C library.
"""
import argparse
import concurrent.futures
import os
import shutil
import struct
import subprocess
import sys
import tarfile
import wave
from pathlib import Path

HERE = Path(__file__).resolve().parent
PORT = HERE.parent
sys.path.insert(0, str(PORT))
import port_paths  # noqa: E402

TOOLS = PORT.parent / 'Tools/toolchains'
HIDDEN = getattr(subprocess, 'CREATE_NO_WINDOW', 0)
WORKERS = max(1, min(24, (os.cpu_count() or 1) - 8))


def setting(name, default):
    path = Path(os.environ.get(name) or default)
    if not path.exists():
        sys.exit(f'build: {name} is not there: {path}')
    return path


GCC = setting('ARM_GCC_BIN', TOOLS / 'arm-gnu-toolchain/bin')
LIBCTRU_TAR = setting('LIBCTRU_TAR', TOOLS / 'libctru-2.7.1/src.tar.gz')
MAKEROM = setting('MAKEROM', TOOLS / 'makerom-0.19.0/makerom.exe')
BANNERTOOL = setting('BANNERTOOL', TOOLS / 'bannertool-1.2.3/bannertool-1.2.3-windows/bannertool.exe')
WORK = port_paths.setting('UPDATER_BUILD', port_paths.WORK / '3ds_updater')

ARCH = ['-march=armv6k', '-mtune=mpcore', '-mfloat-abi=hard', '-mfpu=vfpv2', '-mtp=soft']   # as libctru's Makefile
FLAGS = [*ARCH, '-O2', '-g', '-mword-relocations', '-ffunction-sections', '-fdata-sections', '-D__3DS__']
# what the program needs of libctru, folders and single files
LIBRARY = ['allocator/*.cpp', 'allocator/mappable.c', 'gfx.c', 'srv.c', 'svc.s', 'os.c', 'os-versionbin.c', 'env.c', 'errf.c', 'thread.c', 'synchronization.c', 'path_buf.c',
           'gpu/gx.c', 'gpu/gxqueue.c', 'services/ac.c', 'services/am.c', 'services/apt.c', 'services/cfgu.c', 'services/fs.c', 'services/gspgpu.c',
           'services/gsplcd.c', 'services/hid.c', 'services/irrst.c', 'services/ps.c', 'services/ptmsysm.c', 'services/ptmu.c', 'services/srvpm.c',
           'services/soc/*.c', 'system/allocateHeaps.c', 'system/ctru_exit.c', 'system/ctru_init.c', 'system/initArgv.c', 'system/readtp.s',
           'system/stack_adjust.s', 'util/rbtree/*.c', 'util/utf/*.c']


def run(*command):
    done = subprocess.run([str(part) for part in command], capture_output=True, text=True, errors='replace', creationflags=HIDDEN)
    if done.returncode:
        sys.exit(f'build: {Path(str(command[0])).name} failed\n{done.stdout}{done.stderr}'[:6000])
    return done.stdout + done.stderr


def unpack_library():
    root = WORK / 'libctru'
    if not (root / 'ready').exists():
        shutil.rmtree(root, ignore_errors=True)
        with tarfile.open(LIBCTRU_TAR) as archive:
            archive.extractall(root, filter='data')
        source = next(root.glob('*/libctru'))
        source.rename(root / 'libctru')
        # its locks are numbers in devkitPro's C library but pointers in this one: give them types of their own
        header = root / 'libctru/include/3ds/synchronization.h'
        words = header.read_text('utf-8')
        for old, new in (('typedef _LOCK_T LightLock;', 'typedef s32 LightLock;'),
                         ('typedef _LOCK_RECURSIVE_T RecursiveLock;', 'typedef struct { LightLock lock; u32 thread_tag, counter; } RecursiveLock;')):
            if words.count(old) != 1:
                sys.exit(f'build: another libctru than expected, not found once: {old}')
            words = words.replace(old, new)
        header.write_text(words, 'utf-8')
        (root / 'ready').write_text('')
    return root / 'libctru'


def compile_all(jobs):
    """[(source, object, flags)], those whose object is older than any source or header"""
    def one(job):
        source, target, flags = job
        compiler = 'arm-none-eabi-g++' if source.suffix == '.cpp' else 'arm-none-eabi-gcc'
        language = ['-x', 'assembler-with-cpp'] if source.suffix in ('.s', '.S') else []
        target.parent.mkdir(parents=True, exist_ok=True)
        if source.suffix == '.cpp':
            flags = [*flags, '-fno-rtti', '-fno-exceptions', '-std=gnu++11']
        return subprocess.run([str(part) for part in (GCC / compiler, *flags, *language, '-c', source, '-o', target)],
                              capture_output=True, text=True, errors='replace', creationflags=HIDDEN)
    with concurrent.futures.ThreadPoolExecutor(WORKERS) as pool:
        results = list(pool.map(one, jobs))
    words = ''.join(done.stderr for done in results)
    if any(done.returncode for done in results):
        sys.exit('build: compiling failed\n' + words[:6000])
    if words:
        print(words[:4000])


def silence(path):
    with wave.open(str(path), 'wb') as sound:
        sound.setnchannels(1)
        sound.setsampwidth(2)
        sound.setframerate(22050)
        sound.writeframes(bytes(2 * 2205))


def pictures(out):
    from PIL import Image, ImageDraw, ImageFont
    ball = Image.open(PORT / 'runtime/icon/dbfusions.png').convert('RGBA')
    icon = Image.new('RGBA', (48, 48), (16, 20, 31, 255))
    icon.alpha_composite(ball.resize((44, 44), Image.LANCZOS), (2, 2))
    icon.convert('RGB').save(out / 'icon.png')
    banner = Image.new('RGBA', (256, 128), (16, 20, 31, 255))
    banner.alpha_composite(ball.resize((84, 84), Image.LANCZOS), (10, 22))
    draw = ImageDraw.Draw(banner)
    font = lambda size: ImageFont.truetype('C:/Windows/Fonts/DejaVuSans-Bold.ttf' if os.name == 'nt' else 'DejaVuSans-Bold.ttf', size)
    draw.text((104, 38), 'DBFusions', font=font(24), fill=(242, 244, 248))
    draw.text((104, 68), 'Updater', font=font(24), fill=(255, 154, 31))
    banner.save(out / 'banner.png')


def set_title_version(cia, version):
    """writes the title version into the built file and reads it back. makerom 0.19.0 leaves the middle number 0 whatever it is
    told (-ver, -minor, RemasterVersion), so it is written here: into the title metadata, at 0x9C behind its signature of 0x140
    bytes, and into the ticket, at 0xA6 behind the same (3dbrew, Title metadata and Ticket). The signatures are makerom's own
    and no console takes them without custom firmware anyway"""
    data = bytearray(cia.read_bytes())
    align = lambda value: value + 63 & ~63
    header, _, _, certs, ticket_size = struct.unpack_from('<IHHII', data, 0)
    ticket = align(align(header) + certs)
    places = (ticket + 0x140 + 0xA6, align(ticket + ticket_size) + 0x140 + 0x9C)
    old = [struct.unpack_from('>H', data, at)[0] for at in places]
    # what makerom writes has the other two numbers right, anything else there means these are not the places
    if any(number != version & ~0x3F0 for number in old):
        sys.exit(f'build: {cia} holds the versions {old}, not the expected {version & ~0x3F0}')
    for at in places:
        struct.pack_into('>H', data, at, version)
    cia.write_bytes(data)
    if any(struct.unpack_from('>H', cia.read_bytes(), at)[0] != version for at in places):
        sys.exit(f'build: {cia} did not take the title version')


def main():
    options = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    options.add_argument('--loopback', action='store_true')
    options.add_argument('--version', default=(HERE / 'VERSION').read_text('utf-8').strip())
    options = options.parse_args()
    numbers = options.version.split('.')
    # the title version has 6, 6 and 4 bits for them
    if len(numbers) != 3 or not all(n.isdigit() and int(n) < limit for n, limit in zip(numbers, (64, 64, 16))):
        sys.exit(f'build: a version is a.b.c with a and b below 64 and c below 16, not {options.version}')
    major, minor, micro = map(int, numbers)
    out = WORK / ('loopback' if options.loopback else 'app')
    out.mkdir(parents=True, exist_ok=True)
    library = unpack_library()
    include = [f'-I{HERE / "shim"}', f'-I{library / "include"}', f'-I{library / "source"}']

    archive = WORK / 'libctru.a'
    shims = [path for path in (HERE / 'shim').rglob('*') if path.is_file()]
    if not archive.exists() or archive.stat().st_mtime < max(path.stat().st_mtime for path in [*shims, Path(__file__)]):
        sources = [path for pattern in LIBRARY for path in sorted((library / 'source').glob(pattern))]
        objects = [WORK / 'libctru_o' / (path.relative_to(library / 'source').as_posix().replace('/', '_') + '.o') for path in sources]
        compile_all([(source, target, [*FLAGS, *include]) for source, target in zip(sources, objects)])
        archive.unlink(missing_ok=True)
        run(GCC / 'arm-none-eabi-ar', 'rcs', archive, *objects)

    sources = [*sorted((HERE / 'source').glob('*.c')), HERE / 'shim/shim.c', HERE / 'shim/crt0.S']
    own = [f'-DAPP_VERSION="{options.version}"', *(['-DLOOPBACK'] if options.loopback else [])]
    # the objects don't know which version and switches they were compiled with, so the program's own are made again every time
    objects = [out / (path.name + '.o') for path in sources]
    warnings = ['-Wall', '-Wno-unused-parameter']
    compile_all([(source, target, [*FLAGS, *include, *own, *warnings]) for source, target in zip(sources, objects)])
    elf = out / 'updater.elf'
    run(GCC / 'arm-none-eabi-g++', *ARCH, '-nostartfiles', f'-T{HERE / "shim/app.ld"}', '-Wl,--gc-sections', '-Wl,-z,max-page-size=0x1000',
        f'-Wl,-Map={out / "updater.map"}', *objects, archive, '-lm', '-o', elf)
    print(run(GCC / 'arm-none-eabi-size', elf).strip())

    pictures(out)
    silence(out / 'silence.wav')
    run(BANNERTOOL, 'makebanner', '-i', out / 'banner.png', '-a', out / 'silence.wav', '-o', out / 'banner.bin')
    run(BANNERTOOL, 'makesmdh', '-s', 'DBFusions Updater', '-l', 'Installs builds of the port and starts the game', '-p', 'SloppyTheClown',
        '-i', out / 'icon.png', '-o', out / 'icon.bin')
    cia = out / 'DBFusions_Updater.cia'
    cia.unlink(missing_ok=True)
    run(MAKEROM, '-f', 'cia', '-o', cia, '-elf', elf, '-rsf', HERE / 'app.rsf', '-icon', out / 'icon.bin', '-banner', out / 'banner.bin',
        '-exefslogo', '-target', 't', '-major', major, '-micro', micro)
    set_title_version(cia, major << 10 | minor << 4 | micro)
    print(f'{cia}: {cia.stat().st_size} bytes')


main()
