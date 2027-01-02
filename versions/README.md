# The game's other versions

Everything of ours names functions and data by their address in the American game with its update v2.2.0. The other regions, and the
game without the update, are nearly the same program compiled again: the functions are there, at other addresses. The port
is one program with the code of all of them: a function that is the same in several versions is in it once, and tables say where each
version has it. Our addresses are moved to each version.

| Version | What it is | Share of the American v2.2.0's code found in it |
|---|---|---|
| `2.2.0` | American, updated | |
| `eu-2.2.0` | European, updated | 99.5% |
| `jp-2.2.0` | Japanese, updated | 98.7% |
| `eu-1.0.0` | European without the update | 96.7% |
| `jp-1.0.0` | Japanese without the update | 90.9% |
| `1.0.0` | American without the update | 78.2% |

The player starts `DragonBallFusions.exe`. It looks at the files in `roms\` and takes the tables of the version they are. A version
that was left out of the build plays with Zakuro's interpreter: slower, without mods, cheats and the Save Editor.
Saves, mods and cheats are kept apart by region (the title id).

## How it is built
1. `bash versions/make_maps.sh` compares the versions' code (`map_addresses.py`) and writes a map of addresses for each. `by_hand.tsv` has the
   places it can't find, with the reason for each.
2. `bash scripts/port.sh` moves the addresses in the mods' C code for each version (`retarget.py`), translates them all and builds the
   program. It stops when a mod names an address that has no place in a version; a mod with the line `/* retarget: only v2.2.0 (USA) */` is left out of the others. Our decompiled functions are only in v2.2.0 (USA)'s code.
   How functions are found to be the same: `recompiler/src/all_versions.rs` and `recompiler/added/shared.rs`.
   `PORT_VERSIONS="2.2.0 eu-2.2.0"` builds only those; versions whose code.bin isn't there are left out.
3. The maps are also inside the program: `loader/version.rs` moves the addresses in the cheat scripts when they are read, a player's own too.

`offsets.tsv` lists the constants that aren't addresses but places in the game's structures, where a version has them elsewhere (only the
Japanese game without the update so far). The Lua scripts ask `game.version` for the same thing.

## When something is wrong in one version only
A map says where something is, not that it works the same there. `bash versions/diff.sh <version> <address> ...` shows how a function
differs, addresses aside. `diff_offsets.py` (same arguments as `diff_function.py`) shows only
the places with another number, also where a list of functions has a wrong end: run it on the functions a mod's struct offsets come from. `python tests/retarget_test.py <folder of the maps>` checks that every address in the mods is moved.
