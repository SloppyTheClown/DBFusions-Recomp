"""Shows only where a function of v2.2.0 (USA) uses another number in another version: a struct or a constant that moved.

    python diff_offsets.py <v2.2.0 code.bin> <its exheader> <its functions.csv> <other code.bin> <exheader> <functions.csv> <map.tsv> <address> ...

Like diff_function.py, which cuts a function short when the other version's list has a wrong end for it. This one reads as many
bytes as v2.2.0's has. Run it for the functions a mod's struct offsets come from; what differs goes into offsets.tsv.
"""
import difflib
import sys

from address_map import AddressMap
from diff_function import lines
from map_addresses import Version


def text_of(line):
    """without the address in front, which is another one in every version"""
    return " ".join(str(part) for part in line[1:]) if isinstance(line, (tuple, list)) else line.split(" ", 1)[1]


def main():
    if len(sys.argv) < 9:
        sys.exit(__doc__)
    here, there, addresses = Version(*sys.argv[1:4]), Version(*sys.argv[4:7]), AddressMap(sys.argv[7])
    for argument in sys.argv[8:]:
        start = int(argument, 16)
        other, _ = addresses.look_up(start)
        if other is None or start not in here.size:
            print(f"{start:X}: not found, look at it by hand")
            continue
        there.size[other] = here.size[start]
        ours, theirs = [[text_of(line) for line in lines(version, place)] for version, place in ((here, start), (there, other))]
        changed = [(ours[a:b], theirs[c:d]) for kind, a, b, c, d in difflib.SequenceMatcher(None, ours, theirs, False).get_opcodes() if kind != "equal"]
        print(f"{start:X} -> {other:X}: {len(ours)} instructions, " + (f"{len(changed)} places differ" if changed else "the same"))
        for old, new in changed[:12]:
            print(f"    {' | '.join(old[:3])}   ->   {' | '.join(new[:3])}"[:200])


if __name__ == "__main__":
    main()
