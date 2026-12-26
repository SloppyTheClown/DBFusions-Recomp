# Pose options mod (PC port)

In the Changing Room the hero's **standing pose**, **second pose** (motion 0x27) and **victory pose** can be changed. All addresses are v2.2.0's. Made
2026-12-21; second pass the same day moved it from an overlay panel into the game's own menu.

## What it does
The Changing Room's "Select part to change!" menu gets three more buttons under the clothing and colour ones: **Standing
Pose**, **Second Pose** and **Victory Pose**. They are the game's own buttons (same graphics, highlight and sounds). Each opens a list page like
the clothes picker, with the game's 49 pose names (Victory Pose: Default, Victory (male), Victory (female) and 48 poses). Moving through the list shows the pose on the preview; on the Second Pose
and Victory Pose pages the preview plays that pose. A picks the pose you are on and writes it into the hero (both save rows and the live
character); B leaves the page and puts the old pose back, as the clothes picker does. Save in the game (START/OK in the room) to keep it, as with any change there.

The game started with `FUSIONS_OVERRIDE=original` does not have it, and the mod loader can switch it off (`pose_options`).
`FUSIONS_POSE_LOG=1` writes up to 120 lines of what it does to stderr.

## How (`pose_options.c`)
* 0x3697C0 (room steps): in the room (maker mode 2) the step list gets three more entries of kind 0, which the game draws as
  "part_vari" buttons.
* 0x368FDC (button press): a press on one of our buttons opens our page: the maker's height page (rows at +0x4F4), filled with
  49 pose rows instead of heights; closing it writes the pose and puts the height page back as it was.
* 0x13CC0C / 0x3EAC74 (texts): our button labels, page prompt and row names.
* 0x400B68 / 0x400FAC (row picked): keeps the body size; a new pick writes the live row and reloads the model one frame later.
* `fusions_pose_motion` (called from `character_pictures`' 0x42EA28 hook): on the Second Pose page the preview plays motion 0x27.
* No Zakuro patch: the overlay panel of the first pass (patch 0013) is gone.

## Victory pose
Only the player's own character does a victory pose after a won battle; the Changing Room and the save editor's "Victory pose" (My Character) choose it: the
game's own, the men's, the women's or one of the 48 poses. It is kept in byte +0x4E of the hero's two rows, which is 0 in every row
of the game and read by nothing, so a save stays usable in the original game.
* 0x409EF8 (gives a battle character its poses from its row): remembers the choice of the hero.
* 0x409FBC (the callback that turns a motion into a clip): answers motion 0x15 with the chosen clip for the hero.
* Known limit: the choice is read when the battle starts; a save state loaded in the middle of a battle has the game's own pose.
