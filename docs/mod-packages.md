# Mod packages: loading mods from zips

The package form, how the port serves files from zips, the tool, the tests.

## For the player
* Put `<mod>.zip` in `<data>\mods\` (normally `Documents\DbFusions\mods\`) and start the game. A new version next to the old one is
  enough: the highest version of an id is used. Read at the start only.
* Order and on/off: `<data>\mods\mods.json`, `{"format": 1, "mods": [{"id": "...", "enabled": true}]}`; **lower wins**. Zips not in
  it are on and come last, by file name. `modkit/modpack.py install/list/move/enable/disable/remove` write it.
* `zakuro.log` has a line per mod, conflict and refused zip (`mods: ...`). A bad package is left out, the others still load.
* An ordinary download is refused ("no mod.json"): it has to be made into a package first.

## Package
```json
{"format": 1, "id": "<uuid>", "name": "...", "version": "1.0.0", "game": "2.2.0",
 "author": "", "packed_by": "", "source": "", "credits": "", "description": "",
 "items": [{"key": "face_126a", "type": "file", "path": "chara/face/face_126a.jtex",
            "file": "files/chara/face/face_126a.jtex", "place": "replace"}]}
```
* `path`: in the game's CPKs, capitals don't matter. `place`: `replace` = must exist in the game (else a warning, left out); `new` =
  an added path. Files are raw (not CRILAYLA). Zip entries stored or deflated, up to 256 MB each.
* Unknown fields, item types or formats are refused, on purpose.

## Packer (`modkit/modpack.py`, help without arguments)
* `convert <download> <project> --name ...` takes zip, rar, 7z or a folder; `pack <project> <folder>` makes the zip. Files without
  folders are placed by name when the game has that name once. Several versions in a download: it lists them, `--variant` picks one.
  What is not a game path is listed and left out.
* The id is made with the project and kept. Newer download: `convert` into the same project with a higher `--version`. Project
  lost: `--from <earlier package.zip>`. `pack` refuses other content under a version that is already in the output folder.

## Loader (our files in ``, put into the Zakuro copy by `fix_zakuro.py`)
| File | What |
|---|---|
| `packages.rs` | finds, checks and orders the packages; a file is unpacked when the game first reads it, then kept; CRC checked |
| `cpk_layer.rs` | the changed CPK: new header and TOC in memory, the game's own data from the original, mod files after it |
| `package_changes.py` | the changes to Zakuro's own files that join the two |

* The game opens CPKs as RomFS files and finds files in them itself, so the port shows it a CPK that contains the mods. Byte for
  byte what `cpk_pack.py` would write, without writing it.
* A replaced path is changed in every CPK that has it (`DOF.cpk`, `DOF_patch.cpk`), so it doesn't matter which one the game prefers.
  New paths go into `DOF_patch.cpk`.
* A `romfs/DOF_patch.cpk` in the title's mod folder (how `mod_files.py` sets and the Uncensored patch are used) still works, packages go on
  top. If its file list is behind the content, files can be replaced but not added (warning).
* Only for title 00040000001AA900, update 2.2.0.

## Tests
* `python tests/modpack_test.py <packages>`: loader against `cpk_pack.py` byte for byte, plus order, versions, new folders, refused and
  damaged packages. Needs the example `dump_romfs_file` (command in its header). About 20 s.
* `python tests/modpack_rules_test.py`: ids, versions, order, downloads. A few seconds.
* `python tests/modpack_boot.py <port.exe> <packages>`: starts the game on a new and an old save.
* `python tests/modpack_read_check.py <port.exe>`: proves that the running game reads from a zip (half a minute).

### Results, 2026-12-18
* All of the above pass, with three existing mods together. Also the same bytes on top of the `limit_800` set's `DOF_patch.cpk`.
* New and old save: 3000 frames without a crash. `system.jarc` out of a zip is read 0.25 s after the start; `root.jarc` is not read in
  these 3000 frames, so a boot check says nothing about it or about models.
* A damaged file inside a zip reads as zeros and the game may then wait forever (it does for `system.jarc`); the log names the file.
  `modpack.py install` and `check` find this before the game does.
* Not tried: how the mods look in the game, the Uncensored patch, packages of more than a few MB (start time, memory).
