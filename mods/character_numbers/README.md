# Character-numbers mod (PC port)

Shows a character's number, "No.0043", at the top right of the profile box on the Character List's top screen. It is the same
number as on the dark cards of the list, also for characters that mods add. All addresses are v2.2.0's. Made 2026-12-19.

## How it works
* The profile page has no text to spare, and making a new one would need the game's layout files. The same screen has a text that is
  only used while no character is shown, `Text_nolist` ("There are no characters to sort", screen +0x24). The mod moves it into the
  box `Null_profile` (screen +0x78) and writes the number into it.
* Before the game shows "no character" the text goes back to its old place with its old letters. What it was like is kept in the unused
  second half of the text's own 0x200 letters, so nothing outlives the screen.
* Overridden functions:

| Address | What it is |
|---|---|
| 0x3AD018 (screen, player, not met) | fills the profile with name, race, gender, description |
| 0x3ADA5C (screen, player, ...) | shows a character, or none when the player is 0 |
| 0x3AE860 (screen, index, ., ., say when empty) | the same by index, -1 for none; the Character List uses this one. It writes the "???" of characters that the player hasn't met itself |
| 0x3AD320 (screen, page) | not changed: the functions we call return here, because code.bin has no lone `bx lr` left for it |

* A character you never met has "???" as the profile. The mod writes under it where to find that character, from `../character_hints`.
* Nothing is written to the save. `FUSIONS_OVERRIDE=original` turns it off. There is no switch in the mod loader.
