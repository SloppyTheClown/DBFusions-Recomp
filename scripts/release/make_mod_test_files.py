r"""Writes the launcher and README of the mod-function test build: make_mod_test_files.py <folder> <functions> <of them only compared>

Called by ../build_mod_test.sh. The game files are those of the playable build next to it; the save is a copy.
"""
import datetime
import pathlib
import sys

release, count, compared = pathlib.Path(sys.argv[1]), int(sys.argv[2]), int(sys.argv[3])
BAT = r"""@echo off
rem Starts the test build with the mod-related functions. Other arguments go to the game, e.g. --fullscreen or --mute.
rem It plays on a copy of your save, made the first time: Documents\DbFusions_ModTest. Documents\DbFusions is only read.
setlocal
set "EXE=%~dp0DragonBallFusions_ModTest.exe"
set "ROM=%~dp0..\DragonBallFusions\roms\Dragon Ball Fusions (USA) (Decrypted).3ds"
if not exist "%EXE%" goto missing
if not exist "%ROM%" goto missing
set "DOCS="
for /f "usebackq delims=" %%D in (`powershell -NoProfile -Command "[Environment]::GetFolderPath('MyDocuments')"`) do set "DOCS=%%D"
if not defined DOCS (
    echo Could not find the Documents folder.
    pause
    exit /b 1
)
if exist "%DOCS%\DbFusions_ModTest" goto start
if not exist "%DOCS%\DbFusions" goto start
echo Copying your save for the test ...
robocopy "%DOCS%\DbFusions" "%DOCS%\DbFusions_ModTest" /E /NFL /NDL /NJH /NJS /NP >nul
if errorlevel 8 (
    echo Could not copy the save. Delete "%DOCS%\DbFusions_ModTest" and start this again.
    pause
    exit /b 1
)
:start
rem Mods that were added since: the packages, their order and the numbers of new parts
rem unless the test has its own (its save refers to them). The test save stays as it is.
if exist "%DOCS%\DbFusions\mods" robocopy "%DOCS%\DbFusions\mods" "%DOCS%\DbFusions_ModTest\mods" *.zip mods.json /NFL /NDL /NJH /NJS /NP >nul
if exist "%DOCS%\DbFusions\slots.json" if not exist "%DOCS%\DbFusions_ModTest\slots.json" copy "%DOCS%\DbFusions\slots.json" "%DOCS%\DbFusions_ModTest\slots.json" >nul
start "" /D "%~dp0" "%EXE%" --data "%DOCS%\DbFusions_ModTest" %* "%ROM%"
exit /b 0

:missing
echo Missing: the test program, or the game in ..\DragonBallFusions\game
pause
exit /b 1
"""
README = f"""Dragon Ball Fusions, test build with the mod-related functions (private: it contains the game, don't share it)

Built {datetime.datetime.now():%Y-%m-%d %H:%M}. {count - compared} of our functions run in place of the game's: characters, items, skills,
fusions, saves, QR codes, creation and menus. They are not all byte-matched; most only behaved like the original in our tester.

Start it with Play_Mod_Test.bat. It plays on a copy of your save (Documents\\DbFusions_ModTest), made at the first start.
Mod packages you add
to the normal build come along at every start; one you remove there has to be removed here too.
Delete that folder to take a fresh copy. The normal build and its save are not touched.
If something looks wrong, try the same thing in the normal build to see whether the game itself does it.
"""


def write(name, text):
    (release / name).write_bytes(text.replace("\n", "\r\n").encode("utf-8"))


write("Play_Mod_Test.bat", BAT)
write("README.txt", README)
