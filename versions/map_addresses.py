"""Finds where the functions and data of the game's v2.2.0 (USA) are in another version of the game.

    python map_addresses.py <v2.2.0 code.bin> <v2.2.0 exheader> <its functions.csv> <other code.bin> <other exheader> <its functions.csv> <out.tsv>

functions.csv is what `recomp_fusions analyze` writes. The versions are the same program compiled again, so most functions
are the same but for the addresses in them. Steps:
  1. functions whose code is the same with every address masked out, and like no other in either version, are pairs
  2. a pair's calls and the addresses in its literal pool are pairs too, in the same order; that finds the functions step 1
     couldn't tell apart, and the changed ones, whose words are then lined up
  3. the same for the tables of functions these addresses lead to
  4. every pair of pool words is a vote for a data address
out.tsv has a line for each piece found: v2.2.0's address, the other's, bytes, function/code/data, how sure:
  code       a stretch of the text that is the same but for addresses, over functions' ends if it goes on
  function   only the start of a function, its code differs
  data       <votes for this address>/<all votes>
The result says where something is, not that it still works the same way there: see versions/README.md.
"""
import bisect
import collections
import difflib
import os
import re
import struct
import sys

IMAGE_BASE = 0x100000  # where every 3DS program's code starts
MASKED_ADDRESS = "address"


class Version:
    def __init__(self, code_path, exheader_path, functions_path):
        self.code = open(code_path, "rb").read()
        self.words = struct.unpack(f"<{len(self.code) // 4}I", self.code[: len(self.code) // 4 * 4])
        header = open(exheader_path, "rb").read()
        # exheader's code set info: address, pages, size of text (0x10), rodata (0x20), data (0x30), then the bss size (0x3C)
        self.text_start, _, text_size = struct.unpack_from("<III", header, 0x10)
        data_start, _, data_size = struct.unpack_from("<III", header, 0x30)
        self.text_end = self.text_start + text_size
        self.end = data_start + data_size + struct.unpack_from("<I", header, 0x3C)[0]
        self.starts, self.thumb = [], set()
        for line in open(functions_path, encoding="utf-8").read().splitlines()[1:]:
            address, mode, _ = line.split(",")
            address = int(address, 16)
            if mode == "thumb":
                self.thumb.add(address)
            self.starts.append(address)
        self.starts.sort()
        self.size = {}
        for start, following in zip(self.starts, self.starts[1:] + [self.text_end]):
            self.size[start] = following - start
        self.parsed = {}

    def function_at(self, address):
        """start of the function an address of the text is in"""
        at = bisect.bisect_right(self.starts, address) - 1
        return self.starts[at] if at >= 0 else None

    def read(self, start):
        """(the function's words with addresses masked, [(index, kind, address)])"""
        if start in self.parsed:
            return self.parsed[start]
        masked, addresses = [], []
        if start in self.thumb or start % 4:
            low = start - IMAGE_BASE
            masked = [self.code[low : low + self.size[start]]]
        else:
            first = (start - IMAGE_BASE) // 4
            for index, word in enumerate(self.words[first : first + self.size[start] // 4]):
                here = start + index * 4
                if (word >> 25) & 7 == 5:  # b, bl, blx
                    offset = (word & 0xFFFFFF) << 2
                    offset -= (offset & 0x2000000) << 1
                    target = here + 8 + offset
                    if start <= target < start + self.size[start]:
                        masked.append(word)  # inside the function: part of its shape
                    else:
                        masked.append((word >> 24, MASKED_ADDRESS))
                        addresses.append((index, "function", target))
                elif IMAGE_BASE <= word < self.end:
                    masked.append(MASKED_ADDRESS)
                    addresses.append((index, "function" if word < self.text_end else "data", word))
                else:
                    masked.append(word)
        self.parsed[start] = (tuple(masked), addresses)
        return self.parsed[start]


def unique(version):
    by_code = collections.defaultdict(list)
    for start in version.starts:
        by_code[version.read(start)[0]].append(start)
    return by_code


def run(old, new):
    pairs, how = {}, {}
    taken = {}
    waiting = collections.deque()
    votes = collections.defaultdict(collections.Counter)  # data, and code addresses that aren't a function's start

    def pair(a, b, kind):
        if a in pairs or b in taken:
            return
        pairs[a], taken[b], how[a] = b, a, kind
        waiting.append(a)

    old_codes, new_codes = unique(old), unique(new)
    for code, starts in old_codes.items():
        others = new_codes.get(code, [])
        # very short ones are the same by chance
        if len(starts) == 1 and len(others) == 1 and len(code) >= 4:
            pair(starts[0], others[0], "same")

    old_starts, new_starts = set(old.starts), set(new.starts)

    def vote(kind, a, b):
        if kind == "function" and a in old_starts and b in new_starts:
            if a not in pairs and b not in taken:
                same = old.read(a)[0] == new.read(b)[0]
                function_votes[a][b] += 1
                if same:
                    pair(a, b, "same")
        else:
            votes[a][b] += 1

    function_votes = collections.defaultdict(collections.Counter)

    def spread():
        while waiting:
            a = waiting.popleft()
            b = pairs[a]
            (code_a, found_a), (code_b, found_b) = old.read(a), new.read(b)
            if code_a == code_b:
                for (_, kind, x), (_, _, y) in zip(found_a, found_b):
                    vote(kind, x, y)
                continue
            by_index = {index: (kind, address) for index, kind, address in found_b}
            blocks = difflib.SequenceMatcher(None, code_a, code_b, autojunk=False).get_matching_blocks()
            for at_a, at_b, length in blocks:
                if length < 3:
                    continue
                for index, kind, x in found_a:
                    if at_a <= index < at_a + length and at_b + index - at_a in by_index:
                        vote(kind, x, by_index[at_b + index - at_a][1])

    tables_done = set()

    def tables():
        """tables of functions (a class's virtual ones above all) hold the same functions in the same order"""
        for a, counter in list(votes.items()):
            b, count = counter.most_common(1)[0]
            if a in tables_done or a < old.text_end or b < new.text_end or a % 4 or b % 4 or count * 2 <= sum(counter.values()):
                continue
            tables_done.add(a)
            at_a, at_b = (a - IMAGE_BASE) // 4, (b - IMAGE_BASE) // 4
            while at_a < len(old.words) and at_b < len(new.words):
                x, y = old.words[at_a], new.words[at_b]
                if not (old.text_start <= x < old.text_end and new.text_start <= y < new.text_end):
                    break
                vote("function", x, y)
                at_a, at_b = at_a + 1, at_b + 1

    spread()
    for _ in range(12):
        before = len(pairs)
        tables()
        # what calls point at although the code differs: the most votes, and most of them
        for a, counter in list(function_votes.items()):
            if a in pairs:
                continue
            (b, count), total = counter.most_common(1)[0], sum(counter.values())
            if count * 2 > total and b not in taken:
                pair(a, b, "same" if old.read(a)[0] == new.read(b)[0] else "changed")
        spread()
        # between two neighbours that are neighbours there too: the linker keeps an object's functions in order
        for index in range(1, len(old.starts) - 1):
            a = old.starts[index]
            if a in pairs:
                continue
            below, above = pairs.get(old.starts[index - 1]), pairs.get(old.starts[index + 1])
            if below is None:
                continue
            b = below + new.size[below]
            if b in new_starts and b not in taken:
                same = old.read(a)[0] == new.read(b)[0]
                if same or (above is not None and b + new.size[b] == above):
                    pair(a, b, "same" if same else "changed")
        spread()
        if len(pairs) == before:
            break
    return pairs, how, votes


def masked_text(version):
    """the text's words with every address and every branch's distance masked, without regard to functions: where one ends is
    a guess of the analysis, which it can make differently in two versions"""
    out = []
    for word in version.words[: (version.text_end - IMAGE_BASE) // 4]:
        if (word >> 25) & 7 == 5:
            out.append((word >> 24, MASKED_ADDRESS))
        elif IMAGE_BASE <= word < version.end:
            out.append(MASKED_ADDRESS)
        else:
            out.append(word)
    return out


def segments(old, new, pairs):
    """[(start in old, start in new, bytes)] of the text that is the same, grown from the starts of the paired functions"""
    text_a, text_b = masked_text(old), masked_text(new)
    found, done = [], [False] * len(text_a)
    # the same code first, so a wrong pair can't take what belongs to a right one
    for a, b in sorted(pairs.items(), key=lambda pair: old.read(pair[0])[0] != new.read(pair[1])[0]):
        if a % 4 or b % 4 or a in old.thumb or b in new.thumb:
            continue
        at_a, at_b = (a - IMAGE_BASE) // 4, (b - IMAGE_BASE) // 4
        if done[at_a]:
            continue
        low = 0
        while at_a + low > 0 and at_b + low > 0 and not done[at_a + low - 1] and text_a[at_a + low - 1] == text_b[at_b + low - 1]:
            low -= 1
        high = 0
        most = min(len(text_a) - at_a, len(text_b) - at_b)
        while high < most and not done[at_a + high] and text_a[at_a + high] == text_b[at_b + high]:
            high += 1
        if high - low < 3:
            continue
        for index in range(at_a + low, at_a + high):
            done[index] = True
        found.append((a + low * 4, b + low * 4, (high - low) * 4))
    # where a function changed: the rest of it, lined up
    for a, b in pairs.items():
        at_a, at_b = (a - IMAGE_BASE) // 4, (b - IMAGE_BASE) // 4
        size_a, size_b = old.size[a] // 4, new.size[b] // 4
        if a in old.thumb or b in new.thumb or a % 4 or b % 4 or all(done[at_a : at_a + size_a]):
            continue
        size_b = max(size_b, size_a + 64)
        blocks = difflib.SequenceMatcher(None, text_a[at_a : at_a + size_a], text_b[at_b : at_b + size_b], autojunk=False).get_matching_blocks()
        for in_a, in_b, length in blocks:
            start = 0
            while start < length:
                while start < length and done[at_a + in_a + start]:
                    start += 1
                end = start
                while end < length and not done[at_a + in_a + end]:
                    end += 1
                if end - start >= 3:
                    found.append((a + (in_a + start) * 4, b + (in_b + start) * 4, (end - start) * 4))
                    for index in range(at_a + in_a + start, at_a + in_a + end):
                        done[index] = True
                start = end
    return sorted(found)


def read_by_hand(map_path):
    """the rows of by_hand.tsv for the version of this map"""
    version = re.fullmatch(r"map_(.+)\.tsv", os.path.basename(map_path))
    rows = []
    for line in open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "by_hand.tsv"), encoding="utf-8").read().splitlines()[1:]:
        name, a, b, length, _ = line.split("\t")
        if version and name == version.group(1):
            rows.append((int(a, 16), int(b, 16), int(length), "hand", "sure"))
    return rows


def main():
    if len(sys.argv) != 8:
        sys.exit(__doc__)
    old, new = Version(*sys.argv[1:4]), Version(*sys.argv[4:7])
    pairs, how, votes = run(old, new)
    pieces = segments(old, new, pairs)
    # and what the words of these pieces point at: more votes for data
    votes = collections.defaultdict(collections.Counter)
    for from_a, from_b, length in pieces:
        for step in range(0, length, 4):
            word_a, word_b = (version.words[(start + step - IMAGE_BASE) // 4] for version, start in ((old, from_a), (new, from_b)))
            if old.text_end <= word_a < old.end and new.text_end <= word_b < new.end:
                votes[word_a][word_b] += 1
    lines = [(from_a, from_b, length, "code", "same") for from_a, from_b, length in pieces]
    covered = [piece[0] for piece in pieces]
    for a, b in pairs.items():
        at = bisect.bisect_right(covered, a) - 1
        if at < 0 or a >= pieces[at][0] + pieces[at][2]:
            lines.append((a, b, 4, "function", how[a]))
    for a, counter in votes.items():
        b, count = counter.most_common(1)[0]
        lines.append((a, b, 1, "data", f"{count}/{sum(counter.values())}"))
    by_hand = read_by_hand(sys.argv[7])
    lines = sorted([line for line in lines if line[0] not in {hand[0] for hand in by_hand}] + by_hand)
    with open(sys.argv[7], "w", encoding="utf-8", newline="\n") as out:
        out.write("v2.2.0\tother\tbytes\tkind\thow sure\n")
        out.writelines(f"{a:08X}\t{b:08X}\t{length}\t{kind}\t{sure}\n" for a, b, length, kind, sure in lines)
    kinds = collections.Counter(how.values())
    data = [line for line in lines if line[3] == "data"]
    split = sum(1 for line in data if line[4].split("/")[0] != line[4].split("/")[1])
    same = sum(piece[2] for piece in pieces)
    print(f"{100 * same / (old.text_end - old.text_start):.1f}% of the text is there; {len(old.starts)} functions, {len(new.starts)} in the other: {kinds['same']} the same, {kinds['changed']} changed, "
          f"{len(old.starts) - len(pairs)} not found; {len(data)} data addresses, {split} with votes for another too")


if __name__ == "__main__":
    main()
