# Body types mod (PC port)

Character Creation's **Height** step becomes **Body Type** and lists every body the game's characters have, not only its four
heights. All addresses are v2.2.0's. Made 2026-12-21, first pass.

## What it does
The first step of Character Creation is called "Body Type" ("Choose your body type!"). Its list keeps the game's four heights at
the top and adds 15 more bodies under them: Fat Bottom, Small Girl, Chumbawumba, Stocky, Big And Muscular, Small Creature,
Big Boned, Child, Tiny, Giant, Fat, Very Fat, Short And Wide, Core Day, Gorilla. The loader's character editor uses the same
names. Behind each name are characters of the game with that body, "Core Day (Champa)". Their names are the game's own texts, so they are right in every
language; ours are in the game's six languages (English, German, Spanish, French, Italian, Japanese; [how](../game_texts/README.md)). Two bodies the game's characters have are left out of the list because they looked like the game's own Small and Huge
heights (size 5 class 0, size 3 class 2); the loader can still give them to a character.

A body is two values: the look's size (0-18) and the character's body class (0 normal, 1 heavy, 2 huge). The preview shows
both (`fusions_body_class`, put into the preview's character by [pose_options](../pose_options/README.md) through 0x537D8C).

The game started with `FUSIONS_OVERRIDE=original` does not have it, and the mod loader can switch it off (`body_types`).
`FUSIONS_BODY_LOG=1` writes up to 100 lines of what it does to stderr.

## How
The maker object keeps 200 rows for the height list and the game fills 4. The mod puts its rows after them, with their entries
(size and a text id of its own) and names in rows the game never uses, so they go away with the maker. It serves those texts,
and the step's new title and prompt, through the game's text lookup (0x170598). At the end of creation it writes the picked
body's class into the character's row before the game copies that row into the save.
