# Pairs of moves that make a third one

When two characters do an EX fusion and each has one move of a pair in a slot, the game offers a third move on "Acquired Special Moves". A mod
package can change those pairs and add others ([mod packages](../../docs/mod-packages.md), `move_fusion`): the loader writes them into the
game's table (`battle/pac/ex_skill_fusion_param.bin`). All addresses are v2.2.0's.

| Function | What the mod does there |
|---|---|
| 0x411220 (learn object, character) | makes the list of what a character can learn again when it was made under other rules: with the mods' pairs, or for a multiplayer battle with the game's |
| 0x58AFEC (pairs, move, move) | what two moves make. Only for the caller 0x410DB4, which lists what a fused character can learn: nothing when its list is full (36 moves, the game doesn't check), and in a multiplayer battle the game's own answer |

* Multiplayer: what a fighter can learn is used in a battle by "Mimicry" alone. Since everybody's game answers with the game's own pairs, mods with
  other pairs can play together.
* What didn't fit into the list, and pairs with a move of a mod in them: `mods/learned_moves` says yes when a fused character is taught the result.
* `mods/move_learners` knows the changed pairs, so "Teachable Characters" shows the right ones.

On a 3DS `FUSIONS_MIXED` isn't there, so the pairs of the mods count in multiplayer battles too.
`FUSIONS_OVERRIDE=original` keeps the mod out.
