# Dragon Ball Fusions: PC port

Runs **Dragon Ball Fusions** (Nintendo 3DS, USA, update v2.2.0) as a Windows program, by static recompilation: the game's
code is translated to C on your PC and compiled. Functions from the
[matching decompilation](https://github.com/SloppyTheClown/DBFusions-Decomp) replace the translated ones where they exist.
The port also has a mod loader, code mods and a cheat window.

This repository contains **no game code or data**, and the translated C is never part of it: it is made from your own
legally dumped game and update. A program you build contains the game's code, so don't share it.

## Folders
| Folder | What |
|---|---|
| `recompiler/` | translates the game's code to C and generates the program (runs [3dsrecomp](https://github.com/fearkov/3dsrecomp)) |
| `runtime/` | our changes to [Zakuro](https://github.com/fearkov/zakuro), which plays the part of the 3DS: cheats, prompts, controller fixes |
| `loader/` | the mod loader: serves the game files from zip packages ([format](docs/mod-packages.md)) |
| `glue/` | puts decompiled functions into the recompiled game ([how calls work](glue/CALLS_PLAN.md)) |
| `mods/` | one folder per mod, each with its README |
| `modkit/` | tools for mod makers: `modpack.py` makes and installs packages; readers and writers for CPK, jARC and jPRM files |
| `cheats/` | the cheats shown in the port's cheat window |
| `scripts/` | build scripts, settings (`test_env.sh`) and the files of a playable folder |
| `tests/` | checks; each file says what it needs |

## Mods
| Mod | What | In the port |
|---|---|---|
| `skip_cutscene` | Start during a cutscene asks whether to skip it | always |
| `skip_notifications` | the same for the notifications of a new save | always |
| `character_limit` | 2048 character slots instead of 1088 (experimental) | separate build |
| `ex_fusion_capacity` | stops a retail buffer overflow with many EX fusions (not tested) | no |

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
Set `RECOMP_WORK` to a folder on a local disk and `ZIG` to zig.exe, then:
1. `bash recompiler/build_tool.sh` builds the recompiler.
2. `bash scripts/update_release.sh` makes the glue, builds the program (about 6 minutes) and fills
   `<parent>/_Releases/DragonBallFusions/`.

`bash scripts/port.sh` alone builds the program without decompiled functions.

## Licence
Our own code is CC0 ([LICENSE](LICENSE)), like the decompilation. That does not cover other
people's work, which is listed with its licences in [THIRD_PARTY.md](THIRD_PARTY.md). This project is not connected to the game's owners.
