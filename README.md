# Dragon Ball Fusions Recompiled

**Dragon Ball Fusions** (Nintendo 3DS) as a Windows program. It is a static recompilation: the game's code was translated to C
and compiled for the PC, and functions from the [matching decompilation](https://github.com/SloppyTheClown/DBFusions-Decomp) replace the
translated ones where they exist. It comes with a mod loader, a Save Editor, cheats and controller support.

<a href="https://recomplauncher.com"><picture><source media="(prefers-color-scheme: dark)" srcset="https://recomplauncher.com/assets/press/launcher/badge-light.svg"><img alt="Get it on RecompLauncher" src="https://recomplauncher.com/assets/press/launcher/badge-dark.svg" height="48"></picture></a>

![Features: new body types, custom colors, cutscene skipping, mod loader, pose previews, Save Editor, uncensored content](docs/features.jpg)

New in [0.3.0](docs/release-notes/0.3.0.md) and in [0.2.0](docs/release-notes/0.2.0-alpha.md) ([picture](docs/features-0.2.0.jpg)).

> **Still being tested.** It has mostly run on one PC so far (Windows 10, NVIDIA) and nobody has played it from start to end. Keep copies of a save you care about, and please [report](../../issues) what goes wrong.

## Playing
You need Windows 10 or 11 (64 bit) and the game, decrypted:
* Dragon Ball Fusions (American, European or Japanese), a `.3ds` file
* its update v2.2.0 for the same region, a `.cia` file (optional)
* for the complete uncensoring of the American or European game: the Japanese game and its update v2.2.0 too (optional)

1. Download the newest zip from [Releases](../../releases) and unpack it into a folder of its own.
2. Start `DragonBallFusions.exe`. The first time, a window lists each file in green or red; **Add files...** copies your files into `roms\`.
3. When the files are right, press **Play**. From then on the game starts right away. **Escape** opens the menu: settings, cheats, Save Editor, mods. `readme.txt` lists the keys.

**No ROMs are included, and we can't help you find them.**

* **Without the update** the game can be played too, with mods, cheats and the Save Editor. A save made with the update can't be used
  there: you are asked whether to back it up and start a new one.
* **Several regions** can be in `roms\` together. The game asks once which one to play; Settings > Game changes it. Each region has its
  own saves, mods and cheats.
* **Uncensoring:** the original swords are in every version of the game. The original signs (SATAN CITY, SATANPARK, a poster) and the sounds
  of three sword scenes are only in the Japanese one, so they need its files in `roms\`. The European game is censored like the American.
* **Saves** are in `Documents\DbFusions`. Each time the save changes, and before the Save Editor changes something, a copy is made; the newest
  10 are kept (Settings > Saves). [More about saves](docs/saves.md)
* **One Screen:** the whole game on one screen: menus, battles and shops are on the top screen, the map is a radar in its corner. The first start has it,
  F2 changes between one screen and both, and the next start has what you used last.
* **Sharp menus:** letters, icons and other menu pictures are redrawn at four times their size with smooth edges, at a resolution of 2x or more
  (Settings > Graphics > Menu pictures).
* **Sharp letters:** the game's text is drawn from a scalable font, [Murecho](https://github.com/positype/Murecho-Project), in the same places and just as wide, in all languages
* **Sharp character portraits:** the game takes its own small portraits again at your resolution, bit by bit while menus are open
  (Settings > Graphics).
* **Updates:** the game looks here for a newer version at its start and offers to install it. Settings > Updates turns that off.
* **Steam:** **Add to Steam** in the first window, or `tools\Add_To_Steam.bat`, puts the game into your Steam library.
* **RecompLauncher:** the program works with [RecompLauncher](https://recomplauncher.com) too: it asks for your files, shows the main settings, and
  installs updates (the game's own check is off there). Saves, mods and settings are then in `recompdata` in the game's folder, not in Documents.
* **Linux and Steam Deck:** the game is a Windows program that Steam runs with Proton. `bash tools/Add_To_Steam.sh` adds it to Steam (on
  the Deck in Desktop Mode).

### Nintendo 3DS (experimental)
> **This could damage the game or your save on the 3DS.** Keep another copy of a save you can't lose.

The mods can also run in the original game on a 3DS with custom firmware. [Make the game's build](console/README.md) from your own dump, put it into `3ds\`,
install `3ds\DBFusions_Updater.cia` on the 3DS, and choose **Nintendo 3DS** in the menu. The save is [backed up](console_updater/README.md#backups-of-the-save) before each install.

### Known problems
* Tested on one PC, and started on a Steam Deck: other graphics cards, slow processors and Windows 11 have not been tried.
* No full playthrough yet.
* Windows editions marked "N" need Microsoft's Media Feature Pack.
* The European and Japanese games and the game without the update were only tried for a short time.

### Reporting a problem
Press Escape, choose **Copy info for a report**, and paste it into a new [issue](../../issues/new/choose) with what you did before it
happened. Never attach ROMs, saves of others or game files.

## What is in this repository
The source of the port. It contains **no game code or data**, and the translated C is never part of it: a build makes it from your own
dump. The released program does contain the translated code, in compiled form, but none of the game's files; it can't run without
your dump.

## Folders
| Folder | What |
|---|---|
| `recompiler/` | translates the game's code to C and generates the program (runs [3dsrecomp](https://github.com/fearkov/3dsrecomp)) |
| `runtime/` | our changes to [Zakuro](https://github.com/fearkov/zakuro), which plays the part of the 3DS: cheats, prompts, controller fixes. `zakuro_patches/` has one patch per feature |
| `loader/` | the mod loader: serves the game files from zip packages ([format](docs/mod-packages.md)). Also keeps saves readable by the unmodded game, with modded values in `ex.jprm` ([saves](docs/saves.md)) |
| `glue/` | puts decompiled functions into the recompiled game ([how calls work](glue/CALLS_PLAN.md)) |
| `versions/` | finds the addresses of the American v2.2.0 in the other regions' games and in the game without the update ([how](versions/README.md)) |
| `mods/` | one folder per mod, each with its README |
| `modkit/` | tools for mod makers: `modpack.py` makes and installs packages; `ex_save.py` splits a save into four files the unmodded game can read plus `ex.jprm`, and joins them again; readers and writers for CPK, jARC and jPRM files |
| `cheats/` | the cheats shown in the port's cheat window |
| `console/` | the mods in the original game's update, for a real 3DS with custom firmware ([how](console/README.md)) |
| `console_updater/` | a program for the 3DS that takes that update from the port over the local network, backs up the save, installs it and starts the game. Experimental, it could damage the game or save on the 3DS ([how](console_updater/README.md)) |
| `scripts/` | build scripts, settings (`test_env.sh`) and the files of a playable folder |
| `relay/` | the server for play over the internet, with how to set it up |
| `tests/` | checks; each file says what it needs |

## Mods
| Mod | What | In the port |
|---|---|---|
| `skip_cutscene` | Start during a cutscene asks whether to skip it | always |
| `skip_notifications` | the same for the notifications of a new save | always |
| `character_search` | a search box for the character lists: name, number, or who a fusion is made of | always |
| `uncensored` | "Content: Uncensored / Censored" in the game's settings screen: metal swords, and with a package made of your Japanese dump the original signs and sword sounds | always |
| `show_added_characters` | characters added by mod packages are in the Character List without having them | always |
| `character_numbers` | "No.0043" at the top right of the profile box in the Character List | always |
| `character_pictures` | takes photos with the game's own photo function: the small pictures of characters added by mod packages, and the sharp portraits | always |
| `features` | the switches of the mod loader for the mods above, except `uncensored` | always |
| `custom_colours` | any colour for skin, hair, eyes and clothes, in the game's own colour screens | always |
| `body_types` | Character Creation's Height step lists every body the game's characters have | always |
| `battle_forms` | transformations added by mod packages: gives the move, changes hair, eyes and aura | always |
| `shared_content` | battles and trades with others use only the characters, moves and transformations everyone in the room has | always |
| `street_pass` | StreetPass messages go to other players over the internet by themselves, and the Ziku-kan Radar finds made-up networks | always |
| `pose_options` | the hero's standing pose and second pose can be changed in the Changing Room, the victory pose in the save editor | always |
| `title_version` | the title screen's version text names the port and its version | always |
| `title_first` | the game starts at its title screen; the logos and the movie play when that is left alone | always |
| `move_learners` | "Teachable Characters" appears without the wait at every move | always |
| `one_screen` | with only the top screen shown, the title's menus, character creation, Photo Fusions, the multiplayer room, battles, the pause menu with its pages, conversation answers and the field's map (in a radar) are on it and clickable | the "Top only" arrangement |
| `battle_camera` | no frames from a wrong place when a battle's camera changes: before a fighter's commands, after transformations | always |
| `battle_speed` | holding Start in a battle makes everything run up to four times as fast; not in network battles | always |
| `character_limit` | 2048 character slots instead of 1088 (experimental) | separate build |
| `ex_fusion_capacity` | stops a retail buffer overflow with many EX fusions (not tested) | no |

The **Save Editor** (`runtime/save_editor_window.rs`, in the Escape menu) changes the running game's characters, teams, fusions and items.

Players' own mods are packages (zips), managed and converted in the port's mod loader: `docs/mod-packages.md`.

`scripts/port.sh` compiles every `mods/*/*.c`. Two mods can't replace the same function.

## Building
Windows, Git Bash, Python 3.10+, Rust with the MSVC toolchain, Zig 0.17.0, and about 10 GB on a local disk.
By default everything sits in one parent folder; `scripts/test_env.sh` and `port_paths.py` list the settings
(environment variables) for other places:
```
<parent>/DBFusions-Recomp/       this repository
<parent>/DBFusions-Decomp/       the decompilation, set up as its README says    (FUSIONS_DECOMP)
<parent>/References/3dsrecomp/   commit d143f2c51834
<parent>/References/zakuro/      commit 14e578690472
<parent>/Roms/                   your dump                                      (GAME, GAME_UPDATE, GAME_CODE, GAME_EXHEADER)
```
Set `RECOMP_WORK` to a folder on a local disk and `ZIG` to zig.exe, as environment variables or in a file `local_settings.txt` in
this repository's folder (`RECOMP_WORK=D:/build/fusions`, one on each line; git ignores it), then:
1. `bash recompiler/build_tool.sh` builds the recompiler.
2. `bash scripts/update_release.sh` makes the glue, builds the program (about 6 minutes) and fills
   `<parent>/_Releases/DragonBallFusions/`. That folder holds your ROMs: don't share it.
3. `python scripts/release/make_public_zip.py` makes the zip for a release, without ROMs ([how to release](docs/releasing.md)).

`bash scripts/port.sh` alone builds the program without decompiled functions.

### Changing Zakuro
The build puts the patches in `runtime/zakuro_patches/` on a copy of Zakuro; the clone stays as it is. To change them, open them
as commits, edit and commit there, and save them back:
```
python runtime/edit_zakuro_patches.py open <parent>/References/zakuro <new folder>
python runtime/edit_zakuro_patches.py save <that folder>
```
The top of that script says how to change an existing patch and how to move to a newer Zakuro.

## AI assistance
This project is made with the help of AI tools (Claude): much of the code and the notes was written by them and directed and
tested by a person. The decompiled functions are checked against the original game's bytes; the port is checked with the tests in
`tests/` and by playing, which is why reports from players matter.

## Credits
* [Zakuro](https://github.com/fearkov/zakuro) and [3dsrecomp](https://github.com/fearkov/3dsrecomp) by **fearkov**: the base of this port.
* The icon by **Kaishin** ([Wikimedia Commons](https://commons.wikimedia.org/wiki/File:Dragonballstar.png), public domain).
* The Dragon Ball Fusion Save Editor 1.5 by **Tinifan**: our Save Editor follows its features, layouts and level table.
* **NecroRex**: FusionStudio, whose notes helped to understand the game's code.
* The cheat codes by **ThisisCanada98**, **iSharingan**, **jmapjp** and **kimto**
  ([DragonballFusionsNTR](https://github.com/ThisisCanada98/DragonballFusionsNTR)).
* The authors of the Rust libraries, listed with their licences in [licenses/rust-crates.txt](licenses/rust-crates.txt).

Details and licences: [THIRD_PARTY.md](THIRD_PARTY.md).

## Licence
Our own code is under the [MIT licence](LICENSE): anyone may use, change and share it, as long as the copyright notice stays with it.
There is no warranty. This does not cover other people's work ([THIRD_PARTY.md](THIRD_PARTY.md)) or the game. The decompilation the
port is built with has its own licence, CC0 1.0.

Dragon Ball Fusions is © Bird Studio/Shueisha, Toei Animation, Bandai Namco Entertainment. This is a fan project, not connected to or
endorsed by them.
