"""Find every place in the code that may hold the character limit (0x440) or a value derived from it.

armcc writes the same value in several ways, so a search for `#0x440` alone misses most of them:
  cmp/mov  #0x440, #0x43F, #0x450 (0x440 + 0x10)
  size     #0x1100 (ints), #0x220 (loop unrolled by two), #0x4400 (save records of 0x10 bytes)
  pair     #0x400 and #0x40..#0x5A on the same register within a few instructions (0x440 + n)
  literal  0x43F, 0x440 + n, +-0x440 * 0x54 in a literal pool
`0x440 + n` with n < 0x1B is the list index of base_param_system entry n.
Pairs are often plain struct offsets (add, add, then used as an address): read the code.
Run: python mods/character_limit/limit_literals.py [--all]   (--all: also lone size values)
"""
import csv
import re
import sys
from pathlib import Path

import capstone

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
import port_paths  # noqa: E402
sys.path.insert(0, str(port_paths.DECOMP / 'tools'))
from target import Target  # noqa: E402

LIMIT = 0x440
RECORD_SIZE = 0x54     # base_param record
SYSTEM_RECORDS = 0x1B  # base_param_system records that have a list index
PAIR_WINDOW = 8        # instructions between the two halves of a split constant

INDEXES = {LIMIT + n for n in range(-1, SYSTEM_RECORDS)}
LITERALS = INDEXES | {LIMIT * RECORD_SIZE, -LIMIT * RECORD_SIZE & 0xFFFFFFFF}
SIZES = {LIMIT * 4, LIMIT // 2, LIMIT * 0x10}
IMMEDIATE = re.compile(r'#(-?)(0x[0-9a-f]+|\d+)\]?$')


def sites(target, start, size, text_end, disassembler):
    code = target.read(start, size)
    halves = []  # (position, instruction, value) of recent #0x400 / #0x40..0x5A
    for position in range(0, size - 3, 4):
        for ins in disassembler.disasm(code[position:position + 4], start + position):
            found = IMMEDIATE.search(ins.op_str)
            if not found or 'sp' in ins.op_str:
                continue
            value = int(found.group(2), 0)
            text = f'{ins.address:06X} {ins.mnemonic} {ins.op_str}'
            name = ins.mnemonic[:3]
            if '[pc' in ins.op_str and name == 'ldr':
                word = ins.address + 8 + (-value if found.group(1) else value)
                if word % 4 == 0 and word < text_end and target.word(word) in LITERALS:
                    yield 'literal', f'{text} ; [{word:06X}]={target.word(word):08X}'
            elif '[' in ins.op_str:
                continue
            elif name in ('cmp', 'mov', 'add', 'sub', 'rsb', 'cmn') and value in INDEXES:
                yield 'index', text
            elif value in SIZES:
                yield 'size', text
            elif name in ('add', 'sub', 'mov', 'cmp', 'orr', 'rsb'):
                register = ins.op_str.split(',')[0]
                if value == 0x400 or 0x40 <= value <= 0x5A:
                    for old_position, old, old_value, old_register in halves:
                        if (position - old_position <= PAIR_WINDOW * 4 and old_register in ins.op_str
                                and (value == 0x400) != (old_value == 0x400)):
                            yield 'pair', f'{old.address:06X} {old.mnemonic} {old.op_str} | {text}'
                    halves = [h for h in halves if position - h[0] <= PAIR_WINDOW * 4]
                    halves.append((position, ins, value, register))


def main():
    show_all = '--all' in sys.argv
    target = Target()
    text_end = int(target.settings['text_end'], 0)
    disassembler = capstone.Cs(capstone.CS_ARCH_ARM, capstone.CS_MODE_ARM)
    with open(port_paths.ANALYSIS / 'status.csv', encoding='utf-8') as rows:
        for row in csv.DictReader(rows):
            start, size = int(row['entry'], 16), int(row['size'], 16)
            if size < 8 or start + size > text_end or start % 4:
                continue
            found = list(sites(target, start, size, text_end, disassembler))
            if found and (show_all or any(kind != 'size' for kind, _ in found)):
                for kind, text in found:
                    print(f"{start:06X} {row['status']:8} {kind:8}{text}")


if __name__ == '__main__':
    main()
