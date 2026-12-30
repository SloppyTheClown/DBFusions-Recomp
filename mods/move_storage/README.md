# Special Move Storage

The game's storage for Special Moves holds 30, each copy in a row of its own. With this mod it holds 4000, and moves with the same name
are one row with how many there are of each grade: the game's own picture of the grade and "x2", only "x3" for those without one. Moves you have none of aren't listed.
A name with several different moves has a "+" in front. A (or a click) on it opens it: the moves come below it, indented, each a row of its own that can be taught
or erased, and A on the name closes it again. They also differ in what they raise, so there can be several of one grade. All addresses are v2.2.0's; the mod works in all six versions of the game.

## How it works
* The save has a list of moves, and the game's functions take a position in it. `move_storage.c` makes that position the number of a row, one for
  each different name and one for each move of an open name, and hands out the row's move, so the game's own pages work as they are. Names are told apart by their text's id.
* The page makes the pictures of all rows at once, and its memory ends between 30 and 100 rows. It gets a part of them, and the next part when
  the cursor reaches the end of that; it fades and fills again, as after erasing a move.
* The game can draw 40 pictures in texts at once (0x113CF0, made in 0x109DD4 at its start). 30 rows with up to 5 grades need more, or the counts lie on the names:
  the mod makes room for 152. A state saved without that still has 40.
* The list is scrolled to the cursor's row before the cursor is put there (0x13C9DC), or the cursor is lost after a change of part.

* "Teachable Characters" is made again for each row the cursor comes to, which took some pictures' time in the middle of the scrolling.
  `character_search.c` lets it wait until the list is there (0x3A72D8). A pressed meanwhile counts once it is there.

* The page has two search boxes of `character_search.c`: one for the names of the moves, one for the Teachable Characters. The page starts at its first row again when the search changes.

* **Motion (0x53F1AC):** the rows are the mod's own while they move: the list slides, and the rows at its edges are cut off where the
  list ends. Opening a name lets its moves come out from behind it while the ones below go down; closing is the same backwards.
* Opening or closing a name does not make "Teachable Characters" again (0x3A6FE4), as the move is the same one.

## The save
The game's own file keeps the first 30 moves, so the unmodded game and a 3DS can load it. The others are in `ex.jprm`
([saves](../../docs/saves.md), `loader/ex_save.rs`).

## Tests
`python tests/ex_save_port_test.py` for the save. In the game: 30, 100, 300 and 1000 different moves were opened and paged through both ways, and with 1754 moves
opening and closing names and choosing a move of several were tried in both screen modes.
