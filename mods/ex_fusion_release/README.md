# Ex-fusion-release mod (PC and 3DS port)

An EX fusion can have a fused character in it, and characters stay usable when the EX fusion they are in is gone. All addresses are v2.2.0's. Made 2026-12-28.

* An EX fusion (0x4249B4) marks both members as inside one (0x42D7C8: bit 4 of the owned entry's +0xC) and not available (0x42D55C: bit 3
  off). Taking it apart (0x425598) turns both around.
* When a save is set up, 0x42592C looks at each character who is the result of an EX fusion, was made (bit 5) and is owned: when a member is
  available or the result isn't, the result is taken away (0x42D788). The members' marks stay.
* **Fusions of fusions:** the inner one is the result of a fusion and, being inside another, not available. So the game took it away at the next load, and its own members
  stayed locked for good. It has no such fusion itself: none of its 731 EX fusions, nor the hero's 273, has the result of an EX fusion as a member. This mod answers
  the question "is the result available?" (0x5912FC, call returning to 0x425C6C) with yes for somebody who is inside a fusion. Since 2026-12-29.
  Taking the outer fusion apart gives the inner one back, whole; the inner one can't be taken apart before that: the page that undoes fusions
  leaves out whoever is inside another one (0x380D28, the "owned" rule of lists, and 0x5879A8 where 0x3C9024 counts).
* **"EX Fused":** the pages of the machine ask 0x590D98 if somebody is inside a fusion, and it says no to every fused character without looking. So
  Cellin could be fused again while he was in Double Krillin. This mod answers from his mark (0x591554). The hero and free fusions are left to the game.
* **The orange "!"** (the picture of the "EX Fused" label) is on the card of everyone who is inside a fusion: in both lists, in the tree of partners and on the first
  person's card, not on other pages. A card (+4 layout, +0xC its pane, +0x58 the character) is filled by 0x37EC08; which list it is in follows from the
  call's place, as a range, because the raised character limit moves the calls. 0x37E798 is called for the same card later: there the mod gives the card's unused
  picture "Picture_cost01" the label's texture and place (`MARK_X`, `MARK_Y`, `MARK_SIZE`). Earlier would not do, 0x37F948 hides that picture in between. In the tree the
  card's pane is one level higher (`TREE_CARD`). Since 2026-12-29.
* Only a circle, a character who is needed to make himself, is left out of the table (`loader/characters.rs`); the mod editor refuses to save one.
* **A mod that was turned off** takes its results away with it, the members stay marked.
* This mod runs right after 0x42592C (the next call of 0x429598) and frees everyone marked as inside who is in no fusion that is there now:
  no row with an owned result has him, and no created hero is fused with him.
* A free fusion marks its members in another way (0x42D92C); those are left alone.
