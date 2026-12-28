"""Do the decompiled functions in glue.c still use all the data their originals use?

python glue/find_lost_data.py <glue.c>

Compares the data addresses each original loads with the numbers in our C. A static variable of a decompiled file has no address of the
game's, so Clang gave it one of its own or dropped it: 0x59FB70 no longer wrote three keys, and online battles ended at once (0.3.0).
make_glue.py refuses those functions, this looks from the other side. Needs capstone. Exit code 1 with a finding."""
import re
import struct
import sys
from pathlib import Path

from capstone import CS_ARCH_ARM, CS_MODE_ARM, Cs

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import port_paths  # noqa: E402

BASE, DATA, DATA_END = 0x100000, 0x6C0000, 0xA00000
NEAR = 0x1000  # Clang reaches neighbours from one address
# looked at: loads the address and never uses it
FINE = {0x50128C}


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    code = Path(port_paths.GAME_CODE).read_bytes()
    size = {}
    for name in ("called_leaf_functions.txt", "called_caller_functions.txt"):
        for line in (HERE / "functions" / name).read_text("utf8").splitlines():
            parts = line.split()
            try:
                size[int(parts[-2], 16)] = int(parts[-1], 0)
            except (ValueError, IndexError):
                pass
    bodies = {}
    for m in re.finditer(r"^/\* FUN_([0-9a-f]{8}): (.*?) \*/\n(.*?)(?=^/\* FUN_|^GlueStats)", Path(sys.argv[1]).read_text("utf8"), re.M | re.S):
        source, text = bodies.get(int(m[1], 16), (m[2], ""))
        bodies[int(m[1], 16)] = (source, text + m[3])
    disassembler = Cs(CS_ARCH_ARM, CS_MODE_ARM)
    looked_at = found = 0
    for address, (source, text) in bodies.items():
        if address not in size:
            continue
        looked_at += 1
        used = set()
        for i in disassembler.disasm(code[address - BASE:address - BASE + size[address]], address):
            m = i.mnemonic.startswith("ldr") and re.match(r"r\d+, \[pc, #(-?0x[0-9a-f]+|-?\d+)\]", i.op_str)
            if m:
                used.add(struct.unpack_from("<I", code, i.address + 8 + int(m[1], 0) - BASE)[0])
        ours = {int(x, 16) for x in re.findall(r"0x([0-9A-Fa-f]+)u", text)}
        lost = [hex(a) for a in sorted(used) if DATA <= a < DATA_END and all(abs(a - b) >= NEAR for b in ours)]
        if lost and address not in FINE:
            found += 1
            print(f"{address:08X} {source}: never mentions {', '.join(lost)}")
    print(f"{looked_at} of {len(bodies)} functions looked at, {found} lost data")
    if looked_at < 1000:
        sys.exit("find_lost_data: too few functions, is this a whole glue.c?")
    sys.exit(found > 0)


if __name__ == "__main__":
    main()
