# Show-added-characters mod (PC port)

Why characters of mod packages are in the Character List without having them. All addresses are v2.2.0's. Made 2026-12-19.

* The list builder **0x381398** drops every index above 0x3FB unless the character is owned (0x58F3B8) or **0x591654** says the EX
  fusion with that result was done (bit 5 of the owned entry). The cards (0x3AE860) and the "still dark" tests ask the same two.
* 0x591654 (manager, id) has six callers, all for showing: 0x3814B8, 0x382078, 0x3829D8 (list and its sorting), 0x3AEB7C (card),
  0x3EAA64 (dark card), 0x3EBC04 (names in a list of conditions). Fusion rules and cheats use 0x591660, the code right behind it.
* The mod answers yes there for ids 0x4580 to 0x8FFF whose record has a list number. Teams and other lists of characters the
  player has filter by owned (0x380D68), so an added character is not in those until it joins.
* What a fusion makes is listed as well, dark until it was done, like the game's own (user, 2026-12-29; left out from 2026-12-24 to then). A fusion in battle (manager
  +0x2F0, rows of 0x8C, results at +8 and +0xC) can have several results with one name, one for each version of the two: only the first is listed.
* Nothing is written: a save made with it is the same as without.
