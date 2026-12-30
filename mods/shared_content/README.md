# Shared content mod (PC port)

Players in a room don't need the same mods: battles and trades use only what everyone in the room has. All addresses are v2.2.0's.
Made 2026-12-27.

## What it does
* A team with a character, look or move that somebody in the room lacks can't be chosen for a multiplayer battle, and a message says why.
* A transformation that isn't shared is off in battles with others.
* A special move that isn't shared isn't offered in a trade.

Alone, or when everybody has the same content, it does nothing. `FUSIONS_OVERRIDE=original` keeps it out, `FUSIONS_SHARED_LOG=1` writes up
to 100 lines of what it does to stderr.

## How
`loader/shared_content.rs` compares the game's tables as the mods leave them with the game's own and lists what differs, each with a hash.
The members of a room pass these lists on (since version 2 of the room), `runtime/scripts.rs` looks for differences every 30 frames and gives the
result to this mod in `FUSIONS_NOT_SHARED`.

| Function | What the mod does there |
|---|---|
| 0x3EA808 | the game's check of a team (cost, five members): also no when the team isn't shared. Not when it asks for any team at all (-1), as "Multiplayer Battle" does before anybody was met |
| 0x158EE0 | our text in the message that follows |
| 0x503854 | a team arrived: the other install's numbers of added characters and parts become ours (`FUSIONS_THEIR_NUMBERS`) |
| 0x588CC4, 0x588A28 | the number of a character's moves and the move at a place, only as the trade's pages ask for them |

`mods/battle_forms` asks `fusions_form_shared` before it gives a transformation.

On a 3DS `console/shared.c` does the comparing: the list of the build is put in by `build_code.py --content`, the other player's is read as it comes in.
`console/lua_host.c` asks which teams (`shared.teams`), only while something differs. Test of the comparison: `tests/console_shared_test.py`.

## Known
* An added character or part of a look is the same when the mod's id, its version and the key in the mod are. Its number may differ: each
  install hands them out in its own order (`slots.json`). Someone with another version of the mod counts as without it.
* Changes that are only looks (names, pictures, colours) don't count.
* Cheats don't run in a room (`runtime/scripts.rs`), so they aren't compared.
* Not compared: changes to the EX fusion table, and a `root.jarc` in the folder for loose files, which counts as
  the game's own.
* With more than two people in the room, everyone has to have it.
* Rooms of versions before this one can't be joined.
