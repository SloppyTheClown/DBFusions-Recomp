"""The letters of our questions and notes (popup_style.h), from the font Murecho the port has anyway (runtime/fonts):

    python make_font.py

popup_letters.ttf   the PC's: Latin letters in one weight, a variable font would be drawn in its thinnest
popup_letters.h     the 3DS's: the same letters as pictures of POPUP_TEXT_SIZE dots, 4 bits a dot (0 nothing, 15 all of it)
Needs fonttools and Pillow. Both files are kept in the repository, so only a change of size or font needs this."""
import io
import re
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont
from PIL import Image, ImageDraw, ImageFont

HERE = Path(__file__).resolve().parent
WEIGHT = 450  # between Regular and Medium: as thick as the game's letters beside it
SIZE = int(re.search(r"POPUP_TEXT_SIZE (\d+)", (HERE / "popup_style.h").read_text())[1])
FIRST, LAST = 32, 126


def main():
    font = instantiateVariableFont(TTFont(HERE.parent / "fonts/Murecho-wght.ttf"), {"wght": WEIGHT})
    options = subset.Options(layout_features=["kern"], name_IDs=["*"], notdef_outline=True)
    cut = subset.Subsetter(options)
    cut.populate(unicodes=[*range(32, 127), *range(0xA0, 0x180), 0x2013, 0x2014, 0x2018, 0x2019, 0x201C, 0x201D, 0x2026, 0x00BB])
    cut.subset(font)
    buffer = io.BytesIO()
    font.save(buffer)
    (HERE / "popup_letters.ttf").write_bytes(buffer.getvalue())

    drawn = ImageFont.truetype(io.BytesIO(buffer.getvalue()), SIZE)
    ascent, descent = drawn.getmetrics()
    boxes = [drawn.getbbox(chr(code)) for code in range(FIRST, LAST + 1)]
    top = min(box[1] for box in boxes if box[3] > box[1])
    height = max(box[3] for box in boxes) - top
    places, dots = [], []
    for code in range(FIRST, LAST + 1):
        step = max(1, round(drawn.getlength(chr(code))))
        width = max(step, drawn.getbbox(chr(code))[2])
        image = Image.new("L", (width, height))
        ImageDraw.Draw(image).text((0, -top), chr(code), font=drawn, fill=255)
        places.append((len(dots), width, step))
        # column by column from the bottom up, as the 3DS keeps its pictures
        dots += [image.getpixel((x, y)) >> 4 for x in range(width) for y in reversed(range(height))]
    dots += [0] * (len(dots) % 2)
    packed = [dots[i] | dots[i + 1] << 4 for i in range(0, len(dots), 2)]
    lines = [", ".join(map(str, packed[i:i + 32])) + "," for i in range(0, len(packed), 32)]
    (HERE / "popup_letters.h").write_text(
        "/* made by runtime/popup/make_font.py from the font Murecho (SIL Open Font License 1.1). Dots of 4 bits, the low half of a byte first,\n"
        " * column by column from the left, each from the bottom up */\n"
        f"enum {{ LETTERS_FIRST = {FIRST}, LETTERS_LAST = {LAST}, LETTERS_HEIGHT = {height} }};\n"
        "static const struct { unsigned short first; unsigned char width, step; } letters[] = {\n"
        + "\n".join("    " + " ".join(f"{{{a}, {b}, {c}}}," for a, b, c in places[i:i + 8]) for i in range(0, len(places), 8))
        + "\n};\nstatic const unsigned char letter_dots[] = {\n    " + "\n    ".join(lines) + "\n};\n", newline="\n")
    print(f"{len(buffer.getvalue())} bytes of font, letters {height} high, {len(packed)} bytes of dots, ascent {ascent} descent {descent}")


if __name__ == "__main__":
    main()
