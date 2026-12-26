# Skip-cutscene mod (PC port)

How the port's "Skip cutscene?" prompt works, the dialogue object and special scene manager fields it relies on,
how to test it, what is not covered. All addresses are v2.2.0's. Made 2026-12-18.

## What it does
Start during a dialogue or a story animation pauses the game and asks "Skip cutscene?" (Yes / No). Left/right (D-pad,
stick) choose, A confirms, B / Start / Escape go on watching, the mouse works too. **One Yes skips one part:** the conversation or
the animated scene that is on. The next part plays, and Start asks again. A choice ends the skip too. (Until 2026-12-23 one Yes went on
through everything that followed within 15 seconds; a user lost scenes that way they had not asked to skip.)
The game started with `FUSIONS_OVERRIDE=original` does not have it.

**Lines without a bubble** wait for a button with a turning star on the console's bottom screen (the last line of Gohan's quest in Hercule City). One Screen shows that star
(`show_waiting_star`). **No line goes on by itself.** One build of 2026-12-26 did that for lines "with nothing to read", but took the speaker (+0x1C of a line) for the text (+0x20), so
everything said without a name went on after half a second. The user doesn't want it at all. `FUSIONS_SKIP_LOG=1` lists every wait.

## The parts
| File | Part |
|---|---|
| `mods/skip_cutscene/skip_cutscene.c` | hooks in front of 0x37A028 and 0x499828: what is on, and the skip itself |
| `runtime/zakuro_patches/0003-Ask-to-skip-cutscenes.patch` | the question, its buttons, the pause; two new `GameOverlay` methods |
| `recompiler/src/main.rs` (`CUTSCENES`) | connects the two in the generated program |
| `scripts/port.sh` | always compiles `mods/*.c` in, beside the functions of RECOMP_OVERRIDES |

A further mod is another .c in `mods/`; two mods (or a mod and a glue function) can't override the same address.
The hook at 0x37A028 also tells `mods/one_screen` that a conversation shows its answers (`fusions_one_screen_choices`), because of
that rule: One Screen draws them on the top picture.

## Dialogue object
Vtable 0x6D8B8C, constructor 0x37A7E8, update **0x37A028(obj)**, used by every conversation.
* +0x24 the caller's block: +0x18 first event, +0x1C the choice made, +0x20/+0x24 per-line callback, +0x29 close mode,
  +0x30/+0x34 finish callback.
* +0x100 line count; lines from +0x104, 0x60 each: u16 command at +0x3C (4 to 10 fade the screen, 0x65, the 200s to 700s
  emotes and images), special scene name at +0x3E.
* +0x1918 the event ends in choices, +0x191C next event, +0x19E8 window controller (update 0x3F5AE0), +0x273C window state
  (1 = shown and idle, 0xC-0xE opening, 0x11-0x15 a special scene inside the window), +0x273E window request.
* +0x6DF0 event, +0x6DF4 line, +0x6DF8 state: 1 load, 2 parse, 3 play line, 4 wait for the player, 5 wait for the window to
  close, 6-8 finish.
* 0x37A20C plays line +0x6DF4; past the last one it loads the next event, shows the choices (0x3F68E8), or closes.
* An event's side effects (flags, items) run when it is **parsed** (0x38991C), not line by line. So moving the line index to
  the end loses nothing, and that is the skip. Lines that fade, the question line, and every line of a caller with a
  per-line callback are still played.

## Special scene manager
Pointer at 0x6FBD34, start 0x499344, update **0x499828(mgr)**. Story scenes come from 0x480FAC, which sets the finish
callback +0x4468 to 0x481EB0. Scenes inside a dialogue window come from 0x3F5AE0 with callback 0x3F57F4 (seen running), so
the mod also goes by the file name at +0x4474: `snr_`, `evn_`, `get_`, `oth_`. Battle attacks (`btl_`) are left alone, they have
the game's own skip, 0x499130.
* The mod writes what 0x499130 writes: time = length, the ended flags, event index = count, the last entry's exit fade.
* **Phase (+0x2D4):** 0x499828 starts an exit fade only from phase 3. A skip in phase 2 with an exit fade would never end
  (from reading the code), so the mod waits for 3 in that case.

## Opening movie
`movie/opening.usm`, the only movie. 0x4F9D94 already stops it on A. No mod needed.

## Testing
`FUSIONS_SKIP_LOG=1` logs to stderr. `FUSIONS_SKIP_CUTSCENES=auto` skips without asking, `=<n>` from the n-th update on.
`FUSIONS_SKIP_YES=<n,n,..>` answers Yes like a player, once from each of those drawn pictures on, and logs when there is something to ask.
Window: `tests/window_test.ps1` (the data folder needs that state as slot 1).
Headless: save a state in the first field (frame 8990 of a button-mashing run), then `ZAKURO_INPUT`: stick right to 9110, up
to 9240, A every 30 frames. That picks up the Dragon Ball and runs the first long cutscene: dialogue, a choice, summoning
animation, Shenron inside the dialogue window, a second choice, next map.
