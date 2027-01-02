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

--versions <file>  the moves of mods that are learned into slots, as the tables of this start number them: one line each,
                   "<id in hex> <number> <position> <first: 0 or 1>" (the port has it in savedata_work)

Never changes the folders it reads, and never writes into a folder that has files. Handles characters, their seen
marks, teams, created characters, the partner, stored moves and moves of mods in slots. Every other field is copied as it is, with a note if it seems to name a character from a mod.
"""
import argparse
import collections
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
# character: the stored special moves, a bit for each one ever owned, then their count (u32) and the positions (u16) of their
# versions in ex_skill_equip_param, not their save ids (0x590664 writes them, 0x59175C reads them)
MOVES = 0x792C770E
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

# The three slots of a character: u16 save ids of versions, NO_MOVE = none. In an owned entry from +4, in a created character's
# record in two places (0x42CECC reads +0xA4 and +0x104).
SLOTS, SLOTS_AT, CREATED_SLOTS, NO_MOVE = 3, 4, (0xA4, 0x104), 0xFFFF
RETAIL_EQUIPS, HIGHEST_RETAIL_NUMBER = 3658, 3659    # rows of the game's table (v2.2.0) and their highest save id
CREATED_PLACES = 0xC000     # a created character's slot has the place record * 6 + set * 3 + slot from here on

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
UNIT_LEARNED = 8            # a move of a mod in a slot: at its place (number * 3 + slot), real = the version's id (u32)
UNIT_STORED = 9             # moves of mods in the storage, real = their versions' ids (u32), in order
UNIT_GIFTS = 10             # the versions the storage was given as a gift already (u32 ids)
LEARNED_UNITS = (UNIT_LEARNED, UNIT_STORED, UNIT_GIFTS)
UNITS = {UNIT_ADDED: 'character', UNIT_TEAM: 'team', UNIT_CREATED: 'created character', UNIT_PARTNER: 'partner',
         UNIT_SEEN: 'seen marks', UNIT_FUSED: 'fusion marks', UNIT_MOVES: 'stored moves', UNIT_LEARNED: 'learned move',
         UNIT_STORED: 'stored moves of mods', UNIT_GIFTS: 'gifts'}

# One version of a move that mods' characters learn into a slot (loader/moves.rs). Only the id is the same in every install and at
# every start: number (what a slot holds) and position (what the storage holds) are given anew and never leave the working copy.
# first: the one the storage gets as a gift.
Version = collections.namedtuple('Version', 'id number position first')


def parse_versions(text):
    """Lines "<id in hex> <number> <position> <first: 0 or 1>"; lines that are no version are left out."""
    versions = []
    for line in text.splitlines():
        words = line.split()
        try:
            identity, number, position, first = words
            versions.append(Version(int(identity, 16), int(number), int(position), first == '1'))
        except ValueError:
            pass
    return versions


def ids_of(data):
    return [value for value, in struct.iter_unpack('<I', data[:len(data) // 4 * 4])]


def id_bytes(ids):
    return struct.pack(f'<{len(ids)}I', *ids)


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

    def places(self):
        """The places of all slots, see UNIT_LEARNED."""
        yield from range(len(self.entries) * SLOTS)
        yield from range(CREATED_PLACES, CREATED_PLACES + CREATED_COUNT * len(CREATED_SLOTS) * SLOTS)

    def can_hold(self, place):
        """Is there somebody at this place who can hold a move? (An entry of nobody is blank or zeros.)"""
        if place >= CREATED_PLACES:
            return place - CREATED_PLACES < CREATED_COUNT * len(CREATED_SLOTS) * SLOTS
        number = place // SLOTS
        return number < len(self.entries) and self.entries[number] != BLANK and any(self.entries[number])

    def slot(self, place):
        if place >= CREATED_PLACES:
            return struct.unpack_from('<H', self.character.block(CREATED), created_slot(place))[0]
        return struct.unpack_from('<H', self.entries[place // SLOTS], SLOTS_AT + place % SLOTS * 2)[0]

    def set_slot(self, place, number):
        """An owned entry reaches its file with store_entries()."""
        if place >= CREATED_PLACES:
            block = bytearray(self.character.block(CREATED))
            struct.pack_into('<H', block, created_slot(place), number)
            self.character.set_block(CREATED, bytes(block))
            return
        entry = bytearray(self.entries[place // SLOTS])
        struct.pack_into('<H', entry, SLOTS_AT + place % SLOTS * 2, number)
        self.entries[place // SLOTS] = bytes(entry)

    def stored(self):
        """The positions in the storage, those behind the 30th too."""
        block = self.character.block(MOVES)
        count = min(struct.unpack_from('<I', block, MOVES_COUNT_AT)[0], (len(block) - MOVES_AT) // 2)
        return list(struct.unpack_from(f'<{count}H', block, MOVES_AT))

    def set_stored(self, positions):
        """These positions in place of all of them; zeros where the list gets shorter, what is further behind stays."""
        old = len(self.stored())
        block = bytearray(self.character.block(MOVES))
        struct.pack_into('<I', block, MOVES_COUNT_AT, len(positions))
        length = max(len(positions), old)
        struct.pack_into(f'<{length}H', block, MOVES_AT, *positions, *[0] * (length - len(positions)))
        self.character.set_block(MOVES, bytes(block))

    def take_learned(self, versions, say):
        """Takes the moves of mods out of the slots and the storage: ([record of each slot], [ids of the stored ones]). A number
        or position above the game's that no version has stays: nothing is emptied that ex.jprm can't remember."""
        numbers, positions = {v.number: v for v in versions}, {v.position: v for v in versions}
        records, stored, left = [], [], []
        for place in self.places():
            number = self.slot(place)
            if number in numbers:
                self.set_slot(place, NO_MOVE)
                records.append((UNIT_LEARNED, place, b'', id_bytes([numbers[number].id])))
            elif HIGHEST_RETAIL_NUMBER < number != NO_MOVE:
                say(f'error: a slot holds move number {number}, which no mod has; it stays, the unmodded game may not know it')
        for position in self.stored():
            if position in positions:
                stored.append(positions[position].id)
                continue
            if position >= RETAIL_EQUIPS:
                say(f'error: the storage holds move {position}, which no mod has; it stays, the unmodded game may not know it')
            left.append(position)
        if stored:
            self.set_stored(left)
        return records, stored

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


def created_slot(place):
    """Where the slot at a created character's place is in that field."""
    record, rest = divmod(place - CREATED_PLACES, len(CREATED_SLOTS) * SLOTS)
    return record * CREATED_SIZE + CREATED_SLOTS[rest // SLOTS] + rest % SLOTS * 2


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


def split(save, previous=None, previous_extra=None, say=print, versions=(), kept=()):
    """Turn `save` into what the unmodded game may see; returns the Extra with the rest, or None.
    versions: the moves of mods that go into slots; kept: the records join left out of the files that are split here."""
    limit, real_orders, records = len(save.entries), save.orders(), []
    playtime = save.playtime
    lost = set()
    if previous:
        reason = other_save(previous.playtime, {n: o for n, o in previous.orders().items() if n < FIRST_FILLER}, save)
        if reason:
            raise SaveError(f'--previous is another save: {reason}')
        lost = set(previous.orders()) - set(real_orders)

    # first, so that neither the records of added characters nor those of created ones hold a move of a mod
    learned, stored = save.take_learned(versions, say)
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
    records += learned + [record for record in kept if record[0] == UNIT_LEARNED]
    stored += [value for record in kept if record[0] == UNIT_STORED for value in ids_of(record[3])]
    if stored:
        records.append((UNIT_STORED, 0, b'', id_bytes(stored)))
    records += [record for record in kept if record[0] == UNIT_GIFTS]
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


def join(save, extra, limit, say=print, versions=(), kept=None):
    """Lay ex.jprm over the four files, in the layout for `limit` characters. Moves of mods go back with the numbers and positions of
    `versions`, and the storage gets the gifts it hasn't had; what is left is added to the list `kept`."""
    if any(is_added(n, entry) for n, entry in enumerate(save.entries)) or len(save.entries) != RETAIL_LIMIT:
        raise SaveError('this save is not split: its character.jprm holds characters from mods or has another size')
    there = extra is not None
    if extra:
        reason = other_save(extra.playtime, {n: retail for n, retail, _ in extra.orders}, save)
        if reason:
            say(f'note: {EX_NAME} belongs to another save ({reason}); not used')
            extra = None
    gifts = not there or extra is not None          # a gift would put a new ex.jprm in the place of the one that is left out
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
            elif kind in LEARNED_UNITS:
                pass                    # give_back does these, after everything else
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
    left = give_back(save, extra, versions, gifts, limit, say)
    if kept is not None:
        kept += left
    save.store_entries()
    save.store_seen()
    return extra


def give_back(save, extra, versions, gifts, limit, say):
    """The moves of mods: into their slots, or into the storage when the player filled the slot meanwhile; then the gifts."""
    room = RETAIL_MOVES if limit == RETAIL_LIMIT else RAISED_MOVES
    by_id = {v.id: v for v in versions}
    before = save.stored()
    stored, kept, waiting, given = list(before), [], [], []
    for record in extra.records if extra else []:
        kind, place, _, real = record
        if kind not in LEARNED_UNITS:
            continue
        if len(real) % 4 or kind == UNIT_LEARNED and len(real) != 4:
            raise SaveError(f'{EX_NAME}: the moves of mods are not valid')
        if kind == UNIT_GIFTS:
            given += ids_of(real)
        elif kind == UNIT_STORED:
            for value in ids_of(real):
                if value in by_id and len(stored) < room:
                    stored.append(by_id[value].position)
                else:
                    waiting.append(value)
        else:
            version = by_id.get(ids_of(real)[0])
            if version and save.can_hold(place) and save.slot(place) == NO_MOVE:
                save.set_slot(place, version.number)
            elif version and save.can_hold(place) and len(stored) < room:
                stored.append(version.position)
            else:
                kept.append(record)
    for version in versions:
        if version.first and gifts and version.id not in given and len(stored) < room:
            stored.append(version.position)
            given.append(version.id)
            say(f'note: the Special Move Storage gets the move of a mod ({version.id:08X}) as a gift')
    if stored != before:
        save.set_stored(stored)
    for kind, ids in ((UNIT_STORED, waiting), (UNIT_GIFTS, given)):
        if ids:
            kept.append((kind, 0, b'', id_bytes(ids)))
    return kept


def left_out(previous, extra, limit, versions):
    """What join would leave out of `previous` (a Save that is changed by this), for a split of what was joined from it."""
    kept = []
    if versions or extra and any(record[0] in LEARNED_UNITS for record in extra.records):
        join(previous, extra, limit, say=lambda text: None, versions=versions, kept=kept)
    return kept


def problems(save, versions=()):
    """Why the unmodded game must not get this save."""
    found = [f'{name} has {len(file.bytes())} bytes instead of {RETAIL_SIZES[name]}'
             for name, file in save.files.items() if len(file.bytes()) != RETAIL_SIZES[name]]
    found += [f'character {n} is not in the unmodded game' for n, entry in enumerate(save.entries) if is_added(n, entry)]
    found += [f"character {n} has marks of mods' fusions" for n, _ in fusion_marks(save)]
    found += [f'{UNITS[kind]} {position + 1} uses a character from a mod'
              for kind, position in all_units() if uses_mod(kind, save.unit(kind, position))]
    if any(map(mod_marks, save.seen[:SEEN_CHARACTERS])):
        found.append('characters from mods are marked as seen')
    numbers, positions = {v.number for v in versions}, {v.position for v in versions}
    if any(save.slot(place) in numbers for place in save.places()):
        found.append('a slot holds a move from a mod')
    if positions.intersection(save.stored()):
        found.append('the Special Move Storage holds a move from a mod')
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
    for command in commands.choices.values():
        command.add_argument('--versions')
    commands.choices['split'].add_argument('--previous')
    commands.choices['join'].add_argument('--limit', type=lambda text: int(text, 0))
    options = parser.parse_args()

    versions = parse_versions(Path(options.versions).read_text('utf-8')) if options.versions else []
    save = Save(options.save)
    if options.command == 'check':
        read_extra(options.save)
        found = problems(save, versions)
        if found:
            raise SaveError('not safe for the unmodded game:\n  ' + '\n  '.join(found))
        for place in suspicious(save):
            print(f'note: {place} may name a character from a mod')
        print('safe for the unmodded game, as far as its fields are understood')
        return
    if options.command == 'split':
        if (Path(options.save) / EX_NAME).exists():
            raise SaveError(f'{options.save} already has an {EX_NAME}: it is split. Join it first')
        previous, previous_extra, kept = None, None, []
        if options.previous:
            previous, previous_extra = Save(options.previous), read_extra(options.previous)
            kept = left_out(Save(options.previous), previous_extra, len(save.entries), versions)
        extra = split(save, previous, previous_extra, versions=versions, kept=kept)
        if problems(save, versions):
            raise SaveError('the result would not be safe:\n  ' + '\n  '.join(problems(save, versions)))
    else:
        extra = read_extra(options.save)
        limit = options.limit or (extra.limit if extra else RAISED_LIMIT)
        if not RETAIL_LIMIT <= limit <= 0xFFF:
            raise SaveError(f'the limit has to be between {RETAIL_LIMIT:#x} and 0xfff')
        used = join(save, extra, limit, versions=versions)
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
