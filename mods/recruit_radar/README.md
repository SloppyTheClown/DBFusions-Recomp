# Ziku-kan Radar with the raised character limit

Each time the radar starts, the game makes seven lists of who can turn up (object +0xD3A0, 80 entries of id and rank each, counts at +0xE7A0):
one for each of the five races, one of EX fusions, one of everybody. In a list are the characters who can be recruited now and aren't owned; one
with fewer than five is filled up with owned ones and EX fusions. All addresses are v2.2.0's.

| Function | What the mod does there |
|---|---|
| 0x46E944 (object) | makes the lists itself, in place of this function and 0x46DB1C, which only it calls |

* Why: 0x46DB1C shuffles the numbers of all characters in an array on its stack with room for 1124, and keeps a byte for each in an array of 1125.
  With `character_limit` there are 2496. It wrote over its own stack, and all lists stayed empty.
* New characters of mod packages are in the lists like the game's own, when `scout_param.bin` lets them be recruited
  ([mod packages](../../docs/mod-packages.md), `recruit`).
* One difference: of two missions both have to be done. The game's own check (0x44595C) doesn't look at the first one when the second is a side mission,
  though a battle (0x47B4EC) does. It concerns three characters of the game.

* Only in the American v2.2.0: the other versions keep the game's limit, and the two without the update have another radar (`retarget: only` in the source).

`FUSIONS_OVERRIDE=original` keeps the mod out.
