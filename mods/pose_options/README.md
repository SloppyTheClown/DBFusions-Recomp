# Pose options mod (PC port)

The hero's **standing pose**, **second pose** (motion 0x27) and **victory pose** can be chosen in Character Creation and changed in the Changing Room, which also
gets the hero's **hairstyle** and **hair color**. All addresses are v2.2.0's. Made
2026-12-21; second pass the same day moved it from an overlay panel into the game's own menu.

## What it does
The Changing Room's "Select part to change!" menu gets five more buttons under the clothing and colour ones: **Hairstyle**, **Hair Color**, **Standing
Pose**, **Second Pose** and **Victory Pose**. The two for hair are the pages of Character Creation, which the room can open as well; face, eyes, skin and body
stay with Character Creation (the Dragon Balls start it again). Character Creation's own menu has the three poses behind its last button; it shows five rows,
the sixth comes by scrolling. The names are in the game's six languages. They are the game's own buttons (same graphics, highlight and sounds). Each opens a list page like
the clothes picker, with the game's 49 pose names (Victory Pose: Default, Victory (male), Victory (female) and 48 poses). Moving through the list shows the pose on the preview; on the Second Pose
and Victory Pose pages the preview plays that pose. A picks the pose you are on and writes it into the hero (both save rows and the live
character); B leaves the page and puts the old pose back, as the clothes picker does. Save in the game (START/OK in the room) to keep it, as with any change there.

The game started with `FUSIONS_OVERRIDE=original` does not have it, and the mod loader can switch it off (`pose_options`).
`FUSIONS_POSE_LOG=1` writes up to 120 lines of what it does to stderr.

## How (`pose_options.c`)
* 0x3697C0 (room steps): in the room (maker mode 2) the step list gets three more entries of kind 0 and the kinds 2 and 3 (hair) of Character Creation, whose own list gets the three poses, which the game draws as
  "part_vari" buttons.
* 0x368FDC (button press): a press on one of our buttons opens our page: the maker's height page (rows at +0x4F4), filled with
  49 pose rows instead of heights; closing it writes the pose and puts the height page back as it was.
* 0x13CC0C / 0x3EAC74 (texts): our button labels, page prompt and row names.
* 0x400B68 / 0x400FAC (row picked): keeps the body size; a new pick writes the live row and reloads the model one frame later.
* `fusions_pose_motion` (called from `character_pictures`' 0x42EA28 hook): on the Second Pose page the preview plays motion 0x27.
* 0x537D8C (in `character_pictures`; copies a character for its model) calls `fusions_creation_character`: the preview gets the body and poses chosen so far.
* 0x42C4D4 (in `body_types`; end of creation) calls `fusions_pose_finish`, which writes them into the new hero.
* 0x3FE2C8 (back to the choice of a race): the choices are gone there, as the game's own are.
* No Zakuro patch: the overlay panel of the first pass (patch 0013) is gone.

## Victory pose
Only the player's own character does a victory pose after a won battle; the Changing Room and the save editor's "Victory pose" (My Character) choose it: the
game's own, the men's, the women's or one of the 48 poses. It is kept in byte +0x4E of the hero's two rows, which is 0 in every row
of the game and read by nothing, so a save stays usable in the original game.
* 0x409EF8 (gives a battle character its poses from its row): remembers the choice of the hero.
* 0x409FBC (the callback that turns a motion into a clip): answers motion 0x15 with the chosen clip for the hero.
* Known limit: the choice is read when the battle starts; a save state loaded in the middle of a battle has the game's own pose.
