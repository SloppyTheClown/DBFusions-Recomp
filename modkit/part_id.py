"""Part ids <-> model names, as Dragon Ball Fusions v2.2.0 packs them.

    python part_id.py 188001E8 body_23_l0_f_a_0 hair_406a ...

An id is one u32 with these fields. The game builds the name in 58A90C and compares two ids in 58AD00:

    bits  0-3   kind (KINDS)
    bits  4-12  file number, 0x1FF = any
    bits 13-20  variant 0-254, written a0..z4 (hair and face: only the letter, variant / 10), 0xFF = any
    bits 21-22  m, f, "mask", 3 = any
    bits 23-26  a..i, "mask", 15 = any
    bits 27-30  0..9, a.. (digit table at 6FC660), 15 = any
    bit  31     never compared

"Any" matches every value, so a new id must not use those values: it would be found instead of other rows.
"""
import sys

KINDS = ['', 'body', 'leg', 'head', 'hair', 'face', 'exfp', 'item',
         'vbody', 'vleg', 'vhead', 'vhair', 'vface', 'vexfp', 'vitem']      # table at 6FC1DC
SHORT = ('hair', 'face', 'vhair', 'vface')      # names with only a number and a letter
SEXES = ['m', 'f', 'mask']                      # table at 6FC624
LETTERS = list('abcdefghi') + ['mask']          # table at 6FC634
# bits, position, value that matches everything
NUMBER, VARIANT, SEX, LETTER, DIGIT = (0x1FF, 4), (0xFF, 13), (3, 21), (15, 23), (15, 27)


def field(part, place):
    mask, shift = place
    return part >> shift & mask


def valid(part):
    return part not in (0, 0xFFFFFFFF)          # 58A70C


def wildcard(part):
    """True if a field holds the "any" value."""
    return part & 15 == 15 or any(field(part, place) == place[0] for place in (NUMBER, VARIANT, SEX, LETTER, DIGIT))


def same(first, second):
    """The game's comparison (58AD00)."""
    if not valid(first) or not valid(second):
        return False
    return all(field(first, place) == field(second, place) or place[0] in (field(first, place), field(second, place))
               for place in ((15, 0), NUMBER, VARIANT, SEX, LETTER, DIGIT))


def name(part):
    """The model name of an id; '' for an empty id."""
    if not valid(part):
        return ''
    if part & 15 == 15 or wildcard(part):
        raise ValueError('%08X has a field that matches everything' % part)
    kind, variant = KINDS[part & 15], field(part, VARIANT)
    if kind in SHORT:
        return '%s_%03d%c' % (kind, field(part, NUMBER), ord('a') + variant // 10)
    return '%s_%02d_%c%d_%s_%s_%d' % (kind, field(part, NUMBER), ord('a') + variant // 10, variant % 10,
                                     SEXES[field(part, SEX)], LETTERS[field(part, LETTER)], field(part, DIGIT))


def number(text):
    """The id of a model name."""
    words = text.split('_')
    if words[0] not in KINDS[1:]:
        raise ValueError('%s: unknown kind' % text)
    kind = KINDS.index(words[0])
    if words[0] in SHORT:
        if len(words) != 2 or not words[1][:-1].isdigit() or not 'a' <= words[1][-1] <= 'y':
            raise ValueError('%s: expected a name like hair_406a' % text)
        fields = int(words[1][:-1]), (ord(words[1][-1]) - ord('a')) * 10, 0, 0, 0
    else:
        if len(words) != 6:
            raise ValueError('%s: expected a name like body_23_l0_f_a_0' % text)
        fields = (int(words[1]), (ord(words[2][0]) - ord('a')) * 10 + int(words[2][1]), SEXES.index(words[3]),
                  LETTERS.index(words[4]), int(words[5]))
    part = kind
    for value, (mask, shift) in zip(fields, (NUMBER, VARIANT, SEX, LETTER, DIGIT)):
        if not 0 <= value < mask:
            raise ValueError('%s: %d does not fit' % (text, value))
        part |= value << shift
    return part


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    for text in sys.argv[1:]:
        try:
            if '_' in text:
                print('%08X  %s' % (number(text), text))
            else:
                print('%08X  %s' % (int(text, 16), name(int(text, 16)) or '(empty)'))
        except (ValueError, IndexError) as error:
            sys.exit('%s: %s' % (text, error))


if __name__ == '__main__':
    main()
