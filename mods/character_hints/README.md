# Character hints

A character on the Character List that the player hasn't met is only "???". Below that there is now a hint: which floor or timespace hole
to recruit them on, which mission gives them, which two make them as an EX Fusion and what it needs, a QR code, Shenron, and so on.

`character_hints.c` holds the texts and gives one out by its number. `mods/character_numbers` puts it on the screen, as it already
works on the same page. Characters that mods add say "Added by a mod."; for those a fusion makes it says which two.

The file is made by `make_hints.py` from a table of every source of every character, read from the game's files (not in this
repository). The texts are packed in pairs of letters, 29 KB instead of 79. They are English in every language of the game.
