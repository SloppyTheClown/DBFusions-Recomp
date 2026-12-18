"""Runs Add_To_Steam.bat on a copy of Steam's shortcut files, never on Steam itself: python test_add_to_steam.py

Add, remove, add, add again, remove: other shortcuts must keep every byte, and remove must give back the file as it was. The library
art (really downloaded) must be there under each shortcut's id, stay when a later run has no internet, and be gone
after remove.
"""
import os
import pathlib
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
NAMES = ["Dragon Ball Fusions", "Dragon Ball Fusions (Original Code)"]

SIZES = {"p": (600, 900), "": (920, 430), "_hero": (3840, 1240), "_logo": (1280, 681), "_icon": (1024, 1024)}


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
    (pack / "game").mkdir(parents=True)
    shutil.copy(steam / "config/loginusers.vdf", fake / "config")
    for file in steam.glob("userdata/*/config/shortcuts.vdf"):
        target = fake / file.relative_to(steam)
        target.parent.mkdir(parents=True)
        shutil.copy(file, target)
    for name in ("DragonBallFusions.exe", "DragonBallFusions_Original.exe", "Dragon Ball Fusions (USA) (Decrypted).3ds"):
        (pack / "game" / name).touch()
    shutil.copy(PORT / "scripts/release/Add_To_Steam.bat", pack)
    files = sorted(fake.glob("userdata/*/config/shortcuts.vdf"))
    before = {file: file.read_bytes() for file in files}
    assert files, "no shortcuts.vdf to test on"
    others_before = {file: [entry for entry in entries(file) if vdf.get(entry, "appname") not in NAMES] for file in files}

    def run(*arguments):
        done = subprocess.run(["cmd", "/c", str(pack / "Add_To_Steam.bat"), *arguments], capture_output=True, text=True,
                              stdin=subprocess.DEVNULL, env={**os.environ, "DBF_STEAM": str(fake), "NOPAUSE": "1"})
        print(done.stdout, "exit", done.returncode, done.stderr[-500:])
        if done.returncode:
            sys.exit(done.stdout)

    # Steam may have our shortcuts already (round 0 updates them). Round 0's remove gives the clean start for the byte check.
    had_art = False
    for step in ("add offline", "add", "remove", "add", "add offline", "add", "add offline, folder moved"):
        # port 9 on this PC: nothing listens there
        os.environ["DBF_ART_SITE"] = "http://127.0.0.1:9/" if "offline" in step else ""
        print(step)
        if "moved" in step:
            pack = pack.rename(work / "moved games")
        run(*([step] if step == "remove" else []))
        had_art = step == "add" or (had_art and step != "remove")
        if step == "remove":
            for file in files:
                assert entries(file) == others_before[file], "remove changed another shortcut"
                before[file] = file.read_bytes()
            continue
        for file in files:
            now = entries(file)
            ours = [entry for entry in now if vdf.get(entry, "appname") in NAMES]
            others = [entry for entry in now if entry not in ours]
            assert others == others_before[file], "another shortcut changed"
            assert [vdf.get(entry, "appname") for entry in ours] == NAMES, [vdf.get(e, "appname") for e in ours]
            assert len({vdf.get(entry, "appid") for entry in ours}) == 2
            grid = file.parent / "grid"
            got = {art.name: png_size(art) for art in grid.iterdir()} if grid.exists() else {}
            want, capsules = {}, set()
            for entry in ours:
                uid = vdf.get(entry, "appid") & 0xFFFFFFFF
                assert vdf.get(entry, "icon") == (str(grid / f"{uid}_icon.png") if had_art else ""), vdf.get(entry, "icon")
                if had_art:
                    want |= {f"{uid}{suffix}.png": size for suffix, size in SIZES.items()}
                    capsules.add((grid / f"{uid}p.png").read_bytes())
            assert got == want, (got, want)
            assert len(capsules) == (2 if had_art else 0), "both shortcuts have the same capsule"
    for entry in ours:
        print(*(f"{key}={vdf.get(entry, key)}" for key in ("appname", "appid", "Exe", "StartDir", "LaunchOptions")), sep="\n  ")
    run("remove")
    for file in files:
        assert file.read_bytes() == before[file], "remove did not give back the original file"
        assert not list((file.parent / "grid").iterdir()), "remove left library art behind"
    assert not (pack / "steam_art").exists(), "art was left in the game folder"
    assert not list(pathlib.Path(tempfile.gettempdir()).glob("dbf_art_*")), "the temporary folder was left behind"
    print("OK,", len(files), "accounts")
