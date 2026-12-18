"""Run callee_reads.py again over the pairs of a check_only list: recheck_list.py <list>"""
import re, sys
import callee_reads, original_calls
gone = kept = 0
for line in open(sys.argv[1]):
    if not (m := re.match(r"check only (\w{8}): FUN_(\w{8}) reads (.*), not", line)):
        continue
    callee = int(m[2], 16)
    now = callee_reads.reads(callee | (original_calls.mode.get(callee) == "thumb"))
    left = sorted(set(m[3].split()) & now)
    gone, kept = gone + (not left), kept + bool(left)
    if left != m[3].split():
        print(m[1], m[2], m[3], "->", " ".join(left) or "nothing: false alarm")
print(gone, "pairs gone,", kept, "left")
