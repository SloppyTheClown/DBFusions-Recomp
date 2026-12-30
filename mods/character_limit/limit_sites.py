"""Raise the character limit in a patched image (used by build_code.py).

Two ways, so that no function keeps the old limit:
* functions we have source for are recompiled through a generated wrapper that defines
  CHARACTER_LIMIT and includes the source (see the decomp's include/game/character_limit.h);
* every other function is listed in character_limit_sites.csv, and only the
  constant itself is rewritten. The old value is checked first, so a wrong address is an error.

Columns of the csv:
  function, address  hex; the address is that of the instruction that holds the constant
                     (form data: the start of the table and the word inside it)
  second             hex; the other half when armcc splits the constant over two instructions
                     (0x400 in the first, the rest in the second)
  form               immediate | literal (the instruction loads a word from the literal pool)
                     | data (a word of a constant table, outside the code)
  value              what the constant is: LIMIT, LIMIT+0xC, LIMIT*4, -LIMIT*0x54, LIMIT*4+0x18, ...
                     "0xAD8 -> LIMIT*4+0x18" when retail's constant has nothing to do with the limit: what it is, what it becomes
"""
import csv
import re
from pathlib import Path

SITES = Path(__file__).with_name('character_limit_sites.csv')
RETAIL_LIMIT = 0x440
DEFAULT_LIMIT = 0x9C0       # the port's; RAISED in loader/character_limit.rs
# The "seen" marks of the save, field 1C39FE82 of game.jprm: three for each character and 0x2A4 more in 0x400 bytes. (Next would be the
# main stack of 0x40000 bytes, where the sort functions keep lists of up to 8 bytes for each character.)
LARGEST_LIMIT = (0x400 * 8 - 0x2A4) // 3
MACRO_HEADER = 'game/character_limit.h'
NUMBER = r'0x[0-9A-Fa-f]+|\d+'
VALUE = re.compile(rf'(-?)LIMIT(?:([*/+])({NUMBER}))?(?:\+({NUMBER}))?$')
REPLACED = re.compile(rf'({NUMBER}) -> (.+)$')


def uses_macro(source: Path) -> bool:
    return MACRO_HEADER in source.read_text(encoding='utf-8-sig')


def macro_sources(folder: Path):
    return [source for source in sorted(folder.rglob('*.cpp')) if uses_macro(source)]


def write_wrapper(source: Path, folder: Path, limit: int) -> Path:
    """A file that compiles `source` with another limit and the same compiler settings."""
    settings = [line for line in source.read_text(encoding='utf-8-sig').splitlines()[:10]
                if line.startswith('// armcc')]
    wrapper = folder / f'{source.stem}_limit.cpp'
    wrapper.write_text('\n'.join(settings + [f'#define CHARACTER_LIMIT 0x{limit:X}',
                                             f'#include "{source.resolve().as_posix()}"', '']),
                       encoding='utf-8')
    return wrapper


def evaluate(text: str, limit: int) -> int:
    found = VALUE.match(text)
    if not found:
        raise ValueError(f'cannot read value "{text}"')
    sign, operator, operand, added = found.groups()
    result = limit
    if operator:
        number = int(operand, 0)
        if operator == '/' and limit % number:
            raise ValueError(f'limit 0x{limit:X} is not a multiple of {number}')
        result = {'*': limit * number, '/': limit // number, '+': limit + number}[operator]
    return ((-result if sign else result) + int(added or '0', 0)) & 0xFFFFFFFF


def old_and_new(text: str, limit: int):
    """What retail holds and what this limit needs."""
    replaced = REPLACED.match(text)
    if replaced:
        return int(replaced[1], 0), evaluate(replaced[2], limit)
    return evaluate(text, RETAIL_LIMIT), evaluate(text, limit)


def decode_immediate(instruction: int) -> int:
    """Operand 2 of an ARM data-processing instruction with an immediate."""
    if (instruction >> 25) & 7 != 1:
        raise ValueError(f'{instruction:08X} is not a data-processing instruction with an immediate')
    rotate = ((instruction >> 8) & 0xF) * 2
    value = instruction & 0xFF
    return ((value >> rotate) | (value << (32 - rotate))) & 0xFFFFFFFF


def encode_immediate(instruction: int, value: int) -> int:
    for half in range(16):
        rotate = half * 2
        rotated = ((value << rotate) | (value >> (32 - rotate))) & 0xFFFFFFFF
        if rotated < 0x100:
            return (instruction & ~0xFFF) | (half << 8) | rotated
    raise ValueError(f'0x{value:X} does not fit an ARM immediate; choose a rounder limit')


def literal_address(instruction: int, address: int) -> int:
    if (instruction >> 16) & 0xF7F != 0x51F:  # ldr rD, [pc, #+-offset], any condition
        raise ValueError(f'{instruction:08X} does not load a literal')
    offset = instruction & 0xFFF
    return address + 8 + (offset if instruction & (1 << 23) else -offset)


def new_words(read, row, limit):
    """{address: new word} for one row; ValueError when retail does not hold what the row says."""
    address = int(row['address'], 16)
    old, new = old_and_new(row['value'], limit)
    if row['form'] == 'literal':
        word = literal_address(read(address), address)
        if read(word) != old:
            raise ValueError(f'literal is 0x{read(word):X}, expected 0x{old:X}')
        return {word: new}
    if row['form'] == 'data':
        if read(address) != old:
            raise ValueError(f'data word is 0x{read(address):X}, expected 0x{old:X}')
        return {address: new}
    if row['form'] != 'immediate':
        raise ValueError(f'unknown form "{row["form"]}"')
    if not row['second']:
        parts = {address: (old, new)}
    else:
        parts = {address: (old & ~0xFF, new & ~0xFF), int(row['second'], 16): (old & 0xFF, new & 0xFF)}
    words = {}
    for place, (old_part, new_part) in parts.items():
        if decode_immediate(read(place)) != old_part:
            raise ValueError(f'0x{place:X} holds 0x{decode_immediate(read(place)):X}, expected 0x{old_part:X}')
        words[place] = encode_immediate(read(place), new_part)
    return words


def apply(image: bytearray, target, limit: int, rebuilt):
    """Rewrite the listed constants. rebuilt = [(address, size)] of functions compiled from source.

    Returns (manifest entries, problems)."""
    if limit <= RETAIL_LIMIT or limit > LARGEST_LIMIT:
        return [], [f'character limit must be above 0x{RETAIL_LIMIT:X} and at most 0x{LARGEST_LIMIT:X}']
    entries, problems = {}, []

    def read(address):
        offset = address - target.base
        return int.from_bytes(target.image[offset:offset + 4], 'little')

    with open(SITES, newline='', encoding='utf-8') as rows:
        for number, row in enumerate(csv.DictReader(rows), 2):
            where = f'{SITES.name}:{number} ({row["address"]})'
            try:
                words = new_words(read, row, limit)
            except ValueError as problem:
                problems.append(f'{where}: {problem}')
                continue
            for address, word in words.items():
                if any(start <= address < start + size for start, size in rebuilt):
                    problems.append(f'{where}: function is also built from source; remove the row')
                    continue
                offset = address - target.base
                image[offset:offset + 4] = word.to_bytes(4, 'little')
                # two instructions may share one literal, so collect by address
                entries[address] = {'name': f'constant in 0x{row["function"]}', 'address': f'0x{address:X}',
                                    'size': 4, 'slot': 4, 'kind': 'mod', 'matches_retail': False,
                                    'origin': f'{row["value"]} for LIMIT 0x{limit:X}',
                                    'source': SITES.name}
    return list(entries.values()), problems
