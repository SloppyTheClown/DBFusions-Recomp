"""Copies 3dsrecomp and changes it for this port:
- a function ends where a branch, or the code running on, reaches an overridden address. Unpatched, it makes the target's
  code part of the caller (docs/overrides.md: "only entering at the address goes to the override"), so neither our override
  nor check mode's watcher sees such a tail call;
- it can write the code of every version of the game into one program, each function they share once
  (added/discover_known.rs, added/shared.rs; design: Notes/port/one-program-plan.md);
- it never compiles on every core.
  python split_at_overrides.py <References/3dsrecomp> <new dir>   then build_tool.sh uses the copy"""
import os, shutil, sys
source, copy = sys.argv[1:]
if not os.path.isfile(source + "/src/discover.rs"): sys.exit(f"{source} is not 3dsrecomp")
if os.path.exists(copy): sys.exit(f"{copy} exists already")
ADDED = os.path.dirname(os.path.abspath(__file__)) + "/added/"
shutil.copytree(source, copy, ignore=shutil.ignore_patterns(".git", "target"))


class Change:
    """one source file; every change must find its text exactly once"""
    def __init__(self, name):
        self.path = f"{copy}/src/{name}"
        self.text = open(self.path, encoding="utf-8").read()

    def replace(self, old, new):
        if self.text.count(old) != 1: sys.exit(f"3dsrecomp changed, expected once in {self.path}: {old!r}")
        self.text = self.text.replace(old, new)

    def after(self, old, new):
        self.replace(old, old + new)

    def before(self, old, new):
        self.replace(old, new + old)

    def save(self):
        open(self.path, "w", encoding="utf-8", newline="\n").write(self.text)


# functions end at overridden addresses
discover = Change("discover.rs")
discover.after("    queue: VecDeque<Lead>,\n", """\
    /// overridden addresses, where every other func ends (Fusions patch)
    overridden: BTreeSet<(u32, Mode)>,
""")
discover.after("            while self.text.contains(address) && seen.insert(address) {\n", """\
                if address != entry && self.overridden.contains(&(address, mode)) {
                    break;
                }
""")
discover.replace("                            && self.entries.as_ref().is_some_and(|entries| entries.contains(&target) || far);\n", """\
                            && (self.overridden.contains(&(target, mode))
                                || self.entries.as_ref().is_some_and(|entries| entries.contains(&target) || far));
""")
discover.after("        queue: VecDeque::new(),\n", """\
        overridden: (program.seeds.iter().filter(|(_, source)| *source == Source::Override))
            .map(|&(address, _)| (address & !1, if address & 1 != 0 { Mode::Thumb } else { Mode::Arm }))
            .collect(),
""")
# one program for every version: a second look with every function start known (all_versions.rs in recomp_fusions uses it)
discover.after("    /// paths dropped bc they hit something that can't be code\n    pub dead_ends: usize,\n", """\
    /// where guesses joined other funcs' code, those are labels too (Fusions patch)
    pub joins: BTreeSet<(u32, Mode)>,
""")
discover.after("            dead_ends: 0,\n", "            joins: BTreeSet::new(),\n")
discover.after("        let joins = std::mem::take(&mut self.joins);\n", "        self.analysis.joins = joins.clone();\n")
discover.after("    cuts: BTreeMap<u32, BTreeSet<u32>>,\n", """\
    /// every func start is known already, so words that look like code addrs lead nowhere (Fusions patch)
    all_known: bool,
""")
discover.after("        cuts: BTreeMap::new(),\n", "        all_known: false,\n")
discover.before("        let lead = (address, mode, source, !self.guessing && source != Source::Pointer);\n", """\
        if self.all_known && source == Source::Pointer {
            return;
        }
""")
discover.before("#[cfg(test)]\nmod tests {\n", open(ADDED + "discover_known.rs", encoding="utf-8").read() + "\n")
discover.save()

# one program for every version: code written without a fixed address, see added/shared.rs
shutil.copyfile(ADDED + "shared.rs", copy + "/src/codegen/shared.rs")
codegen = Change("codegen/mod.rs")
codegen.after("mod locals;\n", "pub mod shared;\n")
codegen.after("    pub plan: Option<&'a hoist::Plan>,\n", """\
    /// the callees of a func versions of the game share, by number (Fusions patch, see shared.rs)
    pub shared: Option<&'a std::cell::RefCell<Vec<u32>>>,
""")
codegen.after("    fn at(&self, address: u32) -> String {\n", """\
        if self.shared.is_some() {
            return shared::at(address);
        }
""")
codegen.after("    let lr = scope.link(link);\n", """\
    if let Some(callees) = scope.shared {
        return shared::call(out, callees, &lr, target, thumb, caller_thumb);
    }
""")
codegen.after("        emit!(out, \"    goto L_{target:08X};\");\n", """\
    } else if let Some(callees) = scope.shared {
        shared::jump(out, callees, target, thumb);
""")
codegen.after("                plan: None,\n", "                shared: None,\n")
codegen.after("                plan: Some(&plan),\n", "                shared: None,\n")
codegen.before("    if scope.relative {\n        emit!(out, \"    const uint32_t module_base = {}base;\", scope.prefix);\n", """\
    if scope.shared.is_some() {
        shared::way_in(out, entry, state, &function.labels);
    } else {
""")
codegen.before("    // somewhere else, the host knows where\n", "    }\n")
codegen.replace("        if continues && instructions.get(i + 1) != Some(&next) {\n", """\
        if continues && instructions.get(i + 1) != Some(&next) && scope.shared.is_some() {
            jump(out, scope, next, thumb);
        } else if continues && instructions.get(i + 1) != Some(&next) {
""")
codegen.save()

# never compile on every core: the user works on this pc during port runs (global CLAUDE.md "CPU use" rule, 2026-12-21)
# foreground 75% of cores (24 of 32 here), background half
compile_rs = Change("compile.rs")
compile_rs.replace("    let jobs = if background { cores.saturating_sub(1).max(1) } else { cores };\n", """\
    // never every core: the user works on this pc while it builds (global CLAUDE.md "CPU use" rule)
    // foreground 75% of cores (24 of 32 here), background half
    let jobs = if background { (cores / 2).max(1) } else { (cores * 3 / 4).max(1) };
""")
compile_rs.save()
