# Saves and ex.jprm

The port keeps saves readable by the unmodded game. `user/savedata/00040000001AA900/` holds:

| File | What |
|---|---|
| `system.jprm`, `game.jprm`, `character.jprm`, `network.jprm` | the game's own four files, in the original size and layout, with only values the unmodded game knows |
| `ex.jprm` | everything that needs mods: added characters, teams with them, their "seen" marks, and which characters the hero fused with beyond the 352 the game has marks for, and the stored Special Moves after the first 30, and the moves of mods in slots and the storage. Only there if the save has such things |

Moves of mods that are learned into a slot ([mod packages](mod-packages.md)) are never in the four files: there the slot is empty and the
storage lacks them. With the mod they come back. If you filled the slot in the meantime, the move goes into the storage instead, and if that is
full it waits in `ex.jprm`. While the mod is off, what belongs to it is kept there too.

A value the unmodded game can't hold keeps its last compatible value in the four files. Loading with the mods puts the real one back.

The game without its update can't load a save made with it. The port notices that at the start and offers to put the save into
`<data>/save_backups/<date and time>_with_update/` and begin a new one. To use the old one again, add the update and copy it back (below).
The folder is `00040000001AA900` for the American game, `00040000001AAA00` for the European and `0004000000196D00` for the Japanese one.

## Copying a save
* To another PC: copy all the files in the folder, with the game closed.
* Without `ex.jprm` the save still works, only the modded part and the stored moves after the first 30 are missing.
* To a real 3DS: copy the four files only. The console's save archive has room for four. This has not been tried on a console.
* With `ex.jprm`, use the same mods on both devices: added characters are stored by number, so another set of mods can give a number to
  another character.

## Backups
**Automatic:** each time the game saves, and before the Save Editor changes something, the save is copied to
`<data>/save_backups/automatic/<date and time>/`. A copy made before the Save Editor's change ends in `_before_save_editor`. The newest
10 are kept; Settings > Saves changes the number, 0 turns it off. The files are written one after another, so a copy that is
seconds old is replaced instead of keeping half a save.

**From a 3DS:** DBFusions Updater backs up the save on the 3DS before every install, and when you press **Back up the 3DS save now** in the port's
Nintendo 3DS window. The copies are in `<data>/save_backups/3ds/<number of the 3DS>/<date and time>/` and on the SD card
([more](../console_updater/README.md#backups-of-the-save)).

**When mods add things:** when the mods bring other new parts, characters or fusions than at the last start, the save and `slots.json` (the numbers of the new things)
are first copied to `<data>/save_backups/<date and time>/`. Those copies are never deleted.

To go back: close the game, put the save's files
back into the save folder and `slots.json` into the data folder, **both from the same copy**.

## Playing with a prepared save
`python scripts/test_save.py use` sets your save aside and puts a prepared one in (default: just past the tutorial); `back` returns yours.
`--data <folder>` picks another data folder. Nothing is deleted. The prepared saves are in `saves/` of the `FUSIONS_ASSETS` folder, not in this repo.

## What the port does with it
* Played without the mods, `ex.jprm` stays as it is and is used again when the mods are back. Progress made in between is kept.
* An `ex.jprm` that is damaged, newer than the port, or from another save is not used. It is renamed to `ex_unused.jprm` when a new one has to be written.
* A save from before this change (only the 2048-character build made incompatible ones) is split when it is first loaded. The original is kept in
  `user/savedata/00040000001AA900.before_split/`.
* `user/savedata_work/<folder of the game>.versions` notes how the moves of mods were numbered at the last start, for a save that reached the
  save folder before it was split.
* `user/savedata_work/` is the copy the running game uses. It is made again from the files above at each start, so don't edit or copy it.
* The log has lines starting with `save:` that say what was done.

## For developers
`loader/ex_save.rs` does the work in the port, hooked in by the `0006` patch in `runtime/zakuro_patches/`. `modkit/ex_save.py` does the same as a command line tool
(`split`, `join`, `check`) and describes the format. Both must give the same bytes: `tests/ex_save_port_test.py` compares them, and
`tests/ex_save_learned_test.py` for the moves of mods (`--versions`: a file with their numbers).
