"""List or extract a jARC archive (the game's *.jarc). Read-only; nested jARC files are opened too.

Usage: python modkit/jarc.py <file.jarc> [<output folder>]
Layout (References/FusionStudio/docs/ARCHIVE_SAVING.md, checked on system.jarc): "jARC", size, flags, count,
then per file: u32 offset, size, name offset, id, 0. The id is CRC-32 of the name (checked here).
Output is game data: never put it in DBFusions-Decomp/.
"""
import struct
import sys
import zlib
from pathlib import Path


def entries(data):
    magic, _, _, count = struct.unpack_from('<4sIII', data)
    if magic != b'jARC':
        raise ValueError('not a jARC file')
    for row in range(count):
        offset, size, name_at, crc, _ = struct.unpack_from('<5I', data, 16 + row * 20)
        # Some nested archives (chara/param/configure.jarc) keep only ids: name offset 0.
        name = data[name_at:data.index(b'\0', name_at)].decode('utf8', 'replace') if name_at else f'{crc:08X}'
        yield name, crc, data[offset:offset + size]


def walk(data, prefix=''):
    for name, crc, content in entries(data):
        yield prefix + name, name, crc, content
        if content[:4] == b'jARC':
            yield from walk(content, prefix + name + '/')


if __name__ == '__main__':
    if len(sys.argv) not in (2, 3):
        raise SystemExit(__doc__)
    for path, name, crc, content in walk(Path(sys.argv[1]).read_bytes()):
        note = '' if name == f'{crc:08X}' or zlib.crc32(name.encode()) == crc else ' (id is not crc32(name))'
        print(f'{len(content):9} {crc:08X} {content[:4]!r:18} {path}{note}')
        if len(sys.argv) == 3 and content[:4] != b'jARC':
            out = (Path(sys.argv[2]) / path).resolve()
            if Path(sys.argv[2]).resolve() not in out.parents:
                raise SystemExit(f'{path} points outside the output folder')
            out.parent.mkdir(parents=True, exist_ok=True)
            out.write_bytes(content)
