"""Mod packages for the Dragon Ball Fusions port: one zip per mod, read by the game as it is. No CPK is repacked.

Make a package (a "project" is a folder of yours with project.json and the mod's files):
  python modkit/modpack.py new <project> --name <name> [--author <who made the mod>] [--source <page>] [--credits <text>]
                                        [--description <text>] [--packed-by <you>] [--version 1.0.0]
                                        [--from <earlier package.zip>]     go on with that mod's id
  python modkit/modpack.py convert <download: zip, rar, 7z or folder> <project> [--variant <folder in it>] [--allow-new]
                                        [same options as new]              a project from a mod as it is on the web;
                                        into an existing project: its files are replaced, its id stays, --version must be higher
      for a character made of new parts (loose models and a 288-byte look):
                                        --part <part name>=<file>  for each part, the name the mod's page or look gives it, as in
                                                                   --part "hair_424a=Kulilin hat.jmdl"; a face's _em and _mm come along
                                        --look <character's look>=<file>   as in --look 074a=Cellin.bin
                                        --tables <root.jarc, or a zip with one>   where the mod's parts have their rows, such as the
                                                                   Model Parts Expansion; without it they get the usual ones
  python modkit/modpack.py pack <project> <folder for the zip>
  python modkit/modpack.py check <package.zip>

Use packages (<data> is the port's data folder, the one given with --data; normally Documents/DbFusions):
  python modkit/modpack.py install <data> <package.zip> [--older]           also updates; --older allows going back
  python modkit/modpack.py remove <data> <mod>                              <mod>: its name, or the start of its id
  python modkit/modpack.py enable|disable <data> <mod>
  python modkit/modpack.py move <data> <mod> up|down|top|bottom             a mod further down wins
  python modkit/modpack.py place <data> <mod> <part's key> new|replace      for a part that can replace one of the game's
  python modkit/modpack.py list <data>                                      order, versions, conflicts, the numbers of new things

A mod's id is made once, with its project, and stays the same in every version: that is how an update is known.
Keep the project folder, or start again from your last package with --from. The format: docs/mod-packages.md.
Packages hold other people's work or game data: never commit one.
"""
import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import uuid
import zipfile
from pathlib import Path, PurePosixPath

sys.path.insert(0, str(Path(__file__).resolve().parent))
import jarc_pack  # noqa: E402
import part_id  # noqa: E402
from cpk import Cpk  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from port_paths import ROMS  # noqa: E402

# the CPKs the game reads: the cartridge's and the update's (read only)
GAME_CPKS = [ROMS / 'extracted/1.0.0/romfs/DOF.cpk', ROMS / 'extracted/2.2.0/romfs/DOF_patch.cpk']
CPK_FOLDERS = ('DOF', 'DOF_patch')      # how mods on the web name the folder that stands for a CPK
FORMAT = 1                              # same as in loader/packages.rs
GAME = '2.2.0'
TEXTS = ('name', 'author', 'packed_by', 'source', 'credits', 'description')
MAX_FILE = 256 << 20                    # same as MAX_FILE in loader/packages.rs
MAX_DOWNLOAD = 64 << 30                 # unpacked size of a download: more is no mod. The largest seen, a 4K texture pack, has 4 GB
TAR = Path(os.environ.get('SystemRoot', 'C:/Windows')) / 'System32' / 'tar.exe'     # bsdtar: opens zip, rar and 7z
SLOTS = 'slots.json'                    # in the data folder: the numbers the game gave to new parts, characters and fusions (loader/parts.rs)
PART_KINDS = ('body', 'leg', 'head', 'hair', 'face')
LOOK_PARTS = (*PART_KINDS, 'exfp', 'item')      # the order of a look's part ids, at LOOK_PARTS_AT
LOOK_SIZE, LOOK_PARTS_AT = 0x120, 0xF8
PART_ROW = 0x1C                         # a row of part_*.bin: the id, then these "fields"
# the fields most of the game's rows have, as usual_fields in parts.rs
USUAL_FIELDS = {kind: '0000000000010000' + '00' * 12 + last for kind, last in (('body', '06000000'), ('leg', 'ffffffff'))} \
    | dict.fromkeys(('head', 'hair', 'face'), '00000000' + '00' + '01' * 10 + '00' * 5 + 'ffffffff')
FACE_FILES = {'file': '', 'em': '_em', 'mm': '_mm'}     # a face's textures: item field, how the file name ends
BASE_TABLE, BASE_ROW = 'chara/param/base_param.bin', 0x54      # the characters
CHARACTER_TEXTS = ('name', 'full_name', 'description')
RANKS = ('C', 'B', 'A', 'S', 'G')
ENERGIES = ('red', 'blue', 'purple', 'yellow', 'green')
MOST_CONDITIONS = 6
# of an EX fusion, as ConditionKind in loader/characters.rs
CONDITIONS = ('first_level', 'second_level', 'story_event', 'sub_event', 'defeated', 'first_fused_with', 'second_fused_with',
              'first_knows', 'second_knows', 'allies_over', 'title', 'history_seen', 'has_ally')
IGNORED = {'thumbs.db', 'desktop.ini', '.ds_store'}


class PackError(Exception):
    pass


# ---- the format --------------------------------------------------------------------------------------------------------

def version_of(text):
    if not isinstance(text, str) or not re.fullmatch(r'\d{1,9}\.\d{1,9}\.\d{1,9}', text):
        raise PackError(f'version {text!r}: must be three whole numbers with dots, like 1.0.0')
    return tuple(int(part) for part in text.split('.'))


def game_path(path):
    """The rule of is_game_path in packages.rs."""
    parts = path.split('/')
    return bool(re.fullmatch(r'[!-~]+', path)) and not re.search(r'[\\:*?"<>|]', path) \
        and all(part not in ('', '.', '..') for part in parts)


def item_files(item):
    """{field: name in the zip}; the look of a character is the field look.file"""
    files = {field: item[field] for field in ('file', 'em', 'mm', 'icon', 'scene') if field in item}
    if item.get('type') == 'character' and isinstance(item.get('look'), dict) and 'file' in item['look']:
        files['look.file'] = item['look']['file']
    return files


def is_part(name, kinds=LOOK_PARTS):
    """Is it the name of a part, as part_id in parts.rs takes it."""
    try:
        return name.split('_')[0] in kinds and part_id.name(part_id.number(name)) is not None
    except (ValueError, IndexError):
        return False


def is_id(value, keys):
    """What resolve in parts.rs takes."""
    return isinstance(value, str) and (value[1:] in keys if value.startswith('@') else
                                       bool(re.fullmatch('0x[0-9A-Fa-f]{1,8}', value)) or is_part(value, part_id.KINDS[1:]))


class Keys(set):
    """The keys "@" can name: the package's own, and "<id>/<key>" of the mods it needs, where nobody knows the keys here."""
    def __init__(self, own, needed, moves=()):
        """moves: the keys of its moves, which only other moves can name"""
        super().__init__(own)
        self.needed = needed
        self.moves = moves

    def __contains__(self, key):
        mod, slash, other = key.partition('/')
        return super().__contains__(key) or bool(slash and other) and mod in self.needed


def is_number(value, keys):
    """What whole in parts.rs takes for a u32."""
    return type(value) is int and -(1 << 31) <= value < 1 << 32 or is_id(value, keys)


def character_number(character):
    """The Character List number of a new character from its id: the game's fillers count in tens, those of the raised
    limit in sixteens from 0x5200, then from 0x5208 (loader/character_limit.rs)."""
    number = int(character, 16)
    return int(character[2:]) // 10 + 566 if number < 0x5200 else (2070 if number & 8 else 1078) + (number - 0x5200) // 16


# what an item has: {type: (needed fields, others)}
ITEMS = {'file': ({'path', 'file', 'place'}, set()),
         'part': ({'kind', 'file'}, {'em', 'mm', 'name', 'fields', 'place', 'replace', 'creation'}),
         'look': ({'character'}, {'file', 'parts'}),
         'rows': ({'table', 'rows'}, set()),
         'character': (set(), {'like', 'replace', *CHARACTER_TEXTS, 'icon', 'look', 'listed', 'fields', 'moves', 'join', 'needs', 'ship_line',
                               'recruit', 'reward', 'appears'}),
         'ship_line': ({'character', 'text'}, set()),
         'ex_fusion': ({'result', 'first', 'second'}, {'skill', 'rank', 'energy', 'conditions'}),
         'battle_fusion': ({'result', 'first', 'second', 'moves'}, {'move'}),
         'transformation': ({'name', 'aura', 'characters'}, {'description', 'label', 'boost', 'speed', 'turns', 'energy', 'hair', 'hair_color', 'hair_color_2', 'eyes', 'glow',
                                                              'rainbow', 'gradient', 'part_changes', 'colors', 'aura_effect', 'scene', 'sounds_of', 'needs'}),
         'move': (set(), {'like', 'replace', 'name', 'description', 'energy', 'power', 'effect', 'fields', 'scene', 'sounds_of', 'characters',
                          'learned', 'chance', 'needs'}),
         'move_fusion': ({'result', 'first', 'second'}, set()),
         'avatar': ({'name', 'file'}, set()),
         'texture': ({'file'}, set()),
         'feature': ({'feature'}, set())}
# the port's own additions a mod can need, same as in loader/features.rs
FEATURES = ('skip_cutscenes', 'skip_notifications', 'character_search', 'added_characters',
            'custom_colours', 'body_types', 'pose_options', 'battle_speed')
MOST_MOVES = 16                         # the pairs in a row of chara_ex_skill_learn_param, same as in loader/characters.rs
AVATAR_SIZE = 552                       # a created character in the save, same as in loader/avatars.rs
NOT_TEXTS = {'recruit', 'reward', 'appears', 'creation', 'parts', 'rows', 'look', 'listed', 'fields', 'moves', 'result', 'first', 'second', 'skill', 'energy', 'conditions', 'like', 'replace',
             'move', 'power', 'effect', 'boost', 'speed', 'turns', 'rainbow', 'gradient', 'part_changes', 'colors', 'aura_effect', 'characters', 'chance', 'needs'}
MOST_BANDS = 10                         # these and the rest of a battle's limits: same as in loader/battle.rs
MOST_BOOST = 1600
MOST_TURNS = 99
MOST_ENERGY = 10
MOST_POWER = 9999                       # same as in loader/moves.rs
FIRST_MOVE_FIELD = 0xAC                 # before it are a move's scenes and numbers, same there
LONGEST_LABEL = 8
MOST_LEARNERS = 64
MOST_NEEDS = 6                          # what has to be done before somebody has a form, move or character: as in loader/unlocks.rs
NUMBERED_NEEDS = {'allies_over': (1, 4096), 'training': (0, 117), 'hp_below': (1, 99)}
NAMED_NEEDS = ('story_event', 'sub_event', 'has_ally', 'defeated', 'fused')
COUNTED = ('wishes', 'red_energy', 'blue_energy', 'purple_energy', 'yellow_energy', 'green_energy', 'battles_won', 'sub_missions', 'ex_fusions',
           'allies_recruited', 'ring_outs', 'knockouts', 'damage_dealt', 'special_moves_used', 'support_attacks', 'ultra_fusions')
MOST_STOPS = 12
LOOK_SLOTS = ('body', 'leg', 'head', 'hair', 'face', 'exfp', 'item')
FORM_COLOURS = ('skin', 'gloves', 'top', 'top_2', 'bottom', 'bottom_2', 'boots', 'boots_2', 'tail')
HAIR = ('own', 'super_saiyan')


def check_parts(parts, keys, stop):
    if not isinstance(parts, dict) or set(parts) - set(LOOK_PARTS) or not all(part == 'none' or is_id(part, keys) for part in parts.values()):
        stop('"parts" is {kind of part: a part, "@" and the key of one of the package, or "none"}')


def check_fields(fields, keys, stop):
    if not isinstance(fields, list):
        stop('"fields" is a list')
    for field in fields:
        if not isinstance(field, dict) or set(field) != {'at', 'type', 'value'} or type(field['at']) is not int or field['at'] < 4 \
                or field['type'] not in ('u8', 'u16', 'u32', 'f32') \
                or not (type(field['value']) is int or (type(field['value']) is float if field['type'] == 'f32' else is_id(field['value'], keys))):
            stop('a field is {"at": place after the id, "type": u8, u16, u32 or f32, "value": ...}')


def check_character(item, keys, stop):
    if ('like' in item) == ('replace' in item):
        stop('a character has either "like" or "replace"')
    if not is_number(item.get('like', item.get('replace')), set()):
        stop('"like" and "replace" are the id of a character of the game, such as "0x250"')
    if 'name' not in item and ('like' in item or 'full_name' in item):
        stop('it needs a "name"')
    if any('\0' in item.get(field, '') for field in CHARACTER_TEXTS):
        stop('a text with a zero in it')
    if 'listed' in item and (type(item['listed']) is not bool or 'replace' in item):
        stop('"listed" is true or false, and only for a new character')
    if 'look' in item:
        look = item['look']
        if not isinstance(look, dict) or set(look) - {'file', 'parts'} or not isinstance(look.get('file', ''), str):
            stop('"look" is {"file": a look, "parts": {...}}')
        check_parts(look.get('parts', {}), keys, stop)
    check_fields(item.get('fields', []), keys, stop)
    moves = item.get('moves', [])
    if not isinstance(moves, list) or len(moves) > MOST_MOVES or not all(
            isinstance(move, dict) and set(move) == {'move', 'level'} and is_number(move['move'], set())
            and type(move['level']) is int and move['level'] >= 0 for move in moves):
        stop(f'"moves" is a list of at most {MOST_MOVES} {{"move": a general move id, "level": the level it is learned at}}')
    if set(item) == {'key', 'type', 'replace'}:
        stop('it changes nothing')


def check_fusion(item, keys, stop):
    if not all(is_number(item[field], keys) for field in ('result', 'first', 'second', 'skill') if field in item):
        stop('"result", "first", "second" and "skill" are ids, or "@" and the key of a character of the package')
    if item.get('rank', 'C') not in RANKS:
        stop(f'"rank" is one of {", ".join(RANKS)}')
    energy = item.get('energy', {})
    if not isinstance(energy, dict) or set(energy) - set(ENERGIES) or not all(type(value) is int and 0 <= value < 1 << 16 for value in energy.values()):
        stop(f'"energy" is numbers for {", ".join(ENERGIES)}')
    conditions = item.get('conditions', [{'type': CONDITIONS[0], 'value': 1}])
    if not isinstance(conditions, list) or not 1 <= len(conditions) <= MOST_CONDITIONS:
        stop(f'"conditions" is a list of 1 to {MOST_CONDITIONS}')
    for condition in conditions:
        if not isinstance(condition, dict) or set(condition) != {'type', 'value'} or condition['type'] not in CONDITIONS \
                or not is_number(condition['value'], keys):
            stop(f'a condition is {{"type": one of {", ".join(CONDITIONS)}, "value": ...}}')


def texture_name(file):
    """The name Zakuro knows a texture by, None for another file."""
    name = file.rsplit('/', 1)[-1]
    return name if game_path(name) and name.startswith('tex1_') and name.endswith('.png') else None


def check_item(item, part_keys):
    """Stops on an item the game would refuse, as far as it can be told without the game's tables. part_keys: those "@" can name."""
    def stop(reason):
        raise PackError(f'{reason}: {json.dumps(item)[:200]}')
    needed, others = ITEMS.get(item.get('type') if isinstance(item, dict) and isinstance(item.get('type'), str) else None, (None, None))
    if needed is None:
        stop('an item of a kind this tool does not know')
    has = set(item) - {'key', 'type'}
    if 'key' not in item or needed - has or has - needed - others:
        stop('an item with missing or unknown fields')
    # a part's fields and what it replaces are texts, a character's are not
    other = NOT_TEXTS - {'fields', 'replace'} if item['type'] == 'part' else NOT_TEXTS
    if item['type'] == 'ship_line':
        other = {'character'}
    if any(not isinstance(value, str) for field, value in item.items() if field not in other):
        stop('a field that has to be a text')
    if item.get('place', 'new') not in ('replace', 'new'):
        stop('"place" is new or replace')
    if item['type'] == 'file' and not game_path(item['path']):
        raise PackError(f'{item["path"]!r} is not a path in the game\'s files')
    if item['type'] == 'part':
        kind = item['kind']
        if kind not in PART_KINDS:
            stop(f'"kind" is one of {", ".join(PART_KINDS)}')
        if any(field in item and not is_part(item[field], (kind,)) for field in ('name', 'replace')):
            stop(f'not the name of a {kind}')
        if kind != 'face' and ('em' in item or 'mm' in item):
            stop('only a face has em and mm')
        if not re.fullmatch('[0-9A-Fa-f]{48}', item.get('fields', '0' * 48)):
            stop('"fields" are 48 hex digits')
        if item.get('place') == 'replace' and 'replace' not in item:
            stop('it says nothing to "replace"')
        if 'creation' in item:
            creation = item['creation']
            if kind not in ('hair', 'face'):
                stop('only hair and faces can be listed in the creation screen yet')
            if not isinstance(creation, dict) or set(creation) - {'like'} or not is_part(creation.get('like', f'{kind}_001a'), (kind,)):
                stop('"creation" is {} or {"like": a part of the game}')
    if item['type'] == 'texture' and not texture_name(item['file']):
        stop('a texture is called tex1_....png')
    if item['type'] == 'feature' and item['feature'] not in FEATURES:
        stop(f'"feature" is one of {", ".join(FEATURES)}')
    if item['type'] == 'look':
        check_parts(item.get('parts', {}), part_keys, stop)
        if not item.get('parts') and 'file' not in item:
            stop('it changes nothing')
    if item['type'] == 'rows':
        for row in item['rows'] if isinstance(item['rows'], list) else [None]:
            if not isinstance(row, dict) or set(row) != {'id', 'fields'} or not isinstance(row['fields'], list) \
                    or not (type(row['id']) is int or is_id(row['id'], part_keys)):
                stop('"rows" is [{"id": ..., "fields": [...]}]')
            check_fields(row['fields'], part_keys, stop)
    if item['type'] == 'character':
        check_character(item, part_keys, stop)
        if item.get('join', 'automatic') != 'automatic':  # loader/packages.rs, JOIN_AUTOMATIC
            stop('"join" can only be "automatic"')
        if 'needs' in item and 'join' not in item:
            stop('"needs" are for a character with "join", an EX fusion has "conditions"')
    if 'ship_line' in item or item['type'] == 'ship_line':
        line = item.get('ship_line', item.get('text'))
        if not line.strip() or '<' in line or '\0' in line:
            stop('what somebody says on the ship can not be empty or have a < or a zero in it')
    if item['type'] == 'ship_line' and not is_number(item['character'], part_keys):
        stop('"character" is the id of a character, or "@" and the key of one')
    if item['type'] == 'ex_fusion':
        check_fusion(item, part_keys, stop)
    if item['type'] == 'battle_fusion':
        check_battle_fusion(item, part_keys, stop)
    if item['type'] == 'transformation':
        check_transformation(item, part_keys, stop)
    if item['type'] == 'move':
        check_move(item, part_keys, stop)
    of_moves = Keys(part_keys.moves, part_keys.needed)
    if item['type'] == 'move_fusion' and not (is_number(item['first'], of_moves) and is_number(item['second'], of_moves)
                                              and (item['result'] == 'none' or is_number(item['result'], of_moves))):
        stop('"first", "second" and "result" are ids of moves, or "@" and the key of one; "result" can be "none"')
    if 'needs' in item:
        check_needs(item, part_keys, stop)
    if item['type'] == 'character':
        check_ways(item, stop)
    if 'sounds_of' in item and 'scene' not in item:
        stop('"sounds_of" is for a "scene" of its own')


def check_needs(item, keys, stop):
    """as text_of in loader/unlocks.rs, as far as it can be told here: whether a mission, move or form is there only the loader knows"""
    needs = item['needs']
    if not isinstance(needs, list) or not 1 <= len(needs) <= MOST_NEEDS or not all(isinstance(need, dict) and set(need) == {'type', 'value'} for need in needs):
        stop(f'"needs" is a list of 1 to {MOST_NEEDS} {{"type": ..., "value": ...}}')
    if item['type'] == 'move' and not item.get('characters'):
        stop('"needs" are for the characters that get the move, so it has to name some')
    for kind, value in ((need['type'], need['value']) for need in needs):
        if item['type'] == 'character' and kind in ('rank', 'knows', 'in_form', 'hp_below'):
            stop(f'a character that is not there yet has nothing for "{kind}"')
        if item.get('learned') == 'slot' and kind in ('in_form', 'hp_below'):
            stop(f'"{kind}" is not for a move that is taught into a slot')
        if kind in NAMED_NEEDS:
            good = is_number(value, keys)
        elif kind in NUMBERED_NEEDS:
            good = type(value) is int and NUMBERED_NEEDS[kind][0] <= value <= NUMBERED_NEEDS[kind][1]
        elif kind == 'count':
            good = isinstance(value, dict) and set(value) == {'of', 'at_least'} and value['of'] in COUNTED \
                and type(value['at_least']) is int and 1 <= value['at_least'] <= 999999999
        elif kind == 'rank':
            good = value in RANKS
        elif kind == 'knows':
            good = is_number(value, set()) or isinstance(value, str) and value.startswith('@')
        else:
            good = kind == 'in_form' and isinstance(value, str) and (value == 'super_saiyan' or value.startswith('@'))
        if not good:
            stop(f'not something to need: "{kind}" with {json.dumps(value)}')


def check_ways(item, stop):
    """as check in loader/recruits.rs; whether a mission is there and has room, and who can make room in a fight, only the loader knows"""
    def is_mission(what):
        return isinstance(what, dict) and set(what) == {'type', 'value'} and what['type'] in ('story_event', 'sub_event') and is_number(what['value'], set())

    recruit = item.get('recruit', True)
    if not isinstance(recruit, bool):
        if not isinstance(recruit, dict) or not set(recruit) <= {'after', 'chance'}:
            stop('"recruit" is true, false or {"after": [...], "chance": 50}')
        after, chance = recruit.get('after', []), recruit.get('chance', 1)
        if not isinstance(after, list) or len(after) > 2 or not all(map(is_mission, after)):
            stop('"after" of "recruit" is a list of at most 2 {"type": "story_event" or "sub_event", "value": "0x..."}')
        if type(chance) is not int or not 1 <= chance <= 100:
            stop('the "chance" to recruit it is 1 to 100')
    if 'reward' in item and not is_mission(item['reward']):
        stop('"reward" is {"type": "story_event" or "sub_event", "value": "0x..."}')
    appears = item.get('appears', {'with': 0})
    if not isinstance(appears, dict) or set(appears) != {'with'} or not is_number(appears['with'], set()):
        stop('"appears" is {"with": "0x..."}, one of the game\'s characters')


def check_battle_fusion(item, keys, stop):
    if not all(is_number(item[field], keys) for field in ('result', 'first', 'second', 'move') if field in item):
        stop('"result", "first", "second" and "move" are ids, or "@" and the key of a character of the package')
    moves = item['moves']
    if not isinstance(moves, list) or not 1 <= len(moves) <= MOST_BANDS or not all(
            isinstance(three, list) and len(three) == 3 and all(is_number(move, set()) for move in three) for three in moves):
        stop(f'"moves" is a list of 1 to {MOST_BANDS} [move, move, move], one for each ten levels')


def is_colour(text):
    return isinstance(text, str) and bool(re.fullmatch('#[0-9A-Fa-f]{6}', text))


def check_gradient(gradient, stop):
    """as gradient_text in loader/battle.rs"""
    if not isinstance(gradient, dict) or not {'stops'} <= set(gradient) <= {'stops', 'seconds', 'spread', 'aura', 'body'}:
        stop('"gradient" has "stops", and can have "seconds", "spread", "aura" and "body"')
    stops = gradient['stops']
    if not isinstance(stops, list) or not 2 <= len(stops) <= MOST_STOPS or not all(
            isinstance(one, dict) and set(one) == {'at', 'color'} and type(one['at']) is int and 0 <= one['at'] <= 99 and is_colour(one['color']) for one in stops):
        stop(f'the "stops" of a gradient are 2 to {MOST_STOPS} {{"at": 0 to 99, "color": "#FFCC00"}}')
    if len({one['at'] for one in stops}) != len(stops):
        stop('two "stops" of a gradient are at the same place')
    seconds = gradient.get('seconds', 3)
    if type(seconds) not in (int, float) or not 0.2 <= seconds <= 60 or type(gradient.get('aura', True)) is not bool or not all(
            type(gradient.get(field, 0)) is int and 0 <= gradient.get(field, 0) <= 100 for field in ('spread', 'body')):
        stop('in a gradient "seconds" is 0.2 to 60, "spread" and "body" are 0 to 100, "aura" is true or false')


def check_form_parts(changes, keys, stop):
    """{"hair": {"vhair_001a": "@key", "*": "none"}}, as changes_text in loader/battle.rs"""
    def is_good(slot, part):
        return part == 'none' and slot != 'body' or isinstance(part, str) and is_id(part, keys)
    if not isinstance(changes, dict) or not all(slot in LOOK_SLOTS and isinstance(lines, dict) and all(
            (old == '*' or is_good(slot, old)) and is_good(slot, new) for old, new in lines.items()) for slot, lines in changes.items()):
        stop(f'"part_changes" is {{one of {", ".join(LOOK_SLOTS)}: {{a part or "*": a part or "none"}}}}, and nobody can be without a body')


def check_learners(learners, more, least, keys, stop):
    """who has a transformation or a move; more: other fields each can have"""
    if not isinstance(learners, list) or not least <= len(learners) <= MOST_LEARNERS or not all(
            isinstance(learner, dict) and {'character'} <= set(learner) <= {'character', 'level', *more} and is_number(learner['character'], keys)
            and type(learner.get('level', 1)) is int and learner.get('level', 1) >= 0 for learner in learners):
        stop(f'"characters" is a list of {least} to {MOST_LEARNERS} {{"character": an id, "level": the level it has it from}}')


def check_move(item, keys, stop):
    """as change_move in loader/moves.rs"""
    if ('like' in item) == ('replace' in item) or not is_number(item.get('like', item.get('replace')), set()):
        stop('it needs either "like" or "replace", the id of a move')
    if any('\0' in item.get(field, '') for field in ('name', 'description')):
        stop('a text with a zero in it')
    for field, most in (('energy', MOST_ENERGY), ('power', MOST_POWER)):
        if type(item.get(field, 0)) is not int or not 0 <= item.get(field, 0) <= most:
            stop(f'"{field}" is a number from 0 to {most}')
    if not is_number(item.get('effect', 0), set()):
        stop('"effect" is the id of an effect')
    check_fields(item.get('fields', []), keys, stop)
    if any(field['at'] < FIRST_MOVE_FIELD for field in item.get('fields', [])):
        stop('a field before 0xAC is its scene or its number, those can\'t be set')
    check_learners(item.get('characters', []), (), 1 if 'like' in item and item.get('learned') != 'fusion' else 0, keys, stop)
    if 'replace' in item and ('learned' in item or 'chance' in item):
        stop('"learned" and "chance" are for a new move ("like"), not for "replace"')
    if item.get('learned', 'always') not in ('always', 'slot', 'fusion'):
        stop('"learned" is "always", "slot" or "fusion"')
    if item.get('learned') == 'fusion' and 'needs' in item:
        stop('a move with "learned": "fusion" has no "needs"')
    if 'chance' in item and (item.get('learned') not in ('slot', 'fusion') or type(item['chance']) is not int or not 0 <= item['chance'] <= 100):
        stop('"chance" is a number from 0 to 100, for a move with "learned": "slot" or "fusion"')


def check_transformation(item, keys, stop):
    if any('\0' in item.get(field, '') for field in ('name', 'description', 'label')):
        stop('a text with a zero in it')
    if not 1 <= len(item.get('label', 'SS')) <= LONGEST_LABEL:
        stop(f'"label" is 1 to {LONGEST_LABEL} letters')
    for field, least, most in (('boost', 0, MOST_BOOST), ('speed', -100, MOST_BOOST), ('turns', 0, MOST_TURNS), ('energy', 0, MOST_ENERGY)):
        if type(item.get(field, least)) is not int or not least <= item.get(field, least) <= most:
            stop(f'"{field}" is a number from {least} to {most}')
    hair = item.get('hair', HAIR[0])
    if hair not in HAIR and (not is_id(hair, keys) or is_part(hair, part_id.KINDS[1:]) and not is_part(hair, ('vhair',))):
        stop(f'"hair" is {", ".join(HAIR)} or a hair like "vhair_039a"')
    painted = ('hair_color', 'hair_color_2', 'eyes')
    if hair == 'super_saiyan' and any(field in item for field in painted):
        stop('the Super Saiyan hair has its own colours, name a hair to choose them')
    if not all(re.fullmatch('#[0-9A-Fa-f]{6}', item[field]) for field in ('aura', 'glow', *painted) if field in item):
        stop('the colours are like "#FFCC00"')
    if type(item.get('rainbow', False)) is not bool:
        stop('"rainbow" is true or false')
    if 'gradient' in item:
        check_gradient(item['gradient'], stop)
    check_form_parts(item.get('part_changes', {}), keys, stop)
    colours = item.get('colors', {})
    if not isinstance(colours, dict) or not all(name in FORM_COLOURS and is_colour(text) for name, text in colours.items()):
        stop(f'"colors" is {{one of {", ".join(FORM_COLOURS)}: "#FFCC00"}}')
    if item.get('aura_effect', 'none') != 'none' and not is_number(item['aura_effect'], set()):
        stop('"aura_effect" is the id of an effect, or "none"')
    learners = item['characters']
    check_learners(learners, ('parts',), 1, keys, stop)
    for learner in learners:
        parts = learner.get('parts', {})
        check_form_parts({slot: {'*': part} for slot, part in parts.items()} if isinstance(parts, dict) else parts, keys, stop)


def validate(instructions, files):
    """Stops on anything the game would refuse. files: names in the zip."""
    known = {'format', 'id', 'version', 'game', 'items', 'needs', *TEXTS}
    if instructions.get('format') != FORMAT:
        raise PackError(f'format {instructions.get("format")!r}, this tool knows {FORMAT}')
    if unknown := set(instructions) - known:
        raise PackError(f'mod.json has fields this tool does not know: {", ".join(sorted(unknown))}')
    for field in ('id', 'name'):
        if not isinstance(instructions.get(field), str) or not instructions[field].strip():
            raise PackError(f'mod.json has no {field}')
    if any(not isinstance(instructions.get(field, ''), str) for field in TEXTS):
        raise PackError('a text in mod.json is not a text')
    version_of(instructions.get('version'))
    if instructions.get('game') != GAME:
        raise PackError(f'it is for version {instructions.get("game")!r} of the game, not {GAME}')
    if not isinstance(instructions.get('items'), list):
        raise PackError('mod.json has no items')
    needs = instructions.get('needs', [])
    for need in needs if isinstance(needs, list) else [None]:
        if not isinstance(need, dict) or not {'id', 'name'} <= set(need) <= {'id', 'name', 'version', 'source'} \
                or not all(isinstance(value, str) for value in need.values()):
            raise PackError('"needs" is [{"id": "<the other mod\'s id>", "name": "...", "version": "1.0.0", "source": "..."}], '
                            'without version and source if you like')
        version_of(need.get('version', '1.0.0'))
    keys, paths = set(), set()
    part_keys = Keys((str(item.get('key')) for item in instructions['items']
                      if isinstance(item, dict) and item.get('type') in ('part', 'character')), {need['id'] for need in needs},
                     {str(item.get('key')) for item in instructions['items'] if isinstance(item, dict) and item.get('type') == 'move'})
    for item in instructions['items']:
        check_item(item, part_keys)
        for file in item_files(item).values():
            if file not in files:
                raise PackError(f'{file} is not in the package')
        if item['key'] in keys or item.get('path', '').upper() in paths:
            raise PackError(f'{item["key"]} ({item.get("path", item["type"])}) is in mod.json twice')
        keys.add(item['key'])
        if 'path' in item:
            paths.add(item['path'].upper())


def describe(item):
    """An item in a few words."""
    if item['type'] == 'file':
        return f'{item["place"]:8}{item["path"]}'
    if item['type'] == 'part':
        instead = f', can replace {item["replace"]}' if 'replace' in item else ''
        return f'part    {item["key"]}: a {item["kind"]}{instead}{", in the creation screen" if "creation" in item else ""}'
    if item['type'] == 'look':
        return f'look    {item["character"]}'
    if item['type'] == 'character':
        return f'person  {item["key"]}: {item.get("name", "")}{" for" if "name" in item else "changes to"} {number_text(item["replace"])}' \
            if 'replace' in item else f'person  {item["key"]}: {item["name"]}, like {number_text(item["like"])}'
    if item['type'] == 'ship_line':
        return f'line    {number_text(item["character"])}: {item["text"]!r}'
    if item['type'] == 'ex_fusion':
        return f'fusion  {item["key"]}: {number_text(item["first"])} and {number_text(item["second"])} become {number_text(item["result"])}'
    if item['type'] == 'battle_fusion':
        return f'battle  {item["key"]}: {number_text(item["first"])} and {number_text(item["second"])} can become {number_text(item["result"])}'
    if item['type'] == 'transformation':
        return f'form    {item["key"]}: {item["name"]}, for {len(item["characters"])} characters'
    if item['type'] == 'move':
        what = f'changes {number_text(item["replace"])}' if 'replace' in item else f'like {number_text(item["like"])}'
        return f'move    {item["key"]}: {item.get("name", "")}, {what}'
    if item['type'] == 'move_fusion':
        return f'mix     {item["key"]}: {number_text(item["first"])} and {number_text(item["second"])} make {number_text(item["result"])}'
    if item['type'] == 'avatar':
        return f'avatar  {item["key"]}: {item["name"]}'
    if item['type'] == 'texture':
        return f'texture {texture_name(item["file"])}'
    if item['type'] == 'feature':
        return f'needs   {item["feature"]}'
    return f'rows    {len(item["rows"])} of {item["table"]}'


def number_text(value):
    """An id the same way however the package writes it."""
    if isinstance(value, str) and not value.startswith('0x'):
        return value
    return f'{int(value, 16) if isinstance(value, str) else value:#x}'


def claims(item, place=None):
    """What an item changes that another mod could change too. place: the player's choice for a part."""
    if item['type'] == 'file':
        return [item['path'].upper()]
    if item['type'] == 'part':
        return [item['replace']] if 'replace' in item and (place or item.get('place', 'new')) == 'replace' else []
    if item['type'] == 'look':
        return [f'the look {item["character"]}']
    if item['type'] == 'texture':
        return [f'the texture {texture_name(item["file"])}']
    if item['type'] in ('avatar', 'feature', 'transformation'):
        return []
    if item['type'] == 'ship_line':
        return [f'the ship line of character {number_text(item["character"])}']
    if item['type'] == 'move':
        return [f'the move {number_text(item["replace"])}'] if 'replace' in item else []
    if item['type'] == 'move_fusion':
        pair = sorted((number_text(item['first']), number_text(item['second'])))
        is_own = any(name.startswith('@') and '/' not in name for name in pair)
        return [] if is_own else [f'what the moves {pair[0]} and {pair[1]} make']
    if item['type'] == 'ex_fusion':
        pair = sorted((number_text(item['first']), number_text(item['second'])))
        return [] if any(name.startswith('@') for name in pair) else [f'the EX fusion of {pair[0]} and {pair[1]}']
    if item['type'] == 'battle_fusion':
        pair = sorted((number_text(item['first']), number_text(item['second'])))
        return [] if any(name.startswith('@') for name in pair) else [f'the in-battle fusion of {pair[0]} and {pair[1]}']
    if item['type'] == 'character':
        if 'replace' not in item:
            return []
        who = number_text(item['replace'])
        return [f'the {field.replace("_", " ")} of character {who}' for field in ('name', 'description', 'icon', 'look', 'ship_line', 'recruit', 'reward') if field in item] \
            + [field_claim(BASE_TABLE, who, field) for field in item.get('fields', [])]
    return [field_claim(item['table'], row['id'], field) for row in item['rows'] for field in row['fields']]


def field_claim(table, row, field):
    return f'{table}, row {number_text(row)}, field {field["at"]:#x}'


class Package:
    def __init__(self, path):
        self.path = Path(path)
        try:
            with zipfile.ZipFile(self.path) as archive:
                sizes = {entry.filename: entry.file_size for entry in archive.infolist()}
                if 'mod.json' not in sizes:
                    raise PackError('it has no mod.json, so it is not a mod package')
                if sizes['mod.json'] > 16 << 20:
                    raise PackError('its mod.json is too large')
                self.instructions = json.loads(archive.read('mod.json').decode('utf-8-sig'))
                if not isinstance(self.instructions, dict):
                    raise PackError('its mod.json is not an object')
                validate(self.instructions, sizes)
                self.crcs = {entry.filename: entry.CRC for entry in archive.infolist()}
                for item in self.instructions['items']:
                    for field, file in item_files(item).items():
                        if sizes[file] > MAX_FILE:
                            raise PackError(f'{file} is too large')
                        if (item['type'] == 'look' or field == 'look.file') and sizes[file] != LOOK_SIZE:
                            raise PackError(f'{file} is not a look, it has {sizes[file]} bytes')
                        if item['type'] == 'avatar' and sizes[file] != AVATAR_SIZE:
                            raise PackError(f'{file} is not an avatar, it has {sizes[file]} bytes instead of {AVATAR_SIZE}')
        except (zipfile.BadZipFile, ValueError, OSError, NotImplementedError) as error:
            raise PackError(f'{self.path}: {error}') from error
        except PackError as error:
            raise PackError(f'{self.path}: {error}') from error
        self.id = self.instructions['id']
        self.name = self.instructions['name']
        self.version = version_of(self.instructions['version'])
        self.title = f'{self.name} {self.instructions["version"]}'
        self.items = self.instructions['items']

    def check_contents(self):
        with zipfile.ZipFile(self.path) as archive:
            if bad := archive.testzip():
                raise PackError(f'{self.path}: {bad} is damaged')

    def read(self, item, field='file'):
        with zipfile.ZipFile(self.path) as archive:
            return archive.read(item_files(item)[field])

    def content(self):
        """What makes two packages the same: the instructions and what is in the files."""
        listed = [json.dumps(item | {field: self.crcs[file] for field, file in item_files(item).items()}, sort_keys=True)
                  for item in self.items]
        return sorted(listed), {name: self.instructions.get(name, '') for name in TEXTS}


# ---- the game's files --------------------------------------------------------------------------------------------------

def game_files():
    """{path in capitals: path as the game has it}"""
    files = {}
    for cpk in GAME_CPKS:
        if not cpk.is_file():
            raise PackError(f'{cpk} not found: needed to know the game\'s files')
        files.update({path.upper(): path for path in Cpk(cpk).files})
    return files


# ---- projects ----------------------------------------------------------------------------------------------------------

def load_project(folder):
    path = folder / 'project.json'
    if not path.is_file():
        raise PackError(f'{path} not found: not a mod project (make one with "new" or "convert")')
    try:
        project = json.loads(path.read_text(encoding='utf-8-sig'))
    except ValueError as error:
        raise PackError(f'{path}: {error}') from error
    if not isinstance(project, dict):
        raise PackError(f'{path} is not an object')
    return project


def write_text(path, text):
    """All or nothing, so a full disk or a crash can't leave half a file."""
    temporary = path.with_name(path.name + '.tmp')
    temporary.write_text(text, encoding='utf-8', newline='\n')
    os.replace(temporary, path)


def save_project(folder, project):
    write_text(folder / 'project.json', json.dumps(project, indent=2, ensure_ascii=False) + '\n')


def start_project(folder, options):
    """The project in folder w/ the options put in; a new one, with a new id, when there is none."""
    if (folder / 'project.json').is_file():
        project = load_project(folder)
        if options.from_package:
            raise PackError(f'{folder} is already a project, --from is for a new one')
    else:
        if folder.exists() and any(folder.iterdir()):
            raise PackError(f'{folder} is not empty and not a mod project')
        project = {'format': FORMAT, 'id': str(uuid.uuid4()), 'version': '1.0.0', 'game': GAME, 'items': []}
        if options.from_package:
            earlier = Package(options.from_package)
            project = dict(earlier.instructions)
            print(f'goes on with {earlier.title}, id {earlier.id}')
    for field in (*TEXTS, 'version'):
        if (value := getattr(options, field)) is not None:
            project[field] = value
    if not project.get('name'):
        raise PackError('a new mod needs a name: --name')
    version_of(project['version'])
    return project


def new(options):
    folder = options.project
    if (folder / 'project.json').is_file():
        raise PackError(f'{folder} is already a project')
    project = start_project(folder, options)
    if options.from_package:
        earlier = Package(options.from_package)
        for item in earlier.items:
            for field, file in item_files(item).items():
                if not game_path(file):
                    raise PackError(f'{file}: not a plain path')
                target = folder / file
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes(earlier.read(item, field))
    folder.mkdir(parents=True, exist_ok=True)
    save_project(folder, project)
    print(f'{folder}: {project["name"]}, id {project["id"]}, {len(project["items"])} files')


# ---- converting a download ---------------------------------------------------------------------------------------------

def unpack(source, target):
    """Unpacks a download. tar.exe keeps paths inside the target; links are refused when the files are gathered."""
    if not TAR.is_file():
        raise PackError(f'{TAR} not found: unpack the download yourself and give the folder')
    done = subprocess.run([str(TAR), '-xf', str(source.resolve()), '-C', str(target)], capture_output=True, text=True, errors='replace')
    if done.returncode:
        raise PackError(f'{source} can\'t be unpacked: {done.stderr.strip()[:300]}')


def gather(folder):
    """{path below folder, / separated: file}"""
    files, total = {}, 0
    for path in sorted(folder.rglob('*')):
        if path.is_symlink() or folder.resolve() not in path.resolve().parents:
            raise PackError(f'{path} is a link')
        if path.is_file() and path.name.lower() not in IGNORED:
            total += path.stat().st_size
            if total > MAX_DOWNLOAD:
                raise PackError(f'{folder} holds more than {MAX_DOWNLOAD >> 30} GB')
            files[path.relative_to(folder).as_posix()] = path
    return files


def roots(files):
    """{folder the mod's DOF folders are in: {(path in the game's files): file}}"""
    found = {}
    names = {name.upper() for name in CPK_FOLDERS}
    for path, file in files.items():
        parts = PurePosixPath(path).parts
        at = next((index for index, part in enumerate(parts[:-1]) if part.upper() in names), None)
        if at is not None:
            found.setdefault('/'.join(parts[:at]) or '.', {}).setdefault('/'.join(parts[at + 1:]), []).append(file)
    return found


def inside(folder, path):
    return folder == '.' or path.upper().startswith(folder.strip('/').upper() + '/')


def choose(files, variant):
    """(files with a path in the game, the rest). A download with several versions of the mod needs --variant."""
    if variant is not None:
        variant = variant.replace('\\', '/').strip('/') or '.'
        files = {path: file for path, file in files.items() if inside(variant, path)}
        if not files:
            raise PackError(f'no folder {variant} in the download')
    found = roots(files)
    if len(found) > 1:
        listed = '\n'.join(f'  --variant "{root}"   {len(paths)} files' for root, paths in sorted(found.items()))
        raise PackError(f'the download has several versions of the mod, choose one:\n{listed}')
    if not found:
        return {}, files
    (root, placed), = found.items()
    used = {}
    for path, sources in placed.items():
        if len(sources) > 1 and len({source.read_bytes() for source in sources}) > 1:
            raise PackError(f'{path} is in both DOF and DOF_patch with different content')
        used[path] = sources[0]
    taken = {file for sources in placed.values() for file in sources}
    return used, {path: file for path, file in files.items() if file not in taken}


def key_for(path, taken):
    """A key from the file's name, the whole path when another file has that name."""
    short = PurePosixPath(path).stem
    key = short if short not in taken else path
    if key in taken:
        raise PackError(f'{path}: no key left for it')
    return key


def named(values, what):
    """{name: file} from the options --part and --look"""
    found = {}
    for value in values or []:
        name, equals, file = value.partition('=')
        if not equals or not name or not file or name in found:
            raise PackError(f'--{what} {value!r}: expected --{what} <name>=<file>, each name once')
        found[name] = file.replace('\\', '/')
    return found


def part_rows(source):
    """{part id: its fields in hex} in the part tables of a root.jarc, or of the only one in a zip."""
    if source.suffix.lower() == '.zip':
        with zipfile.ZipFile(source) as archive:
            inside_it = [name for name in archive.namelist() if PurePosixPath(name).name.lower() == 'root.jarc']
            if len(inside_it) != 1:
                raise PackError(f'{source} has {len(inside_it)} files root.jarc, not one: unpack the right one')
            root = archive.read(inside_it[0])
    else:
        root = source.read_bytes()
    rows = {}
    for kind in PART_KINDS:
        try:
            table = jarc_pack.read_path(root, f'chara/param/part_{kind}.bin')
        except (jarc_pack.JarcError, ValueError, IndexError) as error:
            raise PackError(f'{source}: {error}') from error
        for at in range(0, len(table) - PART_ROW + 1, PART_ROW):
            rows[int.from_bytes(table[at:at + 4], 'little')] = table[at + 4:at + PART_ROW].hex()
    return rows


def character_items(files, options, old_items):
    """(items, {name in the project: file}, files used) for --part and --look. files: {path in the download: file}"""
    def only(wanted):
        found = [file for path, file in files.items() if path.upper() == wanted.upper() or path.upper().endswith('/' + wanted.upper())]
        if len(found) != 1:
            raise PackError(f'the download has {len(found)} files {wanted}, not one')
        return found[0]
    items, sources, notes = [], {}, []
    rows = part_rows(options.tables) if options.tables else None
    old_parts = {item.get('name'): item for item in old_items if item['type'] == 'part'}
    old_looks = {item['character']: item for item in old_items if item['type'] == 'look'}
    keys = {}
    for name, wanted in named(options.part, 'part').items():
        kind = name.split('_')[0]
        if not is_part(name, PART_KINDS):
            raise PackError(f'--part {name}: not the name of a part, such as hair_424a or body_25_a0_m_c_0')
        file = only(wanted)
        old = old_parts.get(name, {})
        # the author's other choices (replace, creation, place) stay as they were
        item = {'key': name, 'type': 'part', 'kind': kind} | {field: value for field, value in old.items() if field not in ('file', 'em', 'mm')}
        item['name'] = name
        for field, ending in FACE_FILES.items() if kind == 'face' else [('file', '')]:
            source = file.with_stem(file.stem + ending)
            if source in files.values():
                item[field] = f'parts/{name}{ending}{file.suffix.lower()}'
                sources[item[field]] = source
        fields = rows.get(part_id.number(name)) if rows else None
        if rows and not fields:
            notes.append(f'{name} is not in {options.tables.name}, it gets the usual row')
        if fields and fields != USUAL_FIELDS[kind]:
            item['fields'] = fields
        keys[part_id.number(name)] = item['key']
        items.append(item)
    used_parts = set()
    for character, wanted in named(options.look, 'look').items():
        file = only(wanted)
        look = file.read_bytes()
        if len(look) != LOOK_SIZE:
            raise PackError(f'{wanted} is not a look, it has {len(look)} bytes')
        item = {'key': old_looks.get(character, {}).get('key', f'look_{character}'), 'type': 'look', 'character': character,
                'file': f'looks/{character}.bin', 'parts': {}}
        sources[item['file']] = file
        for index, kind in enumerate(LOOK_PARTS):
            part = int.from_bytes(look[LOOK_PARTS_AT + index * 4:][:4], 'little')
            if part in keys:
                item['parts'][kind] = '@' + keys[part]
                used_parts.add(part)
            elif part_id.valid(part) and not part_id.wildcard(part):
                notes.append(f'the look {character} has the {kind} {part_id.name(part)}, which is not in the package: it must be one of the game\'s')
        items.append(item)
    if options.look:
        notes += [f'no look uses {part_id.name(part)}' for part in keys if part not in used_parts]
    return items, sources, notes


def convert(options):
    folder = options.project
    if not options.download.exists():
        raise PackError(f'{options.download} not found')
    existing = load_project(folder) if (folder / 'project.json').is_file() else None
    if existing and (options.version is None or version_of(options.version) <= version_of(existing['version'])):
        raise PackError(f'the project has version {existing["version"]}, give the new one a higher --version')
    project = start_project(folder, options)
    game = game_files()
    with tempfile.TemporaryDirectory(prefix='modpack_') as temporary:
        download = options.download
        if download.is_file():
            unpack(download, Path(temporary))
            download = Path(temporary)
        files = gather(download)
        made, sources, notes = character_items(files, options, project['items'])
        files = {path: file for path, file in files.items() if file not in sources.values()}
        placed, rest = choose(files, options.variant) if files else ({}, {})
        result, left_out = {}, []
        for path, file in placed.items():
            if path.upper() in game:
                result[game[path.upper()]] = (file, 'replace')
            elif options.allow_new and game_path(path):
                result[path] = (file, 'new')
            else:
                left_out.append(f'{path}: not a file of the game' + ('' if options.allow_new else ' (--allow-new takes it as a new one)'))
        # files without a folder: the game has most names once
        by_name = {}
        for path in game.values():
            by_name.setdefault(PurePosixPath(path).name.upper(), []).append(path)
        for path, file in rest.items():
            places = by_name.get(file.name.upper(), [])
            if placed or len(places) != 1 or places[0] in result:
                left_out.append(f'{path}: ' + (f'the game has {len(places)} files of this name' if len(places) > 1 else
                                               'in the download twice, see --variant' if places and places[0] in result else
                                               'outside the mod\'s DOF folder' if placed else 'not a file of the game'))
            else:
                result[places[0]] = (file, 'replace')
        if not result and not made:
            raise PackError('nothing in the download is a file of the game:\n  ' + '\n  '.join(left_out[:20]))

        # an item keeps its key as long as its path stays
        old_keys = {item['path'].upper(): item['key'] for item in project['items'] if item['type'] == 'file'}
        items, taken = [], {old_keys[path.upper()] for path in result if path.upper() in old_keys} | {item['key'] for item in made}
        for path in sorted(result):
            key = old_keys.get(path.upper())
            if key is None:
                key = key_for(path, taken)
                taken.add(key)
            items.append({'key': key, 'type': 'file', 'path': path, 'file': f'files/{path}', 'place': result[path][1]})
        items += made
        # these are written by hand, no download has them
        by_hand = [item for item in project['items'] if item['type'] in ('rows', 'character', 'ship_line', 'ex_fusion', 'battle_fusion', 'transformation', 'move', 'move_fusion')]
        if inside_files := [file for item in by_hand for file in item_files(item).values() if file.startswith('files/')]:
            raise PackError(f'{inside_files[0]} is a file of a character, and "files" is replaced: keep it in another folder')
        if same := {item['key'] for item in by_hand} & {item['key'] for item in items}:
            raise PackError(f'two items would have the key {min(same)}')
        items += by_hand
        for item in made:
            for field, file in item_files(item).items():
                item[field] = f'files/{file}'
        fresh = folder / 'files.new'
        if fresh.exists():
            shutil.rmtree(fresh)        # ours, left by a run that was stopped
        for path, file in [(path, file) for path, (file, _) in result.items()] + list(sources.items()):
            target = fresh / path
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(file, target)
    if (folder / 'files').exists():
        previous = folder / 'files.previous'
        if previous.exists():
            shutil.rmtree(previous)
        (folder / 'files').rename(previous)
    fresh.rename(folder / 'files')
    project['items'] = items
    save_project(folder, project)
    print(f'{folder}: {project["name"]} {project["version"]}, id {project["id"]}')
    for item in items:
        print(f'  {describe(item)}')
    for note in notes:
        print(f'note: {note}')
    if left_out:
        print('left out:\n  ' + '\n  '.join(left_out))


# ---- packing -----------------------------------------------------------------------------------------------------------

def packages_in(folder):
    """The packages in a folder; zips that are none are told about."""
    found = []
    for path in sorted(folder.glob('*.zip')) if folder.is_dir() else []:
        try:
            found.append(Package(path))
        except PackError as error:
            print(f'warning: {error}')
    return found


def file_name(project):
    name = re.sub(r'[^A-Za-z0-9]+', '_', project['name']).strip('_') or project['id'][:8]
    return f'{name}-{project["version"]}.zip'


def write_package(project, read, path):
    """The zip, the same bytes for the same content."""
    with zipfile.ZipFile(path, 'w', zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        def add(name, data):
            entry = zipfile.ZipInfo(name, (1980, 1, 1, 0, 0, 0))
            entry.compress_type = zipfile.ZIP_DEFLATED
            archive.writestr(entry, data)
        add('mod.json', json.dumps(project, indent=2, ensure_ascii=False) + '\n')
        for file in dict.fromkeys(file for item in project['items'] for file in item_files(item).values()):
            add(file, read(file))


def pack(options):
    folder, out = options.project, options.out
    project = load_project(folder)
    for item in project.get('items', []):
        for file in item_files(item).values() if isinstance(item, dict) else []:
            if isinstance(file, str) and not game_path(file):
                raise PackError(f'{file!r}: must be a plain path in the project')
    present = {path for path, file in gather(folder).items() if file.stat().st_size <= MAX_FILE}
    validate(project, present)
    if not project['items']:
        raise PackError('the project has no items')
    game = game_files()
    for item in project['items']:
        if item['type'] != 'file':
            continue
        if item['place'] == 'replace' and item['path'].upper() not in game:
            raise PackError(f'{item["path"]} is not a file of the game: "place" must be "new", or the path is wrong')
        if item['place'] == 'new' and item['path'].upper() in game:
            raise PackError(f'{item["path"]} is a file of the game: "place" must be "replace"')
    listed = {file for item in project['items'] for file in item_files(item).values()}
    for path in sorted(present - listed):
        if path.startswith('files/'):
            print(f'warning: {path} is in no item, it is not packed')
    out.mkdir(parents=True, exist_ok=True)
    target = out / file_name(project)
    earlier = [package for package in packages_in(out) if package.id == project['id']]
    if target.exists() and all(package.path != target for package in earlier):
        raise PackError(f'{target} exists and is not a package of this mod')
    temporary = target.with_suffix('.tmp')
    try:
        write_package(project, lambda file: (folder / file).read_bytes(), temporary)
        made = Package(temporary)
        for other in earlier:
            if other.version == made.version and other.content() != made.content():
                raise PackError(f'{other.path} has the same version and other content: raise "version" in {folder / "project.json"}')
        if older := [package for package in earlier if package.version < made.version]:
            last = max(older, key=lambda package: package.version)
            if gone := {item['key'] for item in last.items} - {item['key'] for item in made.items}:
                print(f'warning: in {last.title} but no longer here (renamed?): {", ".join(sorted(gone))}')
        os.replace(temporary, target)
    finally:
        temporary.unlink(missing_ok=True)
    digest = hashlib.sha256(target.read_bytes()).hexdigest()
    print(f'{target}: {made.title}, {len(made.items)} items, {target.stat().st_size} bytes\n  id {made.id}\n  SHA-256 {digest}')


def check(options):
    package = Package(options.package)
    package.check_contents()
    print(f'{package.title}, id {package.id}, for game {package.instructions["game"]}')
    for item in package.items:
        print(f'  {describe(item)}')


# ---- a data folder's mods ----------------------------------------------------------------------------------------------

class Library:
    """<data>/mods: the packages and mods.json, read the way packages.rs does."""

    def __init__(self, data):
        if not data.is_dir():
            raise PackError(f'{data} is not a folder')
        self.folder = data / 'mods'
        self.order_file = self.folder / 'mods.json'
        self.slots_file = data / SLOTS
        self.versions = {}
        for package in packages_in(self.folder):
            self.versions.setdefault(package.id, []).append(package)
        # the game uses the highest version, the first file when there are two of it
        self.packages = {key: max(found, key=lambda package: package.version) for key, found in self.versions.items()}
        self.entries = self.read_order()
        for key in self.packages:
            if key not in {entry['id'] for entry in self.entries}:
                self.entries.append({'id': key, 'enabled': True})

    def read_order(self):
        if not self.order_file.is_file():
            return []
        try:
            order = json.loads(self.order_file.read_text(encoding='utf-8-sig'))
            if order['format'] != FORMAT:
                raise PackError(f'{self.order_file} has format {order["format"]}, this tool knows {FORMAT}')
            entries = []
            for entry in order['mods']:
                entries.append({'id': str(entry['id']), 'enabled': bool(entry.get('enabled', True))})
                if place := entry.get('place'):
                    if not set(place.values()) <= {'new', 'replace'}:
                        raise PackError(f'{self.order_file}: "place" of {entry["id"]} is not new or replace')
                    entries[-1]['place'] = dict(place)
            return entries
        except (ValueError, KeyError, TypeError, AttributeError) as error:
            raise PackError(f'{self.order_file} can\'t be read ({error}): correct or delete it') from error

    def save(self):
        self.folder.mkdir(exist_ok=True)
        write_text(self.order_file, json.dumps({'format': FORMAT, 'mods': self.entries}, indent=2) + '\n')

    def slots(self):
        """{(mod id, item's key): what the game has given it}: the name of a part, or a text about a character or a fusion"""
        if not self.slots_file.is_file():
            return {}
        try:
            slots = json.loads(self.slots_file.read_text(encoding='utf-8-sig'))
            return {(slot['mod'], slot['key']): slot['part'] for slot in slots['parts']} \
                | {(slot['mod'], slot['key']): f'character {slot["id"]}, No. {character_number(slot["id"])}' for slot in slots.get('characters', [])} \
                | {(slot['mod'], slot['key']): f'EX fusion {place} after the game\'s' for place, slot in enumerate(slots.get('fusions', []), 1)}
        except (ValueError, KeyError, TypeError) as error:
            raise PackError(f'{self.slots_file} can\'t be read ({error}); don\'t delete it, saves need its numbers') from error

    def find(self, text):
        """The place in the order of the mod with this name or start of id."""
        found = [index for index, entry in enumerate(self.entries) if entry['id'] in self.packages
                 and (self.packages[entry['id']].name.lower() == text.lower() or entry['id'].startswith(text.lower()))]
        if len(found) != 1:
            raise PackError(f'{"several mods are" if found else "no mod is"} called {text!r}, see "list"')
        return found[0]

    def show(self):
        shown = [entry for entry in self.entries if entry['id'] in self.packages]
        if not shown:
            print(f'no mods in {self.folder}')
            return
        winners, conflicts, slots = {}, [], self.slots()
        for number, entry in enumerate(shown, 1):
            package = self.packages[entry['id']]
            print(f'{number:3} {"on " if entry["enabled"] else "off"} {package.title:40} {package.id[:8]}  {len(package.items)} items  {package.path.name}')
            for other in self.versions[entry['id']]:
                if other is not package:
                    print(f'        not used, the same mod: {other.path.name}')
            places = entry.get('place', {})
            for item in package.items:
                if item['type'] == 'part':
                    replaces = 'replace' in item and places.get(item['key'], item.get('place', 'new')) == 'replace'
                    number = f'replaces {item["replace"]}' if replaces else slots.get((package.id, item['key']), 'a new part, numbered at the next start')
                    print(f'        {item["key"]}: {number}')
                elif item['type'] == 'character' and 'like' in item:
                    given = slots.get((package.id, item['key']), 'a new character, numbered at the next start')
                    print(f'        {item["key"]}: {given if item.get("listed", True) else given.split(",")[0] + ", not in the list"}')
                elif (package.id, item['key']) in slots:
                    print(f'        {item["key"]}: {slots[package.id, item["key"]]}')
            if entry['enabled']:
                for item in package.items:
                    for claim in claims(item, places.get(item['key'])):
                        if (before := winners.get(claim)) and before is not package:
                            conflicts.append((item.get('path', claim), before.title, package.title))
                        winners[claim] = package
        for path, loser, winner in conflicts:
            print(f'conflict: {path} is in {loser} and {winner}, {winner} wins')


def install(options):
    library = Library(options.data)
    package = Package(options.package)
    package.check_contents()
    installed = library.versions.get(package.id, [])
    newest = library.packages.get(package.id)
    if newest and package.version < newest.version and not options.older:
        raise PackError(f'{newest.title} is installed, this is older: {package.title} (--older puts it in anyway)')
    if newest and package.version == newest.version and package.content() != newest.content():
        print(f'warning: {newest.title} is installed with other content under the same version, it is replaced')
    library.folder.mkdir(exist_ok=True)
    target = library.folder / file_name(package.instructions)
    if target.exists() and all(other.path != target for other in installed):
        target = target.with_stem(f'{target.stem}-{package.id[:8]}')
    if package.path.resolve() != target.resolve():
        temporary = target.with_suffix('.tmp')
        shutil.copyfile(package.path, temporary)
        os.replace(temporary, target)
    for other in installed:
        if other.path.resolve() != target.resolve():
            other.path.unlink()
    if not any(entry['id'] == package.id for entry in library.entries):
        library.entries.append({'id': package.id, 'enabled': True})
    library.save()
    print(f'{"updated from " + newest.title + " to" if newest else "installed"} {package.title}')
    Library(options.data).show()


def change_order(options):
    library = Library(options.data)
    index = library.find(options.mod)
    entry = library.entries[index]
    package = library.packages[entry['id']]
    if options.command == 'remove':
        for version in library.versions[entry['id']]:
            version.path.unlink()
        del library.entries[index]
        print(f'removed {package.title}')
    elif options.command in ('enable', 'disable'):
        entry['enabled'] = options.command == 'enable'
    elif options.command == 'place':
        item = next((item for item in package.items if item['key'] == options.key and item['type'] == 'part'), None)
        if not item or 'replace' not in item:
            raise PackError(f'{package.title} has no part {options.key} that can also replace one')
        entry.setdefault('place', {})[options.key] = options.where
    else:
        # past the neighbour that is there, entries of mods that are gone don't count
        present = [place for place, other in enumerate(library.entries) if other['id'] in library.packages]
        at = present.index(index)
        to = {'up': max(at - 1, 0), 'down': min(at + 1, len(present) - 1), 'top': 0, 'bottom': len(present) - 1}[options.where]
        library.entries.insert(present[to], library.entries.pop(index))
    library.save()
    Library(options.data).show()


def show_list(options):
    Library(options.data).show()


def main():
    parser = argparse.ArgumentParser(usage=__doc__, add_help=False)
    parser.error = lambda message: (_ for _ in ()).throw(PackError(f'{message}\n(python modkit/modpack.py without arguments shows the help)'))
    commands = parser.add_subparsers(dest='command', required=True)

    def command(name, action, *arguments):
        made = commands.add_parser(name, add_help=False)
        made.error = parser.error
        made.set_defaults(action=action)
        for argument, kind in arguments:
            made.add_argument(argument, type=kind)
        return made

    making = command('new', new, ('project', Path)), command('convert', convert, ('download', Path), ('project', Path))
    for made in making:
        for field in (*TEXTS, 'version'):
            made.add_argument('--' + field.replace('_', '-'))
        made.add_argument('--from', dest='from_package', type=Path)
    making[1].add_argument('--variant')
    making[1].add_argument('--allow-new', action='store_true')
    making[1].add_argument('--part', action='append')
    making[1].add_argument('--look', action='append')
    making[1].add_argument('--tables', type=Path)
    command('pack', pack, ('project', Path), ('out', Path))
    command('check', check, ('package', Path))
    command('install', install, ('data', Path), ('package', Path)).add_argument('--older', action='store_true')
    command('list', show_list, ('data', Path))
    for name in ('remove', 'enable', 'disable'):
        command(name, change_order, ('data', Path), ('mod', str))
    command('move', change_order, ('data', Path), ('mod', str)).add_argument('where', choices=('up', 'down', 'top', 'bottom'))
    choice = command('place', change_order, ('data', Path), ('mod', str), ('key', str))
    choice.add_argument('where', choices=('new', 'replace'))
    options = parser.parse_args()
    options.action(options)


if __name__ == '__main__':
    if len(sys.argv) < 2:
        raise SystemExit(__doc__)
    try:
        main()
    except (PackError, OSError) as problem:
        raise SystemExit(f'error: {problem}')
