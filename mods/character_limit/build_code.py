"""Build code.bin with room for more characters. Retail has 0x440 (1088) slots, the port's American v2.2.0 has
0x9C0 (2496). Higher does not work: the "seen" marks of the save hold three for each character and 676 more in 8192 bits.

Usage: python mods/character_limit/build_code.py [limit]        default 0x9C0

Every source of the decomp that uses CHARACTER_LIMIT, in src/ and nonmatching/, is compiled with the new value, and the constants of
the functions without source are changed one at a time (character_limit_sites.csv). Nothing else changes: nonmatching/'s other
functions stay the game's own. Writes code.bin, code.ips and manifest.json to
$RECOMP_WORK/limit/code. The code alone is not enough: README.md lists the game files that have to grow with it, and
mod_files.py makes them.
"""
import json
import shutil
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
import port_paths  # noqa: E402
sys.path.insert(0, str(port_paths.DECOMP / 'tools'))
import limit_sites  # noqa: E402
import patch  # noqa: E402
from limit_sites import DEFAULT_LIMIT  # noqa: E402
from target import Target  # noqa: E402

OUTPUT = port_paths.WORK / 'limit/code'
CHANGED_FUNCTIONS = 'functions.txt'     # the decomp's own versions of these have retail's limit (scripts/update_release.sh)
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
    with tempfile.TemporaryDirectory() as folder:
        for source in limit_sites.macro_sources(Path(sources)):
            copy = Path(folder) / source.relative_to(sources)
            copy.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source, copy)
        return patch.run(Path(folder), Target(), change=CharacterLimit(limit), out=Path(output))


if __name__ == '__main__':
    if len(sys.argv) > 2 or sys.argv[1:] in (['-h'], ['--help']):
        sys.exit(__doc__)
    build(int(sys.argv[1], 0) if len(sys.argv) == 2 else DEFAULT_LIMIT)
    changed = json.loads((OUTPUT / 'manifest.json').read_text(encoding='utf-8'))['functions']
    # a constant is named after its function: 'constant in 0x3762F8'
    starts = {int((entry['name'] if entry['name'].startswith('constant in ') else entry['address']).split('0x')[-1], 16) for entry in changed}
    (OUTPUT / CHANGED_FUNCTIONS).write_text(''.join(f'{start:X}\n' for start in sorted(starts)), encoding='utf-8', newline='\n')
