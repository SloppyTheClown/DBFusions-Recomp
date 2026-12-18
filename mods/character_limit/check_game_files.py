"""Offline checks of jarc_pack.py, cpk_pack.py and the sets built by mod_files.py (a few seconds, exit 1 on failure).

Usage: python mods/character_limit/mod_files.py build, then python mods/character_limit/check_game_files.py
Reads the built CPKs back with the read-only tools (cpk.py, jarc.py) and compares them with the retail CPK.
Writes nothing.
"""
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
import port_paths  # noqa: E402,F401
import cpk_pack  # noqa: E402
import jarc  # noqa: E402
import jarc_pack  # noqa: E402
import mod_files  # noqa: E402
from cpk import Cpk, utf_rows  # noqa: E402

failures = []


def check(label, good):
    print(('ok    ' if good else 'FAIL  ') + label)
    if not good:
        failures.append(label)


def leaves(data):
    """{path: content} of every file that is not itself an archive."""
    return {path: content for path, _, _, content in jarc.walk(data) if content[:4] != b'jARC'}


def jprm_fields(data):
    count = struct.unpack_from('<H', data, 10)[0]
    return {r[0]: r[1:4] for r in (struct.unpack_from('<IHHII', data, 12 + 16 * i) for i in range(count))}


def rejects(action, *arguments):
    try:
        action(*arguments)
    except (mod_files.ModError, jarc_pack.JarcError, cpk_pack.CpkError):
        return True
    return False


def check_retail_round_trip(retail):
    archives = nested = 0
    bad = []
    for path, (_, _, _) in retail.files.items():
        if not path.endswith('.jarc'):
            continue
        try:
            found = jarc_pack.check(retail.read(path), path)
            archives, nested = archives + 1, nested + len(found) - 1
        except jarc_pack.JarcError as error:
            bad.append(str(error))
    check(f'{archives} jARCs of the CPK and {nested} nested ones rebuild byte-identical', archives and not bad)
    for message in bad[:5]:
        print('      ' + message)


def check_container(name, changed, added=()):
    """Only the named files differ or are new, everything else is bit-for-bit retail. Returns the changed files' content."""
    path = mod_files.OUTPUT / name / mod_files.CPK_IN_SET
    check(f'{name}: only {", ".join(changed)} changed in the CPK, {len(added)} files new',
          cpk_pack.differences(mod_files.SOURCE, path) == sorted([*changed, *added]))
    old, new = mod_files.SOURCE.read_bytes(), path.read_bytes()
    cpk = Cpk(path)
    header = next(utf_rows(cpk._chunk(0)))
    retail = Cpk(mod_files.SOURCE)
    old_content, new_content = next(utf_rows(retail._chunk(0)))['ContentOffset'], header['ContentOffset']
    retail.file.close()
    check(f'{name}: bytes after the tables are retail, new files at the end',
          new[new_content:new_content + len(old) - old_content] == old[old_content:])
    toc_end = header['TocOffset'] + header['TocSize']
    check(f'{name}: the table of files ends before the content', header['TocOffset'] < toc_end <= new_content)
    names = [row['FileName'] if not row['DirName'] else f"{row['DirName']}/{row['FileName']}"
             for row in utf_rows(cpk._chunk(header['TocOffset']))]
    check(f'{name}: the table of files is in the order the game searches', names == sorted(names, key=cpk_pack.sort_key)
          and len(names) == header['Files'])
    ends = [offset + size for offset, size, _ in cpk.files.values()]
    check(f'{name}: all files inside the CPK, aligned, sizes consistent',
          max(ends) <= len(new) and header['ContentOffset'] + header['ContentSize'] == len(new)
          and all(cpk.files[p][0] % header['Align'] == 0 and cpk.files[p][1] == cpk.files[p][2] for p in [*changed, *added]))
    result = {p: cpk.read(p) for p in changed}
    cpk.file.close()
    return result


def check_only_change(label, old, new, path):
    """The archives hold the same files, and only `path` has new content. Returns (old, new) content."""
    before, after = leaves(old), leaves(new)
    check(f'{label}: only {path} changed in the jARC',
          list(before) == list(after) and [p for p in before if before[p] != after[p]] == [path])
    return before[path], after[path]


def check_base_param(old, new):
    size, limit = mod_files.BASE_RECORD, mod_files.NEW_LIMIT
    records = [new[at:at + size] for at in range(0, len(new), size)]
    ids = [struct.unpack_from('<I', r)[0] for r in records]
    check('base_param: 0x800 x 0x54 bytes, retail part unchanged', len(new) == 0x2A000 and new.startswith(old))
    check('base_param: 2048 different ids', len(records) == limit and len(set(ids)) == limit)
    fillers = records[mod_files.RETAIL_LIMIT:]
    retail_filler = records[mod_files.FILLER_RECORD]
    check('base_param: new records equal the retail filler apart from the id',
          all(r[4:] == retail_filler[4:] for r in fillers))
    return set(ids[mod_files.RETAIL_LIMIT:])


def check_filler_ids(filler_ids, root):
    """No other table may mention a filler id: any aligned word of the tables that hold character ids."""
    found = []
    for path, content in leaves(root).items():
        # level_param holds experience totals, two of which happen to fall in the id range.
        if path.endswith('.bin') and path != 'chara/param/level_param.bin':
            usable = len(content) // 4 * 4
            if filler_ids & set(struct.unpack(f'<{usable // 4}I', content[:usable])):
                found.append(path)
    check('base_param: no retail table uses a filler id', not found)
    special = any(i & 0xF0000000 or i & 0x00B80000 for i in filler_ids)
    check('base_param: filler ids avoid the special values of 58FFF4', not special)


def check_save_layout(old, new):
    before, after = jprm_fields(old), jprm_fields(new)
    grown = mod_files.OWNED_ARRAY
    check('character.jprm: 0x93FC bytes, header size right',
          len(new) == 0x93FC and struct.unpack_from('<I', new, 4)[0] == len(new))
    check('character.jprm: same fields in the same order', list(before) == list(after))
    check('character.jprm: 622B6251 is 0x8000 at 0x678', after[grown] == (5, 0x8000, 0x678))
    moved = {0xAA0BF71B: 0x4A78, 0x792C770E: 0x4C90, 0x5A8012E7: 0x4D10, 0x9730FEAD: 0x4D60}   # save-layout.md
    check('character.jprm: the four later fields moved by 0x3C00, the rest kept',
          all(after[c][2] == at + 0x3C00 and after[c][:2] == before[c][:2] for c, at in moved.items())
          and all(after[c] == before[c] for c in before if c not in moved and c != grown))
    blocks = sorted((at, size) for kind, size, at in after.values() if kind == 5)
    start = 12 + 16 * len(after)
    check('character.jprm: blocks do not overlap and end inside the file',
          all(a + s <= b for (a, s), (b, _) in zip(blocks, blocks[1:])) and start + sum(blocks[-1]) == len(new))


def check_fusion(old, new):
    result, first, second = struct.unpack_from('<3I', new, len(old))
    check('EX fusion: one 0x4C record added at the end', new.startswith(old) and len(new) - len(old) == 0x4C)
    check('EX fusion: Krillin + Yamcha = Rappa', (first, second, result) == (0x250, 0x260, 0x4040))


def check_refusals(root, system):
    base = jarc_pack.read_path(root, mod_files.BASE_PARAM)
    save = jarc_pack.read_path(system, mod_files.CHARACTER_SAVE)
    check('refuses: unknown path, damaged archive, wrong table size, too big or missing field, duplicate pair', all((
        rejects(jarc_pack.rebuild, root, {'no/such/file': b''}),
        rejects(jarc_pack.rebuild, root[:-4]),
        rejects(cpk_pack.replace, mod_files.SOURCE, {'no/such/file': b''}),
        rejects(mod_files.grow_base_param, base + bytes(4)),
        rejects(mod_files.grow_save_field, save, mod_files.OWNED_ARRAY, 0x10000),
        rejects(mod_files.grow_save_field, save, 0x12345678, 0x8000),
        rejects(mod_files.add_ex_fusion, jarc_pack.read_path(root, mod_files.EX_FUSION), 0x4040, 0x440, 0x450))))
    path = 'chara/param/configure.jarc/' + leaf_name(root)
    changed = jarc_pack.rebuild(root, {path: b'x' * 0x123})
    before, after = leaves(root), leaves(changed)
    check('a file inside a nested jARC can be replaced with another size, and put back', after[path] == b'x' * 0x123
          and all(after[p] == before[p] for p in before if p != path)
          and jarc_pack.rebuild(changed, {path: before[path]}) == root)


def leaf_name(root):
    return next(p for p in leaves(root) if p.startswith('chara/param/configure.jarc/')).rsplit('/', 1)[1]


def main():
    for name in ('repack', 'ex_fusion', 'limit_800'):
        if not (mod_files.OUTPUT / name / mod_files.CPK_IN_SET).is_file():
            raise SystemExit('error: sets not built, run: python mods/character_limit/mod_files.py build')
    retail = Cpk(mod_files.SOURCE)
    root, system = retail.read(mod_files.ROOT_JARC), retail.read(mod_files.SYSTEM_JARC)
    check_retail_round_trip(retail)

    files = check_container('repack', [mod_files.ROOT_JARC, mod_files.SYSTEM_JARC])
    check('repack: both jARCs are byte-identical to retail',
          files == {mod_files.ROOT_JARC: root, mod_files.SYSTEM_JARC: system})

    files = check_container('ex_fusion', [mod_files.ROOT_JARC])
    check_fusion(*check_only_change('ex_fusion', root, files[mod_files.ROOT_JARC], mod_files.EX_FUSION))

    icons = mod_files.special_icons()
    files = check_container('limit_800', [mod_files.ROOT_JARC, mod_files.SYSTEM_JARC], icons)
    limit = Cpk(mod_files.OUTPUT / 'limit_800' / mod_files.CPK_IN_SET)
    check('limit_800: icons of the special entries under their new numbers',
          all(limit.read(path) == icon for path, icon in icons.items()))
    limit.file.close()
    tables = check_only_change('limit_800', root, files[mod_files.ROOT_JARC], mod_files.BASE_PARAM)
    check_filler_ids(check_base_param(*tables), root)
    check_save_layout(*check_only_change('limit_800', system, files[mod_files.SYSTEM_JARC], mod_files.CHARACTER_SAVE))

    check_refusals(root, system)
    retail.file.close()
    print(f'{len(failures)} failure(s)')
    raise SystemExit(1 if failures else 0)


if __name__ == '__main__':
    main()
