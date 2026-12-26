"""Looks for single dark pictures in a scene, the flicker the user saw in battle and in the Character List (2026-12-24).

    python dark_pictures_test.py <folder> <state> <first frame> <frames> [mods folder] [savedata folder] [dll]

One Screen drew nothing for a picture when the host stopped the game at the first instruction of the game's own drawing function (0x4F6C18), because
that address was also where the mod's call returns to (Notes: menu-layouts.md). Every second picture is only in a few frames in a hundred thousand
unlucky, so this presses A through a whole battle and looks at every picture: one that is mostly black while those 4 before and 4 after it aren't fails.
The game's own fades to black (after "damage total") look the same, so the scene is run once more with the game's own code and what is dark
there as well doesn't count. Paths as in screen_runs.py. Exit code 1 when a picture is dark that shouldn't be."""
import re
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image

import screen_runs

BLACK = 12  # of 255, the brightest channel of a pixel that counts as black
SHARE = 0.3  # how much more of the picture is black than 4 pictures before and after
MOSTLY = 0.45


def black_share(file):
    with Image.open(file) as image:
        return (np.asarray(image.resize((100, 60))).max(2) < BLACK).mean()


def dark_pictures(folder):
    files = {int(re.search(r"top-(\d+)", f.name)[1]): f for f in folder.rglob("zakuro-top-*.ppm")}
    frames = sorted(files)
    share = [black_share(files[frame]) for frame in frames]
    last = len(frames) - 1
    dark = [frame for i, frame in enumerate(frames)
            if 0 < i < last and share[i] > MOSTLY and min(share[i] - share[max(0, i - 4)], share[i] - share[min(last, i + 4)]) > SHARE]
    return len(frames), dark


def main():
    if len(sys.argv) < 5:
        sys.exit(__doc__)
    root, state, first, count = Path(sys.argv[1]).resolve(), sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
    mods, saves, dll = (sys.argv[5:] + ["mods", "saves/user", "c.dll"][len(sys.argv) - 5:])[:3]
    screen_runs.sheet = lambda *_: 0  # thousands of pictures, nobody looks at a sheet of them
    settings = {
        "load": state, "frames": first + count, "at": f"{first + 20}:{first + count - 2}:1", "show": "top", "limit": 400, "dll": dll,
        "mods": mods, "savedata": saves, "input": ",".join(f"{first + t}:A" for t in range(60, count, 40)),
    }
    runs = {"dark_with": {"FUSIONS_ONE_SCREEN": "1"}, "dark_without": {"FUSIONS_OVERRIDE": "original"}}
    with ThreadPoolExecutor(2) as pool:
        found = dict(zip(runs, pool.map(lambda name: (screen_runs.run(root, name, {**settings, "env": runs[name]}), dark_pictures(root / name))[1], runs)))
    seen, dark = found["dark_with"]
    if seen < count // 2 - 20:
        sys.exit(f"only {seen} pictures of {count} frames, the scene did not run")
    own = found["dark_without"][1]
    wrong = [frame for frame in dark if all(abs(frame - other) > 4 for other in own)]
    print(f"{seen} pictures, dark: {dark}, in the game itself: {own}, wrong: {wrong}")
    sys.exit(1 if wrong else 0)


if __name__ == "__main__":
    main()
