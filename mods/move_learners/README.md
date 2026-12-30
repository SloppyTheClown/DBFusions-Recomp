# Teachable Characters without the wait

"Special Move Storage" stood still for about half a second (28 to 30 frames) at every move the cursor came to. With the mod it is 4 to 6
frames. The list is the same. Asked for on 2026-12-26. All addresses are v2.2.0's.

* **Why it was slow:** 0x3CFD94 (the page's list) and 0x3CFD34 (one character) ask all 0x440 characters. For everyone who isn't in the team
  0x3A0BDC builds a complete character (0x423A44), 0x58A3E8 asks it and 0x3A0C70 throws it away.
* **What the mod does:** who can't learn a move is known from the game's tables. Only those who may be able to are asked, the game's way.

| Table (character manager, *(0x6FC1D0)) | Holds |
|---|---|
| +0x304, rows of 0x88 | who learns which 16 moves at which level |
| +0xE8 and +0xEC, rows of 0x4C | EX fusions: result, both parents |
| +0x300, rows of 0xC | a move that two others make together. 0x410DB4 takes those two from the rows of a fusion's parents |

* The hero and other ids with rules of their own (below 2, from 0x30000 on) are always asked.
* Also in the console build since 0.3.2 (`console/README.md`): the same lists for nine moves, no standstill left in the emulator (4 to 6 frames before).
* `FUSIONS_LEARNERS=0` or `FUSIONS_OVERRIDE=original` keeps the mod out, `FUSIONS_LEARNERS_LOG=1` says how many are asked for each move.
