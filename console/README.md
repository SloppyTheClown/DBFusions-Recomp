# Mods on a real 3DS

Compiles the same `mods/<name>/<name>.c` the PC port uses for the console and puts them into the game's own `code.bin`. US update 2.2.0 only.
Made 2026-12-25. The result contains the game: make it from your own dump and never share it.

**Experimental: it could damage the game or your save on the 3DS.** Back up the save first; [DBFusions Updater](../console_updater/README.md) does it before
every install, and a save manager such as Checkpoint does it too.

    set ARM_GCC_BIN=<bin folder of an arm-none-eabi gcc>
    python -X utf8 console/build_code.py <code.bin> <out folder> 0.2.0 --content <list> [--join <ids>] [--forms <text>] [--moves <text>] title_version show_added_characters ...

`body_types` and `pose_options` need `game_texts` in the list, `skip_cutscene` needs `battle_speed`, `battle_forms` needs `shared_content` and `unlock_needs`, `character_numbers` needs
`character_hints`; a build without them stops with "undefined reference".

Always give `ex_fusion_release` when a mod package has EX fusions: without it the game loses a fused character who is inside another fusion at the next load.

Give `move_fusions` when one has pairs of moves that make a third one (`move_fusion`): without it the list of what a fused character can learn can run over.

`--content` is the output of Zakuro's example `dump_romfs_file` (`loader/dump_romfs_file.rs`) for the game files that go with this code, `-` without mods. Its list says
what the mods add; other players' programs compare it with theirs ([how](../mods/shared_content/README.md)).

`from_packages.py` prints the texts for `--join` (characters that join by themselves) `--forms` (transformations) and `--moves` (special moves) from the mod packages.

## Controls
| Where | Buttons |
|---|---|
| anywhere | L + R + SELECT: the menu |
| cutscene or notification | START, then A |
| battle | hold START: everything runs up to four times as fast |
| Character List | SELECT: keyboard for the search |
| color page of the character maker or shop | SELECT: colors of your own; X keeps one for later |
| Options | row "Content": Censored / Uncensored |

Special Move Storage finds the Teachable Characters without standing still. The profile of a character you never met says where to find them.
What a cheat unlocks isn't saved, as in the PC port ([how](../mods/cheat_unlocks/README.md)).

After an EX fusion the game asks if the hero keeps the old clothes and if the moves that no longer fit should be placed, as in the PC port
(only tried in an emulator).

## The menu
* **Mods on and off:** from the next start.
* **Cheats:** the port's Lua scripts (`cheats/lua`), at once. Your own ones go into `/3ds/DBFusions_cheats.lua` on the SD card.
* **Save Editor:** main character (name, level, type, rank, race, gender, poses, body, moves, EX fusion), characters, teams, energies, Dragon Balls.
  Changes stay when you save in the game. Not here, but in the PC port: colors, parts, `.avt` files, the free fusion.
* **Test save:** a second save in `/3ds/DBFusions_test`, new or a copy of the real one, which is not written meanwhile. From the next start.
* **Play online** (on, unless you switch it off): Local Multiplayer finds players over the internet, as Online Multiplayer always does, on the PC port or another 3DS with this build. Switch it
  off to play with 3DS consoles nearby. Not encrypted. The server is the one in `/3ds/DBFusions_online.txt` (`host:port`), else the built-in one. It has to answer plain `ws://` ([relay](../relay/README.md)).

`/3ds/DBFusions_log.txt` says for each start which save was found, whether it is the one saved last, and what was saved.

## How it works
* **Place:** our pages follow the game's zeroed memory, from 0x8AF000. The exheader's data section has to cover both, and the game's big memory
  pool is made smaller by the same size, or its graphics find no memory.
* **Start (`boot.S`):** the game's first instruction calls us; we ask the system for execute permission on our pages and go on.
* **A hook:** the function's first instruction becomes a branch to a stub, which saves all registers in a `Context`, calls the override on the
  game's stack and jumps to the address it returns (`runtime.S`). The replaced instruction is kept in front of a branch to the rest of the
  function, that is what `RECOMP_ORIGINAL` reaches. `build_code.py` refuses an instruction it cannot move.
* **Calling the game** (`recomp_call`, `RECOMP_ORIGINAL(x)(ctx)`) is a plain call and always comes back. Overrides open frames right below the
  game's sp, so our own stack starts 0x100 lower and up to 16 words of stack arguments are copied.
* **Buttons and drawing:** `frame.c` (hooks), `menus.c` (menus), `screen.c` (boxes and text into the finished picture), `popup.c`
  (questions and notes that look like the game's; the PC port's `runtime/game_popup.rs` draws the same from `runtime/popup/popup_style.h`).
* **Settings:** `settings.c`, in `/3ds/DBFusions_mods.bin` on the SD card; requests to the file system: `files.c`.
* **Test save:** `test_save.c` changes the game's requests to the file system just before they are sent.
* **Lua:** 5.4.8, unchanged, in `lua/`. `lua_host.c` has what scripts can call, `lua_memory.c` gives it 376 KB of its own, `lua_system.c` the few
  C functions it needs. `pages.lua` makes the lists of the menus. A cheat that takes longer than a millisecond rests ten times as long.
* **Online:** `wireless.c` answers the game's requests for local wireless (`nwm::UDS`) itself, `online.c` carries the messages to the relay on a thread of
  its own. `--trace` makes an emulator's log show what it answers.
* **Memory:** a multiplayer battle needs nearly all the game has; `build_code.py` stops when ours takes too much (`MOST_TAKEN`).

## State
18 mods, the menus and Lua: 434 KB of code, 1.1 MB in all with Lua's memory, and 256 KB for the sockets. No pictures are made here, only on the PC. Not here: One Screen,
upscaling, the higher character limit.
