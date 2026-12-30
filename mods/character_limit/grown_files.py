"""The game's files as the raised character limit needs them, written apart from loader/character_limit.rs, which makes them when a
game starts: the tests compare the two.

grown() gives {path in the CPKs: content}. Output is game data: never commit it.
"""
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
import port_paths  # noqa: E402, F401  (the folders of the imports below)
import jarc_pack  # noqa: E402
from limit_sites import DEFAULT_LIMIT  # noqa: E402
from cpk import Cpk  # noqa: E402

ROOT_JARC, SYSTEM_JARC = 'pac/root.jarc', 'pac/system.jarc'
BASE_PARAM = 'chara/param/base_param.bin'
CHARACTER_SAVE = 'savedata/character.jprm'
ICON = 'ui/picture/char_icon_{:04}.jtex'
SPECIAL_ICONS = 0x25        # the highest icon in DOF.cpk is 1124 = retail limit 1088 + 0x24

BASE_RECORD, RETAIL_LIMIT = 0x54, 0x440
FILLER_RECORD = 1087        # records 1034..1087 are fillers nobody uses; this one is copied
# Ids of the new ones, one after the other: above the game's normal ids (highest 0x5110), below the giant 0x9000
# (battle/pac/chara_param_giant.bin) and the fusions (0x10000 on), and clear of the special values 58FFF4 rejects.
NEW_IDS = [*range(0x5200, 0x9000, 0x10), *range(0x5208, 0x9000, 0x10)]
# The stored special moves: loader/ex_save.rs, MOVES and RAISED_MOVES_SIZE.
MOVES_ARRAY, MOVES_SIZE = 0x792C770E, 0x44 + 4000 * 2
OWNED_ARRAY, OWNED_ENTRY = 0x622B6251, 0x10     # save-layout.md: one entry per character index
JPRM_HEADER, JPRM_ROW, JPRM_BLOCK = 12, 16, 5   # type 5 = block of bytes, value = its offset


def grow_base_param(data, limit=DEFAULT_LIMIT):
    """base_param with exactly `limit` records."""
    if len(data) != RETAIL_LIMIT * BASE_RECORD:
        raise ValueError(f'base_param has {len(data)} bytes, expected {RETAIL_LIMIT * BASE_RECORD}')
    used = {struct.unpack_from('<I', data, at)[0] for at in range(0, len(data), BASE_RECORD)}
    filler = data[FILLER_RECORD * BASE_RECORD:][:BASE_RECORD]
    ids = NEW_IDS[:limit - RETAIL_LIMIT]
    if used & set(ids) or len(ids) != limit - RETAIL_LIMIT:
        raise ValueError('an id for a new filler is not free')
    return data + b''.join(struct.pack('<I', new_id) + filler[4:] for new_id in ids)


def grow_save_field(data, field, new_size):
    """jPRM with one block field enlarged (zero bytes added at its end) and the blocks after it moved."""
    magic, total, _, count = struct.unpack_from('<4sIHH', data)
    if magic != b'jPRM' or total != len(data):
        raise ValueError('not a jPRM file, or its size is wrong')
    if not 0 < new_size <= 0xFFFF:              # the row keeps the size in a u16 (read with ldrh in 141CB4)
        raise ValueError(f'size {new_size:X} does not fit the u16 in the row')
    rows = [struct.unpack_from('<IHHII', data, JPRM_HEADER + i * JPRM_ROW) for i in range(count)]
    [(_, _, old_size, start, _)] = [row for row in rows if row[:2] == (field, JPRM_BLOCK)]
    added = new_size - old_size
    end = JPRM_HEADER + count * JPRM_ROW + start + old_size
    out = bytearray(data[:end] + bytes(added) + data[end:])
    struct.pack_into('<I', out, 4, len(out))
    for i, (crc, kind, size, value, extra) in enumerate(rows):
        if crc == field:
            size = new_size
        elif kind == JPRM_BLOCK and value > start:
            value += added
        struct.pack_into('<IHHII', out, JPRM_HEADER + i * JPRM_ROW, crc, kind, size, value, extra)
    return bytes(out)


def grown(base_cpk, patch_cpk, limit=DEFAULT_LIMIT):
    """{path: content} of DOF.cpk and the update's DOF_patch.cpk, whose files go first."""
    base, patch = Cpk(base_cpk), Cpk(patch_cpk)
    try:
        root, system = patch.read(ROOT_JARC), patch.read(SYSTEM_JARC)
        # The game loads char_icon_<index>.jtex (format string at 37F068, 37F41C, 37FF1C). The indices from the limit on (race cards
        # of the creation screen, ...) move up with it, so their icons are needed again. The game has none for +0D, +0F and +11.
        icons = {ICON.format(limit + n): (patch if path in patch.files else base).read(path)
                 for n in range(SPECIAL_ICONS) if (path := ICON.format(RETAIL_LIMIT + n)) in patch.files or path in base.files}
    finally:
        base.file.close()
        patch.file.close()
    if len(icons) != SPECIAL_ICONS - 3:
        raise ValueError(f'found {len(icons)} icons of special entries, expected {SPECIAL_ICONS - 3}')
    characters = grow_base_param(jarc_pack.read_path(root, BASE_PARAM), limit)
    save = grow_save_field(jarc_pack.read_path(system, CHARACTER_SAVE), OWNED_ARRAY, limit * OWNED_ENTRY)
    save = grow_save_field(save, MOVES_ARRAY, MOVES_SIZE)
    return {ROOT_JARC: jarc_pack.rebuild(root, {BASE_PARAM: characters}), SYSTEM_JARC: jarc_pack.rebuild(system, {CHARACTER_SAVE: save}), **icons}
