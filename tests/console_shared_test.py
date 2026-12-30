"""Checks how the 3DS build compares another player's list of mods with its own: console/shared.c on this PC, fed whole and byte by byte.

    python tests/console_shared_test.py

The answers have to be those of loader/shared_content.rs (its tests have the same cases). Needs scripts/test_env.sh's zig (ZIG or RECOMP_WORK)."""
import os
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import port_paths

ZIG = os.environ.get("ZIG") or str(port_paths.WORK / "zig/zig-x86_64-windows-0.17.0/zig.exe")
CONSOLE = Path(__file__).resolve().parents[1] / "console"
RULES, CHARACTER, MOVE, PART, PAIR, FORM = range(6)
NAME = 0x80000000


def entry(kind, id, hash=0, other=0, same=None):
    return (kind, id, other, *(same or (id, other)), hash)


OWN = [entry(CHARACTER, 0x100, 5), entry(CHARACTER, 0x4670, same=(NAME | 1, 0)), entry(CHARACTER, 0x4680, same=(NAME | 2, 0)), entry(MOVE, 7, 3),
       entry(PART, 0x9000, same=(NAME | 3, 0)), entry(PAIR, 0x4670, 9, 0x4680, (NAME | 1, NAME | 2)), entry(FORM, 1, 4)]


def number(value):
    out = bytearray()
    while value >= 0x80:
        out.append(value & 0x7F | 0x80)
        value >>= 7
    return bytes(out + bytes([value]))


def message(entries, cut=0):
    """FromRoom::Content of relay/src/wire.rs; None: a member who says nothing"""
    content = b"" if entries is None else number(len(entries)) + b"".join(number(n) for e in entries for n in e)
    whole = bytes([4]) + bytes(6) + number(len(content)) + content
    return whole[:len(whole) - cut]


def without(*gone):
    return [e for i, e in enumerate(OWN) if i not in gone]


# what is sent, and then: rules, the differences as (kind, id, other), the numbers that change (theirs, ours)
CASES = {
    "the same": (message(OWN), 0, [], []),
    "says nothing": (message(None), 0, [], []),
    "no mods": (message([]), 0, [e[:3] for e in OWN], []),
    "one character is missing": (message(without(2)), 0, [OWN[2][:3]], []),
    "other numbers": (message([OWN[0], entry(CHARACTER, 0x4680, same=(NAME | 1, 0)), entry(CHARACTER, 0x4670, same=(NAME | 2, 0)), OWN[3], OWN[4],
                               entry(PAIR, 0x4680, 9, 0x4670, (NAME | 1, NAME | 2)), OWN[6]]), 0, [], [(0x4680, 0x4670), (0x4670, 0x4680)]),
    "something new that isn't here": (message(OWN + [entry(CHARACTER, 0x4690, same=(NAME | 9, 0))]), 0, [], []),
    "a character of the game only they changed": (message(OWN + [entry(CHARACTER, 0x200, 1)]), 0, [(CHARACTER, 0x200, 0)], []),
    "another change of the same character": (message([entry(CHARACTER, 0x100, 6)] + OWN[1:]), 0, [(CHARACTER, 0x100, 0)] * 2, []),
    "another transformation": (message(without(6) + [entry(FORM, 1, 5)]), 0, [(FORM, 1, 0)] * 2, []),
    "other rules": (message(OWN + [entry(RULES, 1, 1)]), 1, [], []),
    "a list that ends too early": (message(OWN, 3), 1, None, []),
    "more than there is room for": (message([entry(MOVE, i, 1) for i in range(5000)]), 1, None, []),
}

MAIN = r'''
#include <stdio.h>
#include <string.h>
#include "online.h"
void online_lock(void) {}
void online_unlock(void) {}
int console_not_shared(int *rules, uint32_t *forms, uint16_t *moves, int most);
int console_renumbered(void);
uint32_t console_our_number(uint32_t theirs);
static const uint32_t asked[] = {0x4670, 0x4680, 0x9000, 0x100, 0};
static void show(void) {
    static uint16_t moves[SHARED_MOST];
    int rules; uint32_t forms, kind, id, other;
    console_not_shared(&rules, &forms, moves, SHARED_MOST);
    printf("%d|", rules);
    for (int i = 0; shared_different(i, &kind, &id, &other); i++) printf("%u %u %u,", (unsigned)kind, (unsigned)id, (unsigned)other);
    printf("|");
    for (int i = 0; i < 5; i++) if (console_our_number(asked[i]) != asked[i]) printf("%u %u,", (unsigned)asked[i], (unsigned)console_our_number(asked[i]));
    printf("|%d %d\n", shared_differs(), console_renumbered());
}
int main(void) {
    for (int i = 0; i < CASES; i++) for (int step = 1; step <= 100000; step = step == 1 ? 700 : step == 700 ? 100000 : 200000) {
        shared_begin();
        for (int at = 0; at < sizes[i]; at += step) shared_take(cases[i] + at, sizes[i] - at < step ? sizes[i] - at : step);
        shared_end();
        show();
    }
    shared_forget();
    show();
    return 0;
}
'''


def main():
    hidden = getattr(subprocess, "CREATE_NO_WINDOW", 0)
    rows = ", ".join("{" + ", ".join(f"{n}u" for n in e) + "}" for e in OWN)
    data = [f"const uint32_t shared_own[][6] = {{{rows}}}, shared_own_count = {len(OWN)};", f"enum {{ CASES = {len(CASES)} }};"]
    for i, (sent, *_) in enumerate(CASES.values()):
        data.append(f"static const uint8_t case_{i}[] = {{{', '.join(map(str, sent))}}};")
    data.append("static const uint8_t *const cases[] = {" + ", ".join(f"case_{i}" for i in range(len(CASES))) + "};")
    data.append("static const int sizes[] = {" + ", ".join(str(len(sent)) for sent, *_ in CASES.values()) + "};")
    with tempfile.TemporaryDirectory() as folder:
        source, program = Path(folder) / "main.c", Path(folder) / "shared.exe"
        source.write_text("#include <stdint.h>\n" + "\n".join(data) + MAIN)
        target = "x86-windows-gnu" if sys.platform == "win32" else "x86-linux-musl"
        subprocess.run([ZIG, "cc", "-target", target, "-O1", "-Wall", "-Werror", "-I", str(CONSOLE), str(source), str(CONSOLE / "shared.c"), "-o", str(program)],
                       check=True, creationflags=hidden)
        lines = subprocess.run([str(program)], capture_output=True, text=True, check=True, creationflags=hidden).stdout.splitlines()
    pairs = lambda text: sorted(tuple(map(int, part.split())) for part in text.split(",") if part)
    wrong = 0
    for i, (name, (_, rules, different, numbers)) in enumerate(CASES.items()):
        for way, line in zip(("byte by byte", "in pieces", "whole"), lines[i * 3:i * 3 + 3]):
            got_rules, got_different, got_numbers, flags = line.split("|")
            good = int(got_rules) == rules and pairs(got_numbers) == sorted(numbers) and (different is None or pairs(got_different) == sorted(different))
            good = good and flags == f"{int(rules or different is None or bool(different))} {int(bool(numbers))}"
            if not good:
                wrong += 1
                print(f"{name}, {way}: {line[:200]}")
    if lines[-1] != "0|||0 0" or len(lines) != len(CASES) * 3 + 1:
        wrong += 1
        print("something is left after the other one is gone:", lines[-1])
    print(f"{len(CASES)} lists, three ways each, {wrong} wrong")
    sys.exit(bool(wrong))


main()
