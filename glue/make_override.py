"""Write the override .c for FUN_00500a74: template + the function copied from the decomp. Usage: make_override.py <out dir>"""
import pathlib, sys
here = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
from port_paths import DECOMP
source = (DECOMP / "src/unsorted/batches/b13/SmallHand_b13x.cpp").read_text(encoding="utf-8")
head = 'extern "C" int FUN_00500a74(int v) {\n'
if len(sys.argv) != 2 or source.count(head) != 1:
    sys.exit("usage: make_override.py <out dir> (or the function moved out of SmallHand_b13x.cpp)")
start = source.index(head)
text = source[start:source.index("\n}\n", start) + 3].replace('extern "C" ', "static ", 1)
template = (here / "FUN_00500a74.c.in").read_text(encoding="utf-8")
out = pathlib.Path(sys.argv[1]) / "FUN_00500a74.c"
out.write_text(template.replace("/*@FUNCTION@*/", text), encoding="utf-8")
print("wrote", out)
