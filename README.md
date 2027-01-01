# Dragon Ball Fusions Recompiled

**Dragon Ball Fusions** (Nintendo 3DS) as a program for Windows and Linux (experimental): sharp, on one screen, with mods, a Save Editor, cheats, controller support and
play over the internet. The mods can run on a real 3DS too (experimental). You bring your own copy of the game.

<a href="https://recomplauncher.com"><picture><source media="(prefers-color-scheme: dark)" srcset="https://recomplauncher.com/assets/press/launcher/badge-light.svg"><img alt="Get it on RecompLauncher" src="https://recomplauncher.com/assets/press/launcher/badge-dark.svg" height="48"></picture></a>

![A battle in One Screen mode](docs/pictures/hero.jpg)

## Highlights
<table>
<tr>
<td width="33%"><img src="docs/pictures/visuals.jpg" alt="Redrawn letters and portraits"><br><b>Redrawn letters and portraits</b><br>Text, menu icons and character portraits are drawn again at your resolution instead of blown up from 240 lines.</td>
<td width="33%"><img src="docs/pictures/roster.jpg" alt="A bigger roster"><br><b>A bigger roster</b><br>Room for 1461 new characters after the original 1023, each with a number, a profile and a portrait in the Character List.</td>
<td width="33%"><img src="docs/pictures/console_3ds.jpg" alt="Mods on a real 3DS (experimental)"><br><b>Mods on a real 3DS (experimental)</b><br>Your own build of the game, sent from the PC over your network and installed with a save backup.</td>
</tr>
<tr>
<td width="33%"><img src="docs/pictures/one_screen.jpg" alt="The whole game on one screen"><br><b>The whole game on one screen</b><br>Menus, battles and shops in one picture, the map is a radar in its corner. F2 brings both screens back.</td>
<td width="33%"><img src="docs/pictures/online.jpg" alt="Online battles (experimental)"><br><b>Online battles (experimental)</b><br>Open the Multiplayer Room and it looks for another player by itself, without codes.</td>
<td width="33%"><img src="docs/pictures/streetpass.jpg" alt="StreetPass over the internet (experimental)"><br><b>StreetPass over the internet (experimental)</b><br>Other players' heroes come to you, for StreetPass battles and Freeform Fusion.</td>
</tr>
<tr>
<td width="33%"><img src="docs/pictures/creation.jpg" alt="Your hero, your way"><br><b>Your hero, your way</b><br>Any colour for skin, hair, eyes and clothes, and every body the game has.</td>
<td width="33%"><img src="docs/pictures/mods.jpg" alt="Mod loader"><br><b>Mod loader</b><br>New characters, moves and transformations from zip files.</td>
<td width="33%"><img src="docs/pictures/editor.jpg" alt="Character editor"><br><b>Character editor</b><br>Make your own characters, with a 3D preview.</td>
</tr>
<tr>
<td width="33%"><img src="docs/pictures/radar.jpg" alt="The Ziku-kan Radar works again"><br><b>The Ziku-kan Radar works again</b><br>Finds networks, and with them characters you don't have yet.</td>
<td width="33%"><img src="docs/pictures/uncensored.jpg" alt="Uncensored"><br><b>Uncensored</b><br>Metal swords, and the original signs with your Japanese copy.</td>
<td width="33%"><img src="docs/pictures/save_editor.jpg" alt="Save Editor"><br><b>Save Editor</b><br>Characters, teams, fusions and items, while the game runs.</td>
</tr>
</table>

## Quickstart
**You need** Windows 10 or 11 (64 bit), or Linux (experimental), and your own copy of the game, decrypted:
* Dragon Ball Fusions, American, European or Japanese: a `.3ds` file
* its update v2.2.0 for the same region: a `.cia` file (optional, StreetPass needs it)
* only for the complete uncensoring of the American or European game: the Japanese game and its update v2.2.0 too

**No ROMs are included, and we can't help you find them.**

1. Download the newest zip from [Releases](../../releases/latest) and unpack it into a folder of its own.
   On Linux and the Steam Deck (in Desktop Mode): the `.AppImage` instead (experimental). Make it executable (right-click > Properties > Permissions, or `chmod +x`);
   **Add to Steam** in its first window puts it into your library. It keeps saves, mods and settings in `Documents/DbFusions`.
2. Start `DragonBallFusions.exe` (or the AppImage) and press **Add files...** to choose your files. Each one turns green when it is right.
3. Press **Play**. From then on the game starts right away.

**Escape** opens the menu with settings, cheats, Save Editor and mods. `readme.txt` lists the keys.

Or install it with [RecompLauncher](https://recomplauncher.com): it asks for your files, shows the main settings and brings the updates.
Saves, mods and settings are then in `recompdata` in the game's folder.

> Keep copies of a save you care about. The game was mostly tested on one PC, and nobody has played it from start to end yet.

## Features
### Picture
* **One Screen:** menus, character creation, Photo Fusions, battles, shops, conversations and the map in one picture, all clickable. F2 changes between one screen and both.
* **Sharp letters:** the text is drawn from a scalable font, [Murecho](https://github.com/positype/Murecho-Project), in the same places and in all languages.
* **Sharp menus:** letters, icons and other menu pictures are redrawn at four times their size with smooth edges, at a resolution of 2x or more.
* **Sharp portraits:** the game takes its small character pictures again at your resolution, bit by bit while menus are open.
* **The right buttons:** texts and menus show the buttons of what you play with: an Xbox or PlayStation controller, the keyboard's keys, or the game's own for Nintendo controllers. Settings > Graphics > Button pictures.
* **Clean battle camera:** no frames from a wrong place when the camera changes.

### Playing
* **Skip cutscenes** with Start, and the notifications of a new save too.
* **Faster battles:** hold Start in a battle and everything runs up to four times as fast (not in online battles).
* **Straight to the title screen:** the logos and the movie only play when you wait there.
* **Character List:** a search box for name, number, or who a fusion is made of. Every character shows its number.
* **Teachable Characters** appears without the wait at every move.
* **Special Move Storage** holds 4000 moves instead of 30. Moves with the same name are one row with how many you have of each grade; choosing it opens the list of them. Moves and characters have a search box each.
* **After an EX fusion of your hero,** or after undoing one, the game offers to place the Special Moves and to put your old clothes back on.
* **QR code characters and outfits** are part of every game.
* **Ziku-kan Radar:** finds networks again.
* **Cheats** in a window of their own.

### Your hero
* **Any colour** for skin, hair, eyes and clothes, in the game's own colour screens.
* **Body types:** Character Creation lists every body the game's characters have, each with characters who have it.
* **Poses:** choose the standing, second and victory pose in Character Creation, or change them later in the Changing Room.
* **Hair:** hairstyle and hair color can be changed in the Changing Room too.

### Mods
* **Mod loader:** install, sort and switch mods as zip files ([format](docs/mod-packages.md)).
* **A bigger roster:** room for 1461 new characters in the American game with its update (53 in the other versions), who can join your team, fuse and fight. One that no longer fits is left out.
* **New moves and transformations**, with their own hair, eyes, aura and portraits.
* **Character editor** with a 3D preview of the poses.

### Together (experimental)
* **Play over the internet:** the Multiplayer Room finds another player by itself. Battles and trades only use what both players have, so your mods don't have to match.
* **StreetPass over the internet:** your hero and team go to other players and theirs come to you.
* **What is sent:** looking for a player starts when you open the Multiplayer Room. Your StreetPass message, with your hero's name, looks and team, goes out after you save. Both use a relay we run; **Escape > Multiplayer** switches them off.

### Content
* **Uncensored or censored**, in the game's own settings screen. The swords are in every version of the game. The original signs (SATAN CITY, SATANPARK, a poster) and the sounds of three sword scenes come from your Japanese copy. The European game is censored like the American.
* **American, European and Japanese:** several can be there together, each with its own saves, mods and cheats. Settings > Game changes which one plays.
* **With or without the update:** a save made with the update can't be used without it. You are asked whether to back it up and start a new one.

### Saves and updates
* **Backups:** a copy each time the save changes, the newest 10 are kept. Saves are in `Documents\DbFusions`. [More about saves](docs/saves.md)
* **Updates:** the game looks here for a newer version at its start and offers it. Settings > Misc > Updates turns that off, and has the choice between public releases and dev builds.
* **Steam:** **Add to Steam** in the first window or in the Escape menu, or `tools\Add_To_Steam.bat`.
* **Linux and Steam Deck:** there are two ways.
  * The Windows zip with Steam's Proton: `bash tools/Add_To_Steam.sh` adds it (on the Deck in Desktop Mode).
  * **Experimental:** the `.AppImage`, a real Linux program. Tried on one Steam Deck (Desktop Mode) and in a virtual Ubuntu so far, not on other PCs. It can do what the
    Windows program can. Everything is in `Documents/DbFusions`, also the `roms` folder.

### Nintendo 3DS (experimental)
> **This could damage the game or your save on the 3DS.** Keep another copy of a save you can't lose.

The mods can also run in the original game on a 3DS with custom firmware. [Make the game's build](console/README.md) from your own dump, put it into `3ds\`,
install `3ds\DBFusions_Updater.cia` on the 3DS, and choose **Nintendo 3DS** in the menu. The save is [backed up](console_updater/README.md#backups-of-the-save) before each install.

## Something wrong?
Press Escape, choose **Copy info for a report**, and paste it into a new [issue](../../issues/new/choose) with what you did before it
happened. Never attach ROMs, saves of others or game files.

## For developers
This is a static recompilation: the game's code is translated to C and compiled for the PC, and functions from the
[matching decompilation](https://github.com/SloppyTheClown/DBFusions-Decomp) replace the translated ones where they exist.
[Building it](docs/building.md) · [Making mods](docs/mod-packages.md) · [Changing Zakuro](docs/changing-zakuro.md) · [Releasing](docs/releasing.md)

## AI assistance
This project is made with the help of AI tools (Claude): much of the code and the notes was written by them and directed and
tested by a person. The decompiled functions are checked against the original game's bytes; the port is checked with the tests in
`tests/` and by playing, which is why reports from players matter.

## Credits
* [Zakuro](https://github.com/fearkov/zakuro) and [3dsrecomp](https://github.com/fearkov/3dsrecomp) by **fearkov**: the base of this port.
* The icon by **Kaishin** ([Wikimedia Commons](https://commons.wikimedia.org/wiki/File:Dragonballstar.png), public domain).
* The Dragon Ball Fusion Save Editor 1.5 by **Tinifan**: our Save Editor follows its features, layouts and level table.
* **Kenney** ([kenney.nl](https://kenney.nl)): the signs of the Xbox buttons and keys, from the set "Input Prompts" (CC0).
* **NecroRex**: FusionStudio, whose notes helped to understand the game's code.
* The cheat codes by **ThisisCanada98**, **iSharingan**, **jmapjp** and **kimto**
  ([DragonballFusionsNTR](https://github.com/ThisisCanada98/DragonballFusionsNTR)).
* The authors of the Rust libraries, listed with their licences in [licenses/rust-crates.txt](licenses/rust-crates.txt).

Details and licences: [THIRD_PARTY.md](THIRD_PARTY.md).

## Licence
Our own code is under the [MIT licence](LICENSE): anyone may use, change and share it, as long as the copyright notice stays with it.
There is no warranty. This does not cover other people's work ([THIRD_PARTY.md](THIRD_PARTY.md)) or the game. The decompilation the
port is built with has its own licence, CC0 1.0.

Dragon Ball Fusions is © Bird Studio/Shueisha, Toei Animation, Bandai Namco Entertainment. This is a fan project, not connected to or
endorsed by them.
