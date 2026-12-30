"""Draws the 3DS build's questions and notes on this PC, with its own console/popup.c and console/screen.c, and checks that both answers can be
touched where they are and that nothing is drawn beside the picture.

    python tests/console_popup_test.py [folder for the pictures]

Needs scripts/test_env.sh's zig (ZIG or RECOMP_WORK) for a 32-bit program: the console's code keeps addresses in 32 bits."""
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import port_paths

ZIG = os.environ.get("ZIG") or str(port_paths.WORK / "zig/zig-x86_64-windows-0.17.0/zig.exe")
CONSOLE = Path(__file__).resolve().parents[1] / "console"
MAIN = r'''
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "console.h"
enum { GUARD = 4096, SIZE = BOTTOM_WIDTH * SCREEN_HEIGHT * 4 };
static const struct { uint32_t format; int bytes; } formats[] = {{0x8051, 3}, {0x8058, 4}, {0x8D62, 2}, {0x8057, 2}};
static const char *const texts[] = {"Skip cutscene?", "Everybody to level 100?\nAll who joined", "One\ntwo\nthree\nfour\nfive"};
int main(void) {
    unsigned char *all = malloc(SIZE + 2 * GUARD), *picture = all + GUARD;
    for (int f = 0; f < 4; f++)
        for (int t = 0; t < 4; t++) {
            memset(all, 0x5A, SIZE + 2 * GUARD);
            screen_begin((uint32_t)picture, SCREEN_HEIGHT, formats[f].format, BOTTOM_WIDTH);
            screen_box(0, 0, BOTTOM_WIDTH, SCREEN_HEIGHT, 0x3070C0);
            if (t < 3) popup_question(texts[t], t != 1);
            else popup_note("SELECT: \"goku\" 14 of 1031");
            for (int i = 0; i < GUARD; i++) if (all[i] != 0x5A || picture[BOTTOM_WIDTH * SCREEN_HEIGHT * formats[f].bytes + i] != 0x5A) return 3;
            fwrite(picture, 1, BOTTOM_WIDTH * SCREEN_HEIGHT * formats[f].bytes, stdout);
        }
    for (int t = 0; t < 3; t++) {
        int seen[3] = {0};
        for (int y = 0; y < SCREEN_HEIGHT; y++) for (int x = 0; x < BOTTOM_WIDTH; x++) seen[popup_touched(texts[t], x, y)]++;
        if (seen[POPUP_YES] != seen[POPUP_NO] || seen[POPUP_YES] < 3000) return 4;
    }
    return 0;
}
'''


def main():
    hidden = getattr(subprocess, "CREATE_NO_WINDOW", 0)
    with tempfile.TemporaryDirectory() as folder:
        source, program = Path(folder) / "main.c", Path(folder) / "popup.exe"
        source.write_text("#ifdef _WIN32\n#include <fcntl.h>\n#include <io.h>\n#endif\n" + MAIN.replace("int main(void) {", "int main(void) {\n#ifdef _WIN32\n    _setmode(1, _O_BINARY);\n#endif", 1))
        target = "x86-windows-gnu" if sys.platform == "win32" else "x86-linux-musl"
        subprocess.run([ZIG, "cc", "-target", target, "-O1", "-w", "-I", str(CONSOLE), str(source), str(CONSOLE / "screen.c"),
                        str(CONSOLE / "popup.c"), "-o", str(program)], check=True, creationflags=hidden)
        done = subprocess.run([str(program)], stdout=subprocess.PIPE, creationflags=hidden)
    if done.returncode:
        sys.exit({3: "something was drawn beside the picture", 4: "an answer can't be touched"}.get(done.returncode, f"the program ended with {done.returncode}"))
    data, at, pictures = done.stdout, 0, []
    for size, kind in ((3, "rgb8"), (4, "rgba8"), (2, "rgb565"), (2, "rgb5a1")):
        for number in range(4):
            part = data[at:at + 320 * 240 * size]
            at += len(part)
            if size == 2:
                raw = Image.frombytes("RGB", (240, 320), b"".join(
                    bytes((w >> 11 << 3, (w >> 5 & 63) << 2 if kind == "rgb565" else (w >> 6 & 31) << 3, (w & 31) << 3 if kind == "rgb565" else (w >> 1 & 31) << 3))
                    for w in memoryview(part).cast("H")))
            else:
                raw = Image.frombytes("RGB", (240, 320), part, "raw", "BGR" if size == 3 else "XBGR")
            pictures.append((f"{kind}_{number}", raw.transpose(Image.Transpose.ROTATE_90)))
    for (_, first), (name, other) in zip(pictures[:4] * 3, pictures[4:]):
        apart = max(abs(a - b) for x, y in zip(first.resize((40, 30)).get_flattened_data(), other.resize((40, 30)).get_flattened_data()) for a, b in zip(x, y))
        if apart > 16:
            sys.exit(f"{name} looks different from the first format's picture ({apart})")
    if len(sys.argv) > 1:
        Path(sys.argv[1]).mkdir(parents=True, exist_ok=True)
        for name, picture in pictures[:4]:
            picture.save(Path(sys.argv[1]) / f"{name}.png")
    print("ok: 16 pictures in 4 formats")


if __name__ == "__main__":
    main()
