# DBFusions Updater for the 3DS (experimental)

> **This could damage the game or your save on the 3DS.** It has been tested on few systems. The save is backed up before every install (below),
> but keep another copy of a save you can't lose.

A program for a 3DS with custom firmware (Luma3DS). While it is open, the port on a PC in the same network finds it (once the player presses
Connect there), sends the console build of the game when it is a newer one, and the 3DS installs it. It updates itself the same way, and it
starts the game.

It holds no game data. The console build does ([`console/`](../console/README.md)): make that from your own dump and never share it.
American version only.

## Using it
1. Install `DBFusions_Updater.cia` on the 3DS (with FBI, for example) and open **DBFusions Updater**.
2. Put the console build, a `.cia`, into the folder `3ds` beside `DragonBallFusions.exe` (in the port: menu > Nintendo 3DS > Open the folder).
   A newer `DBFusions_Updater.cia` can lie there too. Of each the newest is used.
3. In the port choose **Nintendo 3DS...** in the menu and press **Connect**. The first time, both show the same four digits: press **A** on the
   3DS to allow this PC.
4. If the folder has a newer version of this program, the 3DS asks first whether to install it: **A** yes (it restarts afterwards), **B** not now.
5. Before the game's build is sent the port asks: **Install it** or **Not now**.
6. The 3DS backs up the save, then installs. If the backup fails it asks whether to install without one.

Minimize the port's Nintendo 3DS window while it works, and only a progress bar stays in a corner of the game; **+** brings the window back.

The program shows its version at the top right. Version 1.0 can't update itself: the port still sends it the game's build and says so. Copy
`DBFusions_Updater.cia` from the folder `3ds` to the SD card once and install it by hand; from 1.1 on it offers its own updates.

| Button | What |
|---|---|
| A | start the game |
| Y | install the copy on the SD card again, without the PC |
| X | forget the PCs that were allowed |
| SELECT | back up the save now |
| START | close |

It isn't found? Type the address the 3DS shows into the port's Nintendo 3DS window. Some routers keep Wi-Fi devices apart ("guest network",
"client isolation"), then it can't work.

The SD card needs free space for about twice the build while it is updated. The last build stays in `/3ds/DBFusionsUpdater`, so that the next
time only what changed has to be sent.

## Backups of the save
Before anything is installed, also with Y or by an older port, the program copies the game's save to `/3ds/DBFusionsUpdater/saves/<date and time>/`
on the SD card, reads the copy again and compares it. It sends the copy to the PC too, which keeps it in
`save_backups/3ds/<number of the 3DS>/<date and time>/` of the port's data folder. A save that hasn't changed since the newest copy isn't copied again.

The port's window has **Backups to keep** (10 unless changed, for both places; the oldest go first) and **Back up the 3DS save now**. A folder
you give another name, without the date, is never deleted. Both places use the number of the PC that connected last.

After the clock of the 3DS was set back, the next copies get a time just after the newest one, so the newest copy is always the last by name.

The program only ever reads the save. To put a copy back, use a save manager such as Checkpoint: copy the folder's files into a backup of
the game made with it, and restore that one.

## Safety
* It only ever installs the game's update (0004000E001AA900) and newer versions of itself (000400000DBF0500), nothing else.
* Its own new version is checked on the card first and replaces the old one only when the system finishes the install.
* The build is complete and checked on the SD card before the installed update is removed. If the power goes off during the install, the program
  finishes it when it is opened again, and it does not start the game before that.
* A PC has to be allowed once. The key made then travels over the network one time without encryption: allow a PC only in a network you trust.

## Building
`python -X utf8 build.py` (its head lists the tools it needs; devkitPro is not one of them). The version is in `VERSION`: raise it with every
change, or a 3DS that has the old one is not offered the new one. `sender/` is the port's sender as a program of its own:
`send_console_build <folder with the .cia> <file for the keys> [<address of the 3DS> [<folder for the save's backups> [backup]]]`.

| Place | What |
|---|---|
| `source/main.c`, `draw.c` | screens and buttons |
| `source/net.c` | waiting for the PC, the transfer |
| `source/store.c` | the SD card and installing |
| `source/save.c` | backups of the game's save |
| `shim/` | start code, linker script and what libctru expects from devkitPro's C library |
| `../runtime/console_sync.rs` | the PC's side; `console_saves.rs` keeps the backups, `console_window.rs` is the port's window |

## Protocol 2
Port 5790. The PC sends the UDP question `DBFU?` + version byte (2), the 3DS answers `DBFU!` + version byte + its id (16 bytes). Then the PC
connects by TCP: the 3DS is the one that listens, so the PC's firewall has nothing to ask. A message is its length (u32, little endian,
without these five bytes), its type (u8) and its content.

| Type | From | Content |
|---|---|---|
| 1 HELLO | PC | version u16, id 16, random 16, name 32 |
| 2 HELLO | 3DS | version u16, id 16, random 16, PC known u8, installed build 32 (zeros: not known), updater's title version u16 (0: not installed, FFFF: a newer one was not wanted), since 1.2.0 what it can do u8 (bit 0: SAVES) |
| 3 AUTH | PC | HMAC-SHA256(key, "pc" + both random values) |
| 4 AUTH | 3DS | HMAC-SHA256(key, "3ds" + both random values) |
| 5 ASK | 3DS | the player is being asked; the digits, u16 |
| 6 KEY | 3DS | a new key, 32, after A |
| 7 OFFER | PC | HMAC-SHA256(key, "offer" + both random values + the rest) 32, name 64, size u64, count u32, then for each piece its length u32 and SHA-256 |
| 8 NEED | 3DS | one bit for each piece that has to be sent, lowest bit first |
| 9 DATA | PC | number u32, the piece; in order |
| 10 STATUS | 3DS | 1 asking, 2 receiving, 3 installing, 4 making room (u8), done u64, total u64; from 1.1.2 on once a second at least, from the offer or the yes to the result |
| 11 RESULT | 3DS | 0 installed, 1 was installed already, 2 refused, 3 failed (u8), text; since 1.3.0 the text of 0 says how many seconds the SD card, the checks, the network and the install took, for the PC's log |
| 12 UPDATER | PC | HMAC-SHA256(key, "updater" + both random values + the rest) 32, title version u16, name 64, size u32, SHA-256 of the file 32 |
| 13 ANSWER | 3DS | u8: 1 install it, 0 not now |
| 14 SAVES | PC | HMAC-SHA256(key, "saves" + both random values + the rest) 32, backups to keep u8, 1 before an install or 0 u8 |
| 15 SAVE_FILE | 3DS | name 64, content; a file over 256 KB goes on in the next message of the same name |
| 16 SAVES_DONE | 3DS | 0 backed up, 1 no save there, 2 failed, 3 failed and the player wants to install all the same (u8), SHA-256 of the contents of all SAVE_FILE messages 32, the copy's folder or the error 160 |

After AUTH the PC sends UPDATER when its updater `.cia` is newer than the 3DS's, before OFFER. The 3DS asks the player and sends STATUS 1
meanwhile (60 s, then it counts as no). After no the session goes on with OFFER. After yes the PC sends the file as DATA messages in pieces of
up to 256 KB, the 3DS installs it, sends RESULT 0 and restarts; the PC keeps looking and goes on with the game's build.

The PC sends SAVES only to a 3DS that says it can do it: before OFFER, or alone for a backup without an install, then it hangs up after SAVES_DONE. While
the 3DS asks whether to go on without a backup it sends STATUS 1; after no it sends RESULT 2.

The PC sends the pieces with one thread and reads STATUS with another: the 3DS takes nothing while it copies pieces it has, for minutes on a slow
card. When the connection ends, the PC calls again by itself; the 3DS goes on behind the last piece that is right.

Since 1.3.0 the SD card is read and written in whole blocks of 256 KB (`read_ahead`, `write_behind` in `store.c`). Before, each piece was read and written where it
happened to begin. An update of 88 MB of which 3 MB were new took 23 minutes on a real 3DS that way, 21 of them to copy the old pieces from card to card; installing the same file took 82 seconds.

A build's id is the SHA-256 of its list of pieces. The PC cuts where the content says so, not at fixed places, so a piece stays the same when
something in front of it grows.
