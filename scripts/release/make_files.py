r"""Writes the text files of the release folder: python make_files.py <release dir> <our function count> <repo state>

Launchers, README and BUILD.txt come from here. Add_To_Steam.bat is kept beside this script and copied; it downloads the library art, which is never in the release.
Called by ../update_release.sh. Two programs, because a Steam shortcut can't set an environment variable and Steam Input
wants the game itself rather than a .bat (see add_steam_shortcut.py): the one with "Original" in its name leaves our
code off (choose_code in recompiler/src/main.rs).
"""
import datetime
import pathlib
import shutil
import sys

release, count, repo = pathlib.Path(sys.argv[1]), sys.argv[2], sys.argv[3]
ROM = "Dragon Ball Fusions (USA) (Decrypted).3ds"
BAT = r"""@echo off
rem Starts Dragon Ball Fusions {what}.
rem Saves are in Documents\DbFusions. Other arguments go to the game, e.g. --fullscreen or --mute.
rem For the controller start the game from Steam instead: run Add_To_Steam.bat once.
setlocal
set "EXE=%~dp0game\{exe}"
set "ROM=%~dp0game\{rom}"
if not exist "%EXE%" goto missing
if not exist "%ROM%" goto missing
set "DOCS="
for /f "usebackq delims=" %%D in (`powershell -NoProfile -Command "[Environment]::GetFolderPath('MyDocuments')"`) do set "DOCS=%%D"
if not defined DOCS (
    echo Could not find the Documents folder.
    pause
    exit /b 1
)
start "" /D "%~dp0game" "%EXE%" --data "%DOCS%\DbFusions" %* "%ROM%"
exit /b 0

:missing
echo The game folder is incomplete: "%~dp0game"
echo Run DBFusions-Recomp\scripts\update_release.sh in the workspace.
pause
exit /b 1
"""
README = r"""Dragon Ball Fusions, PC build (private: it contains the game, don't share it)

Play_With_Our_Code.bat   our decompiled functions run in place of the game's
Play_Original_Code.bat   the game's own code only, to compare when something looks wrong
Add_To_Steam.bat         adds both to Steam, which makes the controller work
                         ("Add_To_Steam.bat remove" takes them out again). The library pictures are
                         downloaded from SteamGridDB, they are not in this folder.
BUILD.txt                when this was built and how many of our functions are in it

Saves: Documents\DbFusions (both launchers use the same save). zakuro.log there is the log of the last run.
Keys: X = A, Z = B, S = X, A = Y, Q/W = L/R, Enter = Start, Backspace = Select, arrows = D-pad, I/J/K/L = circle pad.
Controller: the triggers (LT/RT) do the same as the bumpers (LB/RB), the 3DS's L and R.

Skipping notifications: on a new save, press Start during the update's notifications and answer "Skip notifications?".
You still get everything they announce. They come back at the next start until you have saved in the game once.
Skipping cutscenes: press Start during a conversation or an animated scene and answer "Skip cutscene?". Left and right
choose, A confirms, B goes on watching. When a conversation asks you something you still answer it yourself. The opening
movie is skipped with A, as on the 3DS. DragonBallFusions_Original does not have this.

Mods: put a mod package (a zip with a mod.json in it) into Documents\DbFusions\mods and start the game. No CPK repacking.
An update goes next to the old zip, the highest version is used; to remove a mod, delete its zip. Downloads made for CPK
repacking have to be turned into a package once, with modkit\modpack.py. Lines with "mods:" in zakuro.log say what was used.

Cheats: all off until you turn them on, under Cheats in the in-game menu (Escape, or the controller's guide button).
Each one is a small Lua script. Edit next to a cheat opens its script, New cheat starts one of your own, Reload reads them
again after you changed them in another program. Your scripts, your versions of the supplied ones, and the list of cheats
that are on are kept in Documents\DbFusions\cheats\00040000001AA900\. Codes in the old 00040000001AA900.txt aren't used any more.
The cheats are rewritten after the codes by ThisisCanada98, iSharingan, jmapjp and kimto
(github.com/ThisisCanada98/DragonballFusionsNTR). A cheat writes into the game's memory, so what it changed stays after
turning it off, and stays for good once you save: copy Documents\DbFusions first if you care about your save.

Made with: Zakuro and 3dsrecomp by fearkov (MIT), gilrs for controllers.
"""


def write(name, text):
    (release / name).write_bytes(text.replace("\n", "\r\n").encode("utf-8"))


write("Play_With_Our_Code.bat",
      BAT.format(what="with our decompiled functions in place of the game's", exe="DragonBallFusions.exe", rom=ROM))
write("Play_Original_Code.bat",
      BAT.format(what="with the game's own code only", exe="DragonBallFusions_Original.exe", rom=ROM))
write("BUILD.txt", f"Built {datetime.datetime.now():%Y-%m-%d %H:%M} for game version 2.2.0\n"
                   f"Our functions in it: {count}\nDecomp: {repo}\n")
write("README.txt", README)
shutil.copyfile(pathlib.Path(__file__).with_name("Add_To_Steam.bat"), release / "Add_To_Steam.bat")
