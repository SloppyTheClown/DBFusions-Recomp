# Character-pictures mod (PC port)

Makes the small picture on the cards of the bottom screen for characters that mods add. The game's own pictures are files drawn
beforehand (`ui/picture/char_icon_%04u.jtex`), so a new character has none. All addresses are v2.2.0's. Made 2026-12-19.

## How it works
1. The mod loader gives the port a list of looks without a picture (`loader/pictures.rs`).
2. The game has a photo function of its own, used for the player's character (object at scene context +0x2A0C, stepped by 0x38B79C).
   While it has nothing to do, the mod lets it take a photo of each look on the list, one after the other.
3. The photo's background is a magenta that no character has. It is taken out again when the photo becomes a picture file.
4. The photo is saved as `<data>/character_pictures/<look>.rgba`, 96x160 pixels. The next time the game reads that character's picture the
   loader makes it from the photo. Until then the card shows the character the new one is based on, usually only in the first minute after
   installing a mod.

## What it has to look out for
* The photo's texture is freed right after the photo. One that stays in the game's memory until the scene changes cuts the free memory in
  two, and the next scene can't load.
* No photo while a scene is closing, or before the tables of body parts are loaded.
* A picture file has identity numbers in its header (+0x20, +0x24, +0x28). Two pictures with the same numbers drawn after each other both
  show the first one, so each made picture gets its own.

The loader also asks for photos of one game character (No. 74 Bardock) in every pose and body, for its pose and body lists. A line
of `wanted.txt` can carry six more numbers for that: size, body class, pose, second pose, motion, gender (-1 keeps the look's own).
The mod writes them into the model and the character before the photo's motions start. A photo with a pose waits 30 game frames
(about half a second) before it is taken, so the stance has played on: at its first frame many stances look the same.

`FUSIONS_PICTURES` is the folder with the list (`wanted.txt`) and the photos, `FUSIONS_PICTURES_LOG=1` tells what it does,
`FUSIONS_OVERRIDE=original` turns it off. Nothing is written to the save.
