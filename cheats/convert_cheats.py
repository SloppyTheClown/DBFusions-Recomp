"""Converts ThisisCanada98's NTR cheat list into the Citra-style file the port reads.

    python -I convert_cheats.py <References/DragonballFusionsNTR folder> <output .txt>

Source: https://github.com/ThisisCanada98/DragonballFusionsNTR (US codes, for update v2.2.0). What changes, and why:
 - folders ([++Name++] ... [--]) become part of each name ("Folder / Cheat"); the same names repeat in many folders
 - {notes} become * lines; nothing is ever written as enabled
 - junk lines that are no code (ABCABEEE DBEDEEEF, CABECCED EACAACEC) go
 - the storage code loops with C1, which Zakuro (like Citra) lacks: written again without it
 - the codes only the EU list or the author's notes have are added at the US addresses
Exits 1 when the source no longer looks as expected.
"""
import re
import sys
from pathlib import Path

CODE = re.compile(r"[0-9A-Fa-f]{8} [0-9A-Fa-f]{8}")
JUNK = {"ABCABEEE DBEDEEEF", "CABECCED EACAACEC"}  # left in by the author after some names, no real code
KINDS = {*"0123456789AB", "C0", *(f"D{digit:X}" for digit in range(0xE))}  # what Zakuro's cheats.rs runs
LOOSE = "Miscellaneous Codes"  # cheats the source leaves outside every folder join this one
BATTLE = "Not tested in a battle with this port yet."
STORAGE = "Fill empty SM Storage slots with specific move"
STORAGE_NOTE = "Puts the move with the ID at the end of line 2 in every empty slot (0967 is Crusher Ball)."


def storage_code():
    """A byte at 30769118 counts the stored moves (up to 30), their 16-bit IDs start 4 bytes after it."""
    lines = ["D3000000 30769118", "D5000000 00000967"]
    for slot in range(30):
        lines += [f"90000000 FF00{slot:04X}",      # if the count (its low byte only) is this slot's number
                  f"D7000000 {4 + 2 * slot:08X}",  #   store the move ID in the slot
                  "DC000000 FFFFFFFE",             #   D7 moved the offset on by 2: back
                  f"20000000 {slot + 1:08X}",      #   one more move
                  "D0000000 00000000"]
    return lines + ["D2000000 00000000"]


def parse(path):
    cheats, folders, name = [], [], None
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        line = line.strip()
        if not line:
            continue
        if line.startswith("[++"):
            folder = re.sub(r"^\[\+*|\+*\]$", "", line).strip()
            if folder == "CAC's Race":  # "CAC's Present" and the "CAC's Top" around it are never closed before it
                if folders[-2:] != ["CAC's Top", "CAC's Present"]:
                    sys.exit(f"line {number}: the folders around CAC's Race changed")
                del folders[-2:]
            folders.append(folder.replace("CAC's Orignal", "CAC's Original"))
            name = None
        elif line == "[--]":
            if folders:
                folders.pop()
            name = None
        elif line.startswith("["):
            name = line[1:-1].strip()
            cheats.append([" / ".join((folders or [LOOSE]) + [name]), [], []])
        elif line.startswith("{"):
            cheats[-1][1].append(line.strip("{}").replace("quiting", "quitting").replace("Pallace", "Palace"))
        elif CODE.fullmatch(line) and name:
            if line not in JUNK:
                cheats[-1][2].append(line.upper())
        else:
            sys.exit(f"line {number}: not understood: {line}")
    if folders:
        sys.exit(f"folders left open: {folders}")
    return cheats


def colour(address, words):
    return ["D3000000 30000000"] + [f"{address + 4 * i:08X} {word:08X}" for i, word in enumerate(words)] + ["D2000000 00000000"]


def extras():
    """What the US list lacks. A colour is three floats (red, green, blue), checked in memory against a save's hair colour."""
    broly = (0x3F72F2F4, 0x3F800000, 0x3F21A1A2)
    blue = (0x3E808081, 0x3F20A0A1, 0x3F58D8D9)  # the notes hold only parts of these bytes: 64, 160, 216 of 255
    note = "From the author's personal notes."
    places = (("Primary hair", 0x789C20), ("Secondary hair", 0x789C2C), ("Tail", 0x789C80),
              ("Default primary hair", 0x78AF40), ("Default secondary hair", 0x78AF4C), ("Fused primary hair", 0x78B180))
    for place, address in places:
        yield [f"CAC's Colours / {place} / Broly Green", [note], colour(address, broly)]
        yield [f"CAC's Colours / {place} / SSGSS Blue", [note + " Missing bytes filled in."], colour(address, blue)]
    # EU list: table at 307046D0 there, 30764AD0 here, 16 bytes a character, 0x400 of them as in the US codes
    for label, first, second in (("LVL 1", 1, 0), ("LVL 100", 0x02FFFFFF, 0x02FFFFFF)):
        yield [f"Team member stuff / All Secondary Characters {label}",
               ["From the EU list, moved to the US address. Also changes characters you don't have. Make a copy of your save first."],
               ["D3000000 30764AD0", "C0000000 000003FF", f"00000000 {first:08X}", f"00000008 {second:08X}",
                "DC000000 00000010", "D2000000 00000000"]]


def main():
    source, out = Path(sys.argv[1]), Path(sys.argv[2])
    cheats = parse(source / "Current Source-US")
    storage = [cheat for cheat in cheats if cheat[0].endswith(STORAGE)]
    if len(storage) != 1 or "C1000000 00000000" not in storage[0][2] or "D5000000 00000967" not in storage[0][2]:
        sys.exit("the storage code changed, see storage_code()")
    storage[0][1:] = [[STORAGE_NOTE], storage_code()]
    cheats += extras()
    for cheat in cheats:
        if any("7417DC" in line for line in cheat[2]):
            cheat[1].append(BATTLE)
    order = []  # a folder's cheats together, in the order the folders first appear
    for cheat in cheats:
        top = cheat[0].split(" / ")[0]
        if top not in order:
            order.append(top)
    cheats.sort(key=lambda cheat: order.index(cheat[0].split(" / ")[0]))
    seen = {}
    for cheat in cheats:  # the same name twice in one folder: number it, the port tells cheats apart by name
        name = cheat[0]
        seen[name] = seen.get(name, 0) + 1
        if seen[name] > 1:
            cheat[0] += f" ({seen[name]})"
    for name, _, lines in cheats:
        if not lines:
            sys.exit(f"{name}: no code")
        for line in lines:
            kind = line[:2] if line[0] in "CD" else line[0]
            if kind not in KINDS:
                sys.exit(f"{name}: Zakuro has no code type {kind}: {line}")
    text = "".join(f"[{name}]\n" + "".join(f"*{note}\n" for note in notes) + "\n".join(lines) + "\n\n" for name, notes, lines in cheats)
    out.write_text(text, encoding="utf-8", newline="\n")
    print(f"{len(cheats)} cheats in {len(order)} folders, all off: {out}")
    print("numbered:", [name for name, count in seen.items() if count > 1])


main()
