"""Writes overrides that count how often matched functions are called in a run (to $TRACE_OUT at exit: count address size).

    python make_trace.py <out dir>      every matched function that calls others (the leaf ones: list_leaf_matches.py)
"""
import csv, pathlib, sys
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
from port_paths import DECOMP
import original_calls

config = DECOMP / "config/v2.2.0"
size = {int(r["address"], 16): int(r["size"], 16) for r in csv.DictReader(open(config / "functions.csv"))}
chosen = []
for r in csv.DictReader(open(config / "matched.csv")):
    a = int(r["address"], 16)
    if a in size and any(original_calls.calls(a, size[a])):
        chosen.append(a)
lines = ['#include <stdio.h>', '#include <stdlib.h>', '#include "overrides.h"', f"static unsigned long long n[{len(chosen)}]; static int on;",
         "static const char *const who[] = {" + ",".join(f'"{a:08X} {size[a]}"' for a in chosen) + "};",
         'static void dump(void) { const char *p = getenv("TRACE_OUT"); FILE *f = p ? fopen(p, "w") : 0; if (!f) return;',
         '  for (unsigned i = 0; i < sizeof n / sizeof *n; i++) if (n[i]) fprintf(f, "%llu %s\\n", n[i], who[i]); fclose(f); }',
         "#define HIT(i) do { if (!on) { on = 1; atexit(dump); } n[i]++; } while (0)"]
for i, a in enumerate(chosen):
    entry = f"0x{a | (original_calls.mode.get(a) == 'thumb'):08X}"
    lines.append(f"RECOMP_OVERRIDE({entry}) {{ HIT({i}); TAIL_CALL(RECOMP_ORIGINAL({entry})); }}")
out = pathlib.Path(sys.argv[1]); out.mkdir(parents=True, exist_ok=True)
(out / "trace.c").write_text("\n".join(lines) + "\n")
print(len(chosen), "functions")
