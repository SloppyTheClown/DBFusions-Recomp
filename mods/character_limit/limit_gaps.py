"""limit_gaps.py: is every character-limit constant moved by `build_code.py`?

Build that image first (python mods/character_limit/build_code.py), then run this from anywhere. It reads the patched image and the manifest and fails when one of these is left:
1. a limit constant still inside a touched function (recompiled or in the site list);
2. a candidate from Analysis/limit_candidates.txt (limit_literals.py, functions in status.csv) that is
   neither touched nor in NOT_A_LIMIT;
3. a limit-like constant in text that no listed function covers: functions reached only through
   pointer tables can be missing from status.csv (found that way: 380E0C, 381368, 38173C);
4. a table in the data sections: three or more neighbouring retail words that are LIMIT + n, not all
   changed (the race models of character creation at 5E34B0 were missed until this check existed).
Also lists patched functions longer than their listed size, which could run over such a function.
Not covered: thumb code, constants built in ways other than one immediate, a literal or 0x400 + rest,
and #0x4400 forms outside listed functions (struct offsets everywhere they were read)."""
import bisect
import csv
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
import port_paths
sys.path.insert(0, str(port_paths.DECOMP / 'tools'))
from limit_sites import SITES, decode_immediate
from target import Target

CODE = port_paths.WORK / 'limit/code'     # written by build_code.py

GAME_START = 0x370000     # below this is library code
LIMITS = set(range(0x440, 0x45B))
# Read and not a character limit: struct offsets, memclr sizes, stack frames.
NOT_A_LIMIT = {int(a, 16) for a in '''38ACA4 38A308 38AC68 38AD18 398A38 3BE148 3BE468 3BE560 3BF878
3922D4 5383C8 429598 3FF2C4 3FFF30 400FAC 40A968 40BD00 47F5D4 491840 491938 491B20 516BB4 491ACC
5071E4 51966C 5315F0 533648 5B3B38 4D53C0 502CBC 503DD8 5A4B04 5A52B8 4EB6C8 501BA0 3BEA90 3FE33C
40BFD8 47F144 516AF4 539174 36C8D4 42C094 42CB5C 46ACC0
3904F0 39761C 3BF958 40C0E8 41DA54 46E5EC 4918FC 491A40 518B20'''.split()}
# Outside listed functions and not a limit: strings read as code (4606D4 4D1930 5B0574), the literals
# of 502CBC / 503DD8 (memclr sizes) and the stack frame of the function at 503EB4.
NOT_A_LIMIT_WORDS = {0x4606D4, 0x4D1930, 0x5B0574, 0x502DE4, 0x503E14, 0x503EB4, 0x504398}

target = Target()
end = int(target.settings['text_end'], 16)
patched = (CODE / 'code.bin').read_bytes()
manifest = json.loads((CODE / 'manifest.json').read_text(encoding='utf-8'))
entries = manifest if isinstance(manifest, list) else next(v for v in manifest.values() if isinstance(v, list))
with open(port_paths.ANALYSIS / 'status.csv', newline='', encoding='utf-8') as rows:
    sizes = {int(r['entry'], 16): int(r['size'], 16) for r in csv.DictReader(rows)}
with open(SITES, newline='', encoding='utf-8') as rows:
    site_functions = {int(r['function'], 16) for r in csv.DictReader(rows) if r['form'] != 'data'}
built_for = {e['origin'].rsplit(' ', 1)[1] for e in entries if ' for LIMIT 0x' in e['origin']}
if len(built_for) != 1:
    sys.exit(f'{CODE} was not built with a raised limit')
print(f'limit {built_for.pop()}')
starts = sorted(set(sizes) | site_functions)
problems = []


def word(address):
    return int.from_bytes(patched[address - target.base:address - target.base + 4], 'little')


def limit_constant(address):
    """The limit-like number the word at `address` holds in the patched image, or None."""
    value = word(address)
    if value in LIMITS:
        return value
    if value >> 28 != 0xF and (value >> 25) & 7 == 1:
        number = decode_immediate(value)
        if number in LIMITS or number == 0x1100:
            return number
        if number == 0x400 and (value >> 21) & 0xF == 2:  # sub #0x400, first half of a pair
            return number
    return None


def next_start(address):
    index = bisect.bisect_right(starts, address)
    return starts[index] if index < len(starts) else end


spans = [(int(e['address'], 16), e['size']) for e in entries if not e['name'].startswith('constant')]
# a recompiled function may be shorter than retail; what is left behind it is never executed
touched = spans + [(start, next_start(start) - start) for start in site_functions]
for start, size in sorted(touched):
    for address in range(start & ~3, (start + size) & ~3, 4):
        if limit_constant(address) is not None:
            problems.append(f'{address:X} in touched {start:X}: still 0x{limit_constant(address):X}')

covered = {start for start, _ in touched}
for line in (port_paths.ANALYSIS / 'limit_candidates.txt').read_text().splitlines():
    start = int(line.split()[0], 16)
    if start >= GAME_START and start not in covered and start not in NOT_A_LIMIT:
        problems.append(f'candidate not covered: {line}')

slots = [(int(e['address'], 16), e['slot']) for e in entries]
for address in range(GAME_START, end, 4):
    start = starts[bisect.bisect_right(starts, address) - 1]
    if address < start + sizes.get(start, 0) or address in NOT_A_LIMIT_WORDS:
        continue
    number = limit_constant(address)
    if number in LIMITS and not any(a + 0 <= address < a + s for a, s in spans):
        # the tail of a shorter recompiled function: dead, unless a hidden function is there
        tail = any(a <= address < a + s for a, s in slots) and start in covered
        if not tail:
            problems.append(f'{address:X} outside every listed function (after {start:X}): 0x{number:X}')

# 0x440 + n up to the last record of base_param_system (36 records); single words of this size in data
# are animation and effect numbers, a run of three only occurs in limit tables
DATA_LIMITS = range(0x440, 0x440 + 36)
TABLE_WORDS = 3
NOT_A_LIMIT_TABLES = {0x72C70C, 0x73083C}  # number curves between negative values, writable data
tables, run = 0, []
for address in range(end, target.base + len(target.image), 4):
    if int.from_bytes(target.image[address - target.base:address - target.base + 4], 'little') in DATA_LIMITS:
        run.append(address)
        continue
    if len(run) >= TABLE_WORDS and run[0] not in NOT_A_LIMIT_TABLES:
        tables += 1
        problems += [f'data table {run[0]:X}: {a:X} still 0x{word(a):X}' for a in run if word(a) in DATA_LIMITS]
    run = []
if not tables:
    problems.append('no limit table found in the data sections: the search is broken')

for entry in entries:
    address = int(entry['address'], 16)
    if address in sizes and entry['size'] > sizes[address]:
        print(f'note: {address:X} is 0x{entry["size"]:X}, listed as 0x{sizes[address]:X} (literal pool?)')
print('\n'.join(problems) or f'OK: {len(covered)} functions, {tables} data tables, no limit constant left')
sys.exit(1 if problems else 0)
