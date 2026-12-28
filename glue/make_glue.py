"""Write recompiler overrides that run our matched functions, with the glue to guest registers and memory generated.

    make_glue.py <out .c> <address>... [--list <file>] [--keep-going] [--check-only a,b,c] [--coverage <dir>]

Each function's decomp source is compiled by Clang for 32-bit ARM (so layouts, pointers and the hard-float calling
convention are the game's) to LLVM IR, and the IR is translated to C whose loads and stores go to guest memory.
--list: addresses from the LAST-BUT-ONE column of a file (called_leaf_functions.txt: calls address size).
--keep-going: leave out what can't be translated, and say why.
--coverage: functions without decomp source come from a folder of the coverage batch (its readable/ and lifted/ FUN_<address>.cpp).
--check-only: these never replace the original in `ours` mode (added to those found by callee_reads.py).
Needs ZIG=<zig.exe>; put ZIG_GLOBAL_CACHE_DIR / ZIG_LOCAL_CACHE_DIR on a local disk.

Functions that call other guest functions take a second way, see CALLS_PLAN.md: what the original calls stays a guest
call, what armcc or armlink inlined is inlined here too. Refused: structs by value, variable arguments, locals in an
inlined function. Reads the original's code.bin to see what it calls (never copies any of it).
"""
import argparse
import bisect
import concurrent.futures
import csv
import os
import pathlib
import re
import subprocess
import sys
import tempfile
import threading

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import port_paths
import callee_reads
import original_calls
from calls_to_c import Resumable, for_inlining
from ir_to_c import Module, Refused, Translator, bits, masked

HERE = pathlib.Path(__file__).resolve().parent
REPO = port_paths.DECOMP
CONFIG = REPO / "config/v2.2.0"
COVERAGE_HEADERS = port_paths.WORKSPACE / "Tools/coverage"  # coverage.h, lifted.h
# signed chars: target.json's flags. Smallest enum container: armcc's default.
CLANG = ["-target", "arm-freestanding-eabihf", "-mcpu=mpcore", "-x", "c++", "-std=c++03", "-S", "-emit-llvm", "-O1", "-g0",
         "-fsigned-char", "-fshort-enums", "-ffreestanding", "-fno-builtin", "-fno-strict-aliasing", "-fwrapv",
         "-fno-delete-null-pointer-checks", "-ffp-contract=off", "-fno-vectorize", "-fno-slp-vectorize",
         "-fno-unroll-loops", "-fno-jump-tables", "-fno-math-errno", "-w",
         "-fno-strict-return", "-ftrivial-auto-var-init=zero"]
# -fno-strict-return: some sources lack a return (FUN_00516624), Clang would drop the code before its end.
# -ftrivial-auto-var-init: lifted versions read registers never set (r2 in 00542924), for the same reason. It also hides
#   missing returns in them, so "check only ... result without a return statement" no longer appears for those.
# bad_alloc: Clang wants it complete for LibraryCallees.h's throw(). The rest are armcc keywords.
PRELUDE = """namespace std { class bad_alloc {}; }
#define __softfp __attribute__((pcs("aapcs")))
#define __nop() ((void)0)
#define __schedule_barrier() ((void)0)
#define __memory_changed() ((void)0)
#define __sqrtf __builtin_sqrtf
#define __weak
"""

def arguments_from_registers(types):
    """AAPCS-VFP: integers in r0-r3 then the stack, floats in s0-s15 with back-filling"""
    core, stack, free, out = 0, 0, [True] * 16, []
    for t in types:
        if t in ("float", "double"):
            size = 1 if t == "float" else 2
            at = next((i for i in range(0, 16, size) if all(free[i:i + size])), None)
            if at is None:
                raise Refused("more float arguments than registers")
            free[at:at + size] = [False] * size
            out.append(f"bits_f(ctx->vfp[{at}])" if size == 1 else f"bits_d(ctx->vfp[{at}] | (uint64_t)ctx->vfp[{at + 1}] << 32)")
        elif bits(t) == 64:
            core += core & 1
            if core < 4:
                out.append(f"(ctx->r[{core}] | (uint64_t)ctx->r[{core + 1}] << 32)")
            else:
                stack = (stack + 7) & ~7
                out.append(f"ld64(ctx, 0, ctx->r[13] + {stack}u)")
                stack += 8
            core += 2
        else:
            if core < 4:
                raw = f"ctx->r[{core}]"
            else:
                raw = f"ld32(ctx, 0, ctx->r[13] + {stack}u)"
                stack += 4
            core += 1
            out.append(masked(raw, t))
    return out


def override(index, address, cname, types, returns, signed):
    """for a function without guest calls: the body of own_<address>"""
    args = arguments_from_registers(types)
    kind = "v" if returns == "void" else {"float": "f", "double": "d"}.get(returns) or ("l" if bits(returns) == 64 else "i")

    def run(held):
        call = f"{cname}({', '.join(['ctx', str(held), 'ctx->r[13]', '&cost'] + args)})"
        if kind == "v":
            return call + ";"
        if kind in "fd":
            return f"result = {kind}_bits({call});"
        return f"result = (uint32_t)sx({call}, {bits(returns)});" if signed else f"result = {call};"

    give = {"v": "", "i": "ctx->r[0] = (uint32_t)result;", "l": "ctx->r[0] = (uint32_t)result; ctx->r[1] = (uint32_t)(result >> 32);",
            "f": "ctx->vfp[0] = (uint32_t)result;", "d": "ctx->vfp[0] = (uint32_t)result; ctx->vfp[1] = (uint32_t)(result >> 32);"}[kind]
    target = f"0x{address:08X}"
    return f"""static uint32_t own_{address:08X}(Context *ctx) {{
    GlueStats *s = &glue_stats[{index}];
    uint64_t result = 0;
    int32_t cost = 0;
    if (glue_mode < 0) glue_start();
    s->calls++;
    if (glue_mode == GLUE_ORIGINAL) TAIL_CALL(RECOMP_ORIGINAL({target}));
    if (glue_mode != GLUE_OURS) {{
        leaf_begin();
        {run(1)}
        return glue_check(ctx, s, RECOMP_ORIGINAL({target}), '{kind}', result, cost);
    }}
    /* nearly out of time slice: let the generated code stop and resume where it should */
    if (ctx->budget < 256) {{ s->short_budget++; TAIL_CALL(RECOMP_ORIGINAL({target})); }}
    s->ours++;
    {run(0)}
    ctx->budget -= cost < ctx->budget ? cost : ctx->budget; /* guest time: our instruction count, not the exact one */
    {give}
    RETURN_TO(ctx->r[14]);
}}
"""


BACK = 0x00302664  # GLUE_BACK in glue_calls.h
FIELDS = "body held locals calls kind result_bits indirect locals_count locals_size locals_at frame slots stack_bytes check_only stats".split()


def zig(arguments):
    program = os.environ.get("ZIG")
    if not program or not pathlib.Path(program).exists():
        sys.exit("set ZIG to zig.exe")
    run = subprocess.run([program, "cc", *arguments], capture_output=True, text=True, encoding="utf-8", errors="replace")
    if run.returncode:
        error = next((line for line in run.stderr.splitlines() if "error:" in line), "error: no message")
        raise Refused("Clang: " + error.split("error:")[-1].strip()[:90])


class Sources:
    """compiled decomp sources, each in up to three forms"""

    def __init__(self, work):
        self.work, self.done, self.locks = work, {}, {}
        (work / "prelude.h").write_text(PRELUDE)

    def once(self, key, make):
        with self.locks.setdefault(key, threading.Lock()):
            if key not in self.done:
                try:
                    self.done[key] = make()
                except Refused as e:
                    self.done[key] = e
        if isinstance(self.done[key], Refused):
            raise Refused(str(self.done[key]))
        return self.done[key]

    def compile(self, source, name, extra):
        out = self.work / (re.sub(r"\W", "_", str(source)) + name)
        includes = [f"-I{d}" for d in [HERE / "include", REPO / "include", *REPO.glob("libs/*/include")] if d.exists()]
        if pathlib.Path(source).is_absolute():  # a coverage source, see add_coverage()
            includes += ["-fdeclspec", "-include", str(HERE / "include/coverage_prelude.h"), f"-I{COVERAGE_HEADERS}"]
            return self.compile_loosely([*CLANG, *extra, "-include", str(self.work / "prelude.h"), *includes], source, out)
        zig([*CLANG, *extra, "-include", str(self.work / "prelude.h"), *includes, str(REPO / source), "-o", str(out)])
        return Module(out.read_text(encoding="utf-8"))

    def compile_loosely(self, flags, source, out):
        """armcc assigns any pointer to any other; Clang does not, so put in the casts its messages ask for"""
        lines = pathlib.Path(source).read_text(encoding="utf-8").splitlines()
        copy = out.with_suffix(".cpp")
        for _ in range(40):
            copy.write_text("\n".join(lines) + "\n", encoding="utf-8")
            run = subprocess.run([os.environ["ZIG"], "cc", *flags, "-ferror-limit=0", "-fno-caret-diagnostics", str(copy), "-o", str(out)],
                                 capture_output=True, text=True)
            if not run.returncode:
                return Module(out.read_text(encoding="utf-8"))
            changed = False
            for m in re.finditer(r":(\d+):\d+: error: .*?assigning to '([^']*\*)'[^\n]* from", run.stderr):
                at = int(m[1]) - 1
                fixed = re.sub(r"^(\s*[^=;]*[^=!<>;] = )(?!\(" + re.escape(m[2]) + r"\))(.*);$", lambda x: f"{x[1]}({m[2]})({x[2]});", lines[at])
                changed |= fixed != lines[at]
                lines[at] = fixed
            if not changed:
                why = re.search(r"error: (.*)", run.stderr)
                raise Refused("Clang: " + (why[1] if why else run.stderr[-200:]))

    def optimized(self, source):
        return self.once((source, "O1"), lambda: self.compile(source, ".ll", []))

    def unoptimized(self, source):
        return self.once((source, "O0"), lambda: self.compile(source, ".raw.ll", ["-fno-exceptions", "-Xclang", "-disable-llvm-passes"]))

    def inlined(self, source, name, keep):
        """only what armcc inlined into the function `name` is inlined"""
        def make():
            text = for_inlining(self.unoptimized(source), name, keep)
            path = self.work / (re.sub(r"\W", "_", f"{source}_{name}") + ".in.ll")
            path.write_text(text, encoding="utf-8")
            out = path.with_suffix(".out.ll")
            flags = [f for f in CLANG if f not in ("-x", "c++", "-std=c++03")]
            zig([*flags, str(path), "-o", str(out)])  # Clang knows IR by .ll
            return Module(out.read_text(encoding="utf-8"))
        return self.once((source, name), make)


class Functions:
    """what the configuration and code.bin say about the functions"""

    def __init__(self, sources):
        self.sources = sources
        rows = lambda name: csv.DictReader(open(CONFIG / name))
        self.matched = {int(r["address"], 16): r["source"] for r in rows("matched.csv")}
        self.size = {int(r["address"], 16): int(r["size"], 16) for r in rows("functions.csv")}
        for r in rows("matched.csv"):  # functions.csv may merge several, matched.csv counts the literals
            a = int(r["address"], 16)
            self.size[a] = min(int(r["size"], 16), self.size.get(a, 1 << 30))
        self.symbols, self.names, self.from_coverage = {}, {}, set()
        thumb = {a for a, m in original_calls.mode.items() if m == "thumb"}
        for a in thumb:
            self.symbols[f"FUN_{a:08x}"] = a | 1
        for r in rows("symbols.csv"):
            a = int(r["address"], 16)
            self.symbols[r["name"]] = a | (a in thumb)
            self.names.setdefault(a, []).append(r["name"])

    def add_coverage(self, folder, wanted):
        """Functions without decomp source take the coverage batch's version: it behaves like the original, not a byte match."""
        for r in csv.DictReader(open(folder / "index.csv")):
            a = int(r["address"], 16)
            if a in wanted and a not in self.matched:
                self.matched[a] = str((folder / r["version"] / f"FUN_{a:08x}.cpp").resolve())
                self.from_coverage.add(a)
        # Their code has switch tables and literals inside: take everything up to the next function
        starts = sorted({int(r["address"], 16) for r in csv.DictReader(open(folder / "index.csv"))} | set(self.size) | {0x5E0000})
        for a in self.from_coverage:
            self.size[a] = starts[bisect.bisect(starts, a)] - a

    def name_in(self, address, module):
        name = next((n for n in self.names.get(address, []) + [f"FUN_{address:08x}"] if n in module.functions), None)
        if not name:
            raise Refused(f"no function for this address in {self.matched[address]}")
        return name

    def own_variables(self, address):
        """The static variables a function uses that only its source file knows, as Clang names them. Nobody else reads them there, so
        Clang drops the writes; in the game others do (three keys in 0x59FB70, without them an online battle ended at once)."""
        module, seen, todo, used = self.sources.unoptimized(self.matched[address]), set(), [], set()
        todo.append(self.name_in(address, module))
        while todo:
            name = todo.pop()
            if name in seen or name not in module.functions:
                continue
            seen.add(name)
            names = set(re.findall(r"@([\w.$]+)", module.functions[name][2]))
            used |= names & module.own_variables
            todo += names
        return ", ".join(sorted(used))

    def translate(self, address, index):
        """(name, C pieces, wrapper, fields of its GlueFunction or None)"""
        if address not in self.matched:
            raise Refused("not in matched.csv")
        source, size = self.matched[address], self.size[address]
        if callee_reads.in_callers_frame(address | (original_calls.mode.get(address) == "thumb")):
            raise Refused("not a function: uses up its caller's frame")
        lost = self.own_variables(address)
        if lost:
            raise Refused(f"has a variable of its own without a known address: {lost}")
        targets, pointer_calls = original_calls.calls(address, size)
        calls = {t & ~1: t for t in targets if 0x100000 <= t < 0x5E0000}
        symbols = self.symbols
        if address in self.from_coverage:
            behind = {original_calls.behind_stub(t): t for t in calls.values()}
            symbols = symbols | {f"FUN_{to & ~1:08x}": t for to, t in behind.items() if to and to & ~1 not in calls}

        def constant(data):
            for a in sorted(original_calls.references(address, size)):
                at = a - 0x100000
                if 0 <= at and original_calls.code[at:at + len(data)] == data:
                    return a
            return None

        def elsewhere(name):
            a = symbols.get(name)
            if a is None and (m := re.fullmatch(r"FUN_([0-9a-fA-F]{8})", name)):
                a = int(m[1], 16)
            if a is None or a & ~1 in calls or a & ~1 not in self.matched:
                return None
            module = self.sources.optimized(self.matched[a & ~1])
            if name not in module.functions:
                return None
            if lost := self.own_variables(a & ~1):
                raise Refused(f"{name} has a variable of its own without a known address: {lost}")
            return module

        prefix = f"o{address:08X}_"

        def without_calls():
            module = self.sources.optimized(source)
            name = self.name_in(address, module)
            translator = Translator(module, symbols, prefix, constant, elsewhere)
            wrapper = override(index, address, *translator.function(name))
            return name, translator.output, wrapper, None

        def with_calls():
            name = self.name_in(address, self.sources.unoptimized(source))
            keep = {n for n in self.sources.unoptimized(source).functions if symbols.get(n, 0) & ~1 in calls}
            module = self.sources.inlined(source, name, keep)
            translator = Resumable(module, symbols, prefix, constant, elsewhere, calls)
            fields = translator.resumable(name, index)
            fields["used"] = sorted(translator.used)
            fields["missing"] = translator.missing
            return name, translator.output, None, fields

        first, second = (with_calls, without_calls) if calls or pointer_calls else (without_calls, with_calls)
        try:
            return first()
        except Refused as e:
            try:
                return second()
            except Refused as other:
                # what matters is why the way that fits the original failed
                raise Refused(f"{e}" if str(e) != "no guest call left in it" else f"{other}")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("out")
    parser.add_argument("addresses", nargs="*")
    parser.add_argument("--list")
    parser.add_argument("--coverage", type=pathlib.Path, help="folder with index.csv, readable/ and lifted/")
    parser.add_argument("--keep-going", action="store_true")
    parser.add_argument("--check-only", default="", help="comma-separated addresses never to run as ours, only to compare")
    parser.add_argument("--taken", default="", help="comma-separated addresses another file overrides: neither replaced nor watched here, "
                        "so functions that call them can't be compared (FUSIONS_OVERRIDE=check) in that build")
    options = parser.parse_args()
    wanted = [int(a, 16) for a in options.addresses]
    if options.list:
        wanted += [int(line.split()[-2], 16) for line in open(options.list) if line.strip()]
    check_only = {int(a, 16) for a in options.check_only.split(",") if a}
    if not wanted:
        parser.error("no addresses")
    taken = {int(a, 16) for a in options.taken.split(",") if a}
    wanted = [a for a in dict.fromkeys(wanted) if a not in taken]
    pieces, stats, refused, own, table, spied = [], [], [], {}, [], set()
    with tempfile.TemporaryDirectory() as work:
        sources = Sources(pathlib.Path(work))
        functions = Functions(sources)
        if options.coverage:
            functions.add_coverage(options.coverage, set(wanted))

        def prepare(address):  # only to have Clang run in parallel; the loop below reports what went wrong
            try:
                functions.translate(address, 0)
            except Refused:
                pass
        with concurrent.futures.ThreadPoolExecutor(12) as pool:
            list(pool.map(prepare, wanted))
        for address in wanted:
            try:
                if address == BACK:
                    raise Refused("return address of the glue")
                name, output, wrapper, fields = functions.translate(address, len(stats))
            except Refused as e:
                refused.append((address, str(e)))
                continue
            pieces += [f"/* {name}: {functions.matched[address]} */", *output]
            if fields:
                spied.update(fields["used"])
                for what, registers in fields["missing"].items():
                    print(f"check only {address:08X}: " + (f"{what} reads {' '.join(registers)}, not passed" if registers
                                                           else "result without a return statement"))
                if address in check_only and not fields["missing"]:
                    print(f"check only {address:08X}: asked for")
                fields["check_only"] = int(bool(fields["missing"]) or address in check_only)
                wrapper = f"static uint32_t own_{address:08X}(Context *ctx) {{ return calls_enter(ctx, &glue_functions[{len(table)}]); }}\n"
                table.append("    { " + ", ".join(str(fields[k]) for k in FIELDS)
                             + f", 0x{address:08X}u, 0x{address + functions.size[address]:08X}u, RECOMP_ORIGINAL(0x{address:08X}) }},")
            own[address] = wrapper
            stats.append(f'    {{ "{address:08X}" }},')
    spied = {target for target in spied if target & ~1 not in taken}
    for address, why in refused:
        print(f"refused {address:08X}: {why}")
    if refused and not options.keep_going:
        sys.exit("nothing written (--keep-going leaves these out)")
    if not stats:
        sys.exit("nothing to write")
    runtime = (HERE / "glue_runtime.h").read_text(encoding="utf-8")
    if table:
        runtime += "\n" + (HERE / "glue_calls.h").read_text(encoding="utf-8")
    entries = []
    for address, wrapper in own.items():
        if address not in spied and address | 1 not in spied:
            entries.append(f"{wrapper}RECOMP_OVERRIDE(0x{address:08X}) {{ STACK_CHECK(); TAIL_CALL(own_{address:08X}); }}\n")
    for target in sorted(spied):
        wrapper = own.get(target & ~1, f"static uint32_t own_{target & ~1:08X}(Context *ctx) {{ TAIL_CALL(RECOMP_ORIGINAL(0x{target:08X})); }}\n")
        entries.append(f"""{wrapper}RECOMP_OVERRIDE(0x{target:08X}) {{
    GlueRecord *r;
    STACK_CHECK();
    if (glue_mode >= GLUE_CHECK && (r = calling_directly(ctx, 0x{target:08X}u))) return spy(ctx, r, 0x{target:08X}u, own_{target & ~1:08X});
    TAIL_CALL(own_{target & ~1:08X});
}}
""")
    tables = "GlueStats glue_stats[] = {\n" + "\n".join(stats) + f"\n}};\nconst unsigned glue_count = {len(stats)};\n"
    if table:
        tables += "const GlueFunction glue_functions[] = {\n" + "\n".join(table) + "\n};\n"
    pathlib.Path(options.out).write_text("\n".join(["/* generated by make_glue.py, don't edit */", runtime, *pieces, tables, *entries]),
                                         encoding="utf-8", newline="\n")
    print(f"wrote {len(stats)} overrides to {options.out}, {len(table)} of them with calls, {len(spied)} callees watched")


if __name__ == "__main__":
    main()
