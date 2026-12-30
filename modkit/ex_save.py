"""Splits a save into four files the unmodded game can read plus ex.jprm, and joins them again.

Usage: python modkit/ex_save.py split <save folder> <new folder> [--previous <folder>]
       python modkit/ex_save.py join  <save folder> <new folder> [--limit 0x9C0]
       python modkit/ex_save.py check <save folder>

split  system, game, character and network.jprm get the unmodded game's size and only values it knows; the rest goes to
       ex.jprm (not written when there is nothing to put in it). --previous is the last split save: a team, created
       character or partner that uses a mod then keeps its last unmodded value from there.
join   puts ex.jprm back over the four files. Anything changed in the unmodded game meanwhile wins.
       --limit is the character limit of the result (default: the one noted in ex.jprm, else 0x9C0).
check  is this folder safe to use in the unmodded game?

Never changes the folders it reads, and never writes into a folder that has files. Handles characters, their seen
marks, teams, created characters, the partner and stored moves. Every other field is copied as it is, with a note if it seems to name a character from a mod.
"""
import argparse
import shutil
import struct
import sys
import tempfile
import zlib
from pathlib import Path

# Sizes of the unmodded game's files (update v2.2.0), last 4 bytes = CRC32 of everything before them.
RETAIL_SIZES = {'system.jprm': 0x200, 'game.jprm': 0x5008, 'character.jprm': 0x5800, 'network.jprm': 0x1800}
EX_NAME = 'ex.jprm'
JPRM_HEADER, JPRM_ROW, JPRM_BLOCK = 12, 16, 5       # type 5 = block of bytes, its value is the offset in the data
JPRM_ALIGNMENT = 8          # the game starts every block at a multiple of this when it writes a file

# Fields (CRC32 of their unknown names).
PLAYTIME = 0x72EC1764       # system: milliseconds played, only grows
PARTNER = 0x9C82D866        # game: one character id, written by 3E4CC0
CREATED = 0x04B8EA06        # character: 3 created characters
OWNED = 0x622B6251          # character: one entry per character number
TEAMS = 0xAA0BF71B          # character: 8 teams
MOVES = 0x792C770E          # character: the stored special moves, a bit for each one ever owned, then their count (u32) and ids (u16)
SEEN = 0x1C39FE82           # game: one bit per thing seen, see SEEN_OTHERS

RETAIL_LIMIT, RAISED_LIMIT = 0x440, 0x9C0      # loader/character_limit.rs
# Retail's characters 1034..1087 are fillers nobody uses: a mod puts its characters there. Their ids are 0x4580..0x5110,
# the raised limit adds 0x5200..0x9000, and no other id in base_param.bin is between 0x4580 and 0x9000.
FIRST_FILLER = 1034
FIRST_MOD_ID, END_MOD_ID = 0x4580, 0x9000
ID_MASK = 0xF0FFFFFF        # 58FFF4 drops these four bits before it looks an id up
NO_ID = 0xFFFFFFFF

# Owned entry: u32, 3 x u16, u16 order in which it was obtained, u32 flags (bit 0 = owned). Blank as 42DB28 writes it.
ENTRY = 0x10
BLANK = struct.pack('<IIII', 0, NO_ID, NO_ID, 0)
ORDER_AT, FLAGS_AT, NO_ORDER = 0xA, 0xC, 0xFFFF
# Always 0 in the unmodded game: which created characters fused with this one, those fusions its own marks have no room for
# (mods/ex_fusion_capacity).
FUSED_AT = 0xD

TEAM_COUNT, TEAM_SIZE = 8, 5
TEAM_COUNTS_AT, TEAM_MEMBERS_AT, TEAM_SECOND_AT = 0xA4, 0xAC, 0x14C     # members: 42D3D4; the second table is not understood
TEAM_ROW = TEAM_SIZE * 4
# The hero (id 0) alone: what a new save has in every team.
HERO_ALONE = struct.pack('<B5I5I', 1, 0, *[NO_ID] * 4, NO_ID, 0, 0, 0, 0)

# With room for more characters there is room for more moves too (mods/move_storage).
MOVES_COUNT_AT, MOVES_AT, RETAIL_MOVES, RAISED_MOVES = 0x40, 0x44, 30, 4000

CREATED_COUNT, CREATED_SIZE = 3, 0x228
PARENTS_AT = 4              # two ids, NO_ID = none (42CF94 writes that for a new one)

# The seen marks are sections of bits without gaps: three with one bit per character, then these (table at 5E46F0, read by
# 3EC97C and 3ECA94). A raised limit makes the first three longer, so all marks behind them move.
SEEN_CHARACTERS = 3
SEEN_OTHERS = (0x10, 0x40, 0x28, 0x82, 0x96, 0x96, 0x40)

# ex.jprm: header, (number, order in the four files, real order) of every obtained character, records, CRC32.
EX_HEADER = struct.Struct('<4sHHQII')       # magic, version, limit, playtime, orders, records
EX_MAGIC, EX_VERSION = b'exSV', 1
EX_ORDER = struct.Struct('<HHH')
EX_RECORD = struct.Struct('<HHHH')          # unit, position, bytes in the four files, real bytes; then both values
UNIT_ADDED, UNIT_TEAM, UNIT_CREATED, UNIT_PARTNER, UNIT_SEEN, UNIT_FUSED = 1, 2, 3, 4, 5, 6
UNIT_MOVES = 7              # the ids of the stored moves behind the 30 the four files have room for
UNITS = {UNIT_ADDED: 'character', UNIT_TEAM: 'team', UNIT_CREATED: 'created character', UNIT_PARTNER: 'partner',
         UNIT_SEEN: 'seen marks', UNIT_FUSED: 'fusion marks', UNIT_MOVES: 'stored moves'}


class SaveError(Exception):
    pass


def crc32(data):
    return struct.pack('<I', zlib.crc32(data))


class Jprm:
    """One save file: rows and blocks by field, written back with a correct size and checksum."""

    def __init__(self, name, data):
        self.name = name
        if len(data) < JPRM_HEADER + 4 or data[:4] != b'jPRM':
            raise SaveError(f'{name} is not a save file')
        if data[-4:] != crc32(data[:-4]):
            raise SaveError(f'{name} is damaged: its checksum is wrong')
        total, _, count = struct.unpack_from('<IHH', data, 4)
        self.base = JPRM_HEADER + count * JPRM_ROW
        if total != len(data) - 4 or self.base > total:
            raise SaveError(f'{name} is damaged: its size is wrong')
        self.data = bytearray(data[:-4])
        self.rows = {}
        for i in range(count):
            at = JPRM_HEADER + i * JPRM_ROW
            field, kind, size, value, extra = struct.unpack_from('<IHHII', data, at)
            if kind == JPRM_BLOCK and size and self.base + value + size > total:
                raise SaveError(f'{name} is damaged: field {field:08X} ends outside the file')
            self.rows[field] = (at, kind, size, value, extra)

    def row(self, field):
        if field not in self.rows:
            raise SaveError(f'{self.name} has no field {field:08X}')
        return self.rows[field]

    def block(self, field):
        _, kind, size, value, _ = self.row(field)
        if kind != JPRM_BLOCK:
            raise SaveError(f'{self.name}: field {field:08X} is not a block')
        return bytes(self.data[self.base + value:self.base + value + size])

    def set_block(self, field, content):
        """Put `content` in; if the size changes, the blocks behind it move, to where the game puts them."""
        at, _, old_size, start, _ = self.row(field)
        self.block(field)
        begin, room, needed = self.base + start, old_size, old_size
        behind = [row for row in self.rows.values() if row[1] == JPRM_BLOCK and row[3] > start]
        if len(content) != old_size:
            # up to the next block: with what the game left free behind this one
            room = max(old_size, min([row[3] for row in behind], default=len(self.data) - self.base) - start)
            needed = -(-len(content) // JPRM_ALIGNMENT) * JPRM_ALIGNMENT
        grown = needed - room
        self.data[begin:begin + room] = content.ljust(needed, b'\0')
        struct.pack_into('<H', self.data, at + 6, len(content))
        if grown:
            for row_at, _, _, value, _ in behind:
                struct.pack_into('<I', self.data, row_at + 8, value + grown)
            struct.pack_into('<I', self.data, 4, len(self.data))
        self.__init__(self.name, self.bytes())

    def value(self, field):
        _, _, _, value, extra = self.row(field)
        return value | extra << 32

    def set_value(self, field, value):
        struct.pack_into('<II', self.data, self.row(field)[0] + 8, value & 0xFFFFFFFF, value >> 32)
        self.__init__(self.name, self.bytes())

    def bytes(self):
        return bytes(self.data) + crc32(self.data)


class Save:
    def __init__(self, folder):
        folder = Path(folder)
        missing = [name for name in RETAIL_SIZES if not (folder / name).is_file()]
        if missing:
            raise SaveError(f'{folder} has no {", ".join(missing)}')
        self.files = {name: Jprm(name, (folder / name).read_bytes()) for name in RETAIL_SIZES}
        self.system, self.game, self.character = (self.files[n] for n in ('system.jprm', 'game.jprm', 'character.jprm'))
        owned = self.character.block(OWNED)
        self.entries = [owned[at:at + ENTRY] for at in range(0, len(owned), ENTRY)]
        if len(owned) % ENTRY or len(self.entries) < RETAIL_LIMIT:
            raise SaveError(f'character.jprm has room for {len(self.entries)} characters, expected at least {RETAIL_LIMIT}')
        self.seen = seen_sections(self.game.block(SEEN), len(self.entries))
        for field, least in ((TEAMS, TEAM_SECOND_AT + TEAM_COUNT * TEAM_ROW), (CREATED, CREATED_COUNT * CREATED_SIZE)):
            if len(self.character.block(field)) < least:
                raise SaveError(f'character.jprm: field {field:08X} is too small')
        if len(self.character.block(MOVES)) < moves_size(RETAIL_LIMIT):
            raise SaveError(f'character.jprm: field {MOVES:08X} is too small')

    @property
    def playtime(self):
        return self.system.value(PLAYTIME)

    def store_entries(self):
        self.character.set_block(OWNED, b''.join(self.entries))

    def store_seen(self):
        """Write the marks in the layout for the number of entries there is now."""
        self.game.set_block(SEEN, seen_block(self.seen, len(self.entries), len(self.game.block(SEEN))))

    def take_moves(self):
        """Takes the stored moves out that the unmodded game has no room for, and the room for them."""
        block, size = self.character.block(MOVES), moves_size(RETAIL_LIMIT)
        if len(block) == size:
            return b''
        count, = struct.unpack_from('<I', block, MOVES_COUNT_AT)
        kept = struct.pack('<I', min(count, RETAIL_MOVES))
        self.character.set_block(MOVES, block[:MOVES_COUNT_AT] + kept + block[MOVES_AT:size])
        return block[size:][:max(count - RETAIL_MOVES, 0) * 2]

    def put_moves(self, limit, more):
        """Room for as many moves as a game with that limit has, and those that were taken out behind the others."""
        if moves_size(limit) == moves_size(RETAIL_LIMIT):
            return
        block = self.character.block(MOVES)
        count = min(struct.unpack_from('<I', block, MOVES_COUNT_AT)[0], RETAIL_MOVES)
        more, at = more[:(RAISED_MOVES - count) * 2], MOVES_AT + count * 2
        # what the game left behind the last one stays, for the same file again
        block = bytearray(block.ljust(moves_size(limit), b'\0'))
        struct.pack_into('<I', block, MOVES_COUNT_AT, count + len(more) // 2)
        block[at:at + len(more)] = more
        self.character.set_block(MOVES, bytes(block))

    def orders(self):
        """{character number: order in which it was obtained}"""
        found = {n: struct.unpack_from('<H', e, ORDER_AT)[0] for n, e in enumerate(self.entries) if any(e)}
        return {n: order for n, order in found.items() if order != NO_ORDER}

    def set_order(self, number, order):
        entry = bytearray(self.entries[number])
        struct.pack_into('<H', entry, ORDER_AT, order)
        self.entries[number] = bytes(entry)

    def unit(self, kind, position):
        """The bytes that belong together, so that no mix of old and new is ever stored."""
        if kind == UNIT_PARTNER:
            return struct.pack('<I', self.game.value(PARTNER))
        if kind == UNIT_CREATED:
            return self.character.block(CREATED)[position * CREATED_SIZE:][:CREATED_SIZE]
        data = self.character.block(TEAMS)
        return b''.join(data[at:at + size] for at, size in team_pieces(position))

    def set_unit(self, kind, position, content):
        if len(content) != len(self.unit(kind, position)):
            raise SaveError(f'{EX_NAME}: {UNITS[kind]} {position + 1} has the wrong size')
        if kind == UNIT_PARTNER:
            self.game.set_value(PARTNER, struct.unpack('<I', content)[0])
            return
        field = CREATED if kind == UNIT_CREATED else TEAMS
        pieces = [(position * CREATED_SIZE, CREATED_SIZE)] if kind == UNIT_CREATED else team_pieces(position)
        block, taken = bytearray(self.character.block(field)), 0
        for at, size in pieces:
            block[at:at + size] = content[taken:taken + size]
            taken += size
        self.character.set_block(field, bytes(block))


def moves_size(limit):
    return MOVES_AT + (RETAIL_MOVES if limit == RETAIL_LIMIT else RAISED_MOVES) * 2


def team_pieces(team):
    """(offset, size) of a team's parts. Its name is not one of them: that is safe in the unmodded game."""
    return (TEAM_COUNTS_AT + team, 1), (TEAM_MEMBERS_AT + team * TEAM_ROW, TEAM_ROW), (TEAM_SECOND_AT + team * TEAM_ROW, TEAM_ROW)


def seen_sizes(limit):
    return [limit] * SEEN_CHARACTERS + list(SEEN_OTHERS)


def seen_sections(block, limit):
    """The seen marks as one number per section, bit n = thing n."""
    bits, sections = int.from_bytes(block, 'little'), []
    for size in seen_sizes(limit):
        sections.append(bits & (1 << size) - 1)
        bits >>= size
    if bits:
        raise SaveError(f'game.jprm: field {SEEN:08X} has marks behind its last known section')
    return sections


def seen_block(sections, limit, length):
    bits, at = 0, 0
    for section, size in zip(sections, seen_sizes(limit)):
        if section >> size:
            raise SaveError(f'a character from {limit} on is marked as seen; that needs a higher limit')
        bits |= section << at
        at += size
    if at > length * 8:
        raise SaveError(f'the seen marks of {limit} characters do not fit in the save')
    return bits.to_bytes(length, 'little')


def mod_marks(section):
    """The marks of characters the unmodded game doesn't have."""
    return section >> FIRST_FILLER << FIRST_FILLER


def is_mod_id(value):
    return value != NO_ID and FIRST_MOD_ID <= value & ID_MASK < END_MOD_ID


def uses_mod(kind, content):
    """Does this team, created character or partner name a character that retail doesn't have?"""
    at, count = {UNIT_TEAM: (1, TEAM_SIZE * 2), UNIT_CREATED: (PARENTS_AT, 2), UNIT_PARTNER: (0, 1)}[kind]
    return any(map(is_mod_id, struct.unpack_from(f'<{count}I', content, at)))


def all_units():
    return ([(UNIT_TEAM, n) for n in range(TEAM_COUNT)] + [(UNIT_CREATED, n) for n in range(CREATED_COUNT)]
            + [(UNIT_PARTNER, 0)])


def without_mod(kind, content):
    """The value used when no earlier unmodded one is known."""
    if kind == UNIT_TEAM:
        return HERO_ALONE
    if kind == UNIT_PARTNER:
        return struct.pack('<I', NO_ID)
    return content[:PARENTS_AT] + struct.pack('<II', NO_ID, NO_ID) + content[PARENTS_AT + 8:]


def is_added(number, entry):
    """Is this a character the unmodded game doesn't have? (Entries nobody obtained may carry flag 2.)"""
    if number >= RETAIL_LIMIT:
        return entry != BLANK and any(entry)
    return number >= FIRST_FILLER and any(entry) and (entry[:FLAGS_AT] != BLANK[:FLAGS_AT] or entry[FLAGS_AT] & 1 == 1)


def fusion_marks(save):
    """[(number, marks)] of the unmodded game's characters that have some."""
    return [(n, entry[FUSED_AT]) for n, entry in enumerate(save.entries[:RETAIL_LIMIT]) if entry[FUSED_AT] and not is_added(n, entry)]


def suspicious(save):
    """Values that look like ids of added characters in blocks this tool does not understand."""
    found = []
    for name, file in save.files.items():
        for field, (_, kind, size, _, _) in file.rows.items():
            if kind != JPRM_BLOCK or not size or field in (OWNED, TEAMS, CREATED, SEEN, MOVES):
                continue
            block = file.block(field)
            values = struct.unpack_from(f'<{size // 4}I', block)
            hits = [i * 4 for i, value in enumerate(values) if is_mod_id(value) and value % 8 == 0]      # as all those ids are
            if hits:
                found.append(f'{name} field {field:08X} at {hits[0]:X}')
    return found


def other_save(then_playtime, then_orders, now):
    """Why `now` can't be a later state of the save noted earlier, or ''. then_orders: {number: order}.

    The four files get no tag of ours, so this compares what only grows: playtime, and who came before whom."""
    if now.playtime < then_playtime:
        return 'it has less playtime'
    orders = now.orders()
    still = [n for n in sorted(then_orders, key=lambda n: (then_orders[n], n)) if n in orders]
    if len(still) * 2 < len(then_orders):
        return 'it has other characters'
    if any(orders[a] > orders[b] for a, b in zip(still, still[1:])):
        return 'its characters were obtained in another order'
    return ''


class Extra:
    """ex.jprm"""

    def __init__(self, limit, playtime, orders, records):
        self.limit, self.playtime, self.orders, self.records = limit, playtime, orders, records

    @classmethod
    def read(cls, path):
        data = path.read_bytes()
        if len(data) < EX_HEADER.size + 4 or data[:4] != EX_MAGIC or data[-4:] != crc32(data[:-4]):
            raise SaveError(f'{path} is damaged')
        _, version, limit, playtime, order_count, record_count = EX_HEADER.unpack_from(data)
        if version != EX_VERSION:
            raise SaveError(f'{path} has version {version}; this tool knows version {EX_VERSION}')
        at, end, records = EX_HEADER.size, len(data) - 4, []
        try:
            orders = [EX_ORDER.unpack_from(data, at + i * EX_ORDER.size) for i in range(order_count)]
            at += order_count * EX_ORDER.size
            for _ in range(record_count):
                kind, position, retail_size, real_size = EX_RECORD.unpack_from(data, at)
                at += EX_RECORD.size
                records.append((kind, position, data[at:at + retail_size], data[at + retail_size:at + retail_size + real_size]))
                at += retail_size + real_size
        except struct.error:
            at = -1
        if at != end:
            raise SaveError(f'{path} is damaged')
        if not RETAIL_LIMIT <= limit <= 0xFFF:      # the block's size has to fit in a u16
            raise SaveError(f'{path} has an impossible character limit, {limit}')
        return cls(limit, playtime, orders, records)

    def bytes(self):
        data = EX_HEADER.pack(EX_MAGIC, EX_VERSION, self.limit, self.playtime, len(self.orders), len(self.records))
        data += b''.join(EX_ORDER.pack(*order) for order in self.orders)
        for kind, position, retail, real in self.records:
            data += EX_RECORD.pack(kind, position, len(retail), len(real)) + retail + real
        return data + crc32(data)


def split(save, previous=None, previous_extra=None, say=print):
    """Turn `save` into what the unmodded game may see; returns the Extra with the rest, or None."""
    limit, real_orders, records = len(save.entries), save.orders(), []
    playtime = save.playtime
    lost = set()
    if previous:
        reason = other_save(previous.playtime, {n: o for n, o in previous.orders().items() if n < FIRST_FILLER}, save)
        if reason:
            raise SaveError(f'--previous is another save: {reason}')
        lost = set(previous.orders()) - set(real_orders)

    for kind, position in all_units():
        real = save.unit(kind, position)
        if not uses_mod(kind, real):
            continue
        retail = previous.unit(kind, position) if previous else None
        # A team from before a character was given away could name somebody who is gone.
        if retail is None or uses_mod(kind, retail) or (kind != UNIT_CREATED and lost):
            retail = without_mod(kind, real)
        save.set_unit(kind, position, retail)
        records.append((kind, position, retail, real))

    for section in range(SEEN_CHARACTERS):
        marks = mod_marks(save.seen[section])
        if marks:
            save.seen[section] ^= marks
            records.append((UNIT_SEEN, section, b'', marks.to_bytes((limit + 7) // 8, 'little')))

    added = [n for n, entry in enumerate(save.entries) if is_added(n, entry)]
    records = [(UNIT_ADDED, n, b'', save.entries[n]) for n in added] + records
    for number in added:
        save.entries[number] = BLANK
    for number, marks in fusion_marks(save):
        records.append((UNIT_FUSED, number, b'\0', bytes([marks])))
        save.entries[number] = save.entries[number][:FUSED_AT] + b'\0' + save.entries[number][FUSED_AT + 1:]
    moves = save.take_moves()
    if moves:
        records.append((UNIT_MOVES, 0, b'', moves))
    # 42D678 gives a new character the number of characters as its order, so a gap would lead to the same order twice.
    added_orders = [real_orders[n] for n in added if n in real_orders]
    for number in save.orders():
        order = real_orders[number]
        save.set_order(number, order - sum(other < order for other in added_orders))
    del save.entries[RETAIL_LIMIT:]
    save.store_entries()
    save.store_seen()

    if previous_extra:              # written by a newer version: not ours to drop
        records += [record for record in previous_extra.records if record[0] not in UNITS]
    for place in suspicious(save):
        say(f'note: {place} may name a character from a mod; copied unchanged')
    if not records:
        return None
    return Extra(limit, playtime, [(n, order, real_orders[n]) for n, order in save.orders().items()], records)


def join(save, extra, limit, say=print):
    """Lay ex.jprm over the four files, in the layout for `limit` characters."""
    if any(is_added(n, entry) for n, entry in enumerate(save.entries)) or len(save.entries) != RETAIL_LIMIT:
        raise SaveError('this save is not split: its character.jprm holds characters from mods or has another size')
    if extra:
        reason = other_save(extra.playtime, {n: retail for n, retail, _ in extra.orders}, save)
        if reason:
            say(f'note: {EX_NAME} belongs to another save ({reason}); not used')
            extra = None
    save.entries += [BLANK] * (limit - RETAIL_LIMIT)
    more = [real for kind, _, _, real in extra.records if kind == UNIT_MOVES and len(real) % 2 == 0] if extra else []
    save.put_moves(limit, more[0] if more else b'')
    if extra:
        now = save.orders()
        lost = [n for n, _, _ in extra.orders if n not in now]
        real_orders = {n: real for n, _, real in extra.orders if n in now}
        for kind, position, retail, real in extra.records:
            if kind not in UNITS:
                say(f'note: {EX_NAME} has a record of unknown kind {kind}; not used')
            elif kind == UNIT_ADDED:
                if position >= limit:
                    raise SaveError(f'{EX_NAME} has character {position}, which needs a limit above {limit}')
                if len(real) != ENTRY or position < FIRST_FILLER:
                    raise SaveError(f'{EX_NAME}: character {position} is not valid')
                save.entries[position] = real
            elif kind == UNIT_SEEN:
                marks = int.from_bytes(real, 'little')
                if position >= SEEN_CHARACTERS or marks != mod_marks(marks):
                    raise SaveError(f'{EX_NAME}: the seen marks are not valid')
                save.seen[position] |= marks        # on top of what was seen in the unmodded game
            elif kind == UNIT_FUSED:
                if len(real) != 1 or position >= RETAIL_LIMIT:
                    raise SaveError(f'{EX_NAME}: the fusion marks are not valid')
                entry = bytearray(save.entries[position])
                if any(entry):          # one that is all zeros stays so, see orders
                    entry[FUSED_AT] |= real[0]
                    save.entries[position] = bytes(entry)
            elif kind == UNIT_MOVES:
                pass                    # they are behind those of the four files, whatever the unmodded game did with these
            elif (kind, position) not in all_units():
                raise SaveError(f'{EX_NAME}: there is no {UNITS[kind]} {position + 1}')
            elif save.unit(kind, position) != retail:
                say(f'note: {UNITS[kind]} {position + 1} was changed in the unmodded game; that one is kept')
            elif kind != UNIT_CREATED and lost:
                say(f'note: {UNITS[kind]} {position + 1} keeps its unmodded value, because a character was given away')
            else:
                save.set_unit(kind, position, real)
        added = {n: order for n, order in save.orders().items() if n >= FIRST_FILLER}
        if added:
            real_orders.update(added)
            if lost:                # close the gaps they left, as split did for the characters from mods
                real_orders = {n: i for i, n in enumerate(sorted(real_orders, key=lambda n: (real_orders[n], n)))}
            newest = max(real_orders.values())
            for n in sorted(set(now) - set(real_orders), key=lambda n: (now[n], n)):
                newest += 1
                real_orders[n] = newest
            for n, order in real_orders.items():
                save.set_order(n, order)
    save.store_entries()
    save.store_seen()
    return extra


def problems(save):
    """Why the unmodded game must not get this save."""
    found = [f'{name} has {len(file.bytes())} bytes instead of {RETAIL_SIZES[name]}'
             for name, file in save.files.items() if len(file.bytes()) != RETAIL_SIZES[name]]
    found += [f'character {n} is not in the unmodded game' for n, entry in enumerate(save.entries) if is_added(n, entry)]
    found += [f"character {n} has marks of mods' fusions" for n, _ in fusion_marks(save)]
    found += [f'{UNITS[kind]} {position + 1} uses a character from a mod'
              for kind, position in all_units() if uses_mod(kind, save.unit(kind, position))]
    if any(map(mod_marks, save.seen[:SEEN_CHARACTERS])):
        found.append('characters from mods are marked as seen')
    return found


def read_extra(folder):
    path = Path(folder) / EX_NAME
    return Extra.read(path) if path.is_file() else None


def write_folder(folder, files):
    """All files or none: they are put together next to the folder and moved there at the end."""
    folder = Path(folder)
    if folder.exists() and (not folder.is_dir() or any(folder.iterdir())):
        raise SaveError(f'{folder} already has files; give a new folder')
    folder.parent.mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(prefix='ex_save_', dir=folder.parent))
    try:
        for name, content in files.items():
            (work / name).write_bytes(content)
        if folder.exists():
            folder.rmdir()
        work.rename(folder)
    except BaseException:
        shutil.rmtree(work, ignore_errors=True)
        raise


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest='command', required=True)
    for name in ('split', 'join', 'check'):
        command = commands.add_parser(name)
        command.add_argument('save')
        if name != 'check':
            command.add_argument('new_folder')
    commands.choices['split'].add_argument('--previous')
    commands.choices['join'].add_argument('--limit', type=lambda text: int(text, 0))
    options = parser.parse_args()

    save = Save(options.save)
    if options.command == 'check':
        read_extra(options.save)
        found = problems(save)
        if found:
            raise SaveError('not safe for the unmodded game:\n  ' + '\n  '.join(found))
        for place in suspicious(save):
            print(f'note: {place} may name a character from a mod')
        print('safe for the unmodded game, as far as its fields are understood')
        return
    if options.command == 'split':
        if (Path(options.save) / EX_NAME).exists():
            raise SaveError(f'{options.save} already has an {EX_NAME}: it is split. Join it first')
        previous, previous_extra = None, None
        if options.previous:
            previous, previous_extra = Save(options.previous), read_extra(options.previous)
        extra = split(save, previous, previous_extra)
        if problems(save):
            raise SaveError('the result would not be safe:\n  ' + '\n  '.join(problems(save)))
    else:
        extra = read_extra(options.save)
        limit = options.limit or (extra.limit if extra else RAISED_LIMIT)
        if not RETAIL_LIMIT <= limit <= 0xFFF:
            raise SaveError(f'the limit has to be between {RETAIL_LIMIT:#x} and 0xfff')
        used = join(save, extra, limit)
    files = {name: file.bytes() for name, file in save.files.items()}
    if options.command == 'split' and extra:
        files[EX_NAME] = extra.bytes()
    write_folder(options.new_folder, files)
    if options.command == 'split':
        print(f'{options.new_folder}: four unmodded files, ' + (f'{EX_NAME} with {len(extra.records)} values' if extra else f'no {EX_NAME} needed'))
    else:
        print(f'{options.new_folder}: room for {len(save.entries)} characters, {EX_NAME} {"used" if used else "not used"}')


if __name__ == '__main__':
    try:
        main()
    except (SaveError, OSError) as error:
        sys.exit(f'error: {error}')
