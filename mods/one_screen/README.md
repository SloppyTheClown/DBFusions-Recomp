# One Screen mod (PC port)

With only the top screen shown (One Screen, F2) the menus below are rearranged so that both screens' content fits on that one, and
they can be clicked there. What there is to pick or press is always at the left or right edge of the screen, beside the box of a text when there is room
(the Tips List, in the middle, is the exception). While you move around, the map is in its corner. Every other arrangement leaves the game as it was.
All addresses are v2.2.0's. Made 2026-12-23.

## What it does
* **Start of the game:** "No initialized save data detected" (a new save waits for a button there), "Saving..." and "Loading save data" are shown on
  the top screen, which is black then.
* **Start page:** "Press Button To Start!" is between the logo and the copyright. While notifications are up it waits behind them.
* **Notifications after loading:** what the bottom screen has then (black, clouds, a waiting star) is never drawn. For a new ally the
  line "... has become your ally!" is above the character's name. Texts, name and values have three quarters of their size.
* **Messages** of the bottom screen that wait for a button ("Save complete.") are shown here too.
* **Main menu, Options** and the title's other pages: on the top screen, without the logo behind them.
* **The back button** is in the lower left corner of every page, where the game has it on the bottom screen (`place_back_button`); right above the box when someone speaks there.
* **Character creation:** the whole menu (race, gender, parts, lists, colors) is between the title and the race's description, left of the
  character. The description is a little smaller, the character a little further right. The colour panel goes to the same place.
* **Photo Fusions:** both characters are smaller and on the left, the choices on the right, Piccolo's text below. The title's star is small there,
  so it covers nobody (the game draws those characters before every flat picture, they can't be put in front of it).
* **Multiplayer room and Change Title:** the character on the left in its own size, the profile on the right with the list below it.
* **After an online battle:** the figure at the left edge in its own size, the profile in two columns at the top beside it, below that the points with "Next" at the lower right, then
  the choices of the Rematch Menu in the same place (`AFTER_BATTLE`). The winner's profile is another layout than the loser's, mirrored; both look the same here.
  The menu that comes up after it isn't drawn for its first picture, in which nothing has its place yet (`room_page_opens`).
* **Players Met:** the players in a card on the left; on the right when the chosen one was met, name, values and figure, with "Favorites" below the figure.
* **Changing Room:** like Character Creation, with the character in the middle of the free space.
* **Clothing Shop:** heading and choices on the left, the character on the right with the star under them. "Buy Clothing" shows seven outfits instead of five, energy needed and
  current energy at the lower right, no second heading. The character stands in the same place on both pages.
* **Every text box** on the top screen, of whatever page, has three quarters of its size and is in the lower corner of the side it has its tail on (`place_box`). The answers are beside or above it at the edge.
* **The question about the moves** after an EX fusion has a long list beside it (`fusion.lua`). The game draws the box of a question stretched out to that height, which looked bad,
  so `draws_list_card` draws a dark card with a gold frame instead, in both screen modes. A box counts as that one when it is far higher than wide (`DRAWN_OUT`, `DRAWN_OUT_HIGH`).
* **The turning star** of a conversation that waits for a button without a text is in the lower right corner (`fusions_one_screen_waits`).
* **Conversations and cutscenes:** the answers are beside the question's box, at the other edge of the screen; where a character stands there (creation, shop) above it at its own edge. Nothing else of a conversation's
  bottom screen comes along, whatever it is.
* **Pause Menu** and its pages (Team Member with moves, learning and forgetting them, Event List, Spec. Move List, Character List with its
  sorting, Training List, Options, Save): the lists beside or below what the top screen shows of the selected line, both smaller, some on a card.
  The Character List is one row over the whole width. The search box is right above it, on Special Move Storage right below the list, on Special Move Learning beside "Teachable Characters". Special Move Storage asks its
  questions in the place of the card, and the search box is gray meanwhile.
* **Warp:** the map as large as the picture is high on the right, the list of places on a card on the left, the floors above it.
* **Dragon Ball History:** the picture as large as it goes beside the list or, while a story is read, beside its text. **Y** puts the texts away and the picture
  alone fills the screen; Y again brings them back. It works in the list too, to look through the pictures. The story's text is as large as its card has room for,
  whatever the language (`fit_history`).
* **Adventure Bonus:** the three cards and everything behind them (characters and moves to choose from) in full size instead of two halves.
* **EX Fusion Machine:** the characters are one row along the bottom, the profile and the heading above it on the left, the model in the free
  space on the right. Picking the second person has the first one, the requirements and the energy to the right of the row. The tree of a
  first person who isn't the hero has a page of its own (376A86AC). The animation has nothing over it, and messages like "... learned!" lie on a
  straight band instead of the game's slanted window.
* **Battles:** everything of the bottom screen but its background. Your side's gauge and fighters are at the lower left, the enemies' at the lower right, both under
  the menu for the commands, which is smaller, as the order of turns is. The goal, its bar mirrored and drawn out to the edge, and the type triangle are at the top right with the battle's map in a
  radar below. In close-ups and under questions all of it is away, and a team's list while a notification of a passive skill is there. The map itself,
  small or large, shows nothing but the map.
* **Radar and map:** the field's map is in the game's own Time-Space Radar, half folded, in the top right corner while you walk or fly around. It floats a little and its lid moves with it. A click on it, the Y key (Settings > Controls) or the
  right stick's click makes it the large map, with "Help" and "Change View" to touch; the same, the game's back button in the corner or a click beside
  it bring the radar back. It is gone while the picture is dark, in conversations, scenes and menus, and from choosing a warp point until the new place is there.
* Changing the arrangement works at any moment, also with a menu open.

**All other pages** (Tips List, tournaments, 100-Man Fight, the quiz, Timespace Holes, Shenron's wishes, StreetPass, ...) follow one general rule: the top
screen's part goes to the left, the bottom screen's to the right, both smaller; a menu with nothing on the top screen goes to the right edge. A first
arrangement: pages get places of their own as they are looked at. `FUSIONS_ONE_SCREEN_REST=0` turns the rule off, then use F2 there.

The game started with `FUSIONS_OVERRIDE=original` does not have it. For tests without a window: `FUSIONS_ONE_SCREEN=1` acts as if only
the top screen was shown (`=0` never, `=<n>` until the n-th picture), `FUSIONS_SCREEN_LOG=1` writes up to 200 lines to stderr.
For a new arrangement `FUSIONS_SCREEN_DUMP=<file>` with `FUSIONS_SCREEN_DUMP_AT=<n,n,..>` writes the pages, layouts and panes of the open
menu and the list of things drawn at those pictures (`screen_dump.c`).

## How
| Part | Does |
|---|---|
| `one_screen.c`, 0x4F6C18 (draws a screen) | after the top screen's own things, draws the bottom screen's menus into the same picture, without their background. Meanwhile the bottom screen has the top one's flat camera and width: pictures beside the width are left out |
| `one_screen.c`, 0x546824 and 0x546B1C (add a flat picture, with and without a texture) | the game rounds every corner to whole pixels of the console; on a page made smaller that puts pictures that belong together up to a pixel apart (the ki orbs and their holes). No rounding while the menus or battle panels are on top |
| the same hook, for the bottom screen | draws nothing in a frame whose top screen had its menus: the game's table of flat pictures has no room for them twice |
| `PLACES` in `one_screen.c` | the panes to move: page, layout, pane, the game's own place and ours. Written before each update of a menu, or taken back |
| `fusions_one_screen_message` | a message of the start is up and the top screen draws no scene: the port shows the whole bottom screen there |
| 0x446194 (updates the task "FieldCharaRadar") | the field's map is running |
| 0x3EA0E0 (makes the shop's outfit list) | seven lines instead of five with One Screen (+0x408 of the list), the scroll bar as high (`set_scroll_height`). Switched off with the page open, the seven are shrunk to the room of five until it is opened again |
| `place_box` | finds a text box by its panes (`PartRoot_0/Button_0/HorizontalBar_0/Null_message`), not by its name: the quiz has boxes of its own |
| `place_answers` | finds the lowest answer shown and puts them all right above the box of the question, however many there are |
| `fusions_one_screen_search_place` | tells the port where the search box goes: 1 = its upper edge is there, 2 = its lower one, 4 more = it waits, gray, 8 = not shown |
| `HISTORY_ART`, `HISTORY_STORY` | pages of our own making: History with its texts away, and with a story open. `PLACES` and `BACKDROPS` treat them like the game's pages |
| `turn_question_box` | the box of a question over a bottom screen page is mirrored, its round end at the screen's left edge |
| `scale_depth` | a pane with a 3D model, in it or up to eight panes below it, needs its depth made smaller too (bit 0x40 at pane +0x2BC). Without it the characters changed their shape as they turned |
| `NOT_BEGUN` in r12 | the host can stop the game at the first instruction of the function we call, whose address is also where our call returns to. With the mark still there it has not run yet. Without it the picture stayed black: the flicker of 2026-12-24 |
| `fusions_one_screen_busy`, called by `skip_cutscene.c` in 0x37A028 and 0x499828 | a conversation or a scene is on, no map then |
| 0x3711A0 (makes a menu) | remembers which menu is the title's |
| `fusions_one_screen_menu`, called by `skip_notifications.c` before 0x370E50 | places the text and the logo, hides the logo under other pages |
| `fusions_one_screen_choices`, called by `skip_cutscene.c` in 0x37A028 | answers of a conversation are up |
| `BATTLE_PLACES`, `look_for_battle` | the battle's panes to move, by name: its display is no menu but trees of pictures in the drawing list. `btl_order_t` there means the timeline is up, `btl_order0*` the command menu, neither a close-up |
| `is_faded` | the list's item that darkens the picture (order 0x7000FF): no radar then |
| `leave_out_of_map` | a battle's display is not drawn on the bottom screen, whose picture is in the radar |
| the cut list in `draw_on` | a picture waits for the next one of the list to be drawn with it (0x546714); if that is one we leave out, the list ends there for a moment |
| `fusions_one_screen_flying` | the player flies. Nothing asks for it since 2026-12-25: the controls are the console's again |
| 0x11355C (works out a touch) | turns a place on the top screen into one of the menu |
| `recompiler/src/main.rs`, `runtime/zakuro_patches/0026` | tells the mod the arrangement, and lets the pointer touch the top screen when the mod says so |
| `runtime/zakuro_patches/0031` to `0033` | the map in the corner: the presenters draw the bottom screen a second time, cut to the glass, `radar.rs` places it, `radar_case.rs` draws the radar from the model in the player's game (`ui/radar/jik.jmdl`) |
| `runtime/zakuro_patches/0034` | the hotkeys to choose, the back button (`back_button.rs`, its two pictures come from the player's game) |
| `runtime/zakuro_patches/0027` | F2 to One Screen always shows the top screen |
