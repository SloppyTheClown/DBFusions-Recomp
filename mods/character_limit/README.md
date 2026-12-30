# Character limit

Gives the American v2.2.0 2496 (0x9C0) character slots instead of 1088 (0x440), which the game has filled except for 53 fillers: room for
1461 new characters. The other versions keep 1088.

| File | What |
|---|---|
| `build_code.py` | builds the changed `code.bin`, and the patch `code.ips` that makes it from the game's, with a set-up checkout of DBFusions-Decomp |
| `limit_sites.py`, `character_limit_sites.csv` | the constants in functions without source and in data tables, each checked against its retail value first |
| `../../loader/character_limit.rs` | what happens when a game starts: patches the player's code and makes the game's files fit |
| `grown_files.py` | the same files made in Python, for the tests |
| `limit_gaps.py`, `limit_literals.py` | search for limit constants that were missed |

`scripts/port.sh` runs `build_code.py`, compiles the program from that `code.bin` and puts the patch in. `build_code.py` also rebuilds every
decompiled source that includes `game/character_limit.h`, the byte-matched ones too. The decomp itself stays at 0x440.

**The code alone is not enough.** Without these changes the game reads and writes past its buffers:
* `base_param` must have exactly as many 0x54-byte records as the limit;
* in `savedata/character.jprm` the field with id `622B6251` must grow from 0x4400 bytes to limit * 0x10, and the fields
  after it and the file size move along;
* the special entries' icons, `ui/picture/char_icon_1088.jtex` and up, are needed again under their new numbers;
* the port converts saves by itself (`docs/saves.md`), so an existing save works. Outside the port it does not fit the new layout.

A mod's own code patch goes on top. When it changes the same places, or has a limit of its own, the game keeps the limit it has then.

**Why 2496 and not more:** the save's "seen" marks have room for three marks for each of 2505 characters, and the number has to fit the
instructions. More needs another save layout.

Tests: `python tests/limit_code_test.py`, `python tests/modpack_fusions_test.py` (fills every place), `python tests/full_roster.py` (data for a
game with every place in use).
