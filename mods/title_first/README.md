# Title First mod (PC port)

The game starts at its title screen. The makers' logos and the opening movie play when the title is left alone for a while, then the title
comes back (asked for on 2026-12-26; the game itself plays both at the start and only the movie later). During the logos A goes to
the next one, after the last one to the movie (user, 2026-12-26); START goes
back to the title at once. All addresses are v2.2.0's.

| Part | Does |
|---|---|
| 0x13C800 (makes entry r1 of a stack and notes its number: scenes, but also the pages of menus, so only for the scene manager *(0x6FD868)) | with the boot scene: the first entry of the list at 0x6FD880 (black picture, movie) becomes the title. After the title: the logos instead of the movie |
| `fusions_title_first_menu`, called by `skip_notifications.c` before 0x370E50 | the logos' page of the boot scene is done at once, also the page in front of them in scene 0x1F |
| 0x3F19A0 (step of the logos' page) | A: the logo's step (+0x13A) becomes 7 with the press noted (+0x140), which the game itself ends at once; the next logo, or the page's end |
| 0x4FE63C (step of scene 0x1F) | on to the movie with 0x502130, as the title does it (0x4FD9A0). The game's own step stays there for good |

* Scenes: 0x19 boot, 0x1F logos (not seen opened by the game itself), 0x21 a black picture, 0x22 opening movie, 0x23 title and its menus.
  The factory is 0x4F7090. The movie asks for the title itself (0x4F9DE4).
* The logos are page 7AE797C4. At the start 0x4F6548 opens it in a small menu; the boot goes on when that menu's +0x1000 is set.
* 0x4F69A0 asks for the list until its first scene is on top. Making the title when 0x21 was asked for put 0x21 on top of the title.
* Without the update the numbers are 1 (Europe) or 2 (USA, Japan) lower from the black picture on, and the latter have no scene 0x1F: there only the
  movie plays. `versions/offsets.tsv`.
* The save data is loaded or made anew before the logos' page ("No initialized save data detected"), so nothing of that is left out.
* `FUSIONS_TITLE_FIRST=0` or `FUSIONS_OVERRIDE=original` gives the game's own start.
