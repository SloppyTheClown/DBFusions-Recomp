"""List or extract files of a CRIWARE CPK (the game's DOF.cpk / DOF_patch.cpk). Read-only.

Usage: python modkit/cpk.py <file.cpk> list [regex]
       python modkit/cpk.py <file.cpk> extract <regex> <output folder>
Output is game data: keep it under Roms/extracted (never commit it).
"""
import re
import struct
import sys
from pathlib import Path


def utf_rows(data):
    """Rows of an @UTF table as dicts (big-endian; an encrypted table is decrypted first)."""
    if data[:4] != b'@UTF':
        key, plain = 0x655F, bytearray()          # CRI's fixed @UTF stream cipher
        for byte in data:
            plain.append(byte ^ (key & 0xFF))
            key = (key * 0x4115) & 0xFFFFFFFF
        data = bytes(plain)
    if data[:4] != b'@UTF':
        raise ValueError('not an @UTF table')
    body = data[8:]
    _, rows_at, strings_at, data_at, _, columns, row_size, count = struct.unpack_from('>HHIIIHHI', body, 0)
    kinds = {0: '>B', 1: '>b', 2: '>H', 3: '>h', 4: '>I', 5: '>i', 6: '>Q', 7: '>q', 8: '>f'}

    def text(at):
        start = strings_at + at
        return body[start:body.index(b'\0', start)].decode('utf8', 'replace')

    def value(kind, at):
        if kind == 10:
            return text(struct.unpack_from('>I', body, at)[0]), at + 4
        if kind == 11:
            offset, size = struct.unpack_from('>II', body, at)
            return body[data_at + offset:data_at + offset + size], at + 8
        return struct.unpack_from(kinds[kind], body, at)[0], at + struct.calcsize(kinds[kind])

    schema, at = [], 24
    for _ in range(columns):
        flags = body[at]
        name, at = text(struct.unpack_from('>I', body, at + 1)[0]), at + 5
        constant = None
        if flags & 0xF0 == 0x30:
            constant, at = value(flags & 15, at)
        schema.append((name, flags, constant))
    for row in range(count):
        at, result = rows_at + row * row_size, {}
        for name, flags, constant in schema:
            if flags & 0xF0 == 0x50:
                constant, at = value(flags & 15, at)
            result[name] = constant
        yield result


def unlayla(data):
    """Decompress a CRILAYLA file: LZ read backwards, after a 0x100-byte raw header."""
    size, packed = struct.unpack_from('<II', data, 8)
    stream, head = data[16:16 + packed], data[16 + packed:16 + packed + 0x100]
    out, position = bytearray(size), size - 1
    bits = count = 0
    at = len(stream) - 1

    def take(n):
        nonlocal bits, count, at
        while count < n:
            bits = (bits << 8) | stream[at]
            at, count = at - 1, count + 8
        count -= n
        got = bits >> count
        bits &= (1 << count) - 1
        return got

    while position >= 0:
        if take(1):
            source, length = position + take(13) + 3, 3
            for width in (2, 3, 5, 8):
                more = take(width)
                length += more
                if more != (1 << width) - 1:
                    break
            else:
                while more == 255:
                    more = take(8)
                    length += more
            for _ in range(length):
                out[position] = out[source]
                position, source = position - 1, source - 1
        else:
            out[position] = take(8)
            position -= 1
    return head + bytes(out)


class Cpk:
    def __init__(self, path):
        self.file = open(path, 'rb')
        header = next(utf_rows(self._chunk(0)))
        toc = header['TocOffset']
        base = min(toc, header['ContentOffset'])
        self.files = {}
        for row in utf_rows(self._chunk(toc)):
            name = '/'.join(part for part in (row['DirName'], row['FileName']) if part)
            self.files[name] = (base + row['FileOffset'], row['FileSize'], row['ExtractSize'])

    def _chunk(self, offset):
        self.file.seek(offset)
        return self.file.read(struct.unpack_from('<Q', self.file.read(16), 8)[0])

    def read(self, name):
        offset, size, _ = self.files[name]
        self.file.seek(offset)
        data = self.file.read(size)
        return unlayla(data) if data[:8] == b'CRILAYLA' else data


def main():
    if len(sys.argv) < 3 or sys.argv[2] not in ('list', 'extract') or (sys.argv[2] == 'extract') != (len(sys.argv) == 5):
        raise SystemExit(__doc__)
    cpk = Cpk(sys.argv[1])
    wanted = re.compile(sys.argv[3] if len(sys.argv) > 3 else '')
    for name, (_, size, full) in cpk.files.items():
        if not wanted.search(name):
            continue
        if sys.argv[2] == 'list':
            print(f'{full:10} {size:10} {name}')
        else:
            path = (Path(sys.argv[4]) / name).resolve()
            if Path(sys.argv[4]).resolve() not in path.parents:
                raise SystemExit(f'{name} points outside the output folder')
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(cpk.read(name))
            print(path)


if __name__ == '__main__':
    main()
