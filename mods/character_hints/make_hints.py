"""character_hints.c: where each character of the game comes from, in the few words that fit under "???" on the Character List.

    python make_hints.py <character_sources.tsv> [--show]

The table lists every source of every character (number, id, name, source kind, place/detail, ...); it was read from the game's files and code
and isn't in this repository. The texts are packed: a byte that is no letter of theirs stands for two others, which may be such ones again. The 3DS build has
little memory left, and they are a quarter as large this way."""
import collections
import csv
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
COUNT = 1024                    # the game's own characters, No.0 to No.1023
# floors of the main missions with a character as reward: word 24 of their rows in the game's adventure/comm/ev_mission.bin, 0 is 1F
MAIN_MISSION_FLOORS = {1: 1, 5: 1, 12: 2, 39: 5, 52: 7}
LINES, WIDTH = 4, 29            # below the "???", in letters of about the usual width
NARROW = {**dict.fromkeys("iljI.,:;'!|()", 0.5), **dict.fromkeys("frt- \"", 0.7), **dict.fromkeys("mwMW", 1.45), **dict.fromkeys("ABCDEGHKNOPQRSUVXYZ+", 1.2)}

TOP = """/* Mod: where to find each of the game's characters, for the ones that are still ??? on the Character List. mods/character_numbers shows it.
 * Made by make_hints.py, don't change it here. The hints by number, one after the other, each ends with 0. A byte with something in hint_pairs
 * stands for the two there */

"""
BOTTOM = """
static int unpack(unsigned byte, char *to, int at, int most) {
    if (hint_pairs[byte][0]) return unpack(hint_pairs[byte][1], to, unpack(hint_pairs[byte][0], to, at, most), most);
    if (at < most - 1) to[at++] = (char)byte;
    return at;
}

/* `to` has room for `most` letters, with the 0 at the end. It stays empty for one who needs no hint */
void fusions_character_hint(unsigned number, char *to, int most) {
    int length = 0;
    if (number < HINTS) {
        const unsigned char *from = hint_data;
        while (number) number -= !*from++;
        while (*from) length = unpack(*from++, to, length, most);
    } else {
        for (const char *from = "Added by a mod."; *from && length < most - 1; from++) to[length++] = *from;
    }
    to[length] = 0;
}
"""


def width(text):
    return sum(NARROW.get(letter, 1.0) for letter in text)


def someone(text):
    """Goku#4A -> Goku No.004"""
    name, number = re.fullmatch(r"(.+)#(\d*)-?[A-Z]?(?:-[A-Z])?", text).groups()
    if not number:  # a form without a card, as Great Ape Broly
        return name
    return f"{name} No.{int(number):03}"


def conditions(text):
    levels, others = {}, []
    before = []
    for part in filter(None, (part.strip() for part in re.split(r',(?=(?:[^"]*"[^"]*")*[^"]*$)', text))):
        if found := re.fullmatch(r"level (\d+) \((first|second)\)", part):
            levels[found[2]] = int(found[1])
        elif found := re.fullmatch(r"more than (\d+) allies", part):
            others.append(f"More than {found[1]} allies.")
        elif found := re.fullmatch(r'title (".*")', part):
            others.append(f"Title {found[1]}.")
        elif found := re.fullmatch(r'Dragon Ball History (".*")', part):
            others.append(f"History {found[1]}.")
        elif found := re.fullmatch(r"(.*) is an ally", part):
            others.append(f"{someone(found[1])} on your side.")
        elif found := re.fullmatch(r"defeated (.*)", part):
            others.append(f"Defeat {someone(found[1])}.")
        elif found := re.fullmatch(r"EX fused before with (.*)", part):
            before.append(someone(found[1]).split(" No.")[0])
        elif part in ("sub event done", "story event done"):
            others.append(f"After a {part.split()[0]} event.")
        elif part == "a special move known":
            if "Needs a Special Move." not in others:
                others.append("Needs a Special Move.")
        else:
            sys.exit(f"make_hints: what is this condition: {part}")
    result = []
    if levels:
        same = len(set(levels.values())) == 1 and len(levels) == 2
        result.append(f"Both Lv. {levels['first']}." if same else " ".join(f"{'First' if who == 'first' else 'Second'} Lv. {level}." for who, level in levels.items()))
    result += others
    if before:
        result.append(f"EX fuse with {' and '.join(before)} before.")
    return result


def after(detail):
    found = re.search(r"can only be recruited after (main|sub) mission (\d+)", detail)
    return f"After {found[1]} mission {found[2]}." if found else ""


def recruited(rows):
    """the places on the map if there are any, else the timespace holes; floors are the areas A to G"""
    on_map, holes = collections.defaultdict(set), collections.defaultdict(set)
    for row in rows:
        found = re.match(r"area ([A-G]), (on the map|timespace hole \d+, rank (\w))(?:, (first visit|mid game|late game))?", row["place/detail"])
        if not found:
            sys.exit(f"make_hints: what is this place: {row['place/detail']}")
        floor = "ABCDEFG".index(found[1]) + 1
        if found[3]:
            holes[floor].add(found[3])
        else:
            on_map[floor].add(found[4] or "")
    places = on_map or holes
    floors = sorted(places)
    text = "Zenkai Attack in battle: " + ", ".join(f"{floor}F" for floor in floors)
    if on_map:
        late = {when for floor in floors for when in places[floor]}
        text += {frozenset(["late game"]): " late in the story.", frozenset(["mid game"]): " mid-story."}.get(frozenset(late), ".")
    else:
        ranks = sorted({rank for floor in floors for rank in places[floor]}, key="CBASG".index)
        text += f", {'/'.join(ranks)}-rank timespace holes."
    return [text, after(rows[0]["place/detail"])]


def hint(rows):
    """one list of sentences, the important ones first"""
    kinds = collections.defaultdict(list)
    for row in rows:
        kinds[row["source kind"]].append(row)
    detail = lambda kind: kinds[kind][0]["place/detail"]
    if "EX fusion" in kinds:
        pair, needs = detail("EX fusion").split(";", 1)
        first, second = (someone(name) for name in pair.split(" + "))
        return [f"EX Fusion: {first} + {second}.", *conditions(needs)]
    if "mission reward" in kinds:
        which, number, title = re.match(r'(main|sub) mission (\d+) (".*")', detail("mission reward")).groups()
        if which == "main":     # these can't be missed: when in the story, and where (user, 2026-12-29)
            return [f"Story Event: Main Mission {number}, {title}, {MAIN_MISSION_FLOORS[int(number)]}F."]
        return [f"Reward of sub mission {number}, {title}."]
    if "QR code" in kinds:
        number = re.search(r"QR code (\d)", detail("QR code"))[1]
        return [f"QR code {number}." if "unlocks" not in detail("QR code") else f"QR code {number} opens the mission for it."]
    if "Shenron wish" in kinds:
        return ["Wish for an ally from Shenron: he has five of them."]
    if "version bonus (update 2.2.0)" in kinds:
        return ["Comes with version 2.2.0, at the title screen."]
    if "normal fusion (in battle)" in kinds:
        first, second = (someone(name) for name in detail("normal fusion (in battle)").split(";")[0].split(" + "))
        return [f"Fusion in battle: {first} + {second}."]
    for kind in ("recruit in battle (Zenkai Attack)", "recruit in battle, only without StreetPass data"):
        if kind in kinds:
            return [*recruited(kinds[kind]), *(["Or in the Ziku-kan Radar."] if "Ziku-kan Radar pool" in kinds else [])]
    if "reward after a battle event" in kinds:
        return ["Joins after a battle in the story."]
    if kinds.keys() & {"start of the game", "the hero"}:
        return [""]
    sys.exit(f"make_hints: no hint for {rows[0]}")


def wrapped(text):
    lines = [""]
    for word in text.split():
        if lines[-1] and width(f"{lines[-1]} {word}") > WIDTH:
            lines.append("")
        lines[-1] += (" " if lines[-1] else "") + word
    return lines


def fitted(sentences):
    """as many of the sentences as there is room for"""
    chosen = ""
    for sentence in filter(None, sentences):
        longer = f"{chosen} {sentence}".strip()
        if len(wrapped(longer)) <= LINES:
            chosen = longer
        elif not chosen:
            sys.exit(f"make_hints: too long: {sentence}")
    return "\n".join(wrapped(chosen))


def packed(texts):
    data = [list(text.encode("ascii")) + [0] for text in texts]
    pairs = {}
    free = [byte for byte in range(1, 256) if byte not in {letter for text in data for letter in text}]
    for new in free:
        counts = collections.Counter(pair for text in data for pair in zip(text, text[1:]) if pair[1])
        best, often = counts.most_common(1)[0]
        if often < 4:
            break
        pairs[new] = best
        for number, text in enumerate(data):
            at, result = 0, []
            while at < len(text):
                if tuple(text[at:at + 2]) == best:
                    result.append(new)
                    at += 2
                else:
                    result.append(text[at])
                    at += 1
            data[number] = result
    return [pairs.get(byte, (0, 0)) for byte in range(256)], [byte for text in data for byte in text]


def main():
    by_number = collections.defaultdict(list)
    with open(sys.argv[1], encoding="utf-8", newline="") as file:
        for row in csv.DictReader(file, delimiter="\t"):
            by_number[int(row["number"])].append(row)
    texts = [fitted(hint(by_number[number])) for number in range(COUNT)]
    if "--show" in sys.argv:
        print("\n".join(f"{number}: {text!r}" for number, text in enumerate(texts)))
        return
    pairs, data = packed(texts)
    rows = lambda values, each: "\n".join("    " + ", ".join(map(str, values[at:at + each])) + "," for at in range(0, len(values), each))
    (HERE / "character_hints.c").write_text(
        TOP + f"enum {{ HINTS = {COUNT} }};\n"
        f"static const unsigned char hint_pairs[{len(pairs)}][2] = {{\n"
        + "\n".join("    " + " ".join(f"{{{a}, {b}}}," for a, b in pairs[at:at + 12]) for at in range(0, len(pairs), 12))
        + f"\n}};\nstatic const unsigned char hint_data[{len(data)}] = {{\n{rows(data, 36)}\n}};\n" + BOTTOM, encoding="ascii", newline="\n")
    print(f"{COUNT} hints, {sum(len(text) + 1 for text in texts)} letters in {len(data) + 2 * len(pairs)} bytes, the longest has {max(map(len, texts))}")


if __name__ == "__main__":
    main()
