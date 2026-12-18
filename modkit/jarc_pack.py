"""Rebuild a jARC archive, with files inside it (or inside nested jARCs) replaced.

Usage: python modkit/jarc_pack.py check <file.jarc> ...
           rebuild every archive and nested archive from its parts; fails unless byte-identical
       python modkit/jarc_pack.py replace <in.jarc> <out.jarc> <path inside>=<file> ...
           path as printed by jarc.py, e.g. chara/param/base_param.bin; / also steps into a nested jARC
Layout: see jarc.py. Kept as they are: flags, row order, names, ids and the 5th word of each row (nonzero in
configure.jarc and timeline.jfmt). Recomputed: offsets, sizes, total size. Files cannot be added or removed.
Output is game data: never put it in DBFusions-Decomp/.
"""
import struct
import sys
from pathlib import Path

HEADER, ROW = 16, 20
MAX_ALIGNMENT = 0x80        # largest seen: root/system/batpac.jarc; configure.jarc uses 4


class JarcError(Exception):
    pass


def read_rows(data):
    """(rows as [offset, size, name offset, id, extra], names) after checking what the writer relies on."""
    if data[:4] != b'jARC':
        raise JarcError('not a jARC file')
    total, _, count = struct.unpack_from('<III', data, 4)
    if total != len(data):
        raise JarcError(f'header says {total:X} bytes, file has {len(data):X}')
    if HEADER + ROW * count > len(data):
        raise JarcError('file table runs past the end')
    rows = [list(struct.unpack_from('<5I', data, HEADER + ROW * i)) for i in range(count)]
    names = [data[r[2]:data.index(b'\0', r[2])].decode('utf8') if r[2] else f'{r[3]:08X}' for r in rows]
    return rows, names


def alignment_of(rows):
    """Largest power of two (up to MAX_ALIGNMENT) that divides every offset."""
    alignment = MAX_ALIGNMENT
    while any(r[0] % alignment for r in rows):
        alignment //= 2
    return alignment


def rebuild(data, replacements=None):
    """New archive bytes; replacements = {path: bytes}. With none, the result must equal the input."""
    replacements = dict(replacements or {})
    rows, names = read_rows(data)
    if not rows:
        if replacements:
            raise JarcError('archive is empty')
        return data
    alignment, data_start = alignment_of(rows), rows[0][0]
    out = bytearray(data[:data_start])           # header, table and names; patched below
    previous_end = data_start
    for i, (row, name) in enumerate(zip(rows, names)):
        offset, size = row[:2]
        if offset < previous_end:
            raise JarcError(f'{name}: files overlap or are out of order')
        if any(data[previous_end:offset]):
            raise JarcError(f'{name}: the gap before it is not zero')
        previous_end = offset + size
        content = data[offset:previous_end]
        inner = {p[len(name) + 1:]: replacements.pop(p) for p in list(replacements) if p.startswith(name + '/')}
        if name in replacements:
            if inner:
                raise JarcError(f'{name}: replaced both whole and in part')
            content = replacements.pop(name)
        elif content[:4] == b'jARC':
            content = rebuild(content, inner)
        elif inner:
            raise JarcError(f'{name} is not an archive')
        out += bytes(-len(out) % alignment)
        row[0], row[1] = len(out), len(content)
        struct.pack_into('<5I', out, HEADER + ROW * i, *row)
        out += content
    if replacements:
        raise JarcError('not in the archive: ' + ', '.join(sorted(replacements)))
    tail = data[previous_end:]
    if any(tail) or len(tail) >= alignment:
        raise JarcError('unexpected data after the last file')
    if tail:                                     # the original pads its end, so pad the new end too
        out += bytes(-len(out) % alignment)
    struct.pack_into('<I', out, 4, len(out))
    return bytes(out)


def read_path(data, path):
    """One file out of an archive, stepping into nested jARCs."""
    rows, names = read_rows(data)
    for row, name in zip(rows, names):
        content = data[row[0]:row[0] + row[1]]
        if name == path:
            return content
        if path.startswith(name + '/') and content[:4] == b'jARC':
            return read_path(content, path[len(name) + 1:])
    raise JarcError(f'not in the archive: {path}')


def check(data, label):
    """Rebuild and compare; returns [(label, files)] for the archive and every nested one."""
    if rebuild(data) != data:
        raise JarcError(f'{label}: rebuilt archive differs')
    rows, names = read_rows(data)
    done = [(label, len(rows))]
    for row, name in zip(rows, names):
        content = data[row[0]:row[0] + row[1]]
        if content[:4] == b'jARC':
            done += check(content, f'{label}/{name}')
    return done


def main():
    arguments = sys.argv[1:]
    if len(arguments) >= 2 and arguments[0] == 'check':
        for path in arguments[1:]:
            for label, count in check(Path(path).read_bytes(), Path(path).name):
                print(f'identical: {label} ({count} files)')
    elif len(arguments) >= 4 and arguments[0] == 'replace' and all('=' in a for a in arguments[3:]):
        if Path(arguments[1]).resolve() == Path(arguments[2]).resolve():
            raise JarcError('input and output are the same file')
        changes = dict(a.split('=', 1) for a in arguments[3:])
        new = rebuild(Path(arguments[1]).read_bytes(), {k: Path(v).read_bytes() for k, v in changes.items()})
        Path(arguments[2]).write_bytes(new)
        print(f'{arguments[2]}: {len(new)} bytes, {len(changes)} files replaced')
    else:
        raise SystemExit(__doc__)


if __name__ == '__main__':
    try:
        main()
    except (JarcError, OSError) as error:
        raise SystemExit(f'error: {error}')
