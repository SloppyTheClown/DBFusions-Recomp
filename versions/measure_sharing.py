"""How much code the six game versions could share in one program.

Reads the instructions noted in the generated code*.c files of finished per-version builds. Two functions are the same
when they have the same instructions at the same distances from their start, not counting where branches that leave the
function go: those become slots in a table per version. Literals are read from the game's memory, so they don't count.

usage: python measure_sharing.py <RECOMP_WORK> [--list <file>]   (--list writes the functions only one version has)
"""
import collections, glob, os, re, sys
from multiprocessing import Pool

VERSIONS = ["port", "port_eu-2.2.0", "port_jp-2.2.0", "port_eu-1.0.0", "port_jp-1.0.0", "port_1.0.0"]
START = re.compile(rb"^uint32_t ([ft])_([0-9A-F]{8})\(Context \*ctx\) \{$", re.M)
COMMENT = re.compile(rb"^    /\* ([0-9A-F]{8}) ([0-9A-F]{4,8}) \*/$", re.M)


def shape(entry, thumb, code):
    """the function without its addresses"""
    own = {a for a, _ in code}
    out = []
    skip = None
    for i, (a, op) in enumerate(code):
        if not thumb and op >> 28 != 15 and (op >> 25) & 7 == 5 or not thumb and op >> 25 == 0x7D:  # b, bl, blx
            offset = ((op & 0xFFFFFF) ^ 0x800000) - 0x800000
            target = a + 8 + offset * 4
            out.append((a - entry, op >> 24, target - entry if target in own and not op >> 24 & 1 else None))
        elif thumb and op >> 11 in (0x1E, 0x1D, 0x1F, 0x1C):  # bl halves and b
            out.append((a - entry, op >> 11, None))
        else:
            out.append((a - entry, op, None))
    return hash(tuple(out))


def read(path):
    with open(path, "rb") as f:
        text = f.read()
    starts = list(START.finditer(text))
    out = []
    for m, following in zip(starts, starts[1:] + [None]):
        body = text[m.end():following.start() if following else len(text)]
        code = [(int(a, 16), int(op, 16)) for a, op in COMMENT.findall(body)]
        entry = int(m[2], 16)
        out.append((entry, (m[1] == b"t", shape(entry, m[1] == b"t", code)), len(code)))
    return out


if __name__ == "__main__":
    work = [(v, p) for v in VERSIONS for p in sorted(glob.glob(os.path.join(sys.argv[1], v, "code", "code[0-9]*.c")))]
    if not work:
        sys.exit("no generated code there")
    rows = collections.defaultdict(list)
    with Pool(20) as pool:
        for (version, _), found in zip(work, pool.map(read, [p for _, p in work], chunksize=8)):
            rows[version] += found
    have, total = collections.Counter(), 0
    listing = open(sys.argv[3], "w") if "--list" in sys.argv else None
    for version in VERSIONS:
        seen, added, new = collections.Counter(), 0, 0
        for entry, key, count in rows[version]:
            seen[key] += 1
            if seen[key] > have[key]:
                have[key] += 1
                new, added = new + 1, added + count
                if listing and version != "port":
                    print(version, f"{entry:08X}", count, sep="\t", file=listing)
        total += added
        print(f"{version:15} {len(rows[version]):6} functions {sum(r[2] for r in rows[version]):8} instructions,"
              f" new {new:6} functions {added:8} instructions")
    print(f"all together {total / sum(r[2] for r in rows['port']):.2f} times the first")
