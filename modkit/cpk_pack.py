"""Write a copy of a CPK with some of its files replaced and new ones added.

Usage: python modkit/cpk_pack.py replace <in.cpk> <out.cpk> <path inside>=<file> ...
       python modkit/cpk_pack.py add <in.cpk> <out.cpk> <new path inside>=<file> ...
       python modkit/cpk_pack.py diff <a.cpk> <b.cpk>     files whose stored bytes differ (exit 1 if any)
The new files are appended uncompressed (79 of the 451 files in the retail DOF_patch.cpk are stored that way)
and only their TOC rows and the header totals change, so every other byte stays retail. The old copy stays in
the file unused: that costs a little space but needs no CRILAYLA compressor. Paths as printed by cpk.py.
Adding files makes the TOC longer, so the content moves back to make room. (Moving the TOC behind the content
instead, where the Uncensored DOF_patch.cpk has it, crashed the game at the start: 2026-12-18.) The new rows go
to their sorted place (the CPK is marked Sorted).
Output is game data: never put it in DBFusions-Decomp/.
"""
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from cpk import Cpk, utf_rows  # noqa: E402

CHUNK_HEADER = 16           # 'CPK ' / 'TOC ', flags, u64 size; the @UTF table follows
CELL_SIZE = {0: 1, 1: 1, 2: 2, 3: 2, 4: 4, 5: 4, 6: 8, 7: 8, 8: 4, 10: 4, 11: 8}    # by @UTF column type
CELL_FORMAT = {2: '>H', 4: '>I', 6: '>Q'}


class CpkError(Exception):
    pass


def cell_positions(table):
    """({column: (offset in row, type)}, first row, row size) of a plain @UTF table; per-row columns only."""
    if table[:4] != b'@UTF':
        raise CpkError('encrypted @UTF table: not supported')
    _, rows_at, strings_at, _, _, columns, row_size, _ = struct.unpack_from('>HHIIIHHI', table, 8)
    cells, at, in_row = {}, 8 + 24, 0
    for _ in range(columns):
        flags, name_at = struct.unpack_from('>BI', table, at)
        at += 5
        start = 8 + strings_at + name_at
        name, kind = table[start:table.index(b'\0', start)].decode(), flags & 15
        if flags & 0xF0 == 0x30:            # one value for all rows, kept in the column list
            at += CELL_SIZE[kind]
        elif flags & 0xF0 == 0x50:          # one value per row
            cells[name] = (in_row, kind)
            in_row += CELL_SIZE[kind]
    return cells, 8 + rows_at, row_size


def set_cell(image, table_at, layout, row, column, value):
    cells, rows_at, row_size = layout
    if column not in cells:
        raise CpkError(f'{column} has no per-row value to change')
    in_row, kind = cells[column]
    struct.pack_into(CELL_FORMAT[kind], image, table_at + rows_at + row * row_size + in_row, value)


def sort_key(path):
    """Order of the rows in the retail 2.2.0 DOF_patch.cpk: whole path, as if in capitals."""
    return path.upper()


def add_rows(table, paths):
    """The TOC table with a row for each new path, in sorted order, ids = row numbers as in retail.

    Offsets and sizes are still those of the row each new one was copied from; the caller sets them."""
    cells, rows_at, row_size = cell_positions(table)
    _, _, strings_at, data_at, _, _, _, count = struct.unpack_from('>HHIIIHHI', table, 8)
    strings_at, data_at = strings_at + 8, data_at + 8
    if any(kind == 11 for _, kind in cells.values()) or any(table[data_at:]):
        raise CpkError('the TOC has binary data, which is not supported')
    if strings_at < rows_at + count * row_size:
        raise CpkError('the TOC strings do not follow its rows')
    names = ['/'.join(p for p in (r['DirName'], r['FileName']) if p) for r in utf_rows(table)]
    if names != sorted(names, key=sort_key):
        raise CpkError('the TOC is not in the expected order, so new files have no right place')
    rows = {name: table[rows_at + i * row_size:rows_at + (i + 1) * row_size] for i, name in enumerate(names)}
    strings = bytearray(table[strings_at:data_at])
    taken = {sort_key(name) for name in names}
    folders = {}        # where each folder's text is
    for name in names:
        folders.setdefault(name.rpartition('/')[0], struct.unpack_from('>I', rows[name], cells['DirName'][0])[0])
    for path in paths:
        if sort_key(path) in taken:
            raise CpkError(f'already in the CPK: {path}')
        taken.add(sort_key(path))
        folder, _, name = path.rpartition('/')
        row = bytearray(rows[names[0]])
        if folder not in folders:
            folders[folder] = len(strings)
            strings += folder.encode() + b'\0'
        struct.pack_into('>I', row, cells['DirName'][0], folders[folder])
        struct.pack_into('>I', row, cells['FileName'][0], len(strings))
        strings += name.encode() + b'\0'
        rows[path] = bytes(row)
    order = sorted(rows, key=sort_key)
    out = bytearray(table[:rows_at])
    for i, path in enumerate(order):
        row = bytearray(rows[path])
        struct.pack_into('>I', row, cells['ID'][0], i)
        out += row
    new_strings_at = len(out)
    out += strings
    out += bytes(-len(out) % 8)                 # retail table sizes are multiples of 8
    struct.pack_into('>I', out, 4, len(out) - 8)
    struct.pack_into('>II', out, 8 + 4, new_strings_at - 8, len(out) - 8)      # strings, (empty) data
    struct.pack_into('>I', out, 8 + struct.calcsize('>HHIIIHH'), len(order))
    return bytes(out)


def replace(source, replacements, additions=None):
    """The new CPK as bytes; both = {path inside: bytes}, additions for paths it does not have yet."""
    additions = additions or {}
    image = bytearray(Path(source).read_bytes())
    cpk = Cpk(source)
    try:
        header_table = cpk._chunk(0)
        header = next(utf_rows(header_table))
        toc_at, align = header['TocOffset'], header['Align']
        toc_table = cpk._chunk(toc_at)
    finally:
        cpk.file.close()
    if header.get('EnableFileCrc') or header.get('EnableTocCrc'):
        raise CpkError('this CPK has checksums, which are not recomputed')
    base = min(toc_at, header['ContentOffset'])      # what FileOffset counts from (same rule as cpk.py)
    if additions:
        content_at = header['ContentOffset']
        if header.get('ItocOffset') or content_at < toc_at:
            raise CpkError('files can only be added to a CPK with nothing but a TOC before its content')
        toc_table = add_rows(toc_table, additions)
        chunk = bytearray(image[toc_at:toc_at + CHUNK_HEADER]) + toc_table
        struct.pack_into('<Q', chunk, 8, len(toc_table))
        chunk += bytes(-(toc_at + len(chunk)) % align)
        moved = max(0, toc_at + len(chunk) - content_at)
        image[toc_at:content_at] = chunk.ljust(content_at + moved - toc_at, b'\0')
        header_layout = cell_positions(header_table)
        if header.get('EtocOffset'):
            # DOF.cpk's table of the files' dates goes by row number; the game never reads it, its bytes stay unused
            for column in ('EtocOffset', 'EtocSize'):
                set_cell(image, CHUNK_HEADER, header_layout, 0, column, 0)
            header['EtocOffset'] = 0
        for column, value in (('ContentOffset', content_at + moved), ('TocSize', CHUNK_HEADER + len(toc_table)),
                              ('Files', header['Files'] + len(additions))):
            set_cell(image, CHUNK_HEADER, header_layout, 0, column, value)
        toc_layout = cell_positions(toc_table)
        for i, row in enumerate(utf_rows(toc_table)):
            set_cell(image, toc_at + CHUNK_HEADER, toc_layout, i, 'FileOffset', row['FileOffset'] + moved)
        header['ContentOffset'] += moved
    toc = list(utf_rows(toc_table))
    rows = {'/'.join(p for p in (r['DirName'], r['FileName']) if p): i for i, r in enumerate(toc)}
    missing = sorted(set(replacements) - set(rows))
    if missing:
        raise CpkError('not in the CPK: ' + ', '.join(missing))
    toc_layout, header_layout = cell_positions(toc_table), cell_positions(header_table)
    for path, content in {**replacements, **additions}.items():
        image += bytes(-len(image) % align)
        new_cells = (('FileOffset', len(image) - base), ('FileSize', len(content)), ('ExtractSize', len(content)))
        for column, value in new_cells:
            set_cell(image, toc_at + CHUNK_HEADER, toc_layout, rows[path], column, value)
        image += content
    # ContentSize only covers the new files when the content is the last part of the CPK (retail DOF_patch.cpk;
    # the Uncensored one has its TOC after the content). EnabledDataSize / EnabledPackedSize are packer
    # statistics that do not equal the file sums even in retail, so they are left alone.
    if header['ContentOffset'] > toc_at and not header.get('EtocOffset'):
        image += bytes(-len(image) % align)
        set_cell(image, CHUNK_HEADER, header_layout, 0, 'ContentSize', len(image) - header['ContentOffset'])
    return bytes(image)


def differences(first, second):
    """Paths whose stored bytes or sizes differ, or that only one CPK has. Nothing is decompressed."""
    a, b = Cpk(first), Cpk(second)
    try:
        found = set(a.files) ^ set(b.files)
        for path in set(a.files) & set(b.files):
            (at_a, size_a, full_a), (at_b, size_b, full_b) = a.files[path], b.files[path]
            a.file.seek(at_a)
            b.file.seek(at_b)
            if (size_a, full_a) != (size_b, full_b) or a.file.read(size_a) != b.file.read(size_b):
                found.add(path)
        return sorted(found)
    finally:
        a.file.close()
        b.file.close()


def main():
    arguments = sys.argv[1:]
    if len(arguments) >= 4 and arguments[0] in ('replace', 'add') and all('=' in a for a in arguments[3:]):
        if Path(arguments[1]).resolve() == Path(arguments[2]).resolve():
            raise CpkError('input and output are the same file')
        changes = dict(a.split('=', 1) for a in arguments[3:])
        contents = {k: Path(v).read_bytes() for k, v in changes.items()}
        new = replace(arguments[1], *((contents,) if arguments[0] == 'replace' else ({}, contents)))
        Path(arguments[2]).write_bytes(new)
        print(f'{arguments[2]}: {len(new)} bytes, {len(changes)} files {"replaced" if arguments[0] == "replace" else "added"}')
    elif len(arguments) == 3 and arguments[0] == 'diff':
        found = differences(arguments[1], arguments[2])
        print('\n'.join(found) or 'no file differs')
        raise SystemExit(1 if found else 0)
    else:
        raise SystemExit(__doc__)


if __name__ == '__main__':
    try:
        main()
    except (CpkError, OSError, ValueError) as error:
        raise SystemExit(f'error: {error}')
