"""For each pair of a check_only list: the caller's source, where the callee is declared, and the retail code of both.

    python missing_args_dossier.py <check_only list> <out dir>     writes <caller>.txt and decls.txt (ROM-derived: scratch folder only)
"""
import csv, pathlib, re, subprocess, sys
HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from port_paths import DECOMP as REPO
CONFIG = REPO / "config/v2.2.0"
sys.path.insert(0, str(HERE)); sys.path.insert(0, str(REPO / "tools"))
import original_calls
from disasm import listing
from target import Target

out = pathlib.Path(sys.argv[2]); out.mkdir(exist_ok=True)
target = Target()
rows = lambda n: csv.DictReader(open(CONFIG / n))
size = {int(r["address"], 16): int(r["size"], 16) for r in rows("functions.csv")}
source = {int(r["address"], 16): r["source"] for r in rows("matched.csv")}
names = {}
for r in rows("symbols.csv"):
    names.setdefault(int(r["address"], 16), []).append(r["name"])
files = [p for d in ("src", "include", "libs", "semantic") for p in (REPO / d).rglob("*") if p.suffix in (".cpp", ".h", ".hpp", ".c")]
text = {p: p.read_text(encoding="utf-8", errors="replace") for p in files}

def plain(a):
    """the part of a mangled name one can search for"""
    found = [f"FUN_{a:08x}"]
    for n in names.get(a, []):
        m = re.match(r"_ZNK?((?:\d+\w+)+)", n) or re.match(r"_Z(\d+\w+)", n)
        found.append(n)
        if m:
            s, parts = m[1], []
            while (k := re.match(r"\d+", s)):
                parts.append(s[k.end():k.end() + int(k[0])]); s = s[k.end() + int(k[0]):]
            if parts: found.append(parts[-1])
    return found

def code(a, limit):
    n = size.get(a, 0x80)
    thumb = original_calls.mode.get(a) == "thumb"
    return "\n".join(listing(target, target.read(a, min(n, limit)), a, thumb, None))

def where(a):
    lines = []
    pattern = re.compile("|".join(rf"\b{re.escape(n)}\b" for n in plain(a)))
    for p, t in text.items():
        for number, line in enumerate(t.splitlines(), 1):
            if pattern.search(line):
                lines.append(f"{p.relative_to(REPO).as_posix()}:{number}: {line.strip()[:170]}")
    return lines

pairs = {}
for line in open(sys.argv[1]):
    if m := re.match(r"check only (\w{8}): (?:FUN_(\w{8}) reads (.*), not|result)", line):
        pairs.setdefault(int(m[1], 16), []).append((int(m[2], 16), m[3]) if m[2] else (None, "no return statement"))
decls = []
seen = set()
for caller, callees in pairs.items():
    s = source.get(caller, "?")
    part = [f"##### {caller:08X} {s} {names.get(caller, '')}"]
    t = text[REPO / s]
    L = t.splitlines()
    hit = [i for i, l in enumerate(L) if any(re.search(rf"\b{re.escape(n)}\b", l) for n in plain(caller))]
    for i in hit:
        if L[i].rstrip().endswith(";"): continue
        j = i
        while j < len(L) and L[j].rstrip() != "}" and not (j == i and L[j].rstrip().endswith("}")): j += 1
        part += [f"{k + 1}: {L[k]}" for k in range(max(0, i - 3), min(j + 1, i + 60))] + ["--"]
    part += ["--- retail caller", code(caller, 0x140)]
    for callee, regs in callees:
        part.append(f"--- callee {callee and hex(callee)} {regs} {names.get(callee, '')} matched in {source.get(callee)}" if callee else regs)
        if callee and callee not in seen:
            seen.add(callee)
            part.append(code(callee, 0x60))
            decls += [f"## {callee:08X} {regs}"] + where(callee)
    (out / f"{caller:08X}.txt").write_text("\n".join(part), encoding="utf-8")
(out / "decls.txt").write_text("\n".join(decls), encoding="utf-8")
print(len(pairs), "callers", len(seen), "callees")
