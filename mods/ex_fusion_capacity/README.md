# EX fusion capacity

The game collects the EX fusions a character takes part in (0x5929B4) in arrays of fixed size and never checks them. Every new character
can fuse with the created hero, so a bigger roster runs over them.

| | The game | With this mod |
|---|---|---|
| The created hero | 344, "done" marks for 352 | 2496 in the American v2.2.0, 688 in the other versions |
| Everybody else | 10 | 344 |

`loader/character_limit.rs` has the same numbers and leaves out what is too much.

| Function (v2.2.0) | Now |
|---|---|
| 0x590F40, 0x42B060, 0x592590 | is it done, mark it, have these two fused: from the table, without an array |
| 0x42FF08, 0x590824, 0x3E7AA0 | the fusion of a pair, who fuses with the hero: the same |
| 0x5929B4 | stops at the array's size; done fusions and those with owned partners go in first |
| 0x3D659C | the fusion screen gets the hero's whole list, in the memory of a cache that nothing uses any more |

**"Done" marks:** the first 352 of the hero's fusions keep the game's own marks. The others have theirs at the partner, in a byte of his
entry in the save that the game leaves at 0 (+0xD; bit 0 = first created character, bit 1 = second). It never gets into the game's own
save files, `ex.jprm` has it (`docs/saves.md`).

**Not exact:** the small marks in lists that say somebody can fuse, or can do so for the first time, look at no more than 344 of the hero's fusions.
