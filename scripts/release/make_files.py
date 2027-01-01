r"""Writes the text files of the release folder: python make_files.py <release dir> <our function count> <repo state>

The release (user 2026-12-21): DragonBallFusions.exe, readme.txt, version.txt, logs\, roms\ (the .3ds and its update,
and the Japanese pair for the uncensoring), tools\ (the mod loader, Add_To_Steam.bat). The game needs no launcher: started w/o
arguments it plays the .3ds in roms\ (zakuro release.rs). A documents\ folder made by hand beside the game makes it
portable. readme.txt and version.txt come from here, Add_To_Steam.bat is kept beside this script and copied into tools\;
it downloads the library art, which is never in the release. Called by ../update_release.sh. To run the game's
own code only, set FUSIONS_OVERRIDE=original (there was a second program for it until 2026-12-21).
"""
import datetime
import pathlib
import shutil
import sys

release, count, repo = pathlib.Path(sys.argv[1]), sys.argv[2], sys.argv[3]
# what the release had before the layout of 2026-12-21 (launchers, game\ folder): taken away so only the new one is left
OLD_FILES = ["Play_With_Our_Code.bat", "Play_Original_Code.bat", "BUILD.txt", "README.txt", "Add_To_Steam.bat",
             "DBFusions Mod Loader.exe", "tools/DragonBallFusions_Original.exe"]
OLD_GAME_FILES = ["DragonBallFusions.exe", "DragonBallFusions_Original.exe"]
VERSION = (pathlib.Path(__file__).resolve().parents[2] / "VERSION").read_text(encoding="utf-8").strip()
README = r"""Dragon Ball Fusions Recompiled, @VERSION@

Still being tested: it has mostly run on one PC so far and nobody has played it from start to end.
Keep copies of a save you care about. Report problems at github.com/SloppyTheClown/DBFusions-Recomp/issues: press Escape in
the game and choose "Copy info for a report", then paste that into the report. Never attach ROMs or game files.

First start: run DragonBallFusions.exe. It needs the game's ROM (.3ds), and its update v2.2.0 (.cia) if you want to play that
version: American, European or Japanese, both of the same region and both decrypted. The window lists each file, green when it can
be used and red when not, and "Add files..." copies them into roms\. The first time, the game starts when you press Play, after
that right away. No ROMs come with this program, and requests for them are not answered. If you share the program, share it without the files in roms\.
Games of several regions can be in roms\ together: you are asked once which one to play, and Settings > Game changes it. Each region
has its own saves, mods and cheats.
Without the update the game can be played too ("Play without the update"), with mods, cheats and the Save Editor. A save made with
the update can't be used there: the game says so and offers to put it into save_backups and start a new one.

DragonBallFusions.exe    the game. It plays the .3ds in roms\.
                         Other arguments go to the game, e.g. --fullscreen or --mute.
readme.txt               this file
version.txt              which version this is and when it was built
licenses\                the licences of the work of others in it
logs\                    zakuro.log is the log of the last run, zakuro.previous.log the one before
roms\                    the game: "place your roms here.txt" in it lists the files
3ds\                     only if you play on a 3DS with custom firmware too, EXPERIMENTAL: DBFusions_Updater.cia is a program
                         for the 3DS. It backs up the save there and installs the game build (.cia) of this folder. That build
                         contains the game, so it isn't included; the project's console\README.md says how to make it.
                         It could damage the game or the save on the 3DS. See Nintendo 3DS in the menu (Escape)
tools\DBFusions Mod Loader.exe       your mods, without starting the game
tools\Add_To_Steam.bat               adds the game to Steam, which makes the controller work, like
                                     the button "Add to Steam" in the first window
                                     ("Add_To_Steam.bat remove" takes it out again). The library pictures are
                                     downloaded from SteamGridDB, they are not in this folder.
tools/Add_To_Steam.sh                the same on Linux and the Steam Deck (there in Desktop Mode), where the game runs with
                                     Steam's Proton: bash tools/Add_To_Steam.sh, or bash tools/Add_To_Steam.sh remove

Saves: Documents\DbFusions.
The save is in Documents\DbFusions\user\savedata\, in 00040000001AA900 for the American game, 00040000001AAA00 for the European
and 0004000000196D00 for the Japanese one, which also names the folders of the mods and cheats: four .jprm files the unmodded game can read, plus ex.jprm if
the save has characters from mods. Copy all of them to another PC (same mods there), only the four to a 3DS (not tried yet).
Backups of a 3DS's own save, made with DBFusions Updater, are in save_backups\3ds.
Don't edit or copy user\savedata_work, the game makes it again at each start.
Portable: make a folder named documents beside DragonBallFusions.exe. From then on the game, the mod loader and
Add_To_Steam.bat keep everything in it (saves, mods, cheats, settings) and nothing in Documents or AppData. To take your
save along, copy the contents of Documents\DbFusions into it first. Run Add_To_Steam.bat again after making it.
Keys: X = A, Z = B, S = X, A = Y, Q/W = L/R, Enter = Start, Backspace = Select, arrows = D-pad, I/J/K/L = circle pad.
The bar at the top has the other keys, they can be clicked too: Escape menu, F2 one screen or both, F5 save state, F8 load it, F1 pause,
F9 next layout, F10 swap the screens (one screen only), F11 fullscreen, F3 the frame rate. Tab, held down: high speed.
With one screen, the Y key or the right stick's click makes the radar a large map and back.
All these keys can be changed: Escape, Settings, Controls. The first start has one screen, later the layout you used last.
On a controller the left stick moves and the right one turns the camera, on foot and in flight.
Controller: the triggers (LT/RT) do the same as the bumpers (LB/RB), the 3DS's L and R.
The pictures of buttons in the game's texts and menus are those of what you used last: an Xbox or PlayStation controller or
the keyboard, Nintendo's own otherwise. If yours is taken for another one: Settings > Graphics > Button pictures.

Searching the character list: click the search box at the top of the bottom screen, press Ctrl+F, or press the left
stick of a controller in, and type a name, a number, or who a fusion is made of. Enter or the stick again goes back to the
list, Escape empties the box.

Skipping notifications: on a new save, press Start during the update's notifications and answer "Skip notifications?".
You still get everything they announce. They come back at the next start until you have saved in the game once.
Skipping cutscenes: press Start during a conversation or an animated scene and answer "Skip cutscene?". Left and right
choose, A confirms, B goes on watching. When a conversation asks you something you still answer it yourself. The opening
movie is skipped with A, as on the 3DS.

Mods: start tools\DBFusions Mod Loader.exe, or choose Mods in the game's menu (Escape, or the controller's guide button); both open
the same window, beside the game.
  Mods                   Install takes mod packages (zips with a mod.json in them), no CPK repacking. There you also turn mods on
                         and off, remove them, and put them in order: where two change the same thing, the lower one wins.
  Convert a mod          makes a package out of a mod you downloaded (zip, rar, 7z or a folder). You can also drop the download on
                         the program. If the mod gives a character a new look, you choose which character.
  Characters             makes and changes characters. The Preview shows the one you are working on in both of its poses, without the
                         game running. Drag it to turn it, double click for the front.
  Features and profiles  turns the skipping, the search and other additions of this build on and off. A profile is a second set of
                         mods with a save of its own, and can be saved as one file.
Changes count from the next start of the game, "Restart the game" does that, so save first. Lines with "mods:" in zakuro.log
say what was used. A new character is at the end of the Character List at once, no cheat is needed to look at it.

Save backups: each time the game saves, and before the Save Editor changes something, your save is copied to
save_backups\automatic in the save folder. The newest 10 are kept; Settings > Saves changes the number. The save is also copied to
save_backups before new characters or parts from mods are used for the first time; those copies are never deleted.
To go back: close the game and copy the files of one backup into user\savedata\00040000001AA900 (or the other regions' folder, above). If the backup has a
slots.json, that one goes into the save folder itself.

Updates: the game asks GitHub once at a start whether there is a newer version, and shows a notice if there is. Nothing is
downloaded until you choose it, and your ROMs, saves and mods stay. Settings > Misc > Updates turns the check off.
There you also choose between public releases and dev builds. Dev builds (their version ends in -dev and a number) are for
testers: newer, but hardly tested. Keep a copy of your saves. Choosing public releases again offers the way back.
Menus are redrawn with smooth edges; Settings > Graphics > Smooth menu pictures shows them as the console did.
The frames per second are at the right of the bar at the top; Settings turns them, or the bar, off.

Cheats: all off until you turn them on, under Cheats in the in-game menu (Escape, or the controller's guide button).
Each one is a small Lua script. Edit next to a cheat opens its script, New cheat starts one of your own, Reload reads them
again after you changed them in another program. Your scripts, your versions of the supplied ones, and the list of cheats
that are on are kept in the save folder under cheats\, in a folder for your game's region (00040000001AA900 is the American one).
Codes in an old .txt file there aren't used any more.
The cheats are rewritten after the codes by ThisisCanada98, iSharingan, jmapjp and kimto
(github.com/ThisisCanada98/DragonballFusionsNTR). A cheat writes into the game's memory, so what it changed stays after
turning it off, and stays for good once you save: copy the save folder first if you care about your save.

Made with: Zakuro and 3dsrecomp by fearkov (MIT), gilrs for controllers, and the Rust libraries listed in
licenses\rust-crates.txt. The signs of Xbox buttons and keys are by Kenney (kenney.nl, CC0). The icon is by Kaishin (Wikimedia Commons, public domain). The Save Editor follows the
Dragon Ball Fusion Save Editor 1.5 by Tinifan. NecroRex's FusionStudio helped to understand the game's code.
This project was made with the help of AI tools (Claude).
A fan project, not connected to or endorsed by the owners of Dragon Ball Fusions. Please buy the game.
"""
ROMS = r"""Put the game's files in this folder, decrypted. Their names don't matter.

To play:
  Dragon Ball Fusions (USA, Europe or Japan), a .3ds file    needed
  its update v2.2.0 for the same region, a .cia file         optional, for the updated game
With games of several regions here you are asked once which one to play; Settings > Game changes it.

For the complete uncensoring:
  Dragon Ball Fusions (Japan), a .3ds file                   optional
  its update v2.2.0 (Japan), a .cia file                     optional
For the American and the European game: the original sounds of three sword scenes and some signs and pictures are only in the Japanese game. The game reads them
from there at each start; without the Japanese files everything else is still uncensored.
"""


def write(name, text):
    (release / name).write_bytes(text.replace("\n", "\r\n").encode("utf-8"))


for name in OLD_FILES:
    (release / name).unlink(missing_ok=True)
old_game = release / "game"
if old_game.is_dir():
    # the .3ds and the update are in roms\ now (update_release.sh copied them there first)
    for name in OLD_GAME_FILES + [path.name for path in (release / "roms").glob("*") if path.is_file()]:
        (old_game / name).unlink(missing_ok=True)
    if not any(old_game.iterdir()):
        old_game.rmdir()
    else:
        print(f"make_files: left {old_game}, it holds files that aren't the release's")
(release / "logs").mkdir(exist_ok=True)
(release / "tools").mkdir(exist_ok=True)
write("version.txt", f"Dragon Ball Fusions Recompiled {VERSION}\nBuilt {datetime.datetime.now():%Y-%m-%d %H:%M} for the game with and without update 2.2.0\n"
                     f"Our functions in it: {count}\nDecomp: {repo}\n")
# a file that only differs in case keeps its old name when written over on Windows, so README.txt went above
write("readme.txt", README.replace("@VERSION@", VERSION))
(release / "roms").mkdir(exist_ok=True)
write("roms/place your roms here.txt", ROMS)
shutil.copytree(pathlib.Path(__file__).resolve().parents[2] / "licenses", release / "licenses", dirs_exist_ok=True)
for script in ("Add_To_Steam.bat", "Add_To_Steam.sh"):
    shutil.copyfile(pathlib.Path(__file__).with_name(script), release / "tools" / script)
# the picture of the Steam shortcut, which Add_To_Steam takes from beside itself
shutil.copyfile(pathlib.Path(__file__).parents[2] / "runtime/icon/dbfusions.png", release / "tools/icon.png")
