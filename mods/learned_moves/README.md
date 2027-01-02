# Learned moves of mods

A move of a mod package with `"learned": "slot"` or `"fusion"` ([mod packages](../../docs/mod-packages.md)) is taught like a move of the game and takes one of
the three slots. The loader adds its rows to the game's tables and gives the storage the C version once; this mod does the things that are no
table. All addresses are v2.2.0's.

| Function | What the mod does there |
|---|---|
| 0x58A3E8 (character, move) | yes for the characters and levels the package names, and for a fusion with one of them in it. Also for what two moves make together (`mods/move_fusions`) when one of the two in the fusion can learn the first and the other the second. The teaching lists ask it |
| 0x58A424 (object, level, move) | the same for StreetPass and Mimicry. 0x58A3E8 runs on into it without a call, so both are needed |
| 0x58B510 (storage, move) | yes for every row of `ex_skill_param` from 495 on, so that 0x41DA94 never sets their "ever owned" bit: there is room for 17 more bits, then the storage's count comes |

`mods/move_learners` lets these moves through to the game, its table of learners doesn't know about them.

The save's four files never hold them: `loader/ex_save.rs` keeps them in `ex.jprm` ([saves](../../docs/saves.md)).

Not known yet: which function moves a traded move between two players. Until it is found a mod's move must not be offered in a trade.
`FUSIONS_OVERRIDE=original` keeps the mod out.
