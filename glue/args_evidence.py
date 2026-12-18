"""Where does a callee really use an argument register?  args_evidence.py <check_only list>   (one line per callee and register)

For every callee of the list: the first instructions that read the register before anything wrote it, with the chain of
calls that leads there, and whether the function reads arguments from its caller's stack. `only ...` marks evidence that
is weak (read only in a deeper call, or only in a conditional instruction), the place to look for false alarms.
"""
import re, sys
import callee_reads as C, original_calls

def evidence(address, register, depth=C.DEPTH, done=None):
    """[(chain, address, text, conditional)] - unconditional direct reads first"""
    done = set() if done is None else done
    if (address, register) in done:
        return []
    done.add((address, register))
    found, seen, work = [], set(), [(address & ~1, address & 1)]
    while work:
        at, thumb = work.pop()
        while (at, thumb) not in seen and len(seen) < C.LIMIT and 0x100000 <= at < 0x100000 + len(original_calls.code):
            seen.add((at, thumb))
            d = C.instruction(at, thumb)
            if d is None:
                break
            name, operands, read, write, conditional, target, size = d
            if name.startswith(("push", "vpush")) or (name.startswith("stm") and operands.startswith("sp!")):
                at += size; continue
            if name.startswith(("bl", "blx")) and target is not None and not name.startswith(("ble", "blt", "bls")):
                callee = target | (thumb ^ name.startswith("blx"))
                if depth:
                    found += [([f"{callee & ~1:08x}", *c], a, t, k) for c, a, t, k in evidence(callee, register, depth - 1, done)]
                if conditional:
                    at += size; continue
                break
            if register in read:
                found.append(([], at, f"{name} {operands}", conditional)); break
            if name == "svc" or name.startswith("blx"):
                break
            if name in ("cbz", "cbnz"):
                work.append((int(operands.split("#")[-1], 16), thumb)); at += size; continue
            if name[0] == "b" and target is not None and name not in ("bic", "bics", "bfi", "bfc", "bkpt"):
                work.append((target, thumb))
                if not conditional: break
                at += size; continue
            if (name.startswith("bx") or "pc" in operands.split(",")[0] or (name.startswith(("pop", "ldm")) and "pc" in operands)) and not conditional:
                break
            if register in write: break
            at += size
    return sorted(found, key=lambda f: (f[3], len(f[0])))

def stack_arguments(address):
    """offsets of the caller's frame the straight-line start of the function reads"""
    at, thumb, depth, found = address & ~1, address & 1, 0, set()
    for _ in range(60):
        d = C.instruction(at, thumb)
        if d is None: break
        name, operands, _, _, conditional, target, size = d
        if name == "push": depth += 4 * len(re.sub(r"[{}]", "", operands).split(","))
        elif name == "vpush": depth += (8 if "d" in operands else 4) * len(operands.split(","))
        elif name == "sub" and operands.startswith("sp, "): depth += int(operands.split("#")[-1], 0)
        elif name.startswith(("ldr", "vldr")) and (m := re.search(r"\[sp(?:, #(0x[0-9a-f]+|\d+))?\]$", operands)):
            if int(m[1] or "0", 0) >= depth: found.add(int(m[1] or "0", 0) - depth)
        elif name[0] == "b" and target is not None and name not in ("bic", "bfi", "bfc") and not name.startswith("bl") and not conditional: break
        elif "pc" in operands.split(",")[0] or name.startswith("bx"): break
        at += size
    return sorted(found)

if __name__ == "__main__":
    callees = {}
    for line in open(sys.argv[1]):
        if m := re.match(r"check only (\w{8}): FUN_(\w{8}) reads (.*), not", line):
            callees.setdefault(int(m[2], 16), [set(), []])
            callees[int(m[2], 16)][0].update(m[3].split()); callees[int(m[2], 16)][1].append(m[1])
    for callee, (registers, callers) in callees.items():
        a = callee | (original_calls.mode.get(callee) == "thumb")
        print(f"{callee:08X} all: {' '.join(sorted(C.reads(a)))}; stack: {stack_arguments(a)}; callers: {' '.join(callers[:6])}{' +%d' % (len(callers) - 6) if len(callers) > 6 else ''}")
        for r in sorted(registers):
            e = evidence(a, r)
            if not e: print(f"    {r}: no read found"); continue
            chain, at, text, conditional = e[0]
            weak = "" if not chain and not conditional else f"   only {'conditional ' if conditional else ''}{'via ' + ' '.join(chain) if chain else ''}"
            print(f"    {r}: {at:08X} {text}{weak} ({len(e)} places)")
