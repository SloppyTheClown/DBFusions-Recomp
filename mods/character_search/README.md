# Character search mod (PC port)

How the port's search box for the character list works, the game's list object and character records it uses, how to test it.
All addresses are v2.2.0's. Made 2026-12-19.

## What it does
While a list of characters is open, a search box lies over the top left of the bottom screen (One Screen: below "Sort"). Click it, press Ctrl+F, or press the left
stick in if that has no button of the game's. It shows how many characters are left. Enter, or the stick again, goes back to
the game with the search kept, Escape (or the x) empties the box and goes back. Opening a list starts
with an empty box. Nothing found: the game's own "There are no characters to sort."

* Every word typed has to fit the character **or one of the two characters it is a fusion of**: "gotenks", "goku piccolo".
* A word fits as a part of the name (no matter the case) or, if it is a number, as the number on the card: `5`, `#5`, `No.5`, `005`.
* Of a fusion made of a fusion only its own two members are looked at, not theirs.
* The game's Sort window still works, the search comes on top of it.
* Characters that are still dark cards are found too, so a search can give them away.
* Special Move Storage (`../move_storage`) has two boxes, one under the moves and one under the Teachable Characters, each with words of its own. Ctrl+F goes round them; the left stick goes from one to the next and then back to the game.
* EX fusions of the hero are left out: they change the hero for a time and have no card.

The game started with `FUSIONS_OVERRIDE=original` does not have it.

## The parts
| File | Part |
|---|---|
| `mods/character_search/character_search.c` | says when a list is open, filters it, has it built again |
| `recompiler/src/main.rs` (`CUTSCENES`) | joins the two: `search`, `set_search`, the hint in the box |
| `runtime/zakuro_patches/0007-Search-box.patch` | the box: `GameOverlay::search`, `menus.rs` `search_box`. Nothing in it is about this game |

## The list
Made by **0x382CC4** (pointer to the last one at 0x6FE16C), built by **0x381398**: all characters, the game's filters, then a
callback f(indices, argument), then the gaps are closed. The mod lends itself that callback for each build, and tells the call
from a normal one by memory alone, so states saved in between work.

| List | |
|---|---|
| +0x14 | character manager |
| +0x6E8, +0x6F0 | pointer to the indices shown (-1 none), their count |
| +0x70C, +0x710 | callback, argument |

| Owner | Update | List at | Built again by |
|---|---|---|---|
| page (made by 0x380688, 8 callers) | 0x3802E8 | +0x6D4 | word +0xE14 = 1, as after the Sort window; +0x2C is 2 when shown |
| panel (made by 0x3A744C, 2 callers) | 0x3A72D8 | +0xC | byte +0x740 = 1 |

## Characters
* Records: manager+0x78, 0x54 each. +0x00 id, +0x4C number on the card. The limit is read from the instruction at 0x58FE3C, so
  programs of `../character_limit` work.
* **Name:** +0x18 is the CRC-32 of the name's key without its ending; continued with `_forEX` it is the message id of the full name.
* The hero is system record 0xC (index limit + 0xC in the list), id 0 or 0x30000, name in manager+0xC2C, card No.000.
* EX fusions: object at manager+0x2FC, table +4, count +8 (1004), 0x4C each: result, first, second. Normal fusions: manager+0x2F0,
  count +0x2F4 (10), 0x8C each: first, second, two results.
* Dead ends: the filter has no function of its own to replace, it is inlined in 0x381398; the record's name without `_forEX` is only "Goku".

## Testing
Without a window: `FUSIONS_SEARCH="goku;#12;zzzz"` searches for one after the other, 60 updates each, while a list is open;
`FUSIONS_SEARCH_LOG=1` logs to stderr (300 lines at most). With `tests/port_drive.py` from a state with the list open.
In the window: `tests/window_test.ps1`, steps `click:<x>:<y>` into the box and then a letter a step.
