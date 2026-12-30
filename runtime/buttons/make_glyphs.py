"""Makes glyphs.png and glyphs.txt, the button pictures that loader/buttons.rs puts in the place of the game's.

    python make_glyphs.py <the folder "Input Prompts" by Kenney was unpacked in>

From kenney.nl/assets/input-prompts (1.5A, CC0): the Xbox and keyboard ones. The copy used has no PlayStation ones, those are drawn here.
A cell is SIZE wide. Red: the sign on the button, green: the button, blue: the button with an outline.
"""
import sys
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageFont

SIZE = 128
COLUMNS = 12
OUTLINE = 7      # pixels around the button
LARGE = 4        # drawn this much larger, then made smaller

XBOX = {"south": "button_a", "east": "button_b", "west": "button_x", "north": "button_y", "l1": "lb", "r1": "rb", "l2": "lt", "r2": "rt",
        "start": "button_menu", "select": "button_view", "l3": "ls", "r3": "rs", "stick": "stick_l", "dpad": "dpad", "up": "dpad_up", "down": "dpad_down",
        "left": "dpad_left", "right": "dpad_right"}
SAME = ("stick", "dpad", "up", "down", "left", "right")   # look the same on a PlayStation's
KEYS = [*"abcdefghijklmnopqrstuvwxyz0123456789", *(f"f{number}" for number in range(1, 13)), "alt", "apostrophe", "arrow_down", "arrow_left",
        "arrow_right", "arrow_up", "backspace", "bracket_close", "bracket_open", "capslock", "comma", "ctrl", "delete", "end", "enter", "equals",
        "escape", "home", "insert", "minus", "numpad_enter", "numpad_plus", "page_down", "page_up", "period", "semicolon", "shift",
        "slash_back", "slash_forward", "space", "tab", "tilde", "asterisk", "any"]


def cell(shape, sign=None):
    """shape: the button, with holes where the sign is unless that is given"""
    outside = Image.new("L", (shape.width + 2, shape.height + 2))       # room around it, so the outside is one piece
    outside.paste(shape, (1, 1))
    outside = outside.point(lambda value: 255 if value > 127 else 0)
    ImageDraw.floodfill(outside, (0, 0), 128)
    inside = outside.crop((1, 1, shape.width + 1, shape.height + 1)).point(lambda value: 0 if value == 128 else 255)
    body = ImageChops.lighter(inside.filter(ImageFilter.MinFilter(3)), shape)
    sign = sign or ImageChops.subtract(body, shape)
    box = body.getbbox()
    scale = (SIZE - 2 * OUTLINE) / max(box[2] - box[0], box[3] - box[1])
    size = (max(1, round((box[2] - box[0]) * scale)), max(1, round((box[3] - box[1]) * scale)))
    at = ((SIZE - size[0]) // 2, (SIZE - size[1]) // 2)
    layers = []
    for layer in (sign, body):
        placed = Image.new("L", (SIZE, SIZE))
        placed.paste(layer.crop(box).resize(size, Image.LANCZOS), at)
        layers.append(placed)
    around = layers[1].filter(ImageFilter.MaxFilter(2 * OUTLINE - 3)).filter(ImageFilter.GaussianBlur(1.5))
    return Image.merge("RGB", (*layers, ImageChops.lighter(around, layers[1])))


def kenney(folder, name):
    return Image.open(folder / f"{name}.png").convert("RGBA").getchannel("A")


def drawn(draw_body, draw_sign):
    layers = []
    for draw in (draw_body, draw_sign):
        layer = Image.new("L", (SIZE * LARGE, SIZE * LARGE))
        draw(ImageDraw.Draw(layer))
        layers.append(layer.resize((SIZE, SIZE), Image.LANCZOS))
    return cell(*layers)


def playstation(font):
    side, middle = SIZE * LARGE, SIZE * LARGE // 2
    thick = side // 13
    reach = side * .19

    def circle(draw):
        draw.ellipse((side * .08, side * .08, side * .92, side * .92), fill=255)

    def shoulder(draw):
        draw.rounded_rectangle((side * .08, side * .22, side * .92, side * .78), side * .16, fill=255)

    def cross(draw):
        for down in (-1, 1):
            draw.line((middle - reach, middle - down * reach, middle + reach, middle + down * reach), fill=255, width=thick)

    def triangle(draw):
        corners = [(middle, middle - side * .27), (middle + side * .25, middle + side * .16), (middle - side * .25, middle + side * .16)]
        draw.line([*corners, corners[0], corners[1]], fill=255, width=thick, joint="curve")

    def ring(draw):
        draw.ellipse((side * .27, side * .27, side * .73, side * .73), outline=255, width=thick)

    def square(draw):
        draw.rectangle((side * .3, side * .3, side * .7, side * .7), outline=255, width=thick)

    def options(draw):
        for row in (-1, 0, 1):
            y = middle + row * side * .13
            draw.rounded_rectangle((side * .3, y - thick * .4, side * .7, y + thick * .4), thick * .4, fill=255)

    def create(draw):
        for turn in (-1, 0, 1):
            draw.line((middle + turn * side * .13, middle + side * .12, middle + turn * side * .2, middle - side * (.18 - abs(turn) * .04)),
                      fill=255, width=int(thick * .8))

    def words(text):
        letters = ImageFont.truetype(str(font), int(side * .4))
        letters.set_variation_by_axes([800])
        return lambda draw: draw.text((middle, middle), text, font=letters, fill=255, anchor="mm")

    signs = {"south": cross, "north": triangle, "east": ring, "west": square, "start": options, "select": create}
    return {name: drawn(circle, sign) for name, sign in signs.items()} | {
        name: drawn(shoulder, words(name.upper())) for name in ("l1", "r1", "l2", "r2", "l3", "r3")}


def main():
    if len(sys.argv) != 2 or not (Path(sys.argv[1]) / "Xbox Series" / "Double").is_dir():
        sys.exit(__doc__)
    source, here = Path(sys.argv[1]), Path(__file__).resolve().parent
    xbox = {name: cell(kenney(source / "Xbox Series" / "Double", f"xbox_{file}")) for name, file in XBOX.items()}
    station = playstation(here.parent / "fonts" / "Murecho-wght.ttf") | {name: xbox[name] for name in SAME}
    cells = {f"xbox_{name}": picture for name, picture in xbox.items()} | {f"ps_{name}": picture for name, picture in station.items()}
    cells |= {f"key_{name}": cell(kenney(source / "Keyboard & Mouse" / "Double", f"keyboard_{name}")) for name in KEYS}
    sheet = Image.new("RGB", (COLUMNS * SIZE, -(-len(cells) // COLUMNS) * SIZE))
    for at, picture in enumerate(cells.values()):
        sheet.paste(picture, (at % COLUMNS * SIZE, at // COLUMNS * SIZE))
    sheet.save(here / "glyphs.png", optimize=True)
    (here / "glyphs.txt").write_text("\n".join(cells) + "\n", encoding="utf-8", newline="\n")
    print(f"{len(cells)} pictures, {(here / 'glyphs.png').stat().st_size // 1024} KB")


if __name__ == "__main__":
    main()
