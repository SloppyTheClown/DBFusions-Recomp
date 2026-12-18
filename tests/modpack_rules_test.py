"""Checks modkit/modpack.py's rules on ids, versions, order and downloads with made-up mods. No game run, a few seconds.

Usage: python tests/modpack_rules_test.py
"""
import json
import shutil
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

TOOL = Path(__file__).resolve().parents[1] / 'modkit/modpack.py'
FACES = ('chara/face/face_126a.jtex', 'chara/face/face_272a.jtex')      # one is in DOF.cpk, one in DOF_patch.cpk
failures = []


def run(*arguments):
    done = subprocess.run([sys.executable, '-X', 'utf8', str(TOOL), *map(str, arguments)], capture_output=True, text=True, encoding='utf-8')
    return done.returncode, done.stdout + done.stderr


def verdict(name, good, text=''):
    print(f'{"ok  " if good else "FAIL"} {name}' + ('' if good else f'\n{text}'))
    if not good:
        failures.append(name)


def works(name, *arguments, says=''):
    code, text = run(*arguments)
    verdict(name, code == 0 and says in text and 'Traceback' not in text, text)
    return text


def refused(name, *arguments, says):
    code, text = run(*arguments)
    verdict(name, code != 0 and says in text and text.startswith('error: '), text)


def main():
    work = Path(tempfile.mkdtemp(prefix='modpack_rules_'))

    def put(path, content=b'data'):
        (work / path).parent.mkdir(parents=True, exist_ok=True)
        (work / path).write_bytes(content)

    def identity(project):
        return json.loads((work / project / 'project.json').read_text(encoding='utf-8'))

    # downloads
    put(f'one/DOF/{FACES[0].upper()}', b'one')
    put('one/DOF/chara/stray.bin')
    put(f'two/v1/DOF/{FACES[0]}', b'two 1')
    put(f'two/v2/dof_patch/{FACES[1]}', b'two 2')
    put('loose/face_272a.jtex', b'loose')
    put('nothing/readme.txt')
    works('a download with DOF paths', 'convert', work / 'one', work / 'p_one', '--name', 'One', says='stray.bin: not a file of the game')
    verdict('a path gets the game\'s capitals', identity('p_one')['items'][0]['path'] == FACES[0])
    refused('several versions in a download are listed', 'convert', work / 'two', work / 'p_two', '--name', 'Two', says='--variant "two'.replace('two', 'v1'))
    verdict('a refused download leaves no project', not (work / 'p_two').exists())
    works('one of them is taken', 'convert', work / 'two', work / 'p_two', '--name', 'Two', '--variant', 'v1')
    works('a file known by its name', 'convert', work / 'loose', work / 'p_loose', '--name', 'Loose', says=FACES[1])
    refused('a download without game files', 'convert', work / 'nothing', work / 'p_nothing', '--name', 'No', says='nothing in the download')
    with zipfile.ZipFile(work / 'evil.zip', 'w') as archive:
        archive.writestr('../../evil.txt', 'x')
        archive.writestr(f'DOF/{FACES[0]}', 'x')
    run('convert', work / 'evil.zip', work / 'p_evil', '--name', 'Evil')
    verdict('a zip can\'t write outside', not any(folder.joinpath('evil.txt').exists() for folder in (work, work.parent, work.parent.parent)))

    # ids and versions
    out = work / 'out'
    first = identity('p_one')['id']
    works('pack', 'pack', work / 'p_one', out)
    works('pack the same again', 'pack', work / 'p_one', out)
    (work / 'p_one/files' / FACES[0]).write_bytes(b'one, changed')
    refused('other content under the same version', 'pack', work / 'p_one', out, says='raise "version"')
    put(f'one/DOF/{FACES[0].upper()}', b'one, newer')
    refused('a new download needs a higher version', 'convert', work / 'one', work / 'p_one', says='higher --version')
    works('a new download into the project', 'convert', work / 'one', work / 'p_one', '--version', '1.10.0')
    works('pack the new version', 'pack', work / 'p_one', out)
    verdict('the id stays', identity('p_one')['id'] == first)
    works('a project from a package', 'new', work / 'p_again', '--from', out / 'One-1.0.0.zip', '--version', '1.2.0', says=first)
    verdict('it has the mod\'s id', identity('p_again')['id'] == first)
    works('pack it', 'pack', work / 'p_again', out)
    works('pack another mod', 'pack', work / 'p_two', out)

    # a data folder
    data = work / 'data'
    data.mkdir()
    works('install', 'install', data, out / 'One-1.2.0.zip', says='installed One 1.2.0')
    works('1.10.0 is newer than 1.2.0', 'install', data, out / 'One-1.10.0.zip', says='updated from One 1.2.0 to One 1.10.0')
    verdict('the old file is gone', [path.name for path in (data / 'mods').glob('*.zip')] == ['One-1.10.0.zip'])
    refused('an older version', 'install', data, out / 'One-1.0.0.zip', says='this is older')
    works('a conflict is shown, the lower wins', 'install', data, out / 'Two-1.0.0.zip', says='Two 1.0.0 wins')
    works('move', 'move', data, 'two', 'up', says='One 1.10.0 wins')
    text = works('disable', 'disable', data, first[:8], says='off One')
    verdict('a mod that is off has no conflict', 'conflict' not in text, text)
    works('an update keeps place and state', 'install', data, out / 'One-1.0.0.zip', '--older', says='  2 off One 1.0.0')
    refused('an unknown mod', 'remove', data, 'nobody', says='no mod is called')
    works('remove', 'remove', data, 'One', says='removed One')
    verdict('only the other is left', [path.name for path in (data / 'mods').glob('*.zip')] == ['Two-1.0.0.zip'])
    refused('a wrong command', 'sort', data, says='invalid choice')
    refused('not a package', 'check', work / 'evil.zip', says='no mod.json')

    shutil.rmtree(work)
    print(f'{len(failures)} failed' if failures else 'all passed')
    raise SystemExit(bool(failures))


if __name__ == '__main__':
    main()
