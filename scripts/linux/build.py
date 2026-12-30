"""Builds the Linux program of the port on a Windows PC. Run it after the Windows port was built (it takes its C code from there).

    . scripts/test_env.sh; python scripts/linux/build.py [all | tools | code | check | loader | program]

Output: $RECOMP_WORK/linux/port/target/x86_64-unknown-linux-gnu/release/dragon-ball-fusions,
$RECOMP_WORK/linux/t_loader/x86_64-unknown-linux-gnu/release/mod_loader
Everything is made in $RECOMP_WORK/linux, the Windows build stays as it is. BUILD_JOBS = compilers at once (default 8).
Needs `rustup target add x86_64-unknown-linux-gnu`. Libraries of the player's system it starts with: libasound.so.2, libudev.so.1, glibc.
"""
import os
import re
import shutil
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import edits

HERE = Path(__file__).resolve().parent
RUST_TARGET = 'x86_64-unknown-linux-gnu'
ZIG_TARGET = 'x86_64-linux-gnu.2.31'     # glibc of Ubuntu 20.04; the Steam Deck's is newer
JOBS = int(os.environ.get('BUILD_JOBS', 8))
BELOW_NORMAL = 0x4000 if os.name == 'nt' else 0     # BELOW_NORMAL_PRIORITY_CLASS, children inherit it
# as in 3dsrecomp's src/compile.rs: FLAGS and UNIX_FLAGS
C_FLAGS = ['-O2', '-ffp-contract=off', '-fno-math-errno', '-w', '-fPIC', '-fvisibility=hidden', '-fdeclspec']     # -fdeclspec: see windows_calls.c
# crate that declares the functions: (its file, name of the library, the name the player's system has it by)
STAND_INS = {'alsa-sys': ('src/generated.rs', 'asound', 'libasound.so.2'), 'libudev-sys': ('src/lib.rs', 'udev', 'libudev.so.1')}
# ALSA has these functions twice under one name (readelf --dyn-syms: name@ALSA_0.9 and name@@ALSA_0.9.0rc4), the old ones take other arguments. A program that
# names no version gets the old ones: no sound on the Steam Deck, "The requested stream type is not supported by the device" (2026-12-29).
ALSA_NEWER, ALSA_NEWER_VERSION = HERE / 'alsa_newer_functions.txt', 'ALSA_0.9.0rc4'


def setting(name):
    value = os.environ.get(name)
    if not value:
        sys.exit(f'build.py: {name} is not set, source scripts/test_env.sh first')
    return value


WORK = Path(setting('RECOMP_WORK'))
ZIG = setting('ZIG')
WINDOWS_PORT, OUT = WORK / 'port', WORK / 'linux'
PORT, ZAKURO, LIBRARIES, WRAPPER = OUT / 'port', OUT / 'zakuro', OUT / 'lib', OUT / 'tools' / 'zig_linux.exe'


def run(command, **options):
    code = subprocess.run([str(part) for part in command], creationflags=BELOW_NORMAL, **options).returncode
    if code:
        sys.exit(f'build.py: {Path(str(command[0])).name} stopped with {code}')


def crate_folder(name):
    """Where Cargo unpacked the version of a crate the port is locked to."""
    lock = (WINDOWS_PORT / 'Cargo.lock').read_text(encoding='utf-8')
    version = re.search(rf'name = "{name}"\nversion = "([^"]+)"', lock)
    home = Path(os.environ.get('CARGO_HOME', Path.home() / '.cargo'))
    found = version and next((home / 'registry/src').glob(f'*/{name}-{version[1]}'), None)
    return found or sys.exit(f'build.py: crate {name} is not in the Cargo cache')


def tools():
    """The compiler wrapper, and stand-ins for the two system libraries: only the names, to link with."""
    WRAPPER.parent.mkdir(parents=True, exist_ok=True)
    LIBRARIES.mkdir(parents=True, exist_ok=True)
    run(['rustc', '-O', HERE / 'zig_linux.rs', '-o', WRAPPER], cwd=OUT)
    shutil.copyfile(WRAPPER, WRAPPER.with_name('zig_ar.exe'))
    for crate, (source, name, soname) in STAND_INS.items():
        text = (crate_folder(crate) / source).read_text(encoding='utf-8')
        names = sorted(set(re.findall(r'^    pub fn (\w+)\s*\(', text, re.M)))
        if not names:
            sys.exit(f'build.py: no functions found in {crate}')
        stub = LIBRARIES / f'{name}.c'
        stub.write_text(''.join(f'void {function}(void) {{}}\n' for function in names), encoding='utf-8')
        versions = []
        if name == 'asound':
            newer = sorted(set(ALSA_NEWER.read_text(encoding='utf-8').split()) & set(names))
            script = LIBRARIES / 'asound.map'
            script.write_text(f'{ALSA_NEWER_VERSION} {{ global: {"; ".join(newer)}; }};\n', encoding='utf-8')
            versions = [f'-Wl,--version-script={script.as_posix()}']
        run([ZIG, 'cc', '-target', ZIG_TARGET, '-shared', '-w', '-fno-builtin', f'-Wl,-soname,{soname}', *versions, '-o', LIBRARIES / f'lib{name}.so', stub])
        print(f'{soname}: {len(names)} names')


def copy_changed(source, target, wanted, edit=lambda inside, data: data):
    """Copies the files that differ, so that Cargo and the compiler find little to do again. Returns the changed ones."""
    changed = []
    for file in source.rglob('*'):
        inside = file.relative_to(source)
        if not wanted(inside) or not file.is_file():
            continue
        new, data = target / inside, edit(inside, file.read_bytes())
        if not new.exists() or new.read_bytes() != data:
            new.parent.mkdir(parents=True, exist_ok=True)
            new.write_bytes(data)
            changed.append(inside)
    return changed


def sources():
    """Our own copies of the Windows port project and Zakuro."""
    copy_changed(WORK / 'zakuro', ZAKURO, lambda file: file.parts[0] not in ('target', '.git', '.github') and file not in edits.ADDED, edits.edit)
    for place, ours in edits.ADDED.items():
        if not (ZAKURO / place).exists() or (ZAKURO / place).read_bytes() != ours.read_bytes():
            shutil.copyfile(ours, ZAKURO / place)
    copy_changed(WINDOWS_PORT / 'src', PORT / 'src', lambda file: True)
    for name in ('build.rs', 'Cargo.lock'):
        shutil.copyfile(WINDOWS_PORT / name, PORT / name)
    manifest = (WINDOWS_PORT / 'Cargo.toml').read_text(encoding='utf-8')
    old = f'{WORK.as_posix()}/zakuro/'
    if old not in manifest:
        sys.exit('build.py: the port project names Zakuro in another way than expected')
    (PORT / 'Cargo.toml').write_text(manifest.replace(old, f'{ZAKURO.as_posix()}/'), encoding='utf-8')


def code():
    """The recompiled game and the mods, the same C as in the Windows program."""
    windows, target = WINDOWS_PORT / 'code', PORT / 'code'
    changed = copy_changed(windows, target, lambda file: file.suffix in ('.c', '.h'))
    # the files the Windows build compiled are those that have an object there
    files = sorted(file.relative_to(windows).with_suffix('') for file in windows.rglob('*.o'))
    everything = any(file.suffix == '.h' for file in changed)
    copy_changed(HERE, target, lambda file: file.name == 'windows_calls.c')
    files.append(Path('windows_calls'))
    todo = []
    for file in files:
        text, made = target / f'{file}.c', target / f'{file}.o'
        if everything or not made.exists() or made.stat().st_mtime < text.stat().st_mtime:
            made.unlink(missing_ok=True)    # so that a stopped run goes on where it was
            todo.append((text, made))

    def compile_one(item):
        text, made = item
        # written under another name first: a stopped compiler must not leave half an object
        half = made.with_suffix('.half.o')
        done = subprocess.run([ZIG, 'cc', '-target', ZIG_TARGET, *C_FLAGS, '-I', str(target), '-c', str(text), '-o', str(half)],
                              creationflags=BELOW_NORMAL, capture_output=True, text=True)
        if done.returncode == 0:
            half.replace(made)
        return text.name, done.returncode, done.stderr
    failed = 0
    with ThreadPoolExecutor(JOBS) as pool:
        for number, (name, status, said) in enumerate(pool.map(compile_one, todo), 1):
            if status:
                failed += 1
                print(f'{name}: {said[:600]}')
            if number % 10 == 0 or number == len(todo):
                print(f'[{number}/{len(todo)}]', flush=True)
    if failed:
        sys.exit(f'build.py: {failed} files did not compile')
    library, names = target / 'librecomp.a', target / 'objects.rsp'
    names.write_text(''.join(f'"{(target / file).as_posix()}.o"\n' for file in files), encoding='utf-8')
    library.unlink(missing_ok=True)     # ar only adds to an old one
    run([ZIG, 'ar', 'rcs', library, f'@{names}'])
    print(f'{library}: {len(files)} objects, {library.stat().st_size >> 20} MB')


def cargo(arguments, folder):
    upper, under = RUST_TARGET.upper().replace('-', '_'), RUST_TARGET.replace('-', '_')
    # no paths of this PC in the program; this replaces the flags in $RECOMP_WORK/.cargo/config.toml, which are for Windows
    home = Path(os.environ.get('CARGO_HOME', Path.home() / '.cargo'))
    remap = [f'--remap-path-prefix={path}={name}' for folder, name in ((home, 'cargo'), (WORK, 'port')) for path in (folder.as_posix(), str(folder))]
    environment = {**os.environ, 'ZIG_LINUX_TARGET': ZIG_TARGET, 'ZIG_LINUX_LIBRARIES': LIBRARIES.as_posix(), 'CARGO_BUILD_JOBS': str(JOBS), f'CARGO_TARGET_{upper}_LINKER': str(WRAPPER),
                   # \x1f between the flags, a folder can have a space in its name
                   'CARGO_ENCODED_RUSTFLAGS': '\x1f'.join([*remap, '-Cstrip=symbols']), f'CC_{under}': str(WRAPPER),
                   f'AR_{under}': str(WRAPPER.with_name('zig_ar.exe'))}
    environment.pop('CC', None)
    environment.pop('FUSIONS_DEVELOPER', None)      # players' build, as update_release.sh --public
    # what pkg-config would say on Linux: `links` of the crate = what to link with
    settings = []
    for links, name in (('alsa', 'asound'), ('libudev', 'udev')):
        for key, value in (('lib', name), ('search', LIBRARIES.as_posix())):
            settings += ['--config', f'target.{RUST_TARGET}.{links}.rustc-link-{key}=["{value}"]']
    run(['cargo', *arguments, '--offline', '--release', '--target', RUST_TARGET, *settings], cwd=folder, env=environment)


def loader():
    cargo(['build', '-p', 'zakuro', '--bin', 'mod_loader', '--target-dir', OUT / 't_loader'], ZAKURO)
    print(OUT / 't_loader' / RUST_TARGET / 'release/mod_loader')


def program():
    cargo(['build'], PORT)
    print(PORT / 'target' / RUST_TARGET / 'release/dragon-ball-fusions')


if __name__ == '__main__':
    step = sys.argv[1] if len(sys.argv) == 2 else 'all'
    if step not in ('all', 'tools', 'code', 'check', 'loader', 'program'):
        sys.exit(__doc__)
    if step in ('all', 'tools'):
        tools()
    if step in ('all', 'code'):
        code()
    if step not in ('tools', 'code'):
        sources()
    if step == 'check':
        cargo(['check'], PORT)
    if step in ('all', 'loader'):
        loader()
    if step in ('all', 'program'):
        program()
