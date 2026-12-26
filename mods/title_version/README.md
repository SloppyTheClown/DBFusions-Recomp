# Title version mod (PC port)

The title screen shows "Ver.2.2.0-Recompiled-v0.2.0-alpha" instead of "Ver.2.2.0" (asked for on 2026-12-23). All addresses are v2.2.0's.

* The text's pane is `Text_version` in the title's logo layout (root2, hash 0x1ED91FCA), 74 x 22 at 158, -109. It is a text pane (class
  0x6DF178): its letters are 0x200 wide characters at +0x33C.
* **0x156410** writes a text into a pane: r0 the pane, r1 the letters, which it copies unless they are the pane's own. The mod puts the
  longer text into the pane's own letters and hands those on. It only acts for that pane's name and a text that starts with "Ver.".
* The game's part stays as it is, so the other versions of the game show their own number.
* The port's part is the file `VERSION` at the top of the repository. The program hands it over before the game starts
  (`fusions_version_set`, `recompiler/src/main.rs`). Tests without the window have none: "Ver.2.2.0-Recompiled".
