"""add_checked.py <glue.c> <stats file>... [--write]   adds functions a check run called and found equal to the original to glue/functions/

The stats files are what FUSIONS_OVERRIDE_LOG wrote with FUSIONS_OVERRIDE=check. A function goes in when it was really compared
(a call that returned and wrote nothing shows nothing) and no run saw a difference. A function that differs goes to differs_from_original.txt and out of the lists, so the port runs the original
code for it; it is not added again until its line there is deleted. Without --write only prints."""
import collections, pathlib, re, sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
import port_paths
LISTS = {False: ROOT / "glue/functions/called_leaf_functions.txt", True: ROOT / "glue/functions/called_caller_functions.txt"}
DIFFERS = ROOT / "glue/functions/differs_from_original.txt"
PROBLEMS = ("wrong_result", "wrong_write", "missed_write", "wrong_call")
HARMLESS = {"0056B424"}  # differs in padding bytes only: Notes, 3ds-decomp-and-port-landscape.md

args = [a for a in sys.argv[1:] if a != "--write"]
glue = pathlib.Path(args[0]).read_text(encoding="utf-8")
table = re.search(r"const GlueFunction glue_functions\[\] = \{\n(.*?)\n\};", glue, re.S)
callers, check_only = set(), set()
for row in table[1].splitlines() if table else []:
    name = re.search(r"RECOMP_ORIGINAL\(0x([0-9A-F]+)\)", row)[1]
    callers.add(name)
    if int(row.split(",")[13], 0):  # field order: FIELDS in make_glue.py. The source relies on leftover registers, never run as ours
        check_only.add(name)

total = collections.defaultdict(collections.Counter)
for path in args[1:]:
    head, *rows = [line.split() for line in open(path)]
    for row in rows:
        total[row[0]].update(dict(zip(head[1:-1], map(int, row[1:-1]))))

listed = {line.split()[1].upper() for p in LISTS.values() for line in p.read_text().splitlines() if line.strip()}
known = {line.split()[0] for line in DIFFERS.read_text(encoding="utf-8").splitlines() if line and line[0] != "#"} if DIFFERS.exists() else set()
sizes = {}
for line in (port_paths.DECOMP / "config/v2.2.0/matched.csv").read_text(encoding="utf-8").splitlines()[1:]:
    address, size = line.split(",")[:2]
    sizes[int(address, 16)] = int(size, 16)

new, differs, unseen = [], [], 0
for name, t in sorted(total.items()):
    if any(t[p] for p in PROBLEMS):
        if name not in HARMLESS:
            differs.append(name)
    elif t["compared"] <= t["no_effect"] and not t["segments"]:
        unseen += t["calls"] > 0
    elif name not in listed | check_only | known and not t["abandoned"]:
        new.append(name)
print(f"{len(total)} functions, {sum(t['calls'] > 0 for t in total.values())} called, {len(new)} new without a difference, "
      f"{len(differs)} differ, {unseen} called but nothing to compare")
print("differ:", " ".join(n + ("(listed)" if n in listed else "") for n in differs))
if "--write" in sys.argv:
    for calls_others, path in LISTS.items():
        rows = [line for line in path.read_text(encoding="utf-8").splitlines() if line.split()[1].upper() not in differs]
        added = [f"{total[n]['calls']} {n} {sizes[int(n, 16)]}" for n in new if (n in callers) == calls_others]
        path.write_text("\n".join(rows + added) + "\n", encoding="utf-8")
        print(f"{path.name}: +{len(added)}, {len(rows) + len(added)} now")
    with open(DIFFERS, "a", encoding="utf-8") as f:
        for n in differs:
            if n not in known:
                f.write(f"{n} calls {total[n]['calls']} " + " ".join(f"{p} {total[n][p]}" for p in PROBLEMS if total[n][p]) + "\n")
