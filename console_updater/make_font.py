"""python make_font.py <font.ttf> <font.h>: draws the letters ' ' to '~' in the updater's two sizes as coverage values."""
import sys

from PIL import Image, ImageDraw, ImageFont

SIZES = (13, 19)            # pixels: SMALL and LARGE in source/app.h
FIRST, LAST = ord(' '), ord('~')


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    out = ['// Made by make_font.py from DejaVu Sans (free licence, licenses/dejavu-LICENSE.txt). Not edited by hand.', '#pragma once',
           f'#define FONT_FIRST {FIRST}', f'#define FONT_COUNT {LAST - FIRST + 1}',
           'typedef struct { u16 offset; u8 width, height; s8 left, top; u8 advance; } Glyph;',
           'typedef struct { const u8 *cover; int line; Glyph glyphs[FONT_COUNT]; } Font;']
    fonts = []
    for number, size in enumerate(SIZES):
        font = ImageFont.truetype(sys.argv[1], size)
        cover, glyphs = bytearray(), []
        for code in range(FIRST, LAST + 1):
            left, top, right, bottom = font.getbbox(chr(code))
            picture = Image.new('L', (max(right - left, 1), max(bottom - top, 1)))
            ImageDraw.Draw(picture).text((-left, -top), chr(code), font=font, fill=255)
            glyphs.append(f'{{{len(cover)},{picture.width},{picture.height},{left},{top},{round(font.getlength(chr(code)))}}}')
            cover += picture.tobytes()
        if len(cover) > 0xFFFF:
            sys.exit('make_font: too large for 16-bit offsets')
        out.append(f'static const u8 cover_{number}[] = {{')
        out += [','.join(map(str, cover[i:i + 40])) + ',' for i in range(0, len(cover), 40)] + ['};']
        fonts.append(f'{{cover_{number}, {sum(font.getmetrics())}, {{{",".join(glyphs)}}}}}')
    out.append('static const Font fonts[] = {' + ',\n'.join(fonts) + '};')
    with open(sys.argv[2], 'w', encoding='ascii', newline='\n') as file:
        file.write('\n'.join(out) + '\n')


main()
