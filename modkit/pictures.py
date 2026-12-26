"""The game's picture files (jIMG, .jtex): their size, and making one that is too large as small as the game's own.

A console has no memory for a mod's larger picture (the port has). Used by the script that puts the mods' files into DOF_patch.cpk for a
3DS. The format and the ETC1 encoder are those of loader/pictures.rs and loader/character_preview.rs; needs Pillow.

A jIMG: 0x80 bytes of header (size of the whole file at +4, width u16 +8, height +10, format +12), then the pixels in tiles of 8x8, row by
row from the top. In a tile the pixels (RGBA4) or the blocks of 4x4 (ETC1) go in a Z.
"""
import struct

from PIL import Image

HEADER = 0x80
# in the header: three numbers of the picture's own. The game doesn't switch textures between two drawings with the same ones
# (loader/pictures.rs, OWN_NUMBERS)
OWN_NUMBERS = slice(0x20, 0x2C)
# the formats the game's files have (Notes on jIMG: 5 the faces, 8 and 11 models and pictures) and their bits a dot
RGBA4, ETC1, ETC1A4 = 5, 8, 11
BITS = {RGBA4: 16, ETC1: 4, ETC1A4: 8}
# how much lighter or darker than its half's colour a dot can be, from the ETC1 standard
STEPS = ((2, 8), (5, 17), (9, 29), (13, 42), (18, 60), (24, 80), (33, 106), (47, 183))


def is_picture(path, data):
    return data[:4] == b'jIMG' or path.lower().endswith('.jtex')


def shape(data):
    """(width, height, format) of a picture file, None when it isn't a jIMG"""
    if data[:4] != b'jIMG' or len(data) < HEADER:
        return None
    width, height = struct.unpack_from('<HH', data, 8)
    return width, height, data[12]


def known(data):
    """can it be read and written? A format of the list, whole tiles, and no more behind the dots"""
    found = shape(data)
    if not found:
        return False
    width, height, kind = found
    return (kind in BITS and width > 0 and height > 0 and width % 8 == 0 and height % 8 == 0
            and len(data) == HEADER + width * height * BITS[kind] // 8)


def larger(data, default):
    """has `data` more dots across or down than `default`? Of one that isn't a jIMG: more bytes"""
    own, theirs = shape(data), shape(default)
    if own and theirs:
        return own[0] > theirs[0] or own[1] > theirs[1]
    return len(data) > len(default)


def morton(index):
    """place in a tile of 8x8"""
    return index & 1 | index >> 1 & 2 | index >> 2 & 4, index >> 1 & 1 | index >> 2 & 2 | index >> 3 & 4


def blocks(width, height):
    """the top left corners of the 4x4 blocks in the file's order"""
    for top in range(0, height, 8):
        for left in range(0, width, 8):
            for y, x in ((0, 0), (0, 4), (4, 0), (4, 4)):
                yield left + x, top + y


def decode(data):
    """a picture file as an RGBA image"""
    if not known(data):
        raise ValueError('a picture of unknown format')
    width, height, kind = shape(data)
    out = bytearray(width * height * 4)

    def put(x, y, colour):
        at = (y * width + x) * 4
        out[at:at + 4] = bytes(colour)

    at = HEADER
    if kind == RGBA4:
        for top in range(0, height, 8):
            for left in range(0, width, 8):
                for index in range(64):
                    value = struct.unpack_from('<H', data, at)[0]
                    x, y = morton(index)
                    put(left + x, top + y, [(value >> shift & 15) * 17 for shift in (12, 8, 4, 0)])
                    at += 2
    else:
        for left, top in blocks(width, height):
            alpha = (1 << 64) - 1
            if kind == ETC1A4:
                alpha, at = struct.unpack_from('<Q', data, at)[0], at + 8
            bits, at = struct.unpack_from('<Q', data, at)[0], at + 8
            colours = block_colours(bits)
            for index in range(16):
                x, y = divmod(index, 4)
                half = (y >= 2) if bits >> 32 & 1 else (x >= 2)
                step = STEPS[bits >> (34 if half else 37) & 7][bits >> index & 1]
                if bits >> (16 + index) & 1:
                    step = -step
                put(left + x, top + y, [*(min(255, max(0, part + step)) for part in colours[half]), (alpha >> index * 4 & 15) * 17])
    return Image.frombytes('RGBA', (width, height), bytes(out))


def block_colours(bits):
    """the colours of a block's two halves"""
    first, second = [0] * 3, [0] * 3
    for channel in range(3):
        shift = channel * 8
        if bits >> 33 & 1:
            base, step = bits >> (59 - shift) & 31, bits >> (56 - shift) & 7
            other = (base + (step - 8 if step > 3 else step)) & 31
            first[channel], second[channel] = base << 3 | base >> 2, other << 3 | other >> 2
        else:
            first[channel], second[channel] = (bits >> (60 - shift) & 15) * 17, (bits >> (56 - shift) & 15) * 17
    return first, second


def half_block(dots, pixels, colour):
    """one half of a block w/ a colour: how far off it is, the row of STEPS, the dots' bits"""
    best = None
    for table, (small, big) in enumerate(STEPS):
        choices = ((small, 0), (big, 1), (-small, 1 << 16), (-big, 1 << 16 | 1))
        shades = [([min(255, max(0, part + step)) for part in colour], bit) for step, bit in choices]
        error, bits = 0, 0
        for index in pixels:
            r, g, b, a = dots[index]
            off, bit = min(((s[0] - r) ** 2 + (s[1] - g) ** 2 + (s[2] - b) ** 2, bit) for s, bit in shades)
            error += off * a
            bits |= bit << index
        if best is None or error < best[0]:
            best = error, table, bits
    return best


def etc1(dots):
    """16 dots (r, g, b, a), down the columns, as a block's 64 bits; colours count as much as they can be seen"""
    best = None
    for flip in (0, 1):
        # the halves are left and right, flipped: top and bottom
        halves = [[i for i in range(16) if ((i % 4 if flip else i // 4) >= 2) == second] for second in (False, True)]
        average = []
        for pixels in halves:
            seen = sum(dots[i][3] for i in pixels) or 1
            average.append([sum(dots[i][c] * dots[i][3] for i in pixels) / seen for c in range(3)])
        # each colour w/ 4 bits a channel, or the first w/ 5 and the second as the difference from it
        coarse = [[int(part / 17 + .5) for part in colour] for colour in average]
        fine = [[int(part * 31 / 255 + .5) for part in colour] for colour in average]
        near = all(-4 <= fine[1][c] - fine[0][c] < 4 for c in range(3))
        for difference in (False, True) if near else (False,):
            bits = flip << 32 | difference << 33
            for c in range(3):
                byte = fine[0][c] << 3 | (fine[1][c] - fine[0][c]) & 7 if difference else coarse[0][c] << 4 | coarse[1][c]
                bits |= byte << (56 - 8 * c)
            error = 0
            for which in (0, 1):
                colour = [part << 3 | part >> 2 for part in fine[which]] if difference else [part * 17 for part in coarse[which]]
                off, table, own = half_block(dots, halves[which], colour)
                error += off
                bits |= own | table << (34 if which else 37)
            if best is None or error < best[0]:
                best = error, bits
    return best[1]


def encode(image, kind):
    """an RGBA image whose sides are multiples of 8 as the dots of a picture file"""
    width, height = image.size
    load = image.load()
    data = bytearray()
    if kind == RGBA4:
        for top in range(0, height, 8):
            for left in range(0, width, 8):
                for index in range(64):
                    x, y = morton(index)
                    r, g, b, a = ((part + 8) // 17 for part in load[left + x, top + y])
                    data += struct.pack('<H', r << 12 | g << 8 | b << 4 | a)
        return bytes(data)
    for left, top in blocks(width, height):
        # ETC1 goes down the columns
        dots = [load[left + index // 4, top + index % 4] for index in range(16)]
        if kind == ETC1A4:
            data += struct.pack('<Q', sum(((dot[3] + 8) // 17) << 4 * index for index, dot in enumerate(dots)))
        else:
            dots = [(*dot[:3], 255) for dot in dots]
        data += struct.pack('<Q', etc1(dots))
    return bytes(data)


def fit(data, default):
    """`data` in the size and format of the picture file `default`, w/ that one's header and its own numbers"""
    if not (known(data) and known(default)):
        raise ValueError('a picture of unknown format')
    width, height, kind = shape(default)
    # premultiplied alpha: what can't be seen gives no colour to its neighbours
    small = decode(data).convert('RGBa').resize((width, height), Image.LANCZOS).convert('RGBA')
    header = bytearray(default[:HEADER])
    header[OWN_NUMBERS] = data[OWN_NUMBERS]
    return bytes(header) + encode(small, kind)
