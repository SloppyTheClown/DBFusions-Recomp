# What has to be done first

The game asks only for a level before somebody has a move. A mod package can ask for more (`"needs"`, [mod packages](../../docs/mod-packages.md#what-has-to-be-done-first)):
`loader/unlocks.rs` checks it and writes it as `FUSIONS_NEEDS`, this mod answers whether it is met. All addresses are v2.2.0's.

| Asked | By | When |
|---|---|---|
| `fusions_needs_met` | `mods/battle_forms` | a battle starts and a fighter would get the form or move |
| | `mods/learned_moves` | the teaching lists ask whether a character can learn a move |
| 0x484C34 (battle, move, who uses it, on whom, ..) | the game's move menu and the computer's choice of a move | `in_form` and `hp_below`: 0 means it can't be chosen now |

* Everything is read from the events and the owned characters in the game's memory, as the game's own functions read them (named in the source). Nothing is written.
* The progress of the player counts neither for the other side nor in a multiplayer battle, where both games have to come to the same answer.
* A need that can't be read is never met.
* A character that joins on its own waits in `joins.needs_met` of `cheats/lua/library.lua`, which knows the same letters.

`FUSIONS_OVERRIDE=original` keeps the mod out, `FUSIONS_FORMS_LOG=1` says which need isn't met.
