"""Print a jPRM file (save layout / scripted parameters): id, type, size, value or block offset.

Usage: python modkit/jprm.py <file.jprm> ...
Entry = u32 crc32(name), u16 type, u16 size, u32 value or offset, u32 0 (read off savedata/*.jprm of v2.2.0;
the meaning of most types is not confirmed). Names: any word in Analysis/crc_names.txt is resolved.
"""
import struct
import sys
import zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from port_paths import ANALYSIS  # noqa: E402
WORDS = ANALYSIS / 'crc_names.txt'
names = {zlib.crc32(w.encode()): w for w in WORDS.read_text('utf8').split()} if WORDS.exists() else {}
if len(sys.argv) < 2:
    raise SystemExit(__doc__)
for path in sys.argv[1:]:
    data = Path(path).read_bytes()
    magic, total, version, count = struct.unpack_from('<4sIHH', data)
    assert magic == b'jPRM', path
    print(f'{path}: size {total:X} (file {len(data):X}), {count} / {version}')
    for row in range(count + 2):
        key, kind, size, value, extra = struct.unpack_from('<IHHII', data, 12 + row * 16)
        print(f'  {row:3} {key:08X} type {kind} size {size:5X} value {value:8X} {extra:X} {names.get(key, "")}')
