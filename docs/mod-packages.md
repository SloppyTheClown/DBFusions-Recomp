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
| `character` | `like` or `replace`; optional `name`, `full_name`, `description`, `icon`, `look`, `listed`, `fields`, `moves`, `ship_line`, `join`, `needs`, `recruit`, `reward`, `appears` | a new character (a copy of `like` with changes), or changes to one of the game's |
| `ship_line` | `character`, `text` | what one of the game's characters, or `@key`, says when the player meets them on the ship |
| `ex_fusion` | `result`, `first`, `second`; optional `skill`, `rank`, `energy`, `conditions` | who two characters become; a pair the game already has is changed. The two may be results of EX fusions themselves, but nobody can be needed to make himself. |
| `transformation` | `name`, `characters`, `hair`, `aura`, ...: [below](#transformations-and-fusions-in-battle) | a new form that characters can use in battle, like Super Saiyan |
| `battle_fusion` | `result`, `first`, `second`, `moves`; optional `move` | two characters of a team who can fuse in the middle of a battle, like Goten and Trunks |
| `move_fusion` | `result`, `first`, `second` | what two special moves make when two characters with them do an EX fusion: [below](#two-moves-that-make-a-third) |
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
  The American game with its update has room for 1461, the others for 53. One that doesn't fit is left out, with a line in the log.
* Without `icon` a new character with a look of its own gets a picture made by the game itself (`mods/character_pictures`); until that is
  there, and without a look, it shows the icon of `like`. `fields` changes single values of its row in the character table
  (rank, race, stats, pose, ...). `moves`: `[{"move": "0x<general move id>", "level": 10}]`, at most 16, in place of all the moves `like`
  learns; one without any moves (`[]`) learns none. EX fusions learn none in the game.
* Everybody the player owns can show up on the ship, a mod's characters too, at most four at a time. Each has one line: `ship_line` of the `character`, else the
  one of `like`. `{"key": "gohan", "type": "ship_line", "character": "0x100", "text": "I'm hungry..."}` is for somebody who isn't in the package. The bubble has
  4 lines: your own line breaks stay if no line has more than 36 letters, else the port breaks the text after 33. No `<`. Ports before 0.3.2-dev-2 don't know either field.
* `skill`, `rank` (C, B, A, S, G) and `energy` of a fusion may be left out if the game has a fusion with the same result, or with `like` as
  the result; otherwise the package must give them.
* A character can be in at most 344 EX fusions, the created hero in 2496 (688 in other versions than the American game with its update). The
  loader leaves the next one out.
* A new character can always do an EX fusion with the created hero: without one in its package (`first` `0x0`) it gets the one of `like`,
  with the same skill, rank and energy, and without its conditions (the game shows one star, for "level 1 or more"). Players see it in the Save Editor under "Fused with".
* `rows` can't add rows, and refuses tables whose ids are not unique. The list is in `loader/parts.rs`.

### Transformations and fusions in battle
```json
{"key": "potential", "type": "transformation", "name": "Potential Unleashed", "description": "Self\nPotential Unleashed", "label": "PU",
 "boost": 100, "speed": 0, "turns": 3, "energy": 5,
 "hair": "vhair_039a", "hair_color": "#FF2BC6", "hair_color_2": "#20F0FF", "eyes": "#20F0FF",
 "aura": "#FFFFFF", "glow": "#FFFFFF", "rainbow": true, "characters": [{"character": "0x100", "level": 1}]}
{"key": "fusion", "type": "battle_fusion", "result": "@kallohan", "first": "0x241", "second": "0x100",
 "moves": [["0x...", "0x...", "0x..."]]}
```
A **transformation** is a Special Move its characters have in every battle, on top of the moves they equipped. The save doesn't change.
* `characters` (1 to 32) with the level each needs. `0x0` is the created hero. Enemies with the same character have the move too.
* `boost`: percent more power and guard (0 to 1600, default 100, Super Saiyan's). `speed`: percent (-100 to 1600, default 0).
  `turns`: 1 to 99, default 3; 0 lasts the whole battle. `energy`: Ki it costs, 0 to 10, default 5.
* `hair`: `own` (default), `super_saiyan` (the hair and colours Super Saiyan gives; no colours then) or a hair: the game's name for it,
  `"0x..."` or `@key` of a `part`. `hair_color`, `hair_color_2` (many hairs have a second colour) and `eyes`: without them the character's own.
* `aura`: colour of the flames, `glow`: dyes the body, all but a bright rim, by multiplying; white leaves it as
  it is, dark or strong colours darken it (default: same as `aura`). `rainbow: true` lets both change through all colours.
* `gradient`: colours that aura and body run through, round and round:
  `{"stops": [{"at": 0, "color": "#FF2BC6"}, {"at": 50, "color": "#20F0FF"}], "seconds": 2, "spread": 25, "aura": true, "body": 0}`. `stops`: 2 to 12
  colours, `at` is the place in the round in percent (0 to 99); after the last one it goes back to the first. `seconds`: one round, 0.2 to 60 (default 3).
  `spread`: percent of a round each flame is ahead of the one before (default 0). `aura`: do the flames have it (default true)? `body`: how strongly it dyes
  the body in percent (default 30; 0: the body keeps `glow`). It goes before `rainbow`, which is six colours, 3 seconds, spread 9, body 30.
* `part_changes`: what else is worn in the form, `{"<slot>": {"<worn before>": "<worn in the form>"}}`. Slots: `body`, `leg`, `head`, `hair`,
  `face`, `exfp`, `item`. `"*"` stands for every part that has no line of its own, `"none"` takes a part off (not the body). A list of hairs
  like the one Super Saiyan has goes here too, with `"hair": "own"`: `{"hair": {"vhair_002a": "vhair_003a"}}`.
* `parts` of a character in `characters` (`{"character": "0x100", "parts": {"body": "@cape"}}`) is for this character alone and goes before `part_changes`.
* `colors`: `skin`, `gloves`, `top`, `top_2`, `bottom`, `bottom_2`, `boots`, `boots_2`, `tail`, each `"#RRGGBB"`.
* `aura_effect`: another effect of the game as aura, by its id (`"0x4F52D0A4"` is the usual one), or `"none"`. An effect of the mod's own has to be in
  the effects the game has loaded, `effect/_common/ptc_com.jptc`.
* A part `@<mod id>/<key>` of a mod that isn't there leaves that slot as it is; the rest of the form works.
* `part_changes`, `parts`, `colors`, `aura_effect` and 0 turns are new (2026-12-31): older versions of the port refuse the whole mod.
  `gradient` is newer still (from 0.3.2-dev-1 on).
* The mod creation tool (DBFusions-Studio) writes all of this. All lists of one form together have to fit in about 8,000 letters.
* `label`: 1 to 8 letters over the fighter's head; default: the first letters of the name's words.
* The game has room for **4 transformations** of mods at the same time. One more is left out, with a line in the log.

* `scene`, `sounds_of`: a film of its own, as for a `move` below.

```json
{"key": "wave", "type": "move", "like": "0x9d52f93f", "name": "Big Wave", "description": "Enemies\nA bigger one", "energy": 5, "power": 700,
 "scene": "files/wave.jarc", "sounds_of": "spc_as_0380", "characters": [{"character": "0x100", "level": 10}]}
```
A **move** is a special move: `like` makes a new one that starts as a copy of a move of the game, `replace` changes the game's. The id is `ex_skill_param.bin` +A0.
* `characters` (up to 64, at least one for a new move) have it in every battle on top of what they equipped, as with a transformation; the save doesn't
  change, so nothing is lost when the mod goes. A fighter has room for 7 moves, what doesn't fit is left out. Up to 64 moves of all mods can have `characters`.
* `name`, `description` (first line: who it is for), `energy` (Ki, 0 to 10), `power` (0 to 9999, the game's go to about 1000), `effect` (a row of
  `ailment_param.bin`, 0 none). `fields`: other bytes of its row from 0xAC on, as in `rows`. What is left out stays as it is in the game.
* `scene`: the film of the move, a `.jarc` like those in `special/`. It gets a name of its own in the game, no file is replaced. `sounds_of` is the scene of
  the game whose sounds it uses (default: the one the move had). DBFusions-Studio makes these files.
* In multiplayer battles only moves that everyone in the room has are given, film included.
* `needs`: [what has to be done first](#what-has-to-be-done-first).
* New in 0.3.2-dev-1, together with `scene` of a transformation: older versions refuse the whole mod.

#### Moves that are learned
`"learned": "slot"` makes a new move one that is taught into one of the three slots, like the game's, instead of one that is there in every
battle (`"always"`, the default). Only with `like`.

```json
{"key": "wave", "type": "move", "like": "0x9d52f93f", "learned": "slot", "chance": 15, "characters": [{"character": "0x100", "level": 10}]}
```
* `characters` are those who can be taught it, `level` is the level it takes. At most 32, as above.
* `chance`: 0 to 100, default 15 (the game uses 10, 15 and 20): how likely a ring out is to give it to the player.
* Getting it: each move is put into the Special Move Storage once, as grade C, the first time a save is opened with the mod (a new game gets it at
  the next start, and with a full storage a later start tries again). Better grades come from ring outs. Teaching, forgetting and storing are the
  game's own pages. It is not in the Special Move Machine or in encounters, and StreetPass neither sends nor takes it.
* Its versions have the grades of the move it is like.
* The save's four files never hold it, it is in `ex.jprm` ([saves](saves.md)). While the mod is off the slot is empty; the move comes back with the mod.
* On a 3DS (`console/`) it is a move that is always there.
* New in 0.3.2-dev-2: older versions refuse the whole mod.

#### Two moves that make a third
When two characters do an EX fusion and each has one move of a pair in a slot, the game offers a third move on the page after it: Illusion Thunder and
Full Power Special Beam Cannon make Illusion Beam Cannon. The game has 30 such pairs.

```json
{"key": "big_beam", "type": "move_fusion", "result": "@wave", "first": "0x9d52f93f", "second": "0xa04a66db"}
```
* A pair the game has (in either order) makes this `result` instead, any other pair is new. `"result": "none"`: the two make nothing any more.
* All three are general move ids, `"@key"` of a `move` in the package, or `"@<mod id>/<key>"` of a new move of a needed mod. They have to be
  moves that go into slots, so a new one needs `"learned": "slot"` or `"fusion"`.
* `"learned": "fusion"` is for a move that is only made this way: as `"slot"`, but the player gets none in the storage and `characters` may be left out.
  Whoever is in `characters` can be taught it too. `chance` is as with `"slot"`; `needs` are not possible.
* The result is offered as grade C. It can also be taught to the fused character later, when one of the two can learn the first move and the other the second.
* A fusion that exists already gets nothing by itself: the page comes when the EX fusion is made.
* In multiplayer battles the pairs matter only for "Mimicry", which goes by the game's own there. So mods with other pairs can play together.
* On a 3DS the `result` can't be a move of a mod.
* New in 0.3.2-dev-2, together with `"learned": "fusion"`: older versions refuse the whole mod.

A **battle_fusion** gives both characters the move "Fusion" when they are in the same team. After 3 turns, or when the battle ends, they split.
* `result` is a real character of its own, so its stats decide how strong the fusion is. Usually a new `character` in the same package.
* `moves`: the fused fighter's three moves for each ten levels: 1 to 10 lists, the last one counts for all higher levels. Give the id of a
  **version** of the move (`ex_skill_equip_param.bin` +4). Versions have ranks from C to G and bonuses that go with them, and the game's own
  fusions climb through them. A general move id also works, but then the fighter always gets the first version, rank C, the weakest.
* `move`: another fusion move than the normal one, `0x28bee6b1`.

### How the player gets a character
Without any of these a new character can be got the way the one it is like is: recruited in a battle under the same condition, if that one can be.
They can be combined, and all but `join` also work with `replace`, for one of the game's characters.

| Field | What happens |
|---|---|
| `"join": "automatic"` | joins on the title screen, at once or when its `needs` are met |
| `"recruit": {"after": [{"type": "sub_event", "value": "0x573AD5FB"}], "chance": 50}` | can be recruited with the recruiting attack (Zenkai attack) in a battle. `after`: up to two missions that have to be done first, both (`story_event`, `sub_event`); `chance`: 1 to 100 percent, missing = as the one it is like, or if that one has none, what is usual for its rank (C 100, B 75, A 50, S 25, G 12). `true` = at once, `false` = never |
| `"reward": {"type": "sub_event", "value": "0xBC9095E9"}` | a mission gives it, and its result screen shows it. The game's missions give three things at most; one that is full is refused (the log says so) |
| `"appears": {"with": "0x250"}` | fights in the open world wherever this character of the game does |
| an `ex_fusion` with it as `result` | made in the EX fusion machine |

* **Who can be recruited now and isn't owned also turns up on the Ziku-kan Radar by itself**, so a new character with `recruit` can always be met. `appears`
  puts it into the world too. There are at most five in a fight, so somebody makes room: never the one the field shows, never a character who would then be nowhere
  else. If nobody can, the package is refused. To be won over there it needs `recruit` as well.
* A player who did the mission before the mod was there doesn't get its `reward` any more. For them, `"join": "automatic"` with the mission in `needs` is better.
* `recruit: false` keeps a copy of a recruitable character out of the radar, for somebody who should only come from a fusion.

#### What has to be done first
`needs` of a `transformation`, a `move` with `characters` or a `character` with `"join": "automatic"`: 1 to 6 things, **all** of them have to be met, on top of
the `level` in `characters`.
```json
"needs": [{"type": "story_event", "value": "0x0CD2B854"}, {"type": "knows", "value": "0x358B3033"}, {"type": "hp_below", "value": 50}]
```
| `type` | `value` | For a character that joins |
|---|---|---|
| `story_event`, `sub_event` | the id of a main or side mission that is done, as in the conditions of an EX fusion | yes |
| `has_ally`, `defeated` | a character who was recruited, or beaten in a battle | yes |
| `fused` | a character whose EX fusion has been made | yes |
| `allies_over` | at least so many recruited characters | yes |
| `training` | a line of the Training List, from 0 to 117 | yes |
| `count` | `{"of": "ring_outs", "at_least": 100}`, of: `wishes`, `red_energy`, `blue_energy`, `purple_energy`, `yellow_energy`, `green_energy`, `battles_won`, `sub_missions`, `ex_fusions`, `allies_recruited`, `ring_outs`, `knockouts`, `damage_dealt`, `special_moves_used`, `support_attacks`, `ultra_fusions` | yes |
| `rank` | `C`, `B`, `A`, `S` or `G`: the character's own rank, or a higher one | |
| `knows` | a move the character has: its general id (`0x358B3033` is Super Saiyan), or `@` and the key of a move or transformation of the same package | |
| `in_form` | `super_saiyan`, or `@` and the key of a transformation of the same package: only while in it | |
| `hp_below` | 1 to 99: only with less than so many percent of the health | |

* A transformation or move is there from the first battle after everything is done; a character joins the next time the title screen is shown. Nothing is
  saved for it, so a save that has done it all already gets it at once.
* `in_form` and `hp_below` are asked during the battle: until then the move can't be chosen. They are not for a move that is taught into a slot. With
  `replace` they count for everybody who has that move.
* Needs about the player's progress don't count for enemies, and in battles with other players they count as met for everybody: each game only knows
  the progress of its own player.
* A mission that even a finished game never marks as done (main 51, 53, 54 and 124 to 129, side 67 and 76) is refused.
* Older versions refuse the whole mod, and it can't be put on a 3DS yet.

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
* **Models that lack textures** they say they have can crash the game. The page lists them, and "Repair them in the package" (on) puts the game's own light textures in. For a package that
  is installed already the loader shows a yellow caution sign beside its name; its Details say what is wrong and save a repaired copy.
* What it can't place is left out and listed. It needs the game's `.3ds` with the update's `.cia` beside it, to know the game's files.
* The same from a command line, for checks: the example `mod_converter_tool` (header of `loader/mod_converter_tool.rs`).

## Character editor (the loader's page, `loader/character_editor.rs`)
* Makes new characters from one of the game's, or changes those in a mod that is installed: names, profile, rank, type, race, gender, stats and
  growth, moves, voice, pose, size and every part of the look. The result is an ordinary package with a higher version.
* The same page says whether the character is an EX fusion: the two who fuse, skill, energy and up to 6 conditions.
* To ask for something before the created hero can fuse with a character, add an `ex_fusion` with `"first": "0x0"` (the hero), the character as
  `second` and the conditions; the character editor has the same under Fusion.
* Only characters who are in an EX fusion can be picked as the first person at the EX Fusion Machine.
* A character who is the result of a fusion should not have `"join": "automatic"`: the game refuses to make one who is already in the team.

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
| `moves.rs` | special moves: rows in the game's tables, their films, and who has them in battle or can be taught them |
| `battle.rs` | transformations and fusions in battle: rows in the game's tables, and what `mods/battle_forms` needs to know |
| `messages.rs` | adds names and profiles to the game's texts |
| `parts.rs` | new parts, looks and rows: gives the numbers, changes the tables |
| `pictures.rs` | the cards' pictures of new characters, from the photos the game takes |
| `avatars.rs`, `textures.rs`, `features.rs` | those item types |
| `recipes.rs`, `profiles.rs`, `mod_converter.rs`, `character_names.rs` | above |
| `character_editor.rs` | makes and changes characters and fusions in a package |
| `mod_library.rs`, `mod_session.rs` | what the loader does to the mods folder; how loader and game tell each other to restart |
| `runtime/mod_loader.rs`, `mod_window.rs`, `convert_page.rs`, `character_page.rs` | the loader's window and its pages |
| `runtime/achievements.rs` | tells RecompLauncher what the player has done (`docs/achievements.md`) |
| `runtime/steam.rs` | starts the game through Steam when it is in the library there |
| `jarc.rs` | reads and writes the game's archives (`root.jarc`, `configure.jarc`) |
| `packages.rs` | finds, checks and orders the packages; a file is unpacked when the game first reads it, then kept; CRC checked |
| `cpk_layer.rs` | the changed CPK: new header and TOC in memory, the game's own data from the original, mod files after it |
| `runtime/zakuro_patches/0005-Mod-packages.patch` | the changes to Zakuro's own files that join the two |

* The game opens CPKs as RomFS files and finds files in them itself, so the port shows it a CPK that contains the mods. Byte for
  byte what `cpk_pack.py` would write, without writing it.
* A replaced path is changed in every CPK that has it (`DOF.cpk`, `DOF_patch.cpk`), so it doesn't matter which one the game prefers.
  New paths go into `DOF_patch.cpk`, or into `DOF.cpk` when the game is played without its update.
* `root.jarc` is made in memory at the start, from the one the profile already has, with the raised character limit in it (`loader/character_limit.rs`).
* A `romfs/DOF_patch.cpk` in the title's mod folder (how `mod_files.py` sets and the Uncensored patch are used) still works, packages go on
  top. If its file list is behind the content, files can be replaced but not added (warning).
* A package names the files of the updated game (`"game": "2.2.0"`). It is used with all regions, and without the update too; what that game doesn't have is left out.

## Tests
* `cargo test --release -p zakuro-core --lib packages` and `-p zakuro --lib` in the Zakuro copy: every module, and clicks through the pages.
* `python tests/modpack_test.py <packages>`: loader against `cpk_pack.py` byte for byte, plus order, versions, new folders, refused and
  damaged packages. Needs the example `dump_romfs_file` (command in its header). About 20 s.
* `python tests/modpack_parts_test.py <packages with parts>`: the changed tables byte for byte against a second implementation in Python;
  numbers after an update, another order and another mod in front. About a minute.
* `python tests/modpack_fusions_test.py`: characters, EX fusions, transformations and fusions in battle, checked the same way; broken packages and the limits. About 10 s.
* `python tests/modpack_rules_test.py`: ids, versions, order, downloads, refused items. A few seconds.
* `python tests/mod_library_test.py [steps] [seed]`: the loader's code (`loader/mod_library.rs`) and `modpack.py` do the same random
  changes to two folders and must agree after each one. Needs the example `mod_library_tool`. About 20 s.
* The window itself (`runtime/mod_window.rs`) is clicked through in its unit test.
* `python tests/modpack_boot.py <port.exe> <packages>`: starts the game on a new and an old save.
* `python tests/modpack_read_check.py <port.exe>`: proves that the running game reads from a zip (half a minute).

### Results, 2026-12-18
* All of the above pass, with three existing mods together. 
* New and old save: 3000 frames without a crash (2026-12-19 again, with parts and looks). `system.jarc` out of a zip is read 0.25 s after the start; `root.jarc` is not read in
  these 3000 frames, so a boot check says nothing about it or about models.
* A damaged file inside a zip reads as zeros and the game may then wait forever (it does for `system.jarc`); the log names the file.
  `modpack.py install` and `check` find this before the game does.
* 2026-12-19: all modded models seen in the game, also with the raised limit. A new character is in the Character List, can be saved and
  loaded, and the save still loads without the mod. Not seen yet: a new EX fusion in the fusion screen, a new character in battle.
* Not tried: the Uncensored patch, packages of more than a few MB (start time, memory).
