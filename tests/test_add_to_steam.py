"""Runs Add_To_Steam.bat on a copy of Steam's shortcut files, never on Steam itself: python test_add_to_steam.py

Add, remove, add, add again, remove: other shortcuts must keep every byte, and remove must give back the file as it was. The library
art (really downloaded) must be there under each shortcut's id, stay when a later run has no internet, and be gone
after remove. The "(Original Code)" shortcut of older releases must go, with its art, whenever the script runs. The shortcut
names no .3ds: the program finds the games in roms\\ and asks which one to play when there are several.
"""
import os
import pathlib
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import winreg

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
from port_paths import PORT
import add_steam_shortcut as vdf

steam = pathlib.Path(winreg.QueryValueEx(winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Valve\Steam"), "SteamPath")[0])
NAME, OLD_NAME = "Dragon Ball Fusions", "Dragon Ball Fusions (Original Code)"
OLD_ID = 0x90000001  # of the old shortcut this test puts in

SIZES = {"p": (600, 900), "": (920, 430), "_hero": (3840, 1240), "_logo": (1280, 681), "_icon": (500, 500)}  # _icon is ours, the rest is downloaded


def png_size(file):
    head = file.read_bytes()[:24]
    assert head[:8] == b"\x89PNG\r\n\x1a\n", file
    return struct.unpack(">II", head[16:24])


def entries(file):
    root, _ = vdf.parse_map(file.read_bytes(), 0)
    return [entry for _, _, entry in vdf.get(root, "shortcuts")]


with tempfile.TemporaryDirectory() as work:
    work = pathlib.Path(work)
    fake, pack = work / "Steam", work / "my games"
    (fake / "config").mkdir(parents=True)
    for folder in ("roms", "tools"):  # the release layout (make_files.py): exe in the root, .3ds in roms\, the script in tools\
        (pack / folder).mkdir(parents=True)
    shutil.copy(steam / "config/loginusers.vdf", fake / "config")
    for file in steam.glob("userdata/*/config/shortcuts.vdf"):
        target = fake / file.relative_to(steam)
        target.parent.mkdir(parents=True)
        shutil.copy(file, target)
    (pack / "DragonBallFusions.exe").touch()
    shutil.copy(PORT / "scripts/release/Add_To_Steam.bat", pack / "tools")
    shutil.copy(PORT / "runtime/icon/dbfusions.png", pack / "tools/icon.png")
    files = sorted(fake.glob("userdata/*/config/shortcuts.vdf"))
    before = {file: file.read_bytes() for file in files}
    assert files, "no shortcuts.vdf to test on"
    others_before = {file: [entry for entry in entries(file) if vdf.get(entry, "appname") not in (NAME, OLD_NAME)] for file in files}

    def add_old_shortcut(file):
        """The second shortcut as a release before 2026-12-21 left it, as the last one in the file, with a picture."""
        def text(key, value):
            return b"\x01" + key + b"\0" + value.encode() + b"\0"
        entry = (b"\0" + str(len(entries(file))).encode() + b"\0" + b"\x02appid\0" + struct.pack("<I", OLD_ID)
                 + text(b"appname", OLD_NAME) + text(b"Exe", f'"{pack / "tools/DragonBallFusions_Original.exe"}"')
                 + b"\0tags\0\x08" + b"\x08")
        data = file.read_bytes()
        assert data.endswith(b"\x08\x08")
        file.write_bytes(data[:-2] + entry + data[-2:])
        (file.parent / "grid").mkdir(exist_ok=True)
        (file.parent / "grid" / f"{OLD_ID}p.png").write_bytes(b"old")
        assert vdf.get(entries(file)[-1], "appname") == OLD_NAME

    def run(*arguments):
        done = subprocess.run(["cmd", "/c", str(pack / "tools/Add_To_Steam.bat"), *arguments], capture_output=True, text=True,
                              stdin=subprocess.DEVNULL, env={**os.environ, "DBF_STEAM": str(fake), "NOPAUSE": "1"})
        print(done.stdout, "exit", done.returncode, done.stderr[-500:])
        if done.returncode:
            sys.exit(done.stdout)

    # Steam may have our shortcuts already, with art in the real grid folder: the first remove gives a clean start
    had_art = False
    for step in ("remove", "add offline", "add", "remove", "add", "add offline", "add", "add offline, folder moved"):
        # port 9 on this PC: nothing listens there
        os.environ["DBF_ART_SITE"] = "http://127.0.0.1:9/" if "offline" in step else ""
        print(step)
        if "moved" in step:
            pack = pack.rename(work / "moved games")
        if step == "add":
            for file in files:
                add_old_shortcut(file)
        run(*([step] if step == "remove" else []))
        had_art = step == "add" or (had_art and step != "remove")
        if step == "remove":
            for file in files:
                assert entries(file) == others_before[file], "remove changed another shortcut"
                before[file] = file.read_bytes()
            continue
        for file in files:
            now = entries(file)
            ours = [entry for entry in now if vdf.get(entry, "appname") in (NAME, OLD_NAME)]
            others = [entry for entry in now if entry not in ours]
            assert others == others_before[file], "another shortcut changed"
            assert [vdf.get(entry, "appname") for entry in ours] == [NAME], [vdf.get(e, "appname") for e in ours]
            assert re.fullmatch('--data "[^"]+"', vdf.get(ours[0], "LaunchOptions")), "the program finds the game by itself"
            grid = file.parent / "grid"
            got = {art.name: png_size(art) for art in grid.iterdir()} if grid.exists() else {}
            want = {}
            for entry in ours:
                uid = vdf.get(entry, "appid") & 0xFFFFFFFF
                assert vdf.get(entry, "icon") == str(grid / f"{uid}_icon.png"), vdf.get(entry, "icon")
                want |= {f"{uid}{suffix}.png": size for suffix, size in SIZES.items() if had_art or suffix == "_icon"}
            assert got == want, (got, want)
    for entry in ours:
        print(*(f"{key}={vdf.get(entry, key)}" for key in ("appname", "appid", "Exe", "StartDir", "LaunchOptions")), sep="\n  ")
    run("remove")
    for file in files:
        assert file.read_bytes() == before[file], "remove did not give back the original file"
        assert not list((file.parent / "grid").iterdir()), "remove left library art behind"
    assert not (pack / "tools/steam_art").exists(), "art was left in the game folder"
    assert not list(pathlib.Path(tempfile.gettempdir()).glob("dbf_art_*")), "the temporary folder was left behind"
    print("OK,", len(files), "accounts")
