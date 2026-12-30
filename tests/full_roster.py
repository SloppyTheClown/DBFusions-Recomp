"""Makes the data for a game with every character place in use: a package with a new character for each, and a save that owns them all.

    python tests/full_roster.py <save folder> <new folder>

<save folder>: the four files of a save past the tutorial, only read. <new folder> gets mods/ and savedata/, for tests/screen_runs.py.
Each new character has a fusion with the hero (the loader makes it), so the hero's list is as long as it can get.
"""
import shutil
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import port_paths  # noqa: E402, F401
import ex_save  # noqa: E402
import modpack  # noqa: E402
from grown_files import BASE_PARAM, DEFAULT_LIMIT, ROOT_JARC  # noqa: E402
from modpack_parts_test import with_items  # noqa: E402
import jarc_pack  # noqa: E402
from cpk import Cpk  # noqa: E402

TITLE = '00040000001AA900'
FIRST_FILLER, NEVER_USED = 1034, 1087
LIKE = 60           # so many characters of the game are copied in turn, so the list isn't one face


def main():
    if len(sys.argv) != 3:
        raise SystemExit(__doc__)
    source, out = map(Path, sys.argv[1:])
    if out.exists():
        raise SystemExit(f'error: {out} exists already')
    records = jarc_pack.read_path(Cpk(modpack.GAME_CPKS[1]).read(ROOT_JARC), BASE_PARAM)
    base_ids = [struct.unpack_from('<I', records, at)[0] for at in range(0, len(records), 0x54)]
    numbers = [number for number in range(FIRST_FILLER, DEFAULT_LIMIT) if number != NEVER_USED]
    (out / 'mods').mkdir(parents=True)
    with_items(out / 'mods/full.zip', 1, [{'key': f'c{number}', 'type': 'character', 'like': hex(base_ids[10 + number % LIKE]), 'name': f'New {number}'}
                                         for number in numbers])

    save = ex_save.Save(source)
    if len(save.entries) == ex_save.RETAIL_LIMIT:
        ex_save.join(save, ex_save.read_extra(source), DEFAULT_LIMIT)
    order = max(save.orders().values()) + 1
    for number in numbers:
        if number not in save.orders():
            save.entries[number] = struct.pack('<I3HHI', 0x30000, 0xFFFF, 0xFFFF, 0xFFFF, order, 1)
            order += 1
    save.store_entries()
    extra = ex_save.split(save)
    target = out / 'savedata' / TITLE
    target.mkdir(parents=True)
    for name, file in save.files.items():
        (target / name).write_bytes(file.bytes())
    (target / ex_save.EX_NAME).write_bytes(extra.bytes())
    for file in source.parent.glob(source.name + '.*'):     # how the save was formatted
        shutil.copy(file, target.parent / (TITLE + file.suffix))
    print(f'{out}: {len(numbers)} new characters, {order} owned')


if __name__ == '__main__':
    main()
