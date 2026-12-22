# Uncensored mod (PC port)

A row "Content: Uncensored / Censored" in the game's own settings screen, what the American version censored, and how the
mod puts the originals back. All addresses are v2.2.0's. Made 2026-12-19.

## What it does
The settings screen (Options in the main menu and in the pause menu) gets a sixth row. **Uncensored is the default.** OK keeps the
choice, B leaves it as it was. It counts from the next time the game loads a file: a place you stand in changes when you enter it
again. The game's save is not touched; the port keeps the choice in `censored.txt` (0 or 1) in its data folder.

| Changed in the American version | Original comes from |
|---|---|
| Four special move scenes have a wooden sword, not a metal one | the American game itself, it still has the original files |
| The sounds of three of them | a dump of the Japanese version |
| Signs: SATAN CITY is smeared over, SATANPARK removed; a poster of Mr. Satan | a dump of the Japanese version |

| Scene | Moves (names read from `ex_skill_param`) |
|---|---|
| `spc_at_0020` | Sword Attack, Slashing Sword Attack, Shining Sword Attack |
| `spc_at_0250` | Sword Slash, Masterwork Sword Slash, Legendary Sword Slash |
| `spc_at_0270` | Evil Sword Attack, Nightmare Sword Attack, Darkness Sword Attack |
| `spc_at_0640` | Light Sword |

Not part of it:
* `spc_at_0030`, `0540`, `0550`, `spc_as_0300`, `0301`, `snr_op_0010` and `snr_ed_0010` have an `_en_us` file too, but for the language.
* "Hercule" for Mr. Satan in the English text is the name of the English dub; the text stays as it is.

## The signs and sounds
They need your own dump of the Japanese version (the game and its update 2.2.0); the European version is censored like the American.
9 of the 13 files are in the Japanese game itself, 4 of the signs only in its update. **Put both in the `roms` folder beside the
American or European ones**; the port finds them there and reads the files out of them. The other way is a package made from `DOF.cpk` and `DOF_patch.cpk`:

    python mods/uncensored/package.py <folder for the zip> <DOF.cpk> <DOF_patch.cpk>
    python modkit/modpack.py install <data folder> <the zip>

Without the Japanese files the swords still change, signs and sounds stay the American ones. The package adds its 13 files under
`original/` and replaces none, so it changes nothing while Content is Censored. It is game data: never share or commit it.

## The parts
| File | Part |
|---|---|
| `uncensored.c` | exchanges the file names, adds the row, keeps the choice on OK |
| `package.py` | makes the package; takes the list of files from `uncensored.c` |
| `recompiler/src/main.rs` | reads and writes `censored.txt` |
| `runtime/zakuro_patches/0008-Data-folder-for-the-overlay.patch` | tells the port's part where the data folder is |

## Finding files
**0x18FC40** is CRI's search in the CPKs, everything that opens or measures a file by name ends there:
(binder, path, ?, file info, [sp] ?, [sp+4] ?, [sp+8] where to put "found"). The mod asks for the original first, and for the
game's own file when there is none. Case is ignored and both slashes are used: the game asks for `pac\adv_stgbt.jarc`.

## The settings screen
Page constructor 0x3602D4, twelve layout pointers from +0x3C; the one with name (+0x10C) 0x895F72A4 has the list.
* **0x3600B8** fills the rows. 0x3EA0E0(layout, list, columns, rows) before it makes the list longer; it then scrolls by itself.
* Row i has a text node (type 0xC) and a selector (type 0x12), both with id i. Node: +8 first child, +0xC next (links point at
  +4), +0x10 type, +0x64 id; 0x54CD88 searches.
* Selector: +0x234 the choice, +0x238 its texts, 0x200 UTF-16 units each. 0x54F3E4 sets how many, 0x54F9E0 chooses.
* **0x35FCB8**(page, event, kind) gets the events. Kind 1 is a button, its name at event+0x1B0; OK is "decide", B doesn't send it.

Calling back into the game: a frame on its stack and 0x177E04 as return address, the way of `glue/glue_calls.h`.

## Testing
`FUSIONS_CENSORED=0` or `1` sets the choice for one run, `FUSIONS_CENSORED_LOG=1` logs what it exchanged, `=2` also every file the
game looks for. `FUSIONS_OVERRIDE=original` turns the mod off.
* **A save state made without the package can't be used with it:** the list of files is in the state's memory, and the game
  hangs at the next loading screen.
* A sword scene without a character who has the move: the cheat "CAC's Moves / Slot 1 / Light Sword".
* Run headless 2026-12-19: both settings screens, all four scenes and the Hercule City gate, each both ways; the gate without
  the package.
