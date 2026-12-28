"""Clang's LLVM IR for 32-bit ARM to C that works on guest memory (used by make_glue.py)."""
import re
import struct

FLAGS = r"^((nuw|nsw|exact|disjoint|nneg|samesign|fast|nnan|ninf|nsz|arcp|contract|afn|reassoc) )+"


class Refused(Exception):
    pass


def closing(text, at):
    """index of the bracket that closes the one at `at`"""
    depth = 0
    for i in range(at, len(text)):
        depth += (text[i] in "([{<") - (text[i] in ")]}>")
        if not depth:
            return i
    raise Refused("unbalanced brackets")


def split(text):
    """split at top-level commas"""
    parts, depth, start = [], 0, 0
    for i, c in enumerate(text):
        if c in "([{<":
            depth += 1
        elif c in ")]}>":
            depth -= 1
        elif c == "," and not depth:
            parts.append(text[start:i].strip())
            start = i + 1
    last = text[start:].strip()
    return parts + [last] if last else parts


def typed(text):
    """'ptr noundef align 4 %x' -> ('ptr', '%x')"""
    text = text.strip()
    if text[0] in "[{<":
        end = closing(text, 0) + 1
        kind, rest = text[:end], text[end:]
    else:
        kind, _, rest = text.partition(" ")
    rest = rest.strip()
    while True:
        if m := re.match(r"(noundef|nonnull|zeroext|signext|nocapture|readonly|writeonly|readnone|noalias|returned|immarg|"
                         r"dead_on_return|dead_on_unwind|writable|align \d+)(\s+|$)", rest):
            rest = rest[m.end():]
        elif m := re.match(r"(captures|initializes|range|dereferenceable|dereferenceable_or_null|nofpclass|sret)\(", rest):
            rest = rest[closing(rest, m.end() - 1) + 1:].strip()
        else:
            return kind, rest


class Module:
    def __init__(self, text):
        self.text = text
        self.constants = {}  # name -> (type and value)
        for m in re.finditer(r"^@([\w.$]+) = (?:\w+ )*constant (.+)$", text, re.M):
            self.constants[m[1]] = m[2]
        self.own_variables = set(re.findall(r"^@([\w.$]+) = (?:\w+ )*internal (?:\w+ )*global ", text, re.M))
        self.structs = dict(re.findall(r"^(%\S+) = type (.+)$", text, re.M))
        self.functions = {}  # name -> (text before the name, parameters, body)
        for m in re.finditer(r"^define (.*?)@([\w.$]+)\(", text, re.M):
            end = closing(text, m.end() - 1)
            start = text.index("{\n", end) + 2
            self.functions[m[2]] = (m[1], text[m.end():end], text[start:text.index("\n}", start)])

    def constant_bytes(self, name):
        """a string or an array of numbers as the guest has it, None for anything else"""
        kind, value = typed(re.sub(r", (align|comdat|section).*$", "", self.constants[name]))
        if m := re.match(r'c"(.*)"$', value):
            return re.sub(rb"\\([0-9A-F]{2})", lambda h: bytes([int(h[1], 16)]), m[1].encode())
        m = re.fullmatch(r"\[\d+ x (i8|i16|i32|float)\]", kind)
        if not m or value[0] != "[":
            return None
        out = b""
        for item in split(value[1:-1]):
            number = item.split()[1]
            if m[1] == "float":
                out += struct.pack("<f", struct.unpack("<d", struct.pack("<Q", int(number, 16)))[0] if number.startswith("0x") else float(number))
            else:
                size = int(m[1][1:]) // 8
                out += (int(number) % (1 << 8 * size)).to_bytes(size, "little")
        return out

    def layout(self, t):
        """(size, alignment, field offsets or None)"""
        t = t.strip()
        if t in ("ptr", "float"):
            return 4, 4, None
        if t == "double":
            return 8, 8, None
        if m := re.fullmatch(r"i(\d+)", t):
            size = {1: 1, 8: 1, 16: 2, 32: 4, 64: 8}.get(int(m[1]))
            if not size:
                raise Refused(f"type {t}")
            return size, size, None
        if m := re.fullmatch(r"\[(\d+) x (.+)\]", t):
            size, align, _ = self.layout(m[2])
            return size * int(m[1]), align, None
        if t in self.structs:
            return self.layout(self.structs[t])
        packed = t.startswith("<{")
        if packed or t.startswith("{"):
            at, most, offsets = 0, 1, []
            for field in split(t[2:-2] if packed else t[1:-1]):
                size, align, _ = self.layout(field)
                if packed:
                    align = 1
                at = (at + align - 1) // align * align
                offsets.append(at)
                at += size
                most = max(most, align)
            return (at + most - 1) // most * most, most, offsets
        raise Refused(f"type {t}")


def bits(t):
    if t == "ptr":
        return 32
    m = re.fullmatch(r"i(\d+)", t)
    if not m or int(m[1]) > 64:
        raise Refused(f"integer operation on {t}")
    return int(m[1])


def ctype(t):
    if t in ("float", "double"):
        return t
    return "uint64_t" if bits(t) > 32 else "uint32_t"


def masked(expr, t):
    n = bits(t)
    return f"(uint32_t)({expr})" if n == 32 else f"(uint64_t)({expr})" if n == 64 else f"((uint64_t)({expr}) & 0x{(1 << n) - 1:X}u)"


class Translator:
    """one function (and what it calls in the same file) from IR to C"""

    def __init__(self, module, symbols, prefix, constant=lambda data: None, elsewhere=lambda name: None):
        """constant: the guest address of a constant's bytes, or None
        elsewhere: the Module of a function in another file that the original has inlined, or None"""
        self.module, self.symbols, self.prefix = module, symbols, prefix
        self.constant, self.elsewhere = constant, elsewhere
        self.done, self.output = {}, []

    def global_address(self, name):
        if name in self.symbols:
            return self.symbols[name]
        if m := re.fullmatch(r"(?:DAT|PTR|FUN)_([0-9a-fA-F]{8})", name):
            return self.symbols.get("FUN_" + m[1].lower(), int(m[1], 16))
        if name in self.module.constants and (data := self.module.constant_bytes(name)) and (address := self.constant(data)):
            return address
        raise Refused(f"no guest address for global {name}")

    def value(self, t, text):
        text = text.strip()
        if text[0] == "%":
            return "v_" + re.sub(r"\W", "_", text[1:].strip('"'))
        if text in ("undef", "poison", "null", "false", "zeroinitializer"):
            if t[0] in "[{<%":
                raise Refused("aggregate value")
            return "0"
        if text == "true":
            return "1"
        if t in ("float", "double"):
            number = struct.unpack("<d", struct.pack("<Q", int(text, 16)))[0] if text.startswith("0x") else float(text)
            if t == "float":
                return f"bits_f(0x{struct.unpack('<I', struct.pack('<f', number))[0]:08X}u)"
            return f"bits_d(0x{struct.unpack('<Q', struct.pack('<d', number))[0]:016X}ull)"
        if text[0] == "@":
            return f"0x{self.global_address(text[1:].strip(chr(34))):08X}u"
        if m := re.fullmatch(r"getelementptr\s+(?:\w+(?:\([^)]*\))?\s+)*\((.*)\)", text):
            return self.gep(m[1])
        if m := re.fullmatch(r"(?:inttoptr|ptrtoint) \((.*) to \w+\)", text):
            return self.value(*typed(m[1]))
        if re.fullmatch(r"-?\d+", text):
            n = bits(t)
            return f"0x{int(text) & ((1 << n) - 1):X}" + ("ull" if n > 32 else "u")
        raise Refused(f"operand {text[:40]}")

    def gep(self, text):
        kind, base, *indexes = split(text)
        out, offset = [self.value(*typed(base))], 0
        for depth, index in enumerate(indexes):
            it, iv = typed(index)
            if depth == 0:
                step = self.module.layout(kind)[0]
            else:
                kind = self.module.structs.get(kind, kind)
                if m := re.fullmatch(r"\[(\d+) x (.+)\]", kind):
                    kind = m[2]
                    step = self.module.layout(kind)[0]
                else:
                    offset += self.module.layout(kind)[2][int(iv)]
                    kind = split(kind.strip("<>").strip()[1:-1])[int(iv)]
                    continue
            if re.fullmatch(r"-?\d+", iv):
                offset += int(iv) * step
            else:
                out.append(f"(uint32_t)sx({self.value(it, iv)}, {bits(it)}) * {step}u")
        if offset % (1 << 32):
            out.append(f"0x{offset % (1 << 32):X}u")
        return "(uint32_t)(" + " + ".join(out) + ")"

    def load(self, t, address):
        if t == "float":
            return f"bits_f(ld32(ctx, held, {address}))"
        if t == "double":
            return f"bits_d(ld64(ctx, held, {address}))"
        bits(t)
        return f"ld{self.module.layout(t)[0] * 8}(ctx, held, {address})" + (" & 1u" if t == "i1" else "")

    def store(self, t, address, value):
        if t == "float":
            return f"st32(ctx, held, {address}, f_bits({value}));"
        if t == "double":
            return f"st64(ctx, held, {address}, d_bits({value}));"
        bits(t)
        return f"st{self.module.layout(t)[0] * 8}(ctx, held, {address}, {value});"

    def function(self, name):
        """returns its C name, argument types, return type and whether a small result is sign-extended"""
        if name in self.done:
            return self.done[name]
        head, params, body = self.module.functions[name]
        signed = "signext" in head
        if "arm_aapcscc" in head:
            raise Refused("__softfp function: floats in integer registers")
        _, returns = typed("x " + re.sub(r"\b(dso_local|internal|hidden|linkonce_odr|weak_odr|fastcc|unnamed_addr|"
                                         r"local_unnamed_addr)\s+", "", head))
        returns = returns.strip()
        if returns != "void":
            ctype(returns)
        arguments = []
        for p in split(params):
            if "byval" in p or p == "...":
                raise Refused("struct passed or returned through memory")
            t, v = typed(p)
            ctype(t)
            arguments.append((t, self.value(t, v)))
        cname = self.prefix + re.sub(r"\W", "_", name)
        self.done[name] = (cname, [t for t, _ in arguments], returns, signed)
        blocks, jump, label_name = self.blocks_of(body, len(arguments))
        code = []
        for b, lines in blocks.items():
            real = [x for x in lines if " = phi " not in x]
            code.append(f"{label_name(b)}: *cost += {len(real)}; GIVE_UP({'' if returns == 'void' else 0});")
            code += ["    " + self.instruction(line, b, jump, returns) for line in real]
        locals_ = "".join(f"    {ctype(t)} {v} = 0;\n" for v, t in self.types.items())
        frame = (self.frame + 7) & ~7
        signature = ", ".join(["Context *ctx", "int held", "uint32_t sp", "int32_t *cost"] + [f"{ctype(t)} {v}" for t, v in arguments])
        self.output.append(f"static ALWAYS_INLINE {'void' if returns == 'void' else ctype(returns)} {cname}({signature}) {{\n{locals_}"
                           + (f"    sp = (sp & ~7u) - {frame}u;\n" if frame else "") + "\n".join(code) + "\n}\n")
        return self.done[name]

    def blocks_of(self, body, entry_label):
        """the body's lines by block, a function writing the C for a jump, and one for a block's C label"""
        # put each switch on one line (only the instruction: values can be named %switch)
        body = re.sub(r"^ *switch ([^\[]*)\[(.*?)\]",
                      lambda m: f"switch {m[1]}[{' | '.join(x.strip() for x in m[2].strip().splitlines())}]", body, flags=re.S | re.M)
        blocks, label = {}, str(entry_label)  # the unnamed entry block takes the number after the arguments
        for line in body.splitlines():
            line = line.split(" ; ")[0].strip() if re.match(r'[\w.$"-]+:', line) else line.strip()
            if not line:
                continue
            if m := re.fullmatch(r'([\w.$"-]+):', line):
                label = m[1].strip('"')
            else:
                blocks.setdefault(label, []).append(re.sub(r",? ?![\w.]+ ![\w.]+", "", line))
        self.types, self.frame = {}, 0
        phis = {}
        for b, lines in blocks.items():
            for line in lines:
                if m := re.match(r"(%\S+) = phi (.*)", line):
                    t, sources = typed(re.sub(FLAGS, "", m[2]))
                    ctype(t)
                    self.types[self.value(t, m[1])] = t
                    for v, source in re.findall(r"\[ (.+?), %([\w.$\"-]+) \]", sources):
                        phis.setdefault((source.strip('"'), b), []).append((t, self.value(t, m[1]), self.value(t, v)))

        def label_name(b):
            return "L_" + re.sub(r"\W", "_", b)

        def jump(source, target):
            target = target.strip('"')
            moves = phis.get((source, target), [])
            if not moves:
                return f"goto {label_name(target)};"
            read = " ".join(f"{ctype(t)} t{i} = {v};" for i, (t, _, v) in enumerate(moves))
            write = " ".join(f"{d} = t{i};" for i, (_, d, _) in enumerate(moves))
            return f"{{ {read} {write} goto {label_name(target)}; }}"

        self.phis = phis
        return blocks, jump, label_name

    def instruction(self, line, block, jump, returns):
        dest, text = None, line
        if m := re.match(r"(%\S+) = (.*)", line):
            dest, text = self.value("ptr", m[1]), m[2]
        text = re.sub(r"^(tail|musttail|notail) ", "", text)
        op, _, rest = text.partition(" ")

        def let(t, expr):
            ctype(t)
            self.types[dest] = t
            return f"{dest} = {expr};"

        if op == "ret":
            return "return;" if returns == "void" else f"return {self.value(*typed(rest))};"
        if op == "br":
            if m := re.fullmatch(r"label %(\S+)", rest):
                return jump(block, m[1])
            m = re.fullmatch(r"i1 (.+), label %(\S+), label %(\S+)", rest)
            return f"if ({self.value('i1', m[1])}) {jump(block, m[2])} else {jump(block, m[3])}"
        if op == "switch":
            m = re.fullmatch(r"(\w+) (\S+), label %(\S+) \[(.*)\]", rest)
            cases = re.findall(r"\w+ (-?\w+), label %([\w.$-]+)", m[4])
            return (f"switch ({self.value(m[1], m[2])}) {{ " + " ".join(f"case {self.value(m[1], v)}: {jump(block, to)}" for v, to in cases)
                    + f" default: {jump(block, m[3])} }}")
        if op == "load":
            t, address = split(re.sub(r"^volatile ", "", rest))[:2]
            return let(t, self.load(t, self.value(*typed(address))))
        if op == "store":
            what, address = split(re.sub(r"^volatile ", "", rest))[:2]
            t, v = typed(what)
            return self.store(t, self.value(*typed(address)), self.value(t, v))
        if op == "getelementptr":
            return let("ptr", self.gep(re.sub(r"^((inbounds|nuw|nusw|inrange\([^)]*\)) )+", "", rest)))
        if op == "alloca":
            parts = split(rest)
            if len(parts) > 1 and not parts[1].startswith("align"):
                raise Refused("variable-size local")
            at = self.frame = (self.frame + 7) & ~7
            self.frame += self.module.layout(parts[0])[0]
            return let("ptr", f"sp + {at}u")
        rest = re.sub(FLAGS, "", rest)
        if op in ("add", "sub", "mul", "and", "or", "xor", "shl", "lshr", "ashr", "udiv", "urem", "sdiv", "srem"):
            first, second = split(rest)
            t, a = typed(first)
            a, b, n = self.value(t, a), self.value(t, second), bits(t)
            signs = {"add": "+", "sub": "-", "mul": "*", "and": "&", "or": "|", "xor": "^"}
            if op in signs:
                return let(t, masked(f"{a} {signs[op]} {b}", t))
            if op in ("shl", "lshr"):
                return let(t, masked(f"{b} < {n} ? {a} {'<<' if op == 'shl' else '>>'} {b} : 0", t))
            if op == "ashr":
                return let(t, masked(f"sx({a}, {n}) >> ({b} < {n} ? {b} : {n - 1})", t))
            if op[0] == "u":
                return let(t, masked(f"{op}_({a}, {b})", t))
            return let(t, masked(f"{op}_(sx({a}, {n}), sx({b}, {n}))", t))
        if op in ("fadd", "fsub", "fmul", "fdiv"):
            first, second = split(rest)
            t, a = typed(first)
            sign = {"fadd": "+", "fsub": "-", "fmul": "*", "fdiv": "/"}[op]
            return let(t, f"{'FS' if t == 'float' else 'FD'}({self.value(t, a)} {sign} {self.value(t, second)})")
        if op == "fneg":
            t, a = typed(rest)
            a = self.value(t, a)
            return let(t, f"bits_f(f_bits({a}) ^ 0x80000000u)" if t == "float" else f"bits_d(d_bits({a}) ^ 0x8000000000000000ull)")
        if op in ("icmp", "fcmp"):
            how, _, operands = rest.partition(" ")
            operands = re.sub(FLAGS, "", operands)
            first, second = split(operands)
            t, a = typed(first)
            a, b = self.value(t, a), self.value(t, second)
            return let("i1", self.compare_integers(how, a, b, bits(t)) if op == "icmp" else self.compare_floats(how, a, b))
        if op == "select":
            c, x, y = split(rest)
            (t, x), (_, y) = typed(x), typed(y)
            return let(t, f"{self.value(*typed(c))} ? {self.value(t, x)} : {self.value(t, y)}")
        if op == "freeze":
            t, a = typed(rest)
            return let(t, self.value(t, a))
        if op in ("zext", "trunc", "sext", "ptrtoint", "inttoptr", "bitcast", "sitofp", "uitofp", "fptosi", "fptoui", "fpext", "fptrunc"):
            source, _, to = rest.rpartition(" to ")
            t, a = typed(source)
            return let(to, self.convert(op, t, self.value(t, a), to))
        if op == "call":
            return self.call(re.sub(FLAGS, "", rest), let)
        raise Refused(f"instruction {op}")

    @staticmethod
    def compare_integers(how, a, b, n):
        if how[0] == "s":
            a, b = f"sx({a}, {n})", f"sx({b}, {n})"
        return f"{a} {dict(eq='==', ne='!=', gt='>', ge='>=', lt='<', le='<=')[how if how in ('eq', 'ne') else how[1:]]} {b}"

    @staticmethod
    def compare_floats(how, a, b):
        if how == "ord":
            return f"{a} == {a} && {b} == {b}"
        if how == "uno":
            return f"{a} != {a} || {b} != {b}"
        ordered = {"eq": f"{a} == {b}", "ne": f"({a} < {b} || {a} > {b})", "gt": f"{a} > {b}", "ge": f"{a} >= {b}",
                   "lt": f"{a} < {b}", "le": f"{a} <= {b}"}
        opposite = {"eq": "ne", "ne": "eq", "gt": "le", "ge": "lt", "lt": "ge", "le": "gt"}
        return ordered[how[1:]] if how[0] == "o" else f"!({ordered[opposite[how[1:]]]})"

    @staticmethod
    def convert(op, t, a, to):
        if op == "sext":
            return masked(f"sx({a}, {bits(t)})", to)
        if op == "sitofp":
            return f"({to})sx({a}, {bits(t)})"
        if op == "uitofp":
            return f"({to}){a}"
        if op in ("fptosi", "fptoui"):
            if bits(to) > 32:
                raise Refused("float to 64-bit integer")
            return masked(f"vfp_to_{op[4]}32({a})", to)
        if op == "fpext":
            return f"(double){a}"
        if op == "fptrunc":
            return f"FS((float){a})"
        if op == "bitcast":
            how = {("float", "i32"): "f_bits", ("i32", "float"): "bits_f", ("double", "i64"): "d_bits", ("i64", "double"): "bits_d"}.get((t, to))
            if not how:
                raise Refused(f"bitcast {t} to {to}")
            return f"{how}({a})"
        return masked(a, to)

    def call(self, rest, let):
        m = re.match(r"(.*?)@([\w.$]+)\(", rest)
        if not m:
            raise Refused("calls through a pointer")
        name, args = m[2], split(rest[m.end():closing(rest, m.end() - 1)])
        if name.startswith(("llvm.lifetime", "llvm.assume", "llvm.dbg", "llvm.experimental.noalias")):
            return ";"
        if name.startswith("llvm."):
            if not args:  # llvm.trap: Clang saw undefined behaviour (0x479848), the original function stays
                raise Refused("call of " + name)
            pairs = [typed(a) for a in args]
            v, t, base = [self.value(*p) for p in pairs], pairs[0][0], name.split(".")[1]
            if base in ("memcpy", "memmove"):
                return f"guest_copy(ctx, held, {v[0]}, {v[1]}, (uint32_t){v[2]});"
            if base == "memset":
                return f"guest_fill(ctx, held, {v[0]}, {v[1]}, (uint32_t){v[2]});"
            if base == "fabs":
                return let(t, f"bits_f(f_bits({v[0]}) & 0x7FFFFFFFu)" if t == "float" else f"bits_d(d_bits({v[0]}) & 0x7FFFFFFFFFFFFFFFull)")
            if base == "sqrt":
                return let(t, f"FS(sqrtf({v[0]}))" if t == "float" else f"FD(sqrt({v[0]}))")
            if base in ("umin", "umax"):
                return let(t, f"{v[0]} {'<' if base == 'umin' else '>'} {v[1]} ? {v[0]} : {v[1]}")
            if base in ("smin", "smax"):
                return let(t, f"sx({v[0]}, {bits(t)}) {'<' if base == 'smin' else '>'} sx({v[1]}, {bits(t)}) ? {v[0]} : {v[1]}")
            if base == "abs":
                return let(t, masked(f"sx({v[0]}, {bits(t)}) < 0 ? 0 - {v[0]} : {v[0]}", t))
            if base == "usub" and ".sat." in name:
                return let(t, f"{v[0]} > {v[1]} ? {v[0]} - {v[1]} : 0")
            if base in ("fshl", "fshr") and t == "i32":  # the count is taken modulo 32; by 0 gives the first (fshl) or second word
                both, by = f"((uint64_t){v[0]} << 32 | {v[1]})", f"({v[2]} & 31)"
                return let(t, f"(uint32_t)({both} << {by} >> 32)" if base == "fshl" else f"(uint32_t)({both} >> {by})")
            raise Refused(f"intrinsic {name}")
        if name == "sqrtf":  # declared by the source itself; armcc compiles it to VSQRT
            return let("float", f"FS(sqrtf({self.value(*typed(args[0]))}))")
        if name not in self.module.functions:
            module = self.elsewhere(name)
            if not module:
                raise Refused(f"calls {name}")
            if name not in self.done:
                other = Translator(module, self.symbols, self.prefix + "in_", self.constant, self.elsewhere)
                self.done[name] = other.function(name)
                self.output += other.output
        saved = self.types, self.frame
        cname, types, returns, _ = self.function(name)
        self.types, self.frame = saved
        expected = typed("x " + rest[:m.end(1)])[1].strip()
        if [ctype(typed(a)[0]) for a in args] != [ctype(t) for t in types] or expected != "void" and returns != expected:
            raise Refused(f"{name} is declared differently where it is defined")
        call = f"{cname}({', '.join(['ctx', 'held', 'sp', 'cost'] + [self.value(*typed(a)) for a in args])})"
        return f"{call};" if expected == "void" else let(returns, call)
