# Battle camera mod (PC port)

Takes out four moments in which a battle is seen from a wrong place. The original game has both. All addresses are v2.2.0's. Made 2026-12-24.

## What it does
* **Before a fighter's commands:** back from the choice of a target the camera glides from above the field to in front of the fighter, through the fighter and around its own axis. The last picture
  of that is a crooked close-up, which looks like a flicker. Glides that turn around are cut, the others stay.
* **Before the next fighter's commands,** when the camera turns around to it: the cut is made in the step that asks for the new view, and the top screen gets it at once. Before, two pictures
  showed the old place with nobody in it, most visible after a transformation.
* **After an animation** (a transformation, a finisher): its things are gone one frame before the battle's camera is back, so the field was seen from where the animation's camera had been.
  Now the normal camera is there at once.
* **After a transformation** the new fighter needs a few pictures to load, and stood there all of a sudden. The light at the end of the animation now stays until the fighter is there, then fades.

The game started with `FUSIONS_OVERRIDE=original` does not have it. `FUSIONS_CAMERA_LOG=1` writes up to 100 lines of what it does to stderr.

## How
| Address | What |
|---|---|
| 0x4F08D0 | updates the battle's camera (r0: +0x164 the camera, +0xA99 its mode, 3 = one of the views in the table at 0x4ED9BC, +0xE24/+0xE25 view now and before, +0xB50.. the glide). The step that asks for another view only sets the glide up. When that glide turns around, the step is done a second time, to the glide's end, and the camera copied to 0x7737D4's |
| 0x51EA5C | takes an animation away (+0x10C its cameras, +0x1E0 their count) |
| 0x4F6A6C | draws the top screen's scene. In the one picture after an animation or a cut the fighters are left out: the one it was about would stand there already and vanish again |
| 0x4DEBA4 | updates the step of a battle that gives a fighter its new look, until that is there |
| 0x4DEA2C | begins that step; the animation runs in it, and when 0x51EA5C takes the animation away the light stays |
| 0x7737D4 | the camera the top screen is drawn with, a copy |

Found by comparing pictures frame by frame, with the game's own code alone too, and writing the camera's values beside them. Tested with one transformation and the commands of two battles.
