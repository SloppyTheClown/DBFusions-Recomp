"""Build code.bin with room for more characters. Retail has 0x440 (1088) slots; 0x800 (2048) is the only other value in use.

Usage: python mods/character_limit/build_code.py [limit]        default 0x800

Takes the decomp's patched image (its tools/patch.py and nonmatching/) and adds to it: every source that uses
CHARACTER_LIMIT, the byte-matched ones too, is compiled with the new value, and the constants of the functions without
source are changed one at a time (character_limit_sites.csv). Writes code.bin, code.ips and manifest.json to
$RECOMP_WORK/limit/code. The code alone is not enough: README.md lists the game files that have to grow with it, and
mod_files.py makes them.
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
import port_paths  # noqa: E402
sys.path.insert(0, str(port_paths.DECOMP / 'tools'))
import limit_sites  # noqa: E402
import patch  # noqa: E402
from target import Target  # noqa: E402

OUTPUT = port_paths.WORK / 'limit/code'
SOURCES = port_paths.DECOMP / 'nonmatching'


class CharacterLimit(patch.Change):
    def __init__(self, limit):
        self.limit = limit
        self.origin = f'src/ built with CHARACTER_LIMIT 0x{limit:X}'

    def matched_sources(self):
        return limit_sites.macro_sources(port_paths.DECOMP / 'src')

    def unit(self, source, folder):
        return limit_sites.write_wrapper(source, folder, self.limit) if limit_sites.uses_macro(source) else source

    def apply(self, image, target, rebuilt):
        return limit_sites.apply(image, target, self.limit, rebuilt)


def build(limit, sources=SOURCES, output=OUTPUT):
    """Returns the path of the new code.bin; SystemExit with the reason when it cannot be built."""
    return patch.run(Path(sources), Target(), change=CharacterLimit(limit), out=Path(output))


if __name__ == '__main__':
    if len(sys.argv) > 2 or sys.argv[1:] in (['-h'], ['--help']):
        sys.exit(__doc__)
    build(int(sys.argv[1], 0) if len(sys.argv) == 2 else 0x800)
