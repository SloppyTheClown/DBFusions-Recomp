# Custom colours mod (PC port)

Any colour for skin, hair, eyes and clothes, not just the game's own lists. All addresses are v2.2.0's. Made 2026-12-20.

## What it does
The game's colour screens (character maker, changing an outfit's colours) open as usual, with a wide **Custom Color** row under
the swatches. Touch it or press **Y**: the game's swatches go away and the custom page takes their place, inside the game's own
background, header and back button:

* tabs for the colours being changed (Hair and Hair 2, or Gloves / Top / Top 2 for a top, and so on); L / R switch them;
* a colour wheel (hue around, saturation outwards) and a brightness bar;
* "Color sets": the game's own sets, each drawn with every colour it holds; picking one sets every colour of the set;
* "My sets": the "+" cell keeps all the current colours as a set of your own (right click removes one). Kept in
  `custom_colour_sets.txt` in the port's data folder, lines `<category>:#RRGGBB,...`, up to 12 per kind of colour;
* "Custom colors": 24 slots for single colours (Y keeps the current colour in the highlighted slot, X empties it, right click too).
  Kept in `custom_colours.txt`, for every character and every start.

The controller drives the page while it is open: the D-pad or stick moves the highlight, the character shows the highlighted
colour, **A** picks it. On the wheel, A starts editing: stick / D-pad move the marker, L / R the brightness, A keeps, B undoes.
**Confirm** leaves the page and saves the colour the way the game does; **B** or the game's back button goes back to the game's
page. The mouse works too. A set shows on the character at once; your own colours show a moment after the wheel stops (the game
rebuilds the model each time, and would hide it while it moves).

The game started with `FUSIONS_OVERRIDE=original` does not have it, and the mod loader can switch it off (`custom_colours`).
`FUSIONS_COLOURS_LOG=1` writes up to 200 lines of what it does to stderr.

## How
Each colour list of the maker has room for 200 rows and the game's lists have at most 72, so row **199** of each list is the
player's own colour. The mod writes it there before the game draws, picks it as the game would pick a row, and maps it back to
the game's index 0 where the game saves an index (0x3FEA9C). When the game builds the maker from a saved character it compares
the character's colours with the rows (0x596E24); a colour no row has becomes row 199 again.

| File | Part |
|---|---|
| `mods/custom_colours/custom_colours.c` | finds the open colour screen, writes row 199, picks rows, restores a saved character's colours |
| `recompiler/src/main.rs` (`CUTSCENES`) | joins the two: `colours`, `set_colour`, the names of the colours, the slots file |
| `runtime/zakuro_patches/0010-Colour-panel.patch` | the page (`colour_panel.rs`): wheel, sets, slots, pad control. Nothing in it is about this game |
