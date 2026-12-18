"""Copies 3dsrecomp and makes it end a function where a branch, or the code running on, reaches an overridden address.
Unpatched, it makes the target's code part of the caller (docs/overrides.md: "only entering at the address goes to the
override"), so neither our override nor check mode's watcher sees such a tail call.
  python split_at_overrides.py <References/3dsrecomp> <new dir>   then build_tool.sh uses the copy"""
import os, shutil, sys
source, copy = sys.argv[1:]
if not os.path.isfile(source + "/src/discover.rs"): sys.exit(f"{source} is not 3dsrecomp")
if os.path.exists(copy): sys.exit(f"{copy} exists already")
shutil.copytree(source, copy, ignore=shutil.ignore_patterns(".git", "target"))
path = copy + "/src/discover.rs"
text = open(path, encoding="utf-8").read()
def change(old, new):
    global text
    if text.count(old) != 1: sys.exit(f"3dsrecomp changed, expected once: {old!r}")
    text = text.replace(old, new)
change("    queue: VecDeque<Lead>,\n", "    queue: VecDeque<Lead>,\n    /// overridden addresses, where every other func ends (Fusions patch)\n    overridden: BTreeSet<(u32, Mode)>,\n")
change("            while self.text.contains(address) && seen.insert(address) {\n",
       "            while self.text.contains(address) && seen.insert(address) {\n"
       "                if address != entry && self.overridden.contains(&(address, mode)) {\n                    break;\n                }\n")
change("                            && self.entries.as_ref().is_some_and(|entries| entries.contains(&target) || far);\n",
       "                            && (self.overridden.contains(&(target, mode))\n"
       "                                || self.entries.as_ref().is_some_and(|entries| entries.contains(&target) || far));\n")
change("        queue: VecDeque::new(),\n", """        queue: VecDeque::new(),
        overridden: (program.seeds.iter().filter(|(_, source)| *source == Source::Override))
            .map(|&(address, _)| (address & !1, if address & 1 != 0 { Mode::Thumb } else { Mode::Arm }))
            .collect(),
""")
open(path, "w", encoding="utf-8", newline="\n").write(text)
