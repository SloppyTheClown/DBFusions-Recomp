# StreetPass mod (PC port)

The game's StreetPass and its Ziku-kan Radar without a 3DS: messages go to other players by themselves. All addresses are v2.2.0's.
Made 2026-12-27.

## What it does
* After every save the game makes its StreetPass message. The mod writes it as `own.pass`; `runtime/street_pass.rs` leaves it at the relay
  (`relay/`) and brings back those of others, up to five at a time. The StreetPass page shows them as people met.
* "Undo StreetPass Registration" and a new game delete the message, here and at the relay.
* The Ziku-kan Radar finds networks: `runtime/radar_networks.rs` makes up 9 or 10 each hour. The real ones around are never looked at.

The game without its update v2.2.0 makes messages of another size, which nobody gets: StreetPass needs the update. The radar doesn't.

Without a relay's address nothing leaves the PC, and the radar still works. A switch under Multiplayer turns StreetPass off.

## The folder
`streetpass/<game>/` in the program's data, named by `FUSIONS_STREETPASS`: `own.pass`, `in/0.pass` to `in/4.pass`, and `off` when the player
isn't registered. The program keeps `sent`, `had` (the ones it has had) and `player` (a random secret, only good for replacing or deleting
the own message) there.

## Checked before the game sees it
Someone else's message is a stranger's file. Only one of the right size, with ids that this game's own tables have, gets in; the rest is
deleted.

## Hooks
| Function | What the mod does there |
|---|---|
| 0x12DD18 | the console's network agreement counts as accepted, only for the StreetPass calls |
| 0x2AA160 | the game removes its StreetPass box: writes `off`, deletes `own.pass` |
| 0x56F6C4 | the page is left: the messages it read are deleted |

The other hooks answer the game's calls of the system's StreetPass library; each says in `street_pass.c` what it stands for.
`FUSIONS_STREETPASS_LOG=1` tells what it does, `FUSIONS_OVERRIDE=original` keeps it out.
