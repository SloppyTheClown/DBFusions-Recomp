# Battle forms mod (PC port)

New transformations for battles, added by mod packages (`"type": "transformation"`, `docs/mod-packages.md`). All addresses are v2.2.0's.
Made 2026-12-22.

## What it does
A package names a transformation, who can use it, its boost, and how the fighter looks: another hair, colours for hair, eyes and
aura, a white label over the head like "SS2", and "rainbow" for an aura that goes through all colours. The game has room for four.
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
| 0x479208 | colours of the aura and of the shine on the body |
| 0x55E2D0 | once per frame: the rainbow on the body, and which effects belong to the aura |
| 0x55FF54 | rainbow aura: colours an effect's particles right before they are drawn |

In a rainbow aura every second layer of flames stays in the form's own colour. With a hue on every layer they mix to a pale grey.

Fusions in battle (`"type": "battle_fusion"`) need no code: they are rows in a table of the game.

## Known
* The cutscene is Super Saiyan's, with its golden light.
* Enemies who are one of the form's characters have the move as well.
