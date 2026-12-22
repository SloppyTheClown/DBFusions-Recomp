"""Build changed game files (one test set per folder) and start the PC port with them.

Usage: python mods/character_limit/mod_files.py build             make all sets in <assets>/mods/<set>/
       python mods/character_limit/mod_files.py boot <set> [n]    run the port without a window for n frames (default 3000), with the
                                             set's save and without one; exit 1 if the game crashes
       python mods/character_limit/mod_files.py play <set>        start the game with that set
       python mods/character_limit/mod_files.py exe <set>         make the program of a set with its own code.bin (about 4 min); again
                                             after every change of that code.bin, else "play" uses a slow mode
       python mods/character_limit/mod_files.py new-save <set>    set the set's save aside, so the game starts a new one
Sets:
  repack      nothing changed: root.jarc and system.jarc rebuilt and stored uncompressed
  ex_fusion   one more EX fusion: Krillin + Yamcha = Rappa (no retail fusion uses that pair)
  limit_800   base_param with 2048 records, a 2048-entry save array, the special entries' icons under
              their new numbers, and the code.bin of build_code.py 0x800;
              a save of the normal game can be put in, the port converts it

A set is a complete data folder for the port (its --data option): mods and save together. The player's own folder,
Documents/DbFusions, is never written. "boot" and "play" first bring its mod packages, their order and slots.json into the set, so
install, enable and move them there as for the normal game (modkit/modpack.py). "build" keeps a save that a set already has.
Output is game data: never commit it.
"""
import datetime
import hashlib
import json
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
import port_paths  # noqa: E402
import cpk_pack  # noqa: E402
import jarc_pack  # noqa: E402
from cpk import Cpk  # noqa: E402

BASE_GAME = port_paths.ROMS / 'extracted' / '1.0.0' / 'romfs' / 'DOF.cpk'          # read only
SOURCE = port_paths.ROMS / 'extracted' / '2.2.0' / 'romfs' / 'DOF_patch.cpk'     # read only
OUTPUT = port_paths.ASSETS / 'mods'
GAME = port_paths.RELEASE / 'game'
# The build without our functions: what is seen then comes from the changed files and code.bin alone.
PORT = GAME / 'DragonBallFusions.exe'
GAME_CODE_ONLY = {**os.environ, 'FUSIONS_OVERRIDE': 'original'}  # the sets run without our functions (glue/glue_runtime.h)
ROM = GAME / 'Dragon Ball Fusions (USA) (Decrypted).3ds'
TITLE = '00040000001AA900'
# Zakuro's mods.rs: <data>/mods/<title id>/romfs replaces files of the game and of its update, exefs/code.bin the code.
CPK_IN_SET = Path('mods') / TITLE / 'romfs' / 'DOF_patch.cpk'
CODE_IN_SET = Path('mods') / TITLE / 'exefs' / 'code.bin'
SAVE_IN_SET = Path('user') / 'savedata'
# The player's packages, and in the set the names of the zips that were brought from there.
PLAYER_MODS = Path(os.environ.get('DBF_PLAYER_DATA') or Path.home() / 'Documents' / 'DbFusions') / 'mods'
ORDER, BROUGHT, SLOTS = 'mods.json', 'from_player.json', 'slots.json'
# boot: two runs at once in the interpreter took about 0.014 s per frame (2026-12-18); twice that and more is a hang.
HANG_SECONDS, HANG_SECONDS_PER_FRAME = 30, 0.03
# A copy of the old test save: 277 characters, Krillin and Yamcha among them. Made 2026-12-18 from the Azahar test.
SAVE_SEED = port_paths.OLD_SAVE
LIMIT_SET = 'limit_800'
# The port with the set's code.bin recompiled into it; beside it the SHA-1 of that code.bin.
EXE_IN_SET, EXE_CODE_IN_SET = Path('DragonBallFusions_mod.exe'), Path('DragonBallFusions_mod.code.sha1')
PORT_SCRIPT = port_paths.PORT / 'scripts/port.sh'
PORT_FOLDER = port_paths.WORK / 'limit/port'       # local disk; about 3 GB
SETS_WITH_OLD_SAVE = ('repack', 'ex_fusion')
CODE_FOLDER = port_paths.WORK / 'limit/code'       # where build_code.py writes

ROOT_JARC, SYSTEM_JARC = 'pac/root.jarc', 'pac/system.jarc'
BASE_PARAM = 'chara/param/base_param.bin'
EX_FUSION = 'battle/pac/ex_fusion_chara_no_param.bin'
CHARACTER_SAVE = 'savedata/character.jprm'
ICON = 'ui/picture/char_icon_{:04}.jtex'
SPECIAL_ICONS = 0x25        # the highest icon in DOF.cpk is 1124 = retail limit 1088 + 0x24

# record sizes of the game's tables, and what the 0x800 code expects.
BASE_RECORD, RETAIL_LIMIT, NEW_LIMIT = 0x54, 0x440, 0x800
EX_RECORD = 0x4C
# Retail records 1034..1087 are fillers nobody uses; 1087 is the one copied.
FILLER_RECORD, FIRST_RETAIL_FILLER = 1087, 1034
# Ids for the new fillers (0x5200..0x8DF0): above the retail normal ids (highest 0x5110), below the giant 0x9000
# (battle/pac/chara_param_giant.bin) and the fusions (0x10000 on), and clear of the special values 58FFF4
# rejects (bits 0x80000, 0x200000, 0x300000, 0x800000).
FIRST_NEW_ID, ID_STEP = 0x5200, 0x10
OWNED_ARRAY, OWNED_ENTRY = 0x622B6251, 0x10     # save-layout.md: one entry per character index
JPRM_HEADER, JPRM_ROW, JPRM_BLOCK = 12, 16, 5   # jprm.py; type 5 = block of bytes, value = its offset
KRILLIN, YAMCHA, RAPPA = 0x250, 0x260, 0x4040
LEVEL_OF_CHARACTER_1 = 1                        # fusion condition type (discord-resources.md)


class ModError(Exception):
    pass


def grow_base_param(data, limit=NEW_LIMIT):
    """base_param padded to exactly `limit` records with copies of a retail filler under unused ids."""
    if len(data) != RETAIL_LIMIT * BASE_RECORD:
        raise ModError(f'base_param has {len(data)} bytes, expected {RETAIL_LIMIT * BASE_RECORD}')
    used = {struct.unpack_from('<I', data, at)[0] for at in range(0, len(data), BASE_RECORD)}
    filler = data[FILLER_RECORD * BASE_RECORD:(FILLER_RECORD + 1) * BASE_RECORD]
    out = bytearray(data)
    for number in range(limit - RETAIL_LIMIT):
        new_id = FIRST_NEW_ID + number * ID_STEP
        if new_id in used or new_id >= 0x9000:
            raise ModError(f'filler id {new_id:X} is not free')
        out += struct.pack('<I', new_id) + filler[4:]
    return bytes(out)


def grow_save_field(data, field, new_size):
    """jPRM with one block field enlarged (zero bytes added at its end) and the blocks after it moved."""
    magic, total, _, count = struct.unpack_from('<4sIHH', data)
    if magic != b'jPRM' or total != len(data):
        raise ModError('not a jPRM file, or its size is wrong')
    if not 0 < new_size <= 0xFFFF:              # the row keeps the size in a u16 (read with ldrh in 141CB4)
        raise ModError(f'size {new_size:X} does not fit the u16 in the row')
    blocks_at = JPRM_HEADER + count * JPRM_ROW
    rows = [struct.unpack_from('<IHHII', data, JPRM_HEADER + i * JPRM_ROW) for i in range(count)]
    matching = [r for r in rows if r[0] == field and r[1] == JPRM_BLOCK]
    if len(matching) != 1:
        raise ModError(f'field {field:08X} found {len(matching)} times')
    old_size, start = matching[0][2], matching[0][3]
    added = new_size - old_size
    if added < 0 or added % 4:
        raise ModError('a field can only grow, by a multiple of 4')
    end = blocks_at + start + old_size
    out = bytearray(data[:end] + bytes(added) + data[end:])
    struct.pack_into('<I', out, 4, len(out))
    for i, (crc, kind, size, value, extra) in enumerate(rows):
        if crc == field:
            size = new_size
        elif kind == JPRM_BLOCK and value > start:
            value += added
        struct.pack_into('<IHHII', out, JPRM_HEADER + i * JPRM_ROW, crc, kind, size, value, extra)
    return bytes(out)


def add_ex_fusion(data, result=RAPPA, first=KRILLIN, second=YAMCHA):
    """EX fusion table with one record at the end. The end matters: for the created character (ingredient 0) the
    save keeps 'already fused' bits by position in the table (590F40), so inserting would shift them."""
    if len(data) % EX_RECORD:
        raise ModError('EX fusion table is not a whole number of records')
    records = [data[at:at + EX_RECORD] for at in range(0, len(data), EX_RECORD)]
    if any({first, second} == set(struct.unpack_from('<II', r, 4)) for r in records):
        raise ModError('that pair already has an EX fusion')
    # Skill and rank from the retail fusion with this result; red energy 1; condition: level 1 or higher.
    model = next(r for r in records if struct.unpack_from('<I', r)[0] == result)
    skill, rank = struct.unpack_from('<I', model, 0xC)[0], struct.unpack_from('<H', model, 0x1A)[0]
    record = struct.pack('<4I6H2I', result, first, second, skill, 1, 0, 0, 0, 0, rank, LEVEL_OF_CHARACTER_1, 1)
    return data + record.ljust(EX_RECORD, b'\0')


def special_icons():
    """{new path: icon}. The game loads ui/picture/char_icon_<index>.jtex (format string at 37F068, 37F41C, 37FF1C).

    The indexes from the limit on (race cards of the creation screen, ...) move up with the limit, so their icons
    are needed again under the new numbers. Retail has none for +0D, +0F and +11."""
    cpk = Cpk(BASE_GAME)
    try:
        found = {n: ICON.format(RETAIL_LIMIT + n) for n in range(SPECIAL_ICONS)}
        icons = {ICON.format(NEW_LIMIT + n): cpk.read(path) for n, path in found.items() if path in cpk.files}
    finally:
        cpk.file.close()
    if len(icons) != SPECIAL_ICONS - 3:
        raise ModError(f'found {len(icons)} icons of special entries, expected {SPECIAL_ICONS - 3}')
    return icons


def contents():
    """{set: {path in the CPK: new bytes}}"""
    cpk = Cpk(SOURCE)
    try:
        root, system = cpk.read(ROOT_JARC), cpk.read(SYSTEM_JARC)
    finally:
        cpk.file.close()
    fusion = {EX_FUSION: add_ex_fusion(jarc_pack.read_path(root, EX_FUSION))}
    base = {BASE_PARAM: grow_base_param(jarc_pack.read_path(root, BASE_PARAM))}
    save = {CHARACTER_SAVE: grow_save_field(jarc_pack.read_path(system, CHARACTER_SAVE), OWNED_ARRAY,
                                            NEW_LIMIT * OWNED_ENTRY)}
    return {
        'repack': {ROOT_JARC: jarc_pack.rebuild(root), SYSTEM_JARC: jarc_pack.rebuild(system)},
        'ex_fusion': {ROOT_JARC: jarc_pack.rebuild(root, fusion)},
        'limit_800': {ROOT_JARC: jarc_pack.rebuild(root, base), SYSTEM_JARC: jarc_pack.rebuild(system, save)},
    }


def build_limit_code():
    """code.bin with the raised limit."""
    done = subprocess.run([sys.executable, str(Path(__file__).with_name('build_code.py')), hex(NEW_LIMIT)],
                          capture_output=True, text=True)
    if done.returncode:
        raise ModError('build_code.py failed: ' + (done.stdout + done.stderr)[-600:])
    return (CODE_FOLDER / 'code.bin').read_bytes()


def write(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)


def seed_save(folder):
    target = folder / SAVE_IN_SET / TITLE
    if target.exists():
        return 'save kept'
    files = sorted(SAVE_SEED.glob('*.jprm'))
    if len(files) != 4:
        raise ModError(f'{SAVE_SEED}: expected 4 save files, found {len(files)}')
    for file in files:
        write(target / file.name, file.read_bytes())
    return 'old test save copied in'


def build():
    for name, files in contents().items():
        folder = OUTPUT / name
        additions = special_icons() if name == LIMIT_SET else {}
        write(folder / CPK_IN_SET, cpk_pack.replace(SOURCE, files, additions))
        if name in SETS_WITH_OLD_SAVE:
            note = seed_save(folder)
        else:
            write(folder / CODE_IN_SET, build_limit_code())
            note = 'code.bin with the raised limit, no save made'
        print(f'{folder}: {", ".join(files)}; {note}')


def code_sha1(folder):
    return hashlib.sha1((folder / CODE_IN_SET).read_bytes()).hexdigest()


def build_exe(name):
    """The port with the set's code.bin recompiled: 10100 frames in 5 s instead of 72 s (2026-12-18)."""
    folder = OUTPUT / name
    if not (folder / CODE_IN_SET).is_file():
        raise ModError(f'{name} has no code.bin of its own; it runs in the normal program')
    git = shutil.which('git')
    # git is in cmd\, bin\ or mingw64\bin\ of Git's folder; a plain "bash" could be WSL's
    bash = next((path for path in (up / 'bin' / 'bash.exe' for up in Path(git or '.').parents) if path.is_file()), None)
    if not bash:
        raise ModError('Git Bash not found')
    log = PORT_FOLDER.with_name('port_build.log')
    log.parent.mkdir(parents=True, exist_ok=True)
    sha1 = code_sha1(folder)
    settings = {key: value for key, value in os.environ.items() if key != 'RECOMP_OVERRIDES'}
    settings.update(RECOMP_PORT=PORT_FOLDER.as_posix(), GAME_CODE=(folder / CODE_IN_SET).as_posix(),
                    PORT_VERSIONS='2.2.0')  # the changed code.bin is this version's
    with log.open('wb') as output:
        done = subprocess.run([str(bash), PORT_SCRIPT.as_posix()], env=settings, stdout=output, stderr=output)
    built = PORT_FOLDER / 'target' / 'release' / 'dragon-ball-fusions.exe'
    if done.returncode or not built.is_file():
        raise ModError(f'the build failed, see {log}')
    shutil.copy2(built, folder / EXE_IN_SET)
    write(folder / EXE_CODE_IN_SET, sha1.encode())
    print(f'{folder / EXE_IN_SET}: made from code.bin {sha1}')


def own_exe(folder):
    """The set's own program if it was made from its present code.bin."""
    made_from = folder / EXE_CODE_IN_SET
    if (folder / EXE_IN_SET).is_file() and made_from.is_file() and made_from.read_text().strip() == code_sha1(folder):
        return folder / EXE_IN_SET
    return None


def command_line(name, *options, data=None):
    """A set with its own code.bin needs the program made from it, or else the port's interpreter (slow: fps drops).

    The normal program would interpret only the changed functions and run the rest recompiled, and then the game hangs
    about 18 s after the start once a save is loaded, even when the change is one instruction that does nothing
    (register move in 0x5914A8, 2026-12-18)."""
    folder = OUTPUT / name
    for needed in (folder / CPK_IN_SET, PORT, ROM):
        if not needed.is_file():
            raise ModError(f'{needed} not found (sets: repack, ex_fusion, limit_800; make them with "build")')
    program = [str(PORT)]
    if (folder / CODE_IN_SET).is_file():
        if own_exe(folder):
            program = [str(own_exe(folder))]
        else:
            print(f'{name}: slow mode, its own program is missing or old (make it with "exe {name}")')
            program.append('--interpreter')
    return [*program, '--data', str(data or folder), *options, str(ROM)]


def bring_packages(name):
    """The set's mods folder gets the player's zips and mods.json; zips that are gone there go here too. Zips put into
    the set by hand stay."""
    source, target = PLAYER_MODS, OUTPUT / name / 'mods'
    list_file = target / BROUGHT
    before = json.loads(list_file.read_text(encoding='utf-8')) if list_file.is_file() else []
    zips = sorted(p for p in source.glob('*') if p.suffix.lower() == '.zip' and p.is_file()) if source.is_dir() else []
    for old in set(before) - {p.name for p in zips}:
        (target / Path(old).name).unlink(missing_ok=True)
    for path in zips:
        there = target / path.name
        if not there.is_file() or (there.stat().st_size, int(there.stat().st_mtime)) != (path.stat().st_size, int(path.stat().st_mtime)):
            shutil.copy2(path, there)
    if (source / ORDER).is_file():
        shutil.copy2(source / ORDER, target / ORDER)
    # the numbers of new parts: the same as in the player's game as long as the set has given out none itself
    slots, own_slots = source.parent / SLOTS, target.parent / SLOTS
    if slots.is_file() and not own_slots.is_file():
        shutil.copy2(slots, own_slots)
    list_file.write_text(json.dumps([p.name for p in zips], indent=2), encoding='utf-8')
    print(f'{name}: {len(zips)} mod packages from {source}')


def boot(name, frames):
    """Headless runs. They show that the files load and nothing crashes, not that the screens are right.

    Loading a save runs code that a first start does not (limit_800 crashed only there), so both are tried.
    Each run gets a copy of the set, which leaves the set's own save alone."""
    command_line(name)      # complains if something is missing
    bring_packages(name)
    runs = ['new save'] + (['with save'] if (OUTPUT / name / SAVE_IN_SET).is_dir() else [])
    with tempfile.TemporaryDirectory(dir=OUTPUT) as scratch, ThreadPoolExecutor() as pool:
        crashed = [run for run, bad in zip(runs, pool.map(
            lambda run: boot_once(name, run, frames, Path(scratch) / run.replace(' ', '_')), runs)) if bad]
    if 'with save' not in runs:
        print(f'{name}: has no save yet, so loading one was NOT tested')
    if crashed:
        raise ModError(f'{name} crashed: ' + ', '.join(crashed))


def boot_once(name, run, frames, folder):
    """True if the game crashed."""
    shutil.copytree(OUTPUT / name / 'mods', folder / 'mods', copy_function=os.link)     # same files, no copy
    if run == 'with save':
        shutil.copytree(OUTPUT / name / SAVE_IN_SET, folder / SAVE_IN_SET)
    command = command_line(name, '--mute', '--headless', str(frames), data=folder)
    try:
        done = subprocess.run(command, cwd=GAME, env=GAME_CODE_ONLY, capture_output=True, text=True, encoding='utf-8', errors='replace',
                              timeout=HANG_SECONDS + frames * HANG_SECONDS_PER_FRAME)
    except subprocess.TimeoutExpired:       # run() has ended the port
        print(f'{name}, {run}: HANGS, stopped')
        return True
    text = re.sub(r'\x1b\[[0-9;]*m', '', done.stdout + done.stderr)
    log = OUTPUT / f'boot_{name}_{folder.name}.txt'
    log.write_text(text, encoding='utf-8')
    # The port exits 0 when the game inside it crashes; only its log says so.
    bad = done.returncode != 0 or re.search(r'fatal errors?:|undefined instruction', text, re.I) is not None
    lines = [f'{name}, {run}: {"CRASHED" if bad else "ok"}, exit {done.returncode}, log {log}']
    wanted = re.compile(r'mods|linked|changed|panic|fatal|abort|undefined|unmapped|ERROR|interpreted|update to', re.I)
    for line in [l for l in text.splitlines() if wanted.search(l)][:20]:
        lines.append('  ' + line[:220])
    print('\n'.join(lines))
    return bad


def new_save(name):
    save = OUTPUT / name / SAVE_IN_SET
    if not save.is_dir():
        raise ModError(f'{name} has no save')
    kept = save.with_name('savedata_' + datetime.datetime.now().strftime('%Y-%m-%d_%H%M%S'))
    save.rename(kept)
    print(f'old save kept as {kept}; the game will start a new one')


def main():
    command, rest = (sys.argv[1] if len(sys.argv) > 1 else ''), sys.argv[2:]
    if command == 'build' and not rest:
        build()
    elif command == 'boot' and len(rest) in (1, 2):
        boot(rest[0], int(rest[1]) if len(rest) == 2 else 3000)
    elif command == 'play' and len(rest) == 1:
        command = command_line(rest[0])
        bring_packages(rest[0])
        subprocess.Popen(command, cwd=GAME, env=GAME_CODE_ONLY)
    elif command == 'exe' and len(rest) == 1:
        build_exe(rest[0])
    elif command == 'new-save' and len(rest) == 1:
        new_save(rest[0])
    else:
        raise SystemExit(__doc__)


if __name__ == '__main__':
    try:
        main()
    except (ModError, cpk_pack.CpkError, jarc_pack.JarcError, OSError, subprocess.TimeoutExpired) as error:
        raise SystemExit(f'error: {error}')
