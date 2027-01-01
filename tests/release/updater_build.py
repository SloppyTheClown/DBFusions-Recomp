"""The game's program once more, from the same sources, which also takes updates signed with a key of ours for tests. The real key is only at its owner's,
so the finished release can only be tested with updates it must refuse. Needs the finished port in <RECOMP_WORK>/port, about 5 minutes the first time.

    python -X utf8 tests/release/updater_build.py        makes it and says where it is
"""
import functools
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

PORT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(PORT), str(PORT / 'scripts/release')]
import port_paths  # noqa: E402
import sign  # noqa: E402

PLACE = port_paths.WORK / 'release_tests/build'
KEY = PLACE / 'test_key'
HIDDEN = getattr(subprocess, 'CREATE_NO_WINDOW', 0)
BELOW_NORMAL = 0x4000 if os.name == 'nt' else 0
WORKERS = max(1, min(24, (os.cpu_count() or 1) - 8))


def run(*command, folder=PORT, **more):
    done = subprocess.run([str(part) for part in command], cwd=folder, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, creationflags=HIDDEN | BELOW_NORMAL, **more)
    if done.returncode:
        raise RuntimeError(f'{Path(str(command[0])).name} ended with {done.returncode}:\n{done.stdout.decode("utf-8", "replace")[-2500:]}')


def signature(version, data):
    """The .sig file for an update, with the key for tests."""
    text = PLACE / f'message_{os.getpid()}'
    text.write_bytes(sign.message(version, data))
    run(sign.ssh_keygen(), '-Y', 'sign', '-f', KEY, '-n', sign.PURPOSE, text)
    made = text.with_name(text.name + '.sig')
    try:
        return made.read_text()
    finally:
        made.unlink()
        text.unlink()


def sources():
    """A copy of its own of all the program is made of, somebody may be building in the usual one. Gives its folder."""
    zakuro = PLACE / 'zakuro'
    PLACE.mkdir(parents=True, exist_ok=True)
    if not KEY.is_file():
        run(sign.ssh_keygen(), '-q', '-t', 'ed25519', '-N', '', '-C', 'only for tests', '-f', KEY)
    keys = zakuro / 'crates/zakuro/src/update_keys.txt'
    before = keys.read_text(encoding='utf-8') if keys.is_file() else None
    run(Path(sys.base_prefix) / 'python.exe', '-X', 'utf8', PORT / 'runtime/fix_zakuro.py', port_paths.WORKSPACE / 'References/zakuro', zakuro, PORT / 'cheats/lua')
    keys.write_text((PORT / 'runtime/update_keys.txt').read_text(encoding='utf-8') + KEY.with_suffix('.pub').read_text(), encoding='utf-8', newline='\n')
    if keys.read_text(encoding='utf-8') == before:
        os.utime(keys, (0, 0))      # fix_zakuro.py wrote it and we wrote it back: nothing new to build
    return zakuro


@functools.cache        # once for all scenarios of a run
def program():
    """Makes it, or only what changed. Gives the .exe."""
    port, zakuro, finished = PLACE / 'port', sources(), port_paths.WORK / 'port'
    (port / 'code').mkdir(parents=True, exist_ok=True)
    shutil.copyfile(port_paths.WORK / 'zakuro/crates/zakuro/dbfusions.res', zakuro / 'crates/zakuro/dbfusions.res')
    usual, ours = f'{port_paths.WORK.as_posix()}/zakuro/', f'{zakuro.as_posix()}/'
    for file in [Path('Cargo.toml'), Path('build.rs'), Path('Cargo.lock'), *(path.relative_to(finished) for path in (finished / 'src').rglob('*') if path.is_file())]:
        data = re.sub(re.escape(usual).encode(), ours.encode(), (finished / file).read_bytes(), flags=re.I) if len(file.parts) == 1 else (finished / file).read_bytes()
        target = port / file
        if file.name == 'Cargo.lock' and target.is_file():
            continue        # it may have a library the finished port was not built with yet
        if not target.is_file() or target.read_bytes() != data:
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(data)
    code, made = finished / 'code/librecomp.a', port / 'code/librecomp.a'      # 1 GB, never changed in place
    if not made.is_file() or not os.path.samefile(code, made):
        made.unlink(missing_ok=True)
        os.link(code, made)
    environment = {name: value for name, value in os.environ.items() if name not in ('CC', 'FUSIONS_DEVELOPER', 'PYTHONPATH')}
    run('cargo', 'build', '-j', WORKERS, '--release', '--target-dir', PLACE / 'target', folder=port, env=environment)
    return PLACE / 'target/release/dragon-ball-fusions.exe'


if __name__ == '__main__':
    print(program())
