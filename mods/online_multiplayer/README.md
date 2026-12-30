# Online Multiplayer mod

"Online Multiplayer" in the Multiplayer room went to Nintendo's servers, which are gone ("Unable to establish a connection."). With this mod it
takes the way of "Local Multiplayer", which this port sends over the internet: the same pages, and a player is looked for by itself.
All addresses are v2.2.0's. Made 2026-12-30.

| Function | What the mod does there |
|---|---|
| 0x39261C | the buttons of the room (page 0xE0B19D16): notes the page |
| 0x5047D0 | begins to connect, r1 = 1 for the wireless and 2 for Nintendo's servers (table 0x5E39DA by the choice, 1 local and 2 online): Online becomes Local |

Without a way to the internet, or with "find players" off, it is the same as "Local Multiplayer" is then: it waits for players nearby or in the same room.
On a 3DS (`console/`) it is the internet in any case; "Local Multiplayer" is too, unless "Play online" is switched off in the menu (L + R + SELECT).
`FUSIONS_OVERRIDE=original` keeps the mod out.
