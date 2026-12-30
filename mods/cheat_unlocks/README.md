# Cheat-unlocks mod (PC and 3DS port)

What a cheat of the menu unlocks is there while you play and isn't saved. When the game gives you the same thing, it is saved from then on.
All addresses are v2.2.0's. Made 2026-12-28.

| Held back | Not held back |
|---|---|
| characters and EX Fusions, "met" battle fusions, clothing, training, Dragon Balls | energies, levels, moves (also those in the Special Move Storage) |

The Save Editor, the QR codes and characters that join by a mod are no cheats: what they give is saved. The cheat "Keep what cheats unlock"
takes all marks off, then everything is saved for good.

## How it works
* **Marks:** `cheats/lua/library.lua` marks what a script unlocks. A character has its mark in its own entry (+0xE, always 0 in the game: 0x80, 0x40 if
  it had a place in the list, and the flags from before), the rest is in the field 9730FEAD of character.jprm, 0x9F0 bytes the game never touches. So saved states have the marks too.
* **Saving:** 0x5019F0 copies the fields of each of the four save files into a buffer and asks 0x156D18 for its checksum. There the marked things
  are taken out of the buffer, and the marks with them. The game's own memory isn't changed.
* **A character that is taken out** loses the flags the cheat added, leaves the teams of the copy (the hero takes the place of the last one), and the order
  numbers close up, as the next character gets the number of those that are there. Experience and moves stay, a real recruit sets them anew.
* **Earned after all:** 0x42D678 (owns a character) and 0x42ABA8 (clothing) take the mark off. Training needs nothing: the game works it out again
  from its counters.
* **An EX fusion made with a marked character** is marked too. The other member is free again at the next load (`mods/ex_fusion_release`).
* **Somebody the hero or the free fusion is fused with** is saved all the same, as the created character's record names them.
