"""Which argument registers does a guest function read before it writes them?  callee_reads.py <hex address>...

A matched caller may declare a callee with too few parameters: the original happens to have the right value in
r0, so the bytes match, but compiled for anything else the callee gets garbage. The comparison at run time
cannot see that (nothing declared, nothing to compare), so make_glue.py asks here.

Follows the code of ARM and Thumb functions, jumps and calls included. Pushes do not count as reads: armcc
pushes r0-r3 mostly to make room (so `push {r0}` followed by a load from the stack is missed). A register that is only read on a path never taken still counts.
"""
import functools, sys
import capstone
from capstone import arm
import original_calls

CORE = {getattr(arm, f"ARM_REG_R{i}"): f"r{i}" for i in range(4)}
SINGLE = {getattr(arm, f"ARM_REG_S{i}"): (f"s{i}",) for i in range(16)}
DOUBLE = {getattr(arm, f"ARM_REG_D{i}"): (f"s{2 * i}", f"s{2 * i + 1}") for i in range(8)}
NAMES = {**{k: (v,) for k, v in CORE.items()}, **SINGLE, **DOUBLE}
ALL = frozenset(n for v in NAMES.values() for n in v)
LIMIT = 4000     # instructions looked at per function: more means the walk went astray
DEPTH = 6        # calls followed into calls
decoders = {}
for thumb in (0, 1):
    decoders[thumb] = capstone.Cs(capstone.CS_ARCH_ARM, capstone.CS_MODE_THUMB if thumb else capstone.CS_MODE_ARM)
    decoders[thumb].detail = True


@functools.lru_cache(None)
def instruction(at, thumb):
    i = next(decoders[thumb].disasm(original_calls.code[at - 0x100000:at - 0x100000 + 4], at, 1), None)
    if i is None:
        return None
    reads, writes = i.regs_access()
    listed = [o.reg for o in i.operands[1:] if o.type == arm.ARM_OP_REG]
    if i.mnemonic.startswith("vldm"):    # Capstone leaves out the registers of the list, both ways. Found with
        writes = [*writes, *listed]      # 0x513E08: `vldmia r3, {s0, s1}` made later uses of s0, s1 look like arguments
    elif i.mnemonic.startswith("vstm"):
        reads = [*reads, *listed]
    if i.mnemonic == "mov" and len(set(i.op_str.split(", "))) == 1:
        reads = writes = []  # `mov r0, r0`: the NOP armlink puts where a final jump went to the very next function
    names = lambda registers: frozenset(n for r in registers for n in NAMES.get(r, ()))
    target = next((o.imm & 0xFFFFFFFF for o in i.operands if o.type == arm.ARM_OP_IMM), None)
    return i.mnemonic.split(".")[0], i.op_str, names(reads), names(writes), i.cc not in (arm.ARM_CC_AL, arm.ARM_CC_INVALID), target, i.size


@functools.lru_cache(None)
def reads(address, depth=DEPTH):
    """the argument registers the function at address (bit 0 = Thumb) reads as it was given them"""
    found, seen, work, looked = set(), {}, [(address & ~1, address & 1, frozenset())], 0
    while work:
        at, thumb, written = work.pop()
        while 0x100000 <= at < 0x100000 + len(original_calls.code):
            before = seen.get((at, thumb))
            if before is not None:
                if before <= written:
                    break
                written &= before
            seen[at, thumb] = written
            looked += 1
            decoded = instruction(at, thumb)
            if looked > LIMIT or decoded is None:
                break
            name, operands, read, write, conditional, target, size = decoded
            following = at + size
            if name.startswith(("push", "vpush")) or (name.startswith("stm") and operands.startswith("sp!")):
                at = following
                continue
            # xor of a register with itself, and the like, do not occur in armcc code
            if name.startswith(("bl", "blx")) and target is not None and not name.startswith(("ble", "blt", "bls")):
                callee = target | (thumb ^ name.startswith("blx"))
                if depth:
                    found |= reads(callee, depth - 1) - written
                written |= frozenset() if conditional else ALL
                at = following
                continue
            found |= read - written
            if name == "svc":  # the kernel returns results in r0-r3 (0x108838: handle in r1). Its arguments are not looked at
                written |= {"r0", "r1", "r2", "r3"}
                at = following
                continue
            if name.startswith("blx"):
                written |= ALL  # through a register: what that function reads is not known
                at = following
                continue
            jump = name[0] == "b" and target is not None and name not in ("bic", "bics", "bfi", "bfc", "bkpt")
            if name in ("cbz", "cbnz"):
                target = int(operands.split("#")[-1], 16)
                work.append((target, thumb, written))
                at = following
                continue
            if jump:
                work.append((target, thumb, written))
                if not conditional:
                    break
                at = following
                continue
            leaves = name.startswith("bx") or "pc" in operands.split(",")[0] or (name.startswith(("pop", "ldm")) and "pc" in operands)
            if leaves and not conditional:
                break
            written |= write  # conditional too: armcc pairs `movne r3, ..` with `strne r3, ..`
            at = following
    return frozenset(found)


def in_callers_frame(address):
    """is this a piece of a bigger function? Then it pops, or frees, a frame that it never made"""
    seen, work = set(), [(address & ~1, address & 1)]
    while work:
        at, thumb = work.pop()
        while (at, thumb) not in seen and len(seen) < LIMIT and 0x100000 <= at < 0x100000 + len(original_calls.code):
            seen.add((at, thumb))
            decoded = instruction(at, thumb)
            if decoded is None:
                break
            name, operands, _, _, conditional, target, size = decoded
            if name.startswith(("pop", "vpop")) or (name.startswith("add") and operands.startswith("sp,")) \
                    or (name.startswith(("ldm", "vldm")) and operands.startswith("sp!")):
                return True
            if name.startswith(("push", "vpush")) or (name.startswith(("sub", "str", "stm")) and
                                                      (operands.startswith("sp") or "[sp, #-" in operands)):
                break  # a frame of its own from here on
            if target is not None and name[0] == "b" and name not in ("b", "bic", "bics", "bfi", "bfc", "bkpt") \
                    and name.startswith("bl") and name not in ("ble", "blt", "bls"):
                at += size  # a call
                continue
            if target is not None and name[0] == "b" and name not in ("bic", "bics", "bfi", "bfc", "bkpt"):
                work.append((target, thumb))
                if not conditional:
                    break
            elif name in ("cbz", "cbnz"):
                work.append((int(operands.split("#")[-1], 16), thumb))
            elif not conditional and (name.startswith("bx") or operands.split(",")[0] == "pc"):
                break
            at += size
    return False


if __name__ == "__main__":
    for a in sys.argv[1:]:
        print(a, *sorted(reads(int(a, 16))), "in its caller's frame" if in_callers_frame(int(a, 16)) else "")
