"""Functions that call other guest functions, as C that can stop at each call and go on later (see CALLS_PLAN.md)."""
import re

import callee_reads
from ir_to_c import Refused, Translator, bits, closing, ctype, split, typed

OUTGOING_WORDS = 16  # GLUE_OUTGOING in glue_calls.h
SLOT_LIMIT = 96  # GLUE_SLOTS in glue_calls.h
LOCALS_LIMIT = 2048  # GLUE_LOCALS in glue_runtime.h
LOCALS_COUNT = 64  # GLUE_LOCALS_MAX in glue_calls.h
VALUE = re.compile(r'%(?:"[^"]+"|[\w.$-]+)')
ALLOCA = re.compile(r"%\S+ = alloca ")


def is_64(t):
    return t == "double" or t != "float" and bits(t) == 64


def places(types, soft=False):
    """AAPCS-VFP (soft: base AAPCS): for each argument ("core" | "vfp" | "stack", first word); and the stack words used"""
    core, stack, free, out = 0, 0, [True] * 16, []
    for t in types:
        size = 2 if is_64(t) else 1
        if t in ("float", "double") and not soft:
            at = next((i for i in range(0, 16, size) if all(free[i:i + size])), None)
            if at is None:
                raise Refused("more float arguments than registers")
            free[at:at + size] = [False] * size
            out.append(("vfp", at))
            continue
        if size == 2:
            core += core & 1
        if core + size <= 4:
            out.append(("core", core))
            core += size
        else:
            core = 4
            if size == 2:
                stack += stack & 1
            out.append(("stack", stack))
            stack += size
    return out, stack


def words(t, v):
    """the 32-bit words of a value"""
    if t == "float":
        return [f"f_bits({v})"]
    if t == "double":
        return [f"(uint32_t)d_bits({v})", f"(uint32_t)(d_bits({v}) >> 32)"]
    return [f"(uint32_t){v}", f"(uint32_t)({v} >> 32)"] if bits(t) == 64 else [f"(uint32_t){v}"]


def from_words(t, w):
    if is_64(t):
        both = f"({w[0]} | (uint64_t){w[1]} << 32)"
        return f"bits_d({both})" if t == "double" else both
    if t == "float":
        return f"bits_f({w[0]})"
    return w[0] if bits(t) == 32 else f"({w[0]} & 0x{(1 << bits(t)) - 1:X}u)"


class Resumable(Translator):
    """calls: {address: the same with the Thumb bit} of what the original calls directly"""

    def __init__(self, module, symbols, prefix, constant, elsewhere, calls):
        super().__init__(module, symbols, prefix, constant, elsewhere)
        self.calls = calls
        self.used, self.indirect, self.locals_table, self.resumes = set(), False, [], []
        self.missing = {}  # callee: argument registers it reads and this function does not pass

    def live_after(self, blocks):
        """values still needed after each line: {(block, line number): [C names]}"""
        known = {v: self.value("ptr", v) for v in self.arguments}
        for lines in blocks.values():
            for line in lines:
                if (m := re.match(r"(%\S+) = (\w+)", line)) and m[2] != "alloca":
                    known[m[1]] = self.value("ptr", m[1])
        uses, follow, incoming = {}, {}, {}  # incoming: what a block's phis read on each edge
        for b, lines in blocks.items():
            uses[b] = []
            for line in lines:
                m = re.match(r"(%\S+) = (.*)", line)
                dest, text = m.groups() if m else (None, line)
                phi = text.startswith("phi ")
                uses[b].append((dest, set() if phi else {v for v in VALUE.findall(text) if v in known}))
                if phi:
                    for v, source in re.findall(r"\[ (.+?), %([\w.$\"-]+) \]", line):
                        if v in known:
                            incoming.setdefault((source.strip('"'), b), set()).add(v)
            follow[b] = [x.strip('"') for x in re.findall(r'label %("[^"]+"|[\w.$-]+)', lines[-1])]
        live_in, changed = {b: set() for b in blocks}, True

        def live_out(b):
            return set().union(*[live_in[s] | incoming.get((b, s), set()) for s in follow[b]])

        while changed:
            changed = False
            for b in blocks:
                live = live_out(b)
                for dest, used in reversed(uses[b]):
                    live = live - {dest} | used
                if live != live_in[b]:
                    live_in[b], changed = live, True
        out = {}
        for b in blocks:
            live = live_out(b)
            for i in range(len(uses[b]) - 1, -1, -1):
                dest, used = uses[b][i]
                live = live - {dest}
                out[b, i] = sorted(known[v] for v in live)
                live = live | used
        return out

    def resumable(self, name, index):
        """writes the body to self.output; returns the fields of its GlueFunction (glue_calls.h)"""
        head, params, body = self.module.functions[name]
        if "arm_aapcscc" in head:
            raise Refused("__softfp function: floats in integer registers")
        _, returns = typed("x " + re.sub(r"\b(dso_local|internal|hidden|linkonce_odr|weak_odr|fastcc|unnamed_addr|"
                                         r"local_unnamed_addr)\s+", "", head))
        returns = returns.strip()
        results = set(re.findall(r"^ *ret \S+ (.+)$", body, re.M))
        if results and results <= {"undef", "poison"}:
            returns = "void"  # the source lacks a return: nothing to compare
            self.missing["return"] = []
        if returns != "void":
            ctype(returns)
        arguments = []
        for p in split(params):
            if "byval" in p or p == "...":
                raise Refused("struct passed through memory, or variable arguments")
            t, v = typed(p)
            ctype(t)
            arguments.append((t, v))
        self.arguments = {v for _, v in arguments}
        self.signed = "signext" in head
        blocks, jump, label_name = self.blocks_of(body, len(arguments))
        live = self.live_after(blocks)
        prologue = ["    " + self.local(x, jump, returns) for lines in blocks.values() for x in lines if ALLOCA.match(x)]
        code = []
        for b, lines in blocks.items():
            real = [x for x in lines if not re.match(r"%\S+ = (phi|alloca) ", x)]
            code.append(f"{label_name(b)}: *cost += {len(real)}; GIVE_UP(0);")
            for i, line in enumerate(lines):
                if not re.match(r"%\S+ = (phi|alloca) ", line):
                    self.live = live[b, i]
                    code.append("    " + self.instruction(line, b, jump, returns))
        if not self.resumes:
            raise Refused("no guest call left in it")
        if any("sp = (sp & ~7u)" in x for x in self.output):
            raise Refused("a function it inlines has locals")
        where, stack = places([t for t, _ in arguments])
        enter = []
        for (t, v), (kind, at) in zip(arguments, where):
            source = {"core": "ctx->r[{}]", "vfp": "ctx->vfp[{}]", "stack": "ld32(ctx, 0, ctx->r[13] + {}u)"}[kind]
            raw = [source.format((at + j) * (4 if kind == "stack" else 1)) for j in range(1 + is_64(t))]
            enter.append(f"{self.value(t, v)} = {from_words(t, raw)};")
            self.types[self.value(t, v)] = t
        cases = [f"    case 0: {' '.join(enter)} goto {label_name(next(iter(blocks)))};"]
        text, slots = "\n".join(code), 0
        for k, names in enumerate(self.resumes, 1):
            at, save, load = 0, [], []
            for v in names:
                t = self.types[v]
                values = words(t, v)
                save += [f"g->slot[{at + j}] = {w};" for j, w in enumerate(values)]
                load.append(f"{v} = {from_words(t, [f'g->slot[{at + j}]' for j in range(len(values))])};")
                at += len(values)
            slots = max(slots, at)
            text = text.replace(f"@SAVE{k}@", " ".join(save))
            cases.append(f"    case {k}: {' '.join(load)} goto R_{k};")
        if slots > SLOT_LIMIT:
            raise Refused("too many live values")
        if self.frame > LOCALS_LIMIT or len(self.locals_table) > LOCALS_COUNT:
            raise Refused("too many locals")
        cname = self.prefix + "body"
        declare = "".join(f"    {ctype(t)} {v} = 0;\n" for v, t in self.types.items())
        parameters = "uint32_t sp, int32_t *cost, int at, GlueCall *g"
        self.output.append(
            f"static ALWAYS_INLINE int {cname}(Context *ctx, int held, {parameters}) {{\n{declare}"
            + "".join(x + "\n" for x in prologue) + "    switch (at) {\n" + "\n".join(cases) + "\n    default: return 0;\n    }\n"
            + text + "\n}\n"
            f"static int {cname}_ours(Context *ctx, {parameters}) {{ return {cname}(ctx, 0, sp, cost, at, g); }}\n"
            f"static int {cname}_held(Context *ctx, {parameters}) {{ return {cname}(ctx, 1, sp, cost, at, g); }}\n"
            f"static const uint32_t {cname}_locals[][2] = {{ {' '.join(f'{{ {a}, {n} }},' for a, n in self.locals_table)} {{ 0, 0 }} }};\n"
            f"static const uint32_t {cname}_calls[] = {{ {' '.join(f'0x{a:08X}u,' for a in sorted(self.used))} 0 }};\n")
        kind = "v" if returns == "void" else {"float": "f", "double": "d"}.get(returns) or ("l" if bits(returns) == 64 else "i")
        # the frame from sp up: outgoing arguments, 4 words of header, saved values, locals
        locals_at = (4 * (OUTGOING_WORDS + 4 + slots) + 7) & ~7
        return dict(body=f"{cname}_ours", held=f"{cname}_held", locals=f"{cname}_locals", calls=f"{cname}_calls", kind=f"'{kind}'",
                    result_bits=bits(returns) if kind in "il" else 0, indirect=int(self.indirect),
                    locals_count=len(self.locals_table), locals_size=self.frame, locals_at=locals_at,
                    frame=(locals_at + self.frame + 7) & ~7, slots=slots, stack_bytes=4 * stack, stats=f"&glue_stats[{index}]")

    def local(self, line, jump, returns):
        before = (self.frame + 7) & ~7
        out = super().instruction(line, None, jump, returns)
        self.locals_table.append((before, self.frame - before))
        return out

    def function(self, name):
        """something ours inlines; it can't make guest calls itself"""
        if self.symbols.get(name, 0) & ~1 in self.calls:
            raise Refused(f"inlines {name}, which the original calls")
        if name not in self.done:
            plain = Translator(self.module, self.symbols, self.prefix, self.constant, self.elsewhere)
            self.done[name] = plain.function(name)
            self.output += plain.output
        return self.done[name]

    def instruction(self, line, block, jump, returns):
        if line == "unreachable":
            return "return 0;"
        if not re.match(r"ret\b", line):
            return super().instruction(line, block, jump, returns)
        if returns == "void":
            return "return 0;"
        t, v = typed(line[4:])
        v = self.value(t, v)
        if t in ("float", "double"):
            return f"g->result = {t[0]}_bits({v}); return 0;"
        return f"g->result = (uint32_t)sx({v}, {bits(t)}); return 0;" if self.signed else f"g->result = {v}; return 0;"

    def call(self, rest, let):
        whole = rest
        if " asm " in rest.split("(")[0] + " ":
            raise Refused("inline assembly")
        while m := re.match(r"(noundef|nonnull|zeroext|signext|noalias|arm_aapcs_vfpcc|arm_aapcscc|align \d+) |"
                            r"(?:range|dereferenceable|dereferenceable_or_null|nofpclass)\(", rest):
            rest = rest[m.end():] if m[1] else rest[closing(rest, m.end() - 1) + 1:].lstrip()
        returns, rest = typed(rest)
        variadic = False
        if rest[0] == "(":
            end = closing(rest, 0)
            variadic, rest = "..." in rest[:end], rest[end + 1:].strip()
        m = re.match(r'(@[\w.$]+|%[\w.$-]+|%"[^"]+"|inttoptr \([^()]*\))\(', rest)
        if not m:
            raise Refused("call of " + rest[:30])
        if m[1][0] == "@":
            name = m[1][1:]
            address = self.symbols.get(name)
            if address is None and (h := re.fullmatch(r"FUN_([0-9a-fA-F]{8})", name)):
                address = int(h[1], 16)
            if name.startswith("llvm.") or address is None or address & ~1 not in self.calls:
                return super().call(whole, let)
            target = f"0x{self.calls[address & ~1]:08X}u"
            self.used.add(self.calls[address & ~1])
        else:
            target = self.value("ptr", m[1])
            self.indirect = True
        soft = variadic or " arm_aapcscc " in " " + whole
        raw = split(rest[m.end():closing(rest, m.end() - 1)])
        if any("byval" in a for a in raw):
            raise Refused("struct passed through memory")
        arguments = [typed(a) for a in raw]
        for t, _ in arguments:
            ctype(t)
        where, stack = places([t for t, _ in arguments], soft)
        if stack > OUTGOING_WORDS:
            raise Refused("too many arguments on the stack")
        if m[1][0] == "@" and not variadic:
            passed = {("s" if kind == "vfp" else "r") + str(at + j) for (t, _), (kind, at) in zip(arguments, where)
                      if kind != "stack" for j in range(2 if is_64(t) else 1)}
            missing = callee_reads.reads(self.calls[address & ~1]) - passed
            if missing:
                self.missing[name] = sorted(missing)
        self.resumes.append(self.live)
        k = len(self.resumes)
        out = [f"call_begin(g, {target}, {stack});"]
        for a, (t, v), (kind, at) in zip(raw, arguments, where):
            if v in ("undef", "poison"):
                continue
            v = self.value(t, v)
            n = 32 if t in ("float", "double") else bits(t)
            if n < 32 and " signext " in a:
                v, n = f"(uint32_t)sx({v}, {n})", 32
            elif n < 32 and " zeroext " in a:
                n = 32
            mask = f"0x{(1 << min(n, 32)) - 1:X}u"
            values = [v] if n == 32 and t not in ("float", "double") else words(t, v)
            out += [f"g->{kind}[{at + j}] = {w}; g->{kind}_mask[{at + j}] = {mask};" for j, w in enumerate(values)]
        out.append(f"@SAVE{k}@ return {k}; R_{k}:")
        if returns == "void":
            return " ".join(out) + ";"
        bank = "vfp" if returns in ("float", "double") and not soft else "r"
        return " ".join(out) + " " + let(returns, from_words(returns, [f"ctx->{bank}[0]", f"ctx->{bank}[1]"]))


def for_inlining(module, target, keep):
    """the unoptimized IR marked so that Clang inlines everything into target except the functions in keep"""
    text = re.sub(r"^attributes .*$", lambda m: re.sub(r" (noinline|optnone|alwaysinline)\b", "", m[0]), module.text, flags=re.M)

    def mark(m):
        name = re.search(r"@([\w.$]+)\(", m[0])[1]
        how = "noinline" if name == target or name in keep else "alwaysinline"
        return re.sub(r" (#\d+)", rf" {how} \1", m[0], count=1)
    return re.sub(r"^define .*$", mark, text, flags=re.M)
