# Battle forms mod (PC port)

New transformations for battles, added by mod packages (`"type": "transformation"`, `docs/mod-packages.md`). All addresses are v2.2.0's.
Made 2026-12-22.

## What it does
A package names a transformation, who can use it, its boost, and how the fighter looks: another hair, colours for hair, eyes and
aura, other clothes and parts (for everybody, by what is worn, or for one character), another effect as aura, a white label over the
head like "SS2", and a gradient, colours that aura and body run through ("rainbow" is one). The game has room for four.
Without such a package this mod does nothing. `FUSIONS_OVERRIDE=original` keeps it out, `FUSIONS_FORMS_LOG=1` writes up to 200 lines
of what it does to stderr.

## How
The game has six transformations, the "levels" 0 to 5 of one status effect. Only level 0 (Super Saiyan) is ever learned, and level 5
is refused, so `loader/battle.rs` turns levels 1 to 4 into the forms of mods: move, texts, Ki, boost and turns are rows of the game's
tables. What is no table is here; the loader passes it in `FUSIONS_FORMS`.

| Function | What the mod does there |
|---|---|
| 0x42ECA8 | gives the move to its characters when a battle starts, with the two calls the game uses for "Fusion" |
| 0x40B510 | hair, hair colours and eyes of the form instead of Super Saiyan's |
| 0x500D54 | the form's own aura effect, or none, where the game asks for Super Saiyan's |
| 0x4B285C | going from one form to another: the game takes the old one off first, and its "back to normal" would undo the new look |
| 0x479208 | colours of the aura and of the shine on the body |
| 0x55E2D0 | 30 times a second: the gradient on the body, and which effects belong to the aura |
| 0x55FF54 | gradient: colours an effect's particles right before they are drawn |

Each particle can be further in the gradient than the one before it ("spread"), by its place in the effect's ring. Until 2026-12-31 the rainbow took a
particle's age (+4) for its number and gave it another colour at every frame: the aura flickered.

Fusions in battle (`"type": "battle_fusion"`) need no code: they are rows in a table of the game.

## Known
* The cutscene is Super Saiyan's, with its golden light.
* Enemies who are one of the form's characters have the move as well.
