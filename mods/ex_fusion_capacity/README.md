# EX fusion list capacity

The function at 0x5929B4 (v2.2.0) collects the EX fusions a character takes part in. It ignores the capacity its callers
pass and writes past their 344-entry arrays when a mod gives one character more EX fusions than that. This version stops
at the capacity; the extra fusions are left out of the list.

Not tested in the game, and not built into the port. With the decomp set up, from its folder:
`python tools/patch.py --src <this folder> --mods` makes a patched `code.bin` with it.
