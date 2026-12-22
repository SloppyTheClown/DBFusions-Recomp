"""Shows how a function of v2.2.0 (USA) differs in another version, addresses left out.

    python diff_function.py <v2.2.0 code.bin> <its exheader> <its functions.csv> <other code.bin> <exheader> <functions.csv> <map.tsv> <address> ...

Needs capstone. What to look for: other offsets in loads and stores (a struct changed), other constants, calls added or gone.
"""
import difflib
import re
import sys

import capstone

from address_map import AddressMap
from map_addresses import IMAGE_BASE, Version

TARGET = re.compile(r"#0x[0-9a-f]{6,}")


def lines(version, start):
    decoder = capstone.Cs(capstone.CS_ARCH_ARM, capstone.CS_MODE_THUMB if start in version.thumb else capstone.CS_MODE_ARM)
    decoder.skipdata = True
    raw = version.code[start - IMAGE_BASE : start - IMAGE_BASE + version.size[start]]
    out = []
    for instruction in decoder.disasm(raw, start):
        operands = instruction.op_str
        found = re.search(r"\[pc, #(-?0x[0-9a-f]+|-?\d+)\]", operands)
        if found and instruction.mnemonic.startswith("ldr"):
            at = instruction.address + 8 + int(found.group(1), 0) - IMAGE_BASE
            word = int.from_bytes(version.code[at : at + 4], "little")
            operands = operands.replace(found.group(0), "=address" if IMAGE_BASE <= word < version.end else f"=0x{word:X}")
        if instruction.mnemonic.startswith("b"):
            operands = TARGET.sub(lambda hit: "inside" if start <= int(hit.group(0)[1:], 16) < start + version.size[start] else "function", operands)
        if instruction.mnemonic == ".byte" or IMAGE_BASE <= int.from_bytes(instruction.bytes, "little") < version.end:
            continue  # literal pool
        out.append((instruction.address, f"{instruction.mnemonic} {operands}"))
    return out


def main():
    if len(sys.argv) < 9:
        sys.exit(__doc__)
    old, new, addresses = Version(*sys.argv[1:4]), Version(*sys.argv[4:7]), AddressMap(sys.argv[7])
    for address in (int(text, 16) for text in sys.argv[8:]):
        start = old.function_at(address)
        other, how = addresses.look_up(start)
        if other is None:
            print(f"==== {start:X}: not found")
            continue
        if start not in old.size or other not in new.size:
            print(f"==== {start:X} -> {other:X}, {how}, not the start of a function in " + ("v2.2.0" if start not in old.size else "the other"))
            continue
        a, b = lines(old, start), lines(new, other)
        print(f"==== {start:X} -> {other:X}, {how}, {len(a)} and {len(b)} instructions")
        matcher = difflib.SequenceMatcher(None, [text for _, text in a], [text for _, text in b], autojunk=False)
        for tag, a0, a1, b0, b1 in matcher.get_opcodes():
            if tag != "equal":
                for at, text in a[a0:a1]:
                    print(f"  - {at:X} {text}")
                for at, text in b[b0:b1]:
                    print(f"  + {at:X} {text}")


if __name__ == "__main__":
    main()
