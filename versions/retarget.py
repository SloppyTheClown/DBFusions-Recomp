"""Rewrites the addresses of v2.2.0 (USA) in the code of our mods to another version's: what the port of that version is built from.

    python retarget.py <map.tsv> <out dir> <file.c> ...

Only the code changes, comments keep v2.2.0's addresses. A file with the line ONLY_HERE in it is left out. Fails, writing nothing, when an address has no place in the other version
or two files hook the same function there.
"""
import os
import re
import sys

from address_map import AddressMap, addresses_in

# other places in the game's structures: a version's value for a constant of the mods
OFFSETS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "offsets.tsv")
HOOK = re.compile(r"^RECOMP_OVERRIDE\((0x[0-9A-Fa-f]+)\)", re.M)
# a mod that only v2.2.0 (USA) needs, such as one for its raised character limit
ONLY_HERE = "/* retarget: only v2.2.0 (USA) */"
COMMENT = re.compile(r"/\*.*?\*/|//[^\n]*", re.S)


def retarget(text, addresses):
    """(the new text, [addresses without a place])"""
    comments = [match.span() for match in COMMENT.finditer(text)]
    out, last, lost = [], 0, []
    for match, address in addresses_in(text):
        if any(start <= match.start() < end for start, end in comments):
            continue
        other, _ = addresses.look_up(address)
        if other is None:
            lost.append(address)
            continue
        out += [text[last : match.start()], f"0x{other:08X}"]
        last = match.end(1)  # what follows is C's suffix, 0x...u
    return "".join(out) + text[last:], lost


def offsets_of(map_path):
    """[(constant, value here, value there)] for the version of this map"""
    rows = [line.split("\t") for line in open(OFFSETS, encoding="utf-8").read().splitlines()[1:]]
    return [(name, int(here, 16), int(there, 16)) for version, name, here, there, _ in rows if os.path.basename(map_path) == f"map_{version}.tsv"]


def main():
    if len(sys.argv) < 4:
        sys.exit(__doc__)
    addresses, out = AddressMap(sys.argv[1]), sys.argv[2]
    texts, bad, hooked = {}, [], {}
    unused = {name for name, _, _ in offsets_of(sys.argv[1])}
    for path in sys.argv[3:]:
        source = open(path, encoding="utf-8").read()
        if ONLY_HERE in source.splitlines():
            continue
        text, lost = retarget(source, addresses)
        for name, here, there in offsets_of(sys.argv[1]):
            text, times = re.subn(rf"\b{name} = 0x0*{here:X}\b", f"{name} = 0x{there:X}", text)
            if times:
                unused.discard(name)
        texts[os.path.basename(path)] = text
        for there in HOOK.findall(text):
            if hooked.setdefault(there, path) != path:
                bad.append(f"{path}: {there} there is hooked by {hooked[there]} too")
        if lost:
            bad.append(f"{path}: " + " ".join(f"{address:X}" for address in lost))
    if unused:
        bad.append(f"{OFFSETS}: no mod has " + " ".join(sorted(unused)))
    if bad:
        sys.exit("no place in the other version, or not one of its own:\n  " + "\n  ".join(bad))
    os.makedirs(out, exist_ok=True)
    for name, text in texts.items():
        with open(os.path.join(out, name), "w", encoding="utf-8", newline="\n") as file:
            file.write(text)


if __name__ == "__main__":
    main()
