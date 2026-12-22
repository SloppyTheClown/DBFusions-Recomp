# Character limit (experimental)

Gives the game 2048 (0x800) character slots instead of 1088 (0x440), which retail has filled completely.

| File | What |
|---|---|
| `build_code.py` | builds the changed `code.bin` from a set-up checkout of DBFusions-Decomp |
| `limit_sites.py`, `character_limit_sites.csv` | the constants in functions without source and in data tables, each checked against its retail value first |
| `mod_files.py` | makes the game files that have to grow with it (set `limit_800`), the port's program for it, and starts it |
| `check_game_files.py` | checks those files |
| `limit_cheats.py` | moves the cheats' fixed addresses to the new save layout |
| `limit_gaps.py`, `limit_literals.py` | search for limit constants that were missed |

`build_code.py` also rebuilds every decompiled source that includes `game/character_limit.h`, the byte-matched ones too.
The decomp itself stays at 0x440.

**The code alone is not enough.** Without these changed files the game reads and writes past its buffers:
* `base_param` must have exactly as many 0x54-byte records as the limit (retail: 1088, full);
* in `savedata/character.jprm` the field with id `622B6251` must grow from 0x4400 bytes to limit * 0x10, and the fields
  after it and the file size move along;
* the special entries' icons, `ui/picture/char_icon_0440.jtex` and up, are needed again under their new numbers;
* the port converts saves by itself (`docs/saves.md`), so an existing save works. Outside the port it does not fit the new layout.

0x800 is the only raised value in use. A limit that does not fit the instructions (0x1000 and 0x801, for example) is refused.

Steps: `python mods/character_limit/mod_files.py build`, then `exe limit_800`, then `play limit_800`.
Test: `python tests/limit_code_test.py`.
