# Skip-notifications mod (PC port)

How the port skips the notifications a new save starts with, the title scene's menu and page objects they are made
of, where the rewards are granted, how to test it. All addresses are v2.2.0's. Made 2026-12-18.

## What it does
On a new save the update shows about 30 pages before the title screen (feature pages, "You got a reward!", "... has become
your ally!"). Start during them asks "Skip notifications?", the same prompt as `../skip_cutscene/README.md`. Yes closes every page
to the title screen; the rewards are still given. The game started with `FUSIONS_OVERRIDE=original` does not have it.

## The parts
| File | Part |
|---|---|
| `mods/skip_notifications/skip_notifications.c` | hook in front of 0x370E50: are notifications on, and closing the top page |
| `mods/skip_cutscene/skip_cutscene.c` | `fusions_cutscene_frame` returns what to ask about: 0 nothing, 1 cutscene, 2 notifications |
| `recompiler/src/main.rs` (`CUTSCENES`) | the text for each, and `hurries` |
| `runtime/zakuro_patches/` 0003 and 0004 | the prompt shows that text; `GameOverlay::hurries` runs the game uncapped and without sound |

The game runs all its own steps between the pages, so the skip alone takes about 14 s of page transitions (measured: title
at frame 1900 from 1060). That is why the port fast-forwards while it lasts.

## Menu (title scene)
Object with vtable 0x6D8834, update **0x370E50** once a game update, pointer at 0x6FD868. Depth +0x508; entry i at i*0x18: page
pointer +0x448, page hash +0x44C.

Every page: +0x18 menu, +0x24 argument, +0x2C state (2 shown, 3 leaving, 7 leaving for a page on top), +0x30 target hash,
+0x38 exit kind (1 back to a hash, 2 switch, 3 close), +0x39 exit animation, +0x3C 12 layout pointers.
Vtable +8 update, +0x24 activated (also when the page above closed), +0x28 setup.
* Close: **0x3F2FC4**, only in state 2: state 3, animation 2, kind 3, and byte +0x118 of each layout &= 0xD7. Back to a hash:
  0x3F2948. 0x3F3494 runs the leaving states.

## Pages
| Page | Vtable | What |
|---|---|---|
| 0xCCA336D1 start | 0x6DC6A8 | lowest; step +0x8C: 0 on to the title, 2 and 3 blocks of notifications. Sequencer 0x403568, goes on whenever the pages above it are closed. Seen flags: save+0x3B48, +0x3B49 |
| 0x3FF5896C message | 0x6D8850 | update 0x372C84; +0x379 = 1 ends it with all its parts, its own way |
| 0x18CBF136 reward | 0x6D95EC | steps through 0x39B0B0; **step 4, 0x39AC40, adds the allies** with 0x423DC8(party, id, flag) before it opens the ally page |
| 0x112E6FCF banner | 0x6DA7A0 | "You got a reward!", update 0x3C2B7C; argument+8 exit kind (0 close) |
| 0x837920D1 allies | 0x6D9A10 | update 0x3A1BC8; state +0x4DB8, index +0x4DBC, argument+0x18 count, +0x1C ids. Adds 1 to counter 17 for each ally it shows |
| 0xA0DD03DA maximums | 0x6DAA58 | its setup 0x3C7CD4 raises the maximums |

* Save object = *(*0x6FCDF4 + 0x4988). Counters: save+0x327C, a word each, added to by 0x4F33FC(id, n).
* Party = *0x6FC1D0; owned table = *(*(party+0xC30)), 0x10 each.
* The allies page jumps to its last ally, and the mod adds the ones not shown to counter 17 itself.
* Dead ends: the DLC scene (vtable 0x6DE6BC) and the login bonus screen are not these pages. 0x58FFF4 only looks an ally up.

## Testing
`FUSIONS_SKIP_LOG=1` logs to stderr. `FUSIONS_SKIP_NOTIFICATIONS=auto` skips without asking, `=<n>` from the n-th update on.
Headless from a state just before them (`d_early.st`, frame 1000 of a button-mashing run on no save), `tests/port_drive.py` with
`mem=` on the save object (0x10000 bytes), the party and the owned table (0x6000 bytes); `tests/notes_save_diff.py` compares the
dumps.
