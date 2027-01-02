# Building

The repository has the source of the port and no game code or data. A build makes the translated C from your own dump.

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
this repository's folder (`RECOMP_WORK=D:/build/fusions`, one on each line; git ignores it). Zig's cache in there (`zigcache`) is
emptied before a build when it is over 40 GB; the environment variable `ZIG_CACHE_MAX_GB` sets another limit. Then:
1. `bash recompiler/build_tool.sh` builds the recompiler.
2. `bash scripts/update_release.sh` makes the glue, builds the program (about 6 minutes) and fills
   `<parent>/_Releases/DragonBallFusions/`. That folder holds your ROMs: don't share it.
3. `python scripts/release/make_public_zip.py` makes the zip for a release, without ROMs ([how to release](releasing.md)).

`bash scripts/port.sh` alone builds the program without decompiled functions.

To change Zakuro, see [Changing Zakuro](changing-zakuro.md).

## Folders
| Folder | What |
|---|---|
| `recompiler/` | translates the game's code to C and generates the program (runs [3dsrecomp](https://github.com/fearkov/3dsrecomp)) |
| `runtime/` | our changes to [Zakuro](https://github.com/fearkov/zakuro), which plays the part of the 3DS: cheats, prompts, controller fixes. `zakuro_patches/` has one patch per feature |
| `loader/` | the mod loader: serves the game files from zip packages ([format](mod-packages.md)). Also keeps saves readable by the unmodded game, with modded values in `ex.jprm` ([saves](saves.md)) |
| `glue/` | puts decompiled functions into the recompiled game ([how calls work](../glue/CALLS_PLAN.md)) |
| `versions/` | finds the addresses of the American v2.2.0 in the other regions' games and in the game without the update ([how](../versions/README.md)) |
| `mods/` | one folder per mod, each with its README |
| `modkit/` | tools for mod makers: `modpack.py` makes and installs packages; `ex_save.py` splits a save into four files the unmodded game can read plus `ex.jprm`, and joins them again; readers and writers for CPK, jARC and jPRM files |
| `cheats/` | the cheats shown in the port's cheat window |
| `console/` | the mods in the original game's update, for a real 3DS with custom firmware ([how](../console/README.md)) |
| `console_updater/` | a program for the 3DS that takes that update from the port over the local network, backs up the save, installs it and starts the game. Experimental, it could damage the game or save on the 3DS ([how](../console_updater/README.md)) |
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
| `body_types` | Character Creation's Height step lists every body the game's characters have, with characters who have it | always |
| `game_texts` | our own menu lines in the game's six languages, for the mods that add some | always |
| `battle_forms` | transformations added by mod packages: gives the move, changes hair, eyes and aura | always |
| `shared_content` | battles and trades with others use only the characters, moves and transformations everyone in the room has | always |
| `street_pass` | StreetPass messages go to other players over the internet by themselves, and the Ziku-kan Radar finds made-up networks | always |
| `online_multiplayer` | "Online Multiplayer" in the game finds players over the internet instead of asking for Nintendo's closed servers | always |
| `pose_options` | the hero's standing, second and victory pose in Character Creation and the Changing Room, hairstyle and hair color in the Changing Room | always |
| `title_version` | the title screen's version text names the port and its version | always |
| `title_first` | the game starts at its title screen; the logos and the movie play when that is left alone | always |
| `learned_moves` | the moves of mod packages that are taught into a slot ("learned": "slot") | always |
| `move_fusions` | the pairs of moves that make a third one in an EX fusion, when mod packages change them | always |
| `recruit_radar` | the Ziku-kan Radar finds fighters with the raised character limit too, mod packages' characters included | always |
| `unlock_needs` | what has to be done before somebody has a transformation or move of a mod package ("needs") | always |
| `move_learners` | "Teachable Characters" appears without the wait at every move | always |
| `one_screen` | with only the top screen shown, the title's menus, character creation, Photo Fusions, the multiplayer room, battles, the pause menu with its pages, conversation answers and the field's map (in a radar) are on it and clickable | the "Top only" arrangement |
| `battle_camera` | no frames from a wrong place when a battle's camera changes: before a fighter's commands, after transformations | always |
| `battle_speed` | holding Start in a battle makes everything run up to four times as fast; not in network battles | always |
| `character_limit` | 2496 character slots instead of 1088 | always, in the American v2.2.0 |
| `ex_fusion_capacity` | room for more EX fusions of one character: 2496 for the created hero (688 in the other versions), 344 for others | always |
| `ex_fusion_release` | an EX fusion can have a fused character in it, and someone who is in one that no longer exists (its mod is gone) is free again after loading; an orange "!" on the pictures of those who are in one | always |
| `character_hints` | the texts that say where to find a character; `character_numbers` shows them under the profile of one you never met. Made by `make_hints.py` | always |
| `cheat_unlocks` | what a cheat unlocks is there while you play and isn't saved, unless the game gives it to you as well | always |

The **Save Editor** (`runtime/save_editor_window.rs`, in the Escape menu) changes the running game's characters, teams, fusions and items.

Players' own mods are packages (zips), managed and converted in the port's mod loader: [mod packages](mod-packages.md).

`scripts/port.sh` compiles every `mods/*/*.c`. Two mods can't replace the same function.
