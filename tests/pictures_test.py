"""Checks modkit/pictures.py with made-up pictures: a doubled one comes back close to the original. No game files, a few seconds.

Usage: python tests/pictures_test.py
"""
import struct
import sys
from pathlib import Path

from PIL import Image, ImageDraw

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'modkit'))
import pictures  # noqa: E402

SIZE = (64, 128)    # the character pictures'
failures = []


def verdict(name, good, text=''):
    print(f'{"ok  " if good else "FAIL"} {name}' + ('' if good else f'  {text}'))
    if not good:
        failures.append(name)


def drawing():
    """smooth colours, a round shape and see-through around it, as a figure has"""
    ramp = Image.new('RGBA', SIZE)
    ramp.putdata([(40 + 3 * x, 30 + y, 200 - y, 255) for y in range(SIZE[1]) for x in range(SIZE[0])])
    shape = Image.new('L', SIZE, 0)
    ImageDraw.Draw(shape).ellipse((4, 4, SIZE[0] - 5, SIZE[1] - 5), fill=255)
    ramp.putalpha(shape)
    return ramp


def file_of(image, kind, number):
    data = pictures.encode(image, kind)
    head = bytearray(pictures.HEADER)
    head[:4] = b'jIMG'
    struct.pack_into('<IHHB', head, 4, pictures.HEADER + len(data), *image.size, kind)
    head[pictures.OWN_NUMBERS] = bytes([number]) * 12
    return bytes(head) + data


def off(a, b):
    """mean difference of what is seen, of 255"""
    a, b = a.convert('RGBa').tobytes(), b.convert('RGBa').tobytes()
    return sum(abs(x - y) for x, y in zip(a, b)) / len(a)


def main():
    original = drawing()
    for name, kind in (('ETC1A4', pictures.ETC1A4), ('RGBA4', pictures.RGBA4)):
        default = file_of(original, kind, 1)
        back = off(pictures.decode(default), original)
        verdict(f'{name}: written and read', back < 6, back)
        doubled = file_of(original.resize((SIZE[0] * 2, SIZE[1] * 2), Image.BICUBIC), kind, 2)
        verdict(f'{name}: the doubled one is larger', pictures.larger(doubled, default) and not pictures.larger(default, default))
        small = pictures.fit(doubled, default)
        verdict(f'{name}: size, format and length of the default', pictures.shape(small) == pictures.shape(default) and len(small) == len(default))
        verdict(f'{name}: its own numbers', small[pictures.OWN_NUMBERS] == bytes([2]) * 12 and small[:0x20] == default[:0x20])
        error = off(pictures.decode(small), original)
        verdict(f'{name}: close to the original', error < 8, error)
    plain = file_of(original.convert('RGB').convert('RGBA'), pictures.ETC1, 3)
    error = off(pictures.decode(plain), original.convert('RGB').convert('RGBA'))
    verdict('ETC1: written and read', error < 6, error)
    strange = bytearray(plain)
    strange[12] = 99
    verdict('an unknown format is not taken', not pictures.known(bytes(strange)))
    sys.exit(f'{len(failures)} failed' if failures else 0)


if __name__ == '__main__':
    main()
