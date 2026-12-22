# Mod packages: loading mods from zips

The package form, how the port serves files from zips, the tool, the tests.

## For the player
* **The mod loader** (`DBFusions Mod Loader.exe`): a window of its own, started by itself or by the game's Mods (Escape or the guide button;
  also next to the game in the library). Options: `--data <folder>`, `--game <program>`, `--rom <game>`, and a download to convert.
  * Mods: install, on/off, order (**lower wins**), remove, contents, what is in more than one mod, which zips can't be used and why. For a
    part that can be either: a new part, or in place of the game's. An avatar is put into the save from here.
  * Convert a mod: makes a package out of a download, see below.
  * Features and profiles: the port's own additions on and off; sets of mods with a save of their own, exported and imported as one zip.
  * Changes count from the next start of the game, "Restart the game" does that.
* By hand: put `<mod>.zip` in `<data>\mods\` (normally `Documents\DbFusions\mods\`) and start the game. A new version next to the old
  one is enough: the highest version of an id is used.
* Order and on/off: `<data>\mods\mods.json`, `{"format": 1, "mods": [{"id": "...", "enabled": true}]}`; **lower wins**. Zips not in
  it are on and come last, by file name. The loader writes it, and so does `modkit/modpack.py install/list/move/enable/disable/remove`.
* `zakuro.log` has a line per mod, conflict and refused zip (`mods: ...`). A bad package is left out, the others still load.
* An ordinary download is refused ("no mod.json"): it has to be converted first.

## Package
```json
{"format": 1, "id": "<uuid>", "name": "...", "version": "1.0.0", "game": "2.2.0",
 "author": "", "source": "", "credits": "", "description": "",
 "items": [{"key": "face_126a", "type": "file", "path": "chara/face/face_126a.jtex",
            "file": "files/chara/face/face_126a.jtex", "place": "replace"}]}
```
* `path`: in the game's CPKs, capitals don't matter. `place`: `replace` = must exist in the game (else a warning, left out); `new` =
  an added path. Files are raw (not CRILAYLA). Zip entries stored or deflated, up to 256 MB each.
* Unknown fields, item types or formats are refused, on purpose. So is a key that is there twice.

* `needs` (optional): other mods this one uses, `[{"id": "<its id>", "name": "Hair pack", "version": "1.2.0", "source": "<page>"}]`.
  `version` is the oldest that is enough; it and `source` may be left out. The loader shows a warning when one is missing, off or too old,
  the mod is used anyway. A needed mod is always put in before the one that needs it, wherever it is in the list.
* `"@<id of a needed mod>/<key>"` is that mod's part or character, wherever `"@key"` can be. If it isn't there, a look keeps the part it had;
  in a fusion, condition or row it is an error and the package is left out.

### Item types
| Type | Fields besides `key` | What it does |
|---|---|---|
| `file` | `path`, `file`, `place` | above |
| `part` | `kind` (body, leg, head, hair, face), `file`, `place`; optional `name`, `fields`, `replace`, `creation`, `em` and `mm` (face) | a model as a part of its own, or in place of one of the game's |
| `look` | `character`, `parts` and/or `file` | which parts one character wears |
| `rows` | `table`, `rows` | changes fields of rows that the game has |
| `character` | `like` or `replace`; optional `name`, `full_name`, `description`, `icon`, `look`, `listed`, `fields`, `moves` | a new character (a copy of `like` with changes), or changes to one of the game's |
| `ex_fusion` | `result`, `first`, `second`; optional `skill`, `rank`, `energy`, `conditions` | who two characters become; a pair the game already has is changed |
| `avatar` | `name`, `file` | a created character (552 bytes, an `.avt`); the player puts it into the save in the loader |
| `texture` | `file` | a picture for the emulator's custom textures, `tex1_<w>x<h>_<hash>_<format>.png` |
| `feature` | `feature` | the mod needs this addition of the port: `skip_cutscenes`, `skip_notifications`, `character_search`, `added_characters` |

```json
{"key": "hair", "type": "part", "kind": "hair", "file": "files/hair.jmdl", "name": "hair_424a", "place": "new"}
{"key": "look", "type": "look", "character": "025a", "file": "files/look.bin", "parts": {"hair": "@hair", "item": "none"}}
{"key": "x", "type": "rows", "table": "<name>", "rows": [{"id": 5, "fields": [{"at": 8, "type": "u16", "value": 1}]}]}
```
```json
{"key": "krillcha", "type": "character", "like": "0x250", "name": "Krillcha", "description": "...", "icon": "files/icon.jtex",
 "look": {"parts": {"hair": "@hair"}}}
{"key": "fusion", "type": "ex_fusion", "result": "@krillcha", "first": "0x250", "second": "0x260", "skill": "0x77e0bf46", "rank": "C",
 "energy": {"red": 1}, "conditions": [{"type": "first_level", "value": 1}]}
```
* **New parts get their number from the port, not from the package**: the first free one from 90 (body, leg, head) or 450 (hair, face).
  `name` is only what the mod's own page or look calls it. `@key` in a look means "that part, whatever its number".
* `place` of a part: `new` (default) or `replace` with `"replace": "<the game's part>"`, then everyone who wears it changes. The player can
  switch in the mod loader (or with `modpack.py place`) if the package names a part to replace.
* `creation: {"like": "<the game's hair or face>"}` lists a hair or face in the creation screen for the same races. Clothing can't be
  listed there yet.
* A look's `file` is a whole 0x120-byte look; `parts` then puts single parts on top. Values: `@key`, a part name, `"0x..."`, `"none"`.
* Stacking goes by the smallest unit: path, else row, else field. A lower mod wins; a look `file` replaces the whole look.
* Names, profiles and icons are not part of a look: Krillin with other parts is still called Krillin.
  Use `character` with `replace` for those.
* New characters come last in the Character List (the first one is No. 1024). `@key` is the character's id in fusions, conditions and `rows`.
  The normal game has room for 53; with the raised limit there is more. One that doesn't fit is left out, with a line in the log.
* Without `icon` a new character with a look of its own gets a picture made by the game itself (`mods/character_pictures`); until that is
  there, and without a look, it shows the icon of `like`. `fields` changes single values of its row in the character table
  (rank, race, stats, pose, ...). `moves`: `[{"move": "0x<general move id>", "level": 10}]`, at most 16, in place of all the moves `like`
  learns; one without any moves (`[]`) learns none. EX fusions learn none in the game.
* `skill`, `rank` (C, B, A, S, G) and `energy` of a fusion may be left out if the game has a fusion with the same result, or with `like` as
  the result; otherwise the package must give them.
* A character can be in at most 10 EX fusions, the created hero in 344. The game has no check for this, so the loader leaves the next one out.
* `rows` can't add rows, and refuses tables whose ids are not unique. The list is in `loader/parts.rs`.

### `last_start.json`
`<data>/mods/last_start.json` is written by the game at each start: which mods it left out and why. The loader shows it at the mod.

### `slots.json`
`<data>/slots.json` holds the number of every new part, character and EX fusion. Each is given at the first start with the mod and kept through updates, other
orders, off and on, and removal, because saves refer to it. **Back it up with the save.** If it can't be read, new parts are left out
and the file stays as it is.

## Converter (the loader's page, `loader/mod_converter.rs`)
* Takes a zip, rar, 7z or a folder, also with the archive and its readme and link (.url) beside each other: name, source and description come from
  those. The author is typed in. Files get their place by path, or by name when the game has that name once.
* A loose look asks for the character. Parts the look wants and the game lacks get the download's models; a guess is only made where it is
  certain, the rest is chosen in the page. "Settings of the parts" takes the mod that the parts' rows come from (the Model Parts Expansion).
* **A character becomes a new one** unless you choose to replace one of the game's. It is *based on* a character of the game (stats, moves,
  voice, pose) and *dressed as* the one the mod was made for. The converter guesses both, by the look's name or by the models, and
  you can change the guess. What the two would turn into (Super Saiyan and so on) is not taken over.
* Models of a download that the look doesn't use stay in the package as spare parts, to choose in the character editor.
* What it can't place is left out and listed. It needs the game's `.3ds` with the update's `.cia` beside it, to know the game's files.
* The same from a command line, for checks: the example `mod_converter_tool` (header of `loader/mod_converter_tool.rs`).

## Character editor (the loader's page, `loader/character_editor.rs`)
* Makes new characters from one of the game's, or changes those in a mod that is installed: names, profile, rank, type, race, gender, stats and
  growth, moves, voice, pose, size and every part of the look. The result is an ordinary package with a higher version.
* The same page says whether the character is an EX fusion: the two who fuse, skill, energy and up to 6 conditions.

## Recipes and profiles
* A **recipe** is a package without the mod's own files: `recipe.json` lists them by size and SHA-1. Whoever installs it is asked for the
  original download, and the files are taken from there. To share how a mod is packed without sharing somebody else's mod.
  Only looks (288 bytes, the list of a character's parts) are in the recipe: the converter often takes one out of a table, so the download
  has no such file. `tests/mod_sharing_test.py <folder of packages>` completes every recipe and compares the result with the package.
* A **profile** is a folder `<data>/profiles/<name>` with mods, order, features and save of its own. The export is one zip.

## Packer (`modkit/modpack.py`, help without arguments)
* A character made of loose models and a look: `convert` with `--part` for each model, `--look`, and `--tables` with the table file the
  mod was made for (such as the Model Parts Expansion). The finished package doesn't need that file any more.
* `convert <download> <project> --name ...` takes zip, rar, 7z or a folder; `pack <project> <folder>` makes the zip. Files without
  folders are placed by name when the game has that name once. Several versions in a download: it lists them, `--variant` picks one.
  What is not a game path is listed and left out.
* The id is made with the project and kept. Newer download: `convert` into the same project with a higher `--version`. Project
  lost: `--from <earlier package.zip>`. `pack` refuses other content under a version that is already in the output folder.

## Loader (our files in `loader/`, put into the Zakuro copy by `fix_zakuro.py`)
| File | What |
|---|---|
| `characters.rs` | new characters and EX fusions |
| `messages.rs` | adds names and profiles to the game's texts |
| `parts.rs` | new parts, looks and rows: gives the numbers, changes the tables |
| `pictures.rs` | the cards' pictures of new characters, from the photos the game takes |
| `avatars.rs`, `textures.rs`, `features.rs` | those item types |
| `recipes.rs`, `profiles.rs`, `mod_converter.rs`, `character_names.rs` | above |
| `character_editor.rs` | makes and changes characters and fusions in a package |
| `mod_library.rs`, `mod_session.rs` | what the loader does to the mods folder; how loader and game tell each other to restart |
| `runtime/mod_loader.rs`, `mod_window.rs`, `convert_page.rs`, `character_page.rs` | the loader's window and its pages |
| `runtime/steam.rs` | starts the game through Steam when it is in the library there |
| `jarc.rs` | reads and writes the game's archives (`root.jarc`, `configure.jarc`) |
| `packages.rs` | finds, checks and orders the packages; a file is unpacked when the game first reads it, then kept; CRC checked |
| `cpk_layer.rs` | the changed CPK: new header and TOC in memory, the game's own data from the original, mod files after it |
| `runtime/zakuro_patches/0005-Mod-packages.patch` | the changes to Zakuro's own files that join the two |

* The game opens CPKs as RomFS files and finds files in them itself, so the port shows it a CPK that contains the mods. Byte for
  byte what `cpk_pack.py` would write, without writing it.
* A replaced path is changed in every CPK that has it (`DOF.cpk`, `DOF_patch.cpk`), so it doesn't matter which one the game prefers.
  New paths go into `DOF_patch.cpk`, or into `DOF.cpk` when the game is played without its update.
* `root.jarc` is made in memory at the start, from the one the profile already has, so it works with the raised character limit too.
* A `romfs/DOF_patch.cpk` in the title's mod folder (how `mod_files.py` sets and the Uncensored patch are used) still works, packages go on
  top. If its file list is behind the content, files can be replaced but not added (warning).
* A package names the files of the updated game (`"game": "2.2.0"`). It is used with all regions, and without the update too; what that game doesn't have is left out.

## Tests
* `cargo test --release -p zakuro-core --lib packages` and `-p zakuro --lib` in the Zakuro copy: every module, and clicks through the pages.
* `python tests/modpack_test.py <packages>`: loader against `cpk_pack.py` byte for byte, plus order, versions, new folders, refused and
  damaged packages. Needs the example `dump_romfs_file` (command in its header). About 20 s.
* `python tests/modpack_parts_test.py <packages with parts>`: the changed tables byte for byte against a second implementation in Python;
  numbers after an update, another order and another mod in front. About a minute.
* `python tests/modpack_fusions_test.py`: characters and EX fusions, checked the same way; broken packages and the limits. About 10 s.
* `python tests/modpack_rules_test.py`: ids, versions, order, downloads, refused items. A few seconds.
* `python tests/mod_library_test.py [steps] [seed]`: the loader's code (`loader/mod_library.rs`) and `modpack.py` do the same random
  changes to two folders and must agree after each one. Needs the example `mod_library_tool`. About 20 s.
* The window itself (`runtime/mod_window.rs`) is clicked through in its unit test.
* `python tests/modpack_boot.py <port.exe> <packages>`: starts the game on a new and an old save.
* `python tests/modpack_read_check.py <port.exe>`: proves that the running game reads from a zip (half a minute).

### Results, 2026-12-18
* All of the above pass, with three existing mods together. Also the same bytes on top of the `limit_800` set's `DOF_patch.cpk`.
* New and old save: 3000 frames without a crash (2026-12-19 again, with parts and looks). `system.jarc` out of a zip is read 0.25 s after the start; `root.jarc` is not read in
  these 3000 frames, so a boot check says nothing about it or about models.
* A damaged file inside a zip reads as zeros and the game may then wait forever (it does for `system.jarc`); the log names the file.
  `modpack.py install` and `check` find this before the game does.
* 2026-12-19: all modded models seen in the game, also with the raised limit. A new character is in the Character List, can be saved and
  loaded, and the save still loads without the mod. Not seen yet: a new EX fusion in the fusion screen, a new character in battle.
* Not tried: the Uncensored patch, packages of more than a few MB (start time, memory).
