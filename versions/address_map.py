"""Reads what map_addresses.py wrote, and finds the addresses of v2.2.0 (USA) our sources name.

    python address_map.py check <map.tsv> <v2.2.0 functions.csv> <file> ...
        which addresses in these files have no place in the other version, and which functions changed (diff_function.py shows how)
"""
import bisect
import re
import sys

# text, rodata, data and bss of the versions we know are all in here; bigger numbers are other things
FIRST, LAST = 0x100000, 0x7FFFFF
ADDRESS = re.compile(r"\b0x(0{0,2}[1-7][0-9A-Fa-f](?:_?[0-9A-Fa-f]){4})[uUlL]*\b")  # C's 0x0059D17Cu too
# between two addresses that moved by the same distance, this far apart at most, everything moved by it
NEAR = 0x1000


class AddressMap:
    def __init__(self, path):
        self.found = {}
        self.sure = {}
        self.length = {}
        for line in open(path, encoding="utf-8").read().splitlines()[1:]:
            a, b, length, kind, sure = line.split("\t")
            self.length[int(a, 16)] = int(length)
            self.found[int(a, 16)] = int(b, 16)
            self.sure[int(a, 16)] = (kind, sure)
        self.sorted = sorted(self.found)

    def look_up(self, address):
        """(the other version's address or None, how it was found)"""
        if address in self.found:
            kind, sure = self.sure[address]
            return self.found[address], f"{kind} {sure}"
        at = bisect.bisect_left(self.sorted, address)
        if at and address < self.sorted[at - 1] + self.length[self.sorted[at - 1]]:
            piece = self.sorted[at - 1]
            return address - piece + self.found[piece], "in " + " ".join(self.sure[piece])
        if 0 < at < len(self.sorted):
            below, above = self.sorted[at - 1], self.sorted[at]
            moved = self.found[below] - below
            if moved == self.found[above] - above and above - below <= NEAR:
                return address + moved, "between"
        return None, "not found"


    def changes_after(self, address, functions):
        """[(start, end)] of what isn't the same in the function at address, by v2.2.0's functions.csv starts"""
        at = bisect.bisect_right(functions, address) - 1
        here, end, gaps = functions[at], functions[at + 1], []
        while here < end:
            piece = bisect.bisect_right(self.sorted, here) - 1
            stop = self.sorted[piece] + self.length[self.sorted[piece]] if piece >= 0 else 0
            if stop > here:
                here = stop
                continue
            following = min(self.sorted[piece + 1] if piece + 1 < len(self.sorted) else end, end)
            gaps.append((here, following))
            here = following
        return gaps


def addresses_in(text):
    """[(match, address)] of the numbers in a source that can be addresses of the game"""
    return [(match, int(match.group(1).replace("_", ""), 16)) for match in ADDRESS.finditer(text)]


def main():
    if len(sys.argv) < 5 or sys.argv[1] != "check":
        sys.exit(__doc__)
    addresses = AddressMap(sys.argv[2])
    functions = sorted(int(line.split(",")[0], 16) for line in open(sys.argv[3], encoding="utf-8").read().splitlines()[1:])
    for path in sys.argv[4:]:
        text = open(path, encoding="utf-8").read()
        used = {address for _, address in addresses_in(text)}
        results = {address: addresses.look_up(address) for address in sorted(used)}
        bad = []
        for address, (other, how) in results.items():
            changes = addresses.changes_after(address, functions) if functions[0] <= address < functions[-1] else []
            votes = how.split()[-1].split("/")
            if other is None or len(votes) == 2 and votes[0] != votes[1]:
                bad.append(f"{address:X} {how}")
            if changes:
                bad.append(f"{address:X} changed at " + ", ".join(f"{start:X}-{end:X}" for start, end in changes[:4]) + (" ..." if changes[4:] else ""))
        if used:
            print(f"{path}: {len(used)} addresses, {sum(1 for other, _ in results.values() if other is None)} not found"
                  + "".join(f"\n    {line}" for line in bad))


if __name__ == "__main__":
    main()
