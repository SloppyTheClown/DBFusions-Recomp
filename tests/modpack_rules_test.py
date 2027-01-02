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

    # parts, looks and rows: packages written by hand, as another tool could make them
    def package(name, *items):
        with zipfile.ZipFile(work / name, 'w') as archive:
            archive.writestr('mod.json', json.dumps({'format': 1, 'id': 'parts-test', 'name': 'Parts', 'version': '1.0.0', 'game': '2.2.0',
                                                     'items': list(items)}))
            archive.writestr('a.jmdl', b'model')
            archive.writestr('me.avt', bytes(552))
            archive.writestr('tex1_8x8_0123456789ABCDEF_5.png', b'picture')
        return work / name
    part = {'key': 'hair', 'type': 'part', 'kind': 'hair', 'file': 'a.jmdl', 'name': 'hair_424a'}
    either = {**part, 'replace': 'hair_001a'}
    look = {'key': 'look', 'type': 'look', 'character': '025a', 'parts': {'hair': '@hair', 'item': 'none'}}
    person = {'key': 'person', 'type': 'character', 'like': '0x250', 'name': 'Somebody'}
    fused = {'key': 'fused', 'type': 'ex_fusion', 'result': '@person', 'first': '0x250', 'second': 608, 'skill': 1, 'rank': 'S', 'energy': {'red': 3}}
    two = {'stops': [{'at': 0, 'color': '#FF2BC6'}, {'at': 50, 'color': '#20F0FF'}]}
    form = {'key': 'form', 'type': 'transformation', 'name': 'Form', 'aura': '#FFFFFF', 'characters': [{'character': 0}]}
    move = {'key': 'move', 'type': 'move', 'like': '0x353b3033', 'name': 'Move', 'characters': [{'character': 0}]}
    mixed = {'key': 'mixed', 'type': 'move_fusion', 'result': '@move', 'first': '0x353b3033', 'second': '0x9d52f93f'}
    pair = {'key': 'pair', 'type': 'battle_fusion', 'result': '@person', 'first': '0x241', 'second': '0x100', 'moves': [[1, 2, 3]]}
    row = {'key': 'row', 'type': 'rows', 'table': 'x', 'rows': [{'id': 5, 'fields': [{'at': 8, 'type': 'u16', 'value': 1}]}]}
    for name, says, items in (
            ('a look with a part that is not in the package', '"parts" is', [look]),
            ('a part of no known kind', '"kind" is', [{**part, 'kind': 'tail'}]),
            ('a hair with the name of a body', 'not the name of a hair', [{**part, 'name': 'body_23_l0_f_a_0'}]),
            ('a part that replaces nothing named', 'nothing to "replace"', [{**part, 'place': 'replace'}]),
            ('clothing in the creation screen', 'only hair and faces', [{'key': 'b', 'type': 'part', 'kind': 'body', 'file': 'a.jmdl', 'creation': {}}]),
            ('a model that is missing', 'is not in the package', [{**part, 'file': 'b.jmdl'}]),
            ('a row field over the id', 'a field is', [{**row, 'rows': [{'id': 5, 'fields': [{'at': 0, 'type': 'u16', 'value': 1}]}]}]),
            ('a key that is there twice', 'twice', [part, part]),
            ('a character like one and in place of one', 'either "like" or', [{**person, 'replace': '0x250'}]),
            ('recruiting after three missions', 'at most 2', [{'key': 'p', 'type': 'character', 'like': '0x250', 'name': 'P', 'recruit': {
                'after': [{'type': 'story_event', 'value': '0x51F11710'}] * 3}}]),
            ('recruiting after something else', 'at most 2', [{'key': 'p', 'type': 'character', 'like': '0x250', 'name': 'P', 'recruit': {
                'after': [{'type': 'allies_over', 'value': 3}]}}]),
            ('no chance to recruit', '1 to 100', [{'key': 'p', 'type': 'character', 'like': '0x250', 'name': 'P', 'recruit': {'chance': 0}}]),
            ('a reward for nothing', '"reward" is', [{'key': 'p', 'type': 'character', 'like': '0x250', 'name': 'P', 'reward': '0x51F11710'}]),
            ('a fight beside nobody', '"appears" is', [{'key': 'p', 'type': 'character', 'like': '0x250', 'name': 'P', 'appears': {}}]),
            ('a new character without a name', 'needs a "name"', [{'key': 'p', 'type': 'character', 'like': '0x250'}]),
            ('a character like one of the package', 'id of a character of the game', [person, {**person, 'key': 'q', 'like': '@person'}]),
            ('a changed character that is listed or not', '"listed" is', [{'key': 'p', 'type': 'character', 'replace': '0x250', 'listed': False}]),
            ('a character that changes nothing', 'changes nothing', [{'key': 'p', 'type': 'character', 'replace': '0x250'}]),
            ('a look in the wrong size', 'is not a look', [{**person, 'look': {'file': 'a.jmdl'}}]),
            ('an avatar in the wrong size', 'is not an avatar', [{'key': 'a', 'type': 'avatar', 'name': 'Me', 'file': 'a.jmdl'}]),
            ('a feature the port does not have', '"feature" is', [{'key': 'f', 'type': 'feature', 'feature': 'flying'}]),
            ('an icon that is missing', 'is not in the package', [{**person, 'icon': 'b.jtex'}]),
            ('a fusion of a character that is not in the package', '"result", "first"', [fused]),
            ('a fusion with an unknown rank', '"rank" is', [person, {**fused, 'rank': 'SS'}]),
            ('a fusion with an unknown energy', '"energy" is', [person, {**fused, 'energy': {'pink': 3}}]),
            ('a fusion with seven conditions', '1 to 6', [person, {**fused, 'conditions': [{'type': 'first_level', 'value': 1}] * 7}]),
            ('a move like nothing', 'either "like" or "replace"', [{key: value for key, value in move.items() if key != 'like'}]),
            ('a move that is new and a replacement', 'either "like" or "replace"', [{**move, 'replace': '0x353b3033'}]),
            ('a new move nobody has', '"characters" is', [{**move, 'characters': []}]),
            ('a move from a fusion with needs', 'has no "needs"', [{**move, 'learned': 'fusion', 'needs': [{'type': 'allies_over', 'value': 9}]}]),
            ('a move taught to nobody', '"characters" is', [{**move, 'learned': 'slot', 'characters': []}]),
            ('a pair with a move that is not in the package', '"first", "second"', [mixed]),
            ('a pair with a character', '"first", "second"', [move, person, {**mixed, 'second': '@person'}]),
            ('a pair without a result', 'missing or unknown', [move, {key: value for key, value in mixed.items() if key != 'result'}]),
            ('a move that costs too much', '"energy" is', [{**move, 'energy': 11}]),
            ('a move with a field that is its number', 'before 0xAC', [{**move, 'fields': [{'at': 0xA0, 'type': 'u32', 'value': 1}]}]),
            ('sounds without a scene', '"sounds_of" is', [{**move, 'sounds_of': 'spc_as_0380'}]),
            ('a scene that is not there', 'is not in the package', [{**move, 'scene': 'files/no.jarc'}]),
            ('a transformation nobody has', '"characters" is', [{**form, 'characters': []}]),
            ('a transformation with a colour by name', 'the colours are', [{**form, 'aura': 'white'}]),
            ('a transformation with a face for hair', '"hair" is', [{**form, 'hair': 'face_001a'}]),
            ('a transformation with painted Super Saiyan hair', 'its own colours', [{**form, 'hair': 'super_saiyan', 'eyes': '#00FF00'}]),
            ('a transformation with a long label', '"label" is', [{**form, 'label': 'Potential'}]),
            ('a transformation with too many turns', '"turns" is', [{**form, 'turns': 100}]),
            ('a gradient of one colour', '"stops" of a gradient', [{**form, 'gradient': {'stops': [{'at': 0, 'color': '#FFFFFF'}]}}]),
            ('a gradient with two colours in one place', 'at the same place', [{**form, 'gradient': {'stops': [{'at': 5, 'color': '#FFFFFF'}] * 2}}]),
            ('a gradient that is too fast', '"seconds" is', [{**form, 'gradient': {**two, 'seconds': 0}}]),
            ('a gradient with something else', '"gradient" has', [{**form, 'gradient': {**two, 'speed': 1}}]),
            ('a form without a body', 'without a body', [{**form, 'part_changes': {'body': {'*': 'none'}}}]),
            ('a form with a cape slot', '"part_changes" is', [{**form, 'part_changes': {'cape': {'*': 'none'}}}]),
            ('a form that paints the moon', '"colors" is', [{**form, 'colors': {'moon': '#FFFFFF'}}]),
            ('an in-battle fusion with two moves', '"moves" is', [person, {**pair, 'moves': [[1, 2]]}]),
            ('an in-battle fusion without moves', '"moves" is', [person, {**pair, 'moves': []}]),
            ('an in-battle fusion of nobody', '"result", "first"', [pair]),
            ('a fusion with an unknown condition', 'a condition is', [person, {**fused, 'conditions': [{'type': 'moon', 'value': 1}]}])):
        refused(name, 'check', package('bad.zip', *items), says=says)
    works('an avatar, a texture and a feature', 'check', package('extras.zip', {'key': 'a', 'type': 'avatar', 'name': 'Me', 'file': 'me.avt'},
          {'key': 't', 'type': 'texture', 'file': 'tex1_8x8_0123456789ABCDEF_5.png'}, {'key': 'f', 'type': 'feature', 'feature': 'character_search'}))
    works('a transformation and an in-battle fusion', 'check', package('battle.zip', person, pair, {
        **form, 'hair': 'vhair_039a', 'hair_color': '#FF2BC6', 'eyes': '#20F0FF', 'rainbow': True,
        'characters': [{'character': '@person', 'level': 20}]}))
    works('a transformation with everything new', 'check', package('new_form.zip', {
        **form, 'turns': 0, 'gradient': {**two, 'seconds': 1.5, 'spread': 9, 'aura': False, 'body': 0}, 'colors': {'skin': '#FFCC00'}, 'aura_effect': '0x4CF5D69',
        'part_changes': {'head': {'*': 'none'}, 'hair': {'vhair_001a': 'vhair_003a'}}, 'characters': [{'character': 0, 'parts': {'hair': 'vhair_002a'}}]}))
    works('a move that two others make, and a pair that makes nothing', 'check', package('mixed.zip',
          {key: value for key, value in move.items() if key != 'characters'} | {'learned': 'fusion', 'chance': 5}, mixed, {**mixed, 'key': 'no', 'first': 5, 'result': 'none'}))
    works('a part, a look and a row', 'check', package('good.zip', either, look, row))
    text = works('a character and its fusion', 'check', package('people.zip', person, {**person, 'key': 'other'}, fused,
                                                                 {'key': 'change', 'type': 'character', 'replace': 592, 'icon': 'a.jmdl'}))
    verdict('they are told about', '0x250 and 0x260 become @person' in text and 'changes to 0x250' in text, text)
    people = work / 'people'
    people.mkdir()
    works('a character without a number yet', 'install', people, work / 'people.zip', says='numbered at the next start')
    (people / 'slots.json').write_text(json.dumps({'format': 1, 'parts': [], 'characters': [
        {'mod': 'parts-test', 'key': 'person', 'name': 'Parts', 'id': '0x4600'}], 'fusions': [
        {'mod': 'parts-test', 'key': 'fused', 'name': 'Parts', 'hero': False}]}), encoding='utf-8')
    works('its Character List number', 'list', people, says='person: character 0x4600, No. 1026')
    same_pair = package('pair.zip', {**fused, 'result': '0x4040', 'first': '0x260', 'second': '0x250'})
    with zipfile.ZipFile(same_pair) as archive:
        instructions = json.loads(archive.read('mod.json')) | {'id': 'pair-test', 'name': 'Pair'}
    with zipfile.ZipFile(same_pair, 'w') as archive:
        archive.writestr('mod.json', json.dumps(instructions))
    works('two mods with a fusion of the same two', 'install', people, same_pair, says='conflict: the EX fusion of 0x250 and 0x260')
    again = work / 'people_project'
    works('a project from a package with characters', 'new', again, '--from', work / 'people.zip')
    works('it can be packed', 'pack', again, work / 'people_out')
    parts = work / 'parts'
    parts.mkdir()
    works('install a mod with a part', 'install', parts, work / 'good.zip')
    works('its part in place of the game\'s', 'place', parts, 'Parts', 'hair', 'replace')
    saved = json.loads((parts / 'mods/mods.json').read_text(encoding='utf-8'))['mods'][0]
    verdict('the choice is kept in mods.json', saved.get('place') == {'hair': 'replace'}, saved)
    refused('place for a part that is not there', 'place', parts, 'Parts', 'tail', 'new', says='tail')
    works('install a part that can only be new', 'install', parts, package('only.zip', part), says='')
    refused('it can\'t replace', 'place', parts, 'Parts', 'hair', 'replace', says='replace')

    shutil.rmtree(work)
    print(f'{len(failures)} failed' if failures else 'all passed')
    raise SystemExit(bool(failures))


if __name__ == '__main__':
    main()
