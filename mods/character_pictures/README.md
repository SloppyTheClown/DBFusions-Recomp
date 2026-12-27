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

## Sharp portraits
The game's own icons are photos of this kind too, 48x70 pixels each. With Settings > Graphics > "Sharp character portraits" the port has the game take them again (`loader/portraits.rs`):
1. While a menu or the title screen is open, `fusions_portrait_want` gives this mod the next look. The icons on the screen go first, then the Character List's order. A photo takes about a second.
2. Zakuro draws it at the resolution set, up to 8 times the console's, and keeps that large picture (`photo.rs` in zakuro-gpu) when the mod reads the small one.
3. The magenta is taken out, the icon's part is cut out and saved in `<data>/portraits` as `<look>_<state>_<times>.png`. The state changes with the look and with mods that replace models.
4. The picture stands in for the icon with the same pixels, as one of a texture pack would. A texture pack's own picture goes first, and so does an icon that a mod brings.

The icons show the standing pose at its first moment: pose 0, motion 0, with sex and build from `base_param.bin` (+8, +9). With that the photos of all 1,034 characters match their icons.
The hero and the fusions made in the game have no icon file; the game photographs them itself, and those were sharp before.

## What it has to look out for
* The photo's texture is freed right after the photo. One that stays in the game's memory until the scene changes cuts the free memory in
  two, and the next scene can't load.
* No photo while a scene is closing, or before the tables of body parts are loaded.
* A picture file has identity numbers in its header (+0x20, +0x24, +0x28). Two pictures with the same numbers drawn after each other both
  show the first one, so each made picture gets its own.

A line of `wanted.txt` can carry six more numbers: size, body class, standing pose, second pose, motion, gender (-1 keeps the look's own).
The mod writes them into the model and the character before the photo's motions start. A photo with a pose waits 180 game frames
(3 seconds) before it is taken, so the stance has played on: at its first frame many stances look the same. The loader used this for
its pose and body lists until 2026-12-22; it draws those itself now (`loader/character_preview.rs`), nothing asks for it at the moment.

It takes no photos in a battle: the portraits on the battle's timeline are photos too, and ours kept them dark.
It takes no portraits in Character Creation and in the first 1.5 seconds of any menu page, and gives up one that is under way: a page that
loads a 3D model of its own at the same moment could make the game stand still.

`FUSIONS_PICTURES` is the folder with the list (`wanted.txt`) and the photos, `FUSIONS_PICTURES_LOG=1` tells what it does,
`FUSIONS_OVERRIDE=original` turns it off. Nothing is written to the save.
