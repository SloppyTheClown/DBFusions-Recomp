"""Runs scripts/release/Add_To_Steam.sh with made-up Steam folders in a temporary home, and a made-up steam, flatpak and pgrep.
Nothing of a real Steam is read or changed. Runs on Linux only, from Windows with WSL:

    wsl python3 tests/test_add_to_steam_linux.py [the script]
"""
import os
import pty
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

SCRIPT = Path(sys.argv[1] if len(sys.argv) > 1 else Path(__file__).resolve().parents[1] / 'scripts/release/Add_To_Steam.sh').resolve()
CONFIG = '"InstallConfigStore"\n{\n\t"Software"\n\t{\n\t\t"Valve"\n\t\t{\n\t\t\t"Steam"\n\t\t\t{\n\t\t\t}\n\t\t}\n\t}\n}\n'
# another program's shortcut, which has to stay as it is
ENTRY = b'\x000\0\x02appid\0\x01\x02\x03\x84\x01appname\0Other\0\x01exe\0"/usr/bin/other"\0\x00tags\0\x08\x08'
OTHER = b'\0shortcuts\0' + ENTRY + b'\x08\x08'
FOLDERS = {'steam': '.local/share/Steam', 'flatpak': '.var/app/com.valvesoftware.Steam/.local/share/Steam'}


def program(path, text):
    path.write_text('#!/bin/bash\n' + text)
    path.chmod(0o755)


def run(kind, home):
    release, steam, programs = home / 'My Games/DragonBallFusions', home / FOLDERS[kind], home / 'bin'
    for folder in (release / 'tools/steam_art', steam / 'config', steam / 'userdata/0/config', programs,
                   *(steam / f'userdata/{user}/config' for user in (11, 22))):
        folder.mkdir(parents=True)
    (release / 'DragonBallFusions.exe').write_text('program')
    for name in ('capsule_600x900', 'header_920x430', 'hero', 'logo', 'icon'):
        (release / f'tools/steam_art/{name}.png').write_text(name)
    shutil.copyfile(SCRIPT, release / 'tools/Add_To_Steam.sh')
    config = steam / 'config/config.vdf'
    config.write_text(CONFIG)
    shortcuts = [steam / f'userdata/{user}/config/shortcuts.vdf' for user in (11, 22)]
    shortcuts[0].write_bytes(OTHER)

    running, calls = home / 'running', home / 'calls'
    program(programs / 'pgrep', f'[ -e "{running}" ]')
    # what the script starts Steam with: the program's name and its words are written down
    for name in ('steam', 'flatpak'):
        program(programs / name, f'echo "{name} $*" >> "{calls}"\ncase "$*" in *-shutdown) rm -f "{running}" ;; esac')
    environment = {'HOME': str(home), 'PATH': f'{programs}:{os.environ["PATH"]}', 'TERM': 'xterm'}

    def script(*words, answer=None):
        command = ['bash', str(release / 'tools/Add_To_Steam.sh'), *words]
        if answer is None:
            done = subprocess.run(command, env=environment, capture_output=True, text=True, stdin=subprocess.DEVNULL, start_new_session=True)
            return done.returncode, done.stdout + done.stderr
        process, terminal = pty.fork()   # the question is asked on /dev/tty
        if process == 0:
            os.execvpe(command[0], command, environment)
        os.write(terminal, answer.encode() + b'\n')
        text = b''
        try:
            while part := os.read(terminal, 4096):
                text += part
        except OSError:   # the end, on Linux
            pass
        return os.waitstatus_to_exitcode(os.waitpid(process, 0)[1]), text.decode()

    def entries():
        return [file.read_bytes().count(b'DragonBallFusions.exe') if file.is_file() else 0 for file in shortcuts]

    # Steam runs: nothing changes without a yes, with or without a terminal
    running.touch()
    for answer in (None, 'n'):
        code, text = script(answer=answer)
        assert code == 1 and 'Nothing was changed' in text and entries() == [0, 0] and running.exists(), text
    assert not calls.exists() and not (release / 'documents').exists()
    # with one it is closed and started again, each kind in its own way
    code, text = script(answer='y')
    start = {'steam': 'steam', 'flatpak': 'flatpak run com.valvesoftware.Steam'}[kind]
    assert code == 0 and entries() == [1, 1], text
    assert [line.strip() for line in calls.read_text().splitlines()] == [f'{start} -shutdown', start], calls.read_text()
    assert ENTRY in shortcuts[0].read_bytes()
    assert (release / 'documents').is_dir() and ('flatpak override' in text) == (kind == 'flatpak'), text
    # both accounts have the same id for it, so one entry
    assert config.read_text().count('proton_experimental') == 1 and config.read_text().count('{') == config.read_text().count('}')
    assert not (steam / 'userdata/0/config/shortcuts.vdf').exists()
    assert len(list((shortcuts[1].parent / 'grid').iterdir())) == 4

    # again: the same shortcuts, no second one. The folder made for new players isn't made for who already played
    before = [file.read_bytes() for file in shortcuts]
    (release / 'documents').rmdir()
    code, text = script()
    assert code == 0 and 'updated' in text and [file.read_bytes() for file in shortcuts] == before, text
    assert not (release / 'documents').exists()

    code, text = script('remove')
    assert code == 0 and shortcuts[0].read_bytes() == OTHER and entries() == [0, 0], text
    assert 'proton_experimental' not in config.read_text() and not list((shortcuts[1].parent / 'grid').iterdir())

    (release / 'DragonBallFusions.exe').unlink()
    code, text = script()
    assert code == 1 and 'Not found' in text, text


for kind in FOLDERS:
    with tempfile.TemporaryDirectory() as home:
        run(kind, Path(home).resolve())
print('OK, Steam and its Flatpak')
