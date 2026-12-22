"""Checks that the Mods window (loader/mod_library.rs) and modkit/modpack.py do the same to a mods folder: the same random
installs, moves, switches, choices and removals on two copies, compared after each: was it done, mods.json, the zips, the
order, the conflicts.

Usage: python tests/mod_library_test.py [steps] [seed]     about 20 seconds for 150 steps
Needs the example mod_library_tool (cargo build --release -p zakuro-core --example mod_library_tool --target-dir
<RECOMP_WORK>/t_zakuro_port in the Zakuro copy). Works in a temporary folder.
"""
import contextlib
import io
import json
import random
import re
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from port_paths import WORK as BUILDS  # noqa: E402
import modpack  # noqa: E402

TOOL = BUILDS / 't_zakuro_port/release/examples/mod_library_tool.exe'
PARTS = ['hair_001a', 'hair_002a']
MODS = [f'{number}{number:07}-0000-4000-8000-000000000000' for number in range(1, 6)]


def make_package(folder, number, version, content, **hair):
    """Two of the mods have the same name; all have things in common with others."""
    path = folder / f'{number}-{version}-{content}{len(hair)}.zip'
    items = [{'type': 'file', 'key': 'file', 'path': f'ui/{"Ab"[number % 2]}.bin', 'file': 'files/file', 'place': 'replace'},
             {'type': 'part', 'key': 'hair', 'kind': 'hair', 'file': 'files/part', 'place': 'new', 'replace': PARTS[number % 2], **hair},
             {'type': 'part', 'key': 'own', 'kind': 'hair', 'file': 'files/part', 'place': 'new'}]
    made = {'format': 1, 'id': MODS[number - 1], 'name': ['Süper: Mod!', 'Süper: Mod!', 'Three', '???', 'a--b'][number - 1],
            'version': version, 'game': '2.2.0', 'items': items}
    with zipfile.ZipFile(path, 'w') as archive:
        archive.writestr('mod.json', json.dumps(made))
        archive.writestr('files/file', content)
        archive.writestr('files/part', b'BCH\0' + bytes(0x100))
    return path


def by_window(data, *arguments):
    done = subprocess.run([str(TOOL), str(data), *map(str, arguments)], capture_output=True, text=True, encoding='utf-8', timeout=30)
    shown = [line.split(' ', 2) for line in done.stdout.splitlines() if re.match(r'(on|off) \S+\.zip ', line)]
    conflicts = re.findall(r'^conflict: (.*) wins over (.*)$', done.stdout, re.M)
    return done.returncode == 0, shown, sorted(conflicts), done.stdout + done.stderr


def by_script(*arguments):
    out = io.StringIO()
    with mock.patch.object(sys, 'argv', ['modpack.py', *map(str, arguments)]), contextlib.redirect_stdout(out):
        try:
            modpack.main()
            return True, out.getvalue()
        except (modpack.PackError, OSError) as error:
            return False, f'{out.getvalue()}{error}'


def state(data):
    """The zips and mods.json, without what is only the default."""
    order = data / 'mods/mods.json'
    entries = json.loads(order.read_text(encoding='utf-8'))['mods'] if order.is_file() else []
    return sorted(path.name for path in (data / 'mods').iterdir()), [(entry['id'], entry['enabled'], entry.get('place') or {}) for entry in entries]


def script_list(data):
    library = modpack.Library(data)
    shown = [['on' if entry['enabled'] else 'off', library.packages[entry['id']].path.name, library.packages[entry['id']].title]
             for entry in library.entries if entry['id'] in library.packages]
    _, text = by_script('list', data)
    return shown, sorted((winner, loser) for loser, winner in re.findall(r'^conflict: .* is in (.*) and (.*), \2 wins$', text, re.M))


def main():
    steps, seed = (int(text) for text in (sys.argv[1:] + ['150', '1'][len(sys.argv) - 1:]))
    choose = random.Random(seed)
    if not TOOL.is_file():
        raise SystemExit(f'error: {TOOL} is not there, see the top of this file')
    done_count = refused_count = 0
    with tempfile.TemporaryDirectory() as folder:
        folder = Path(folder)
        zips = [make_package(folder, number, version, content)
                for number in range(1, 6) for version, content in (('1.0.0', 'x'), ('1.0.0', 'y'), ('1.9.0', 'x'), ('1.10.0', 'x'))]
        bad = [make_package(folder, 1, '2.0.0', 'x', replace='hair_01_c0_m_c_0'), make_package(folder, 1, '2.0.0', 'y', name='face_001a'),
               make_package(folder, 1, '2.0.0', 'z', em='files/part')]
        damaged = folder / 'damaged.zip'
        damaged.write_bytes(zips[0].read_bytes()[:200])
        window, script = folder / 'window', folder / 'script'
        for data in (window, script):
            (data / 'mods').mkdir(parents=True)
        for step in range(steps):
            what = choose.choices(['install', 'older', 'enable', 'disable', 'up', 'down', 'new', 'replace', 'remove'], [6, 2, 2, 2, 4, 4, 1, 3, 1])[0]
            if what in ('install', 'older'):
                zip_file = choose.choice([*zips, *bad, damaged])
                mine, theirs = [zip_file], ['install', script, zip_file, *(['--older'] if what == 'older' else [])]
            else:
                mod, key = choose.choice(MODS), choose.choice(['hair', 'hair', 'own'])
                mine = [mod, key] if what in ('new', 'replace') else [mod]
                theirs = {'up': ['move', script, mod, 'up'], 'down': ['move', script, mod, 'down'],
                          'new': ['place', script, mod, key, 'new'], 'replace': ['place', script, mod, key, 'replace']}.get(what, [what, script, mod])
            was_done, shown, conflicts, said = by_window(window, what, *mine)
            script_done, script_said = by_script(*theirs)
            if was_done:
                done_count += 1
            else:
                refused_count += 1
                _, shown, conflicts, _ = by_window(window, 'list')
            for name, one, other in (('done', was_done, script_done), ('files and order', state(window), state(script)),
                                     ('list and conflicts', (shown, conflicts), script_list(script))):
                if one != other:
                    raise SystemExit(f'FAIL step {step}, {what} {mine}: {name}\n window: {one}\n script: {other}\n{said}\n{script_said}')
    print(f'ok   {done_count} changes and {refused_count} refusals are the same in both')


main()
