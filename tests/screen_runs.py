"""Several scripted headless runs side by side, each with its own input, for a mod that is being written.

    python screen_runs.py <folder> <runs.json> [name ...]

runs.json: {"all": {settings for every run}, "<name>": {settings}, ...}. Without names all runs are done, 4 at a time. Settings:
    frames, dll, load (state file), save ("frame:file"), input (ZAKURO_INPUT), mash (press buttons until this frame),
    at (list of frames to keep pictures of, or "from:to:step"), mods (a data folder's mods folder; the slots.json beside it comes along), savedata (folder of the save's files),
    scripts (folder with .lua files and on.txt, they replace the program's own of the same name),
    env ({name: value}), limit (seconds, 170), show ("top", "bottom" or "both")
Paths without a drive are inside <folder>. Output: <folder>/<name>/log.txt and the contact sheet <folder>/<name>.png."""
import json
import os
import re
import shutil
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from PIL import Image, ImageDraw

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import port_paths

BOOT = port_paths.WORK / "t_zakuro_port/release/examples/boot.exe"
GAME_ID = "00040000001AA900"  # the American version, port_paths.GAME
AT_ONCE = 4  # the PC stays usable
COLUMNS = 5


def frames_of(at):
    if isinstance(at, str):
        first, last, step = map(int, at.split(":"))
        return list(range(first, last + 1, step))
    return at


def sheet(folder, picture, show):
    shots = sorted(int(m[1]) for f in folder.glob("zakuro-top-*.ppm") if (m := re.fullmatch(r"zakuro-top-(\d+)\.ppm", f.name)))
    if not shots:
        return 0
    screens = {"top": ["top"], "bottom": ["bottom"]}.get(show, ["top", "bottom"])
    height = 14 + 240 * len(screens)
    columns = min(COLUMNS, len(shots))
    whole = Image.new("RGB", (404 * columns, height * -(-len(shots) // columns)))
    draw = ImageDraw.Draw(whole)
    for i, frame in enumerate(shots):
        x, y = 404 * (i % columns), height * (i // columns)
        draw.text((x, y), str(frame), fill="yellow")
        for k, screen in enumerate(screens):
            file = folder / f"zakuro-{screen}-{frame}.ppm"
            if file.exists():
                with Image.open(file) as image:
                    whole.paste(image, (x + (400 - image.width) // 2, y + 14 + 240 * k))
    whole.save(picture)
    return len(shots)


def run(root, name, settings):
    place = lambda value: str(root / value) if not re.match(r"[A-Za-z]:", str(value)) else str(value)
    folder = root / name
    shutil.rmtree(folder, ignore_errors=True)
    (folder / "t").mkdir(parents=True)
    data = folder / "data"
    data.mkdir()
    if settings.get("mods"):
        shutil.copytree(place(settings["mods"]), data / "mods")
        numbers = Path(place(settings["mods"])).with_name("slots.json")
        if numbers.is_file():       # the save knows the new characters by these
            shutil.copy(numbers, data)
    if settings.get("scripts"):     # .lua files and on.txt, in place of the program's own of the same name
        shutil.copytree(place(settings["scripts"]), data / "cheats" / GAME_ID)
    if settings.get("savedata"):
        shutil.copytree(place(settings["savedata"]), data / "user/savedata")
    env = dict(os.environ, TMP=str(folder / "t"), TEMP=str(folder / "t"), ZAKURO_UPDATE=str(port_paths.GAME_UPDATE), ZAKURO_DATA=str(data),
               ZAKURO_RASTERIZER="hardware", ZAKURO_CLOCK="3944678400000", ZAKURO_KEYBOARD="Test",
               RUST_LOG="info,cranelift_jit=off,wgpu_core=warn,wgpu_hal=warn")
    env.pop("ZAKURO_RECOMPILED", None)
    if settings.get("dll"):  # without: the game itself, nothing of ours in it
        env["ZAKURO_RECOMPILED"] = place(settings["dll"])
    for key, variable in (("load", "ZAKURO_LOAD"),):
        if settings.get(key):
            env[variable] = place(settings[key])
    if settings.get("save"):
        frame, file = settings["save"].split(":", 1)
        env["ZAKURO_SAVE_AT"] = f"{frame}:{place(file)}"
    if settings.get("input"):
        env["ZAKURO_INPUT"] = settings["input"]
    if settings.get("mash"):
        env["ZAKURO_MASH_BUTTONS"], env["ZAKURO_MASH_UNTIL"] = "1", str(settings["mash"])
    if settings.get("at"):
        env["ZAKURO_DUMP_AT"] = ",".join(map(str, frames_of(settings["at"])))
    env.update(settings.get("env", {}))
    began, limit = time.time(), settings.get("limit", 170)
    with open(folder / "log.txt", "wb") as log:
        process = subprocess.Popen([str(BOOT), str(port_paths.GAME), str(settings["frames"])], env=env, cwd=folder, stdout=log, stderr=log)
        ended = ""
        while process.poll() is None:
            time.sleep(0.2)
            if time.time() - began > limit or (folder / "log.txt").stat().st_size > 5_000_000:
                ended = "STOPPED, too long or too much output"
                process.kill()
                process.wait()
    count = sheet(folder / "t", root / f"{name}.png", settings.get("show", "top"))
    return f"{name}: {ended or f'exit {process.returncode}'}, {time.time() - began:.0f} s, {count} pictures"


def main():
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    root = Path(sys.argv[1]).resolve()
    wanted = json.loads(Path(sys.argv[2]).read_text("utf-8"))
    common = wanted.pop("all", {})
    names = sys.argv[3:] or list(wanted)
    missing = [name for name in names if name not in wanted]
    if missing:
        sys.exit(f"screen_runs: not in the list: {', '.join(missing)}")
    with ThreadPoolExecutor(AT_ONCE) as pool:
        jobs = [pool.submit(run, root, name, {**common, **wanted[name], "env": {**common.get("env", {}), **wanted[name].get("env", {})}}) for name in names]
        for job in jobs:
            print(job.result(), flush=True)


if __name__ == "__main__":
    main()
