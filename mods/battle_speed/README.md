# Battle speed

Hold **START** in a battle and everything in it runs up to four times as fast: attacks, transformations, the camera, the messages. Let go and it is
normal again. It works in the port and on a real 3DS (there it goes as fast as the console can). A short press of START still skips an attack's
animation, as in the original game. Not in multiplayer. The question "Skip cutscene?" does not come up in battles any more.

## How it works
The game's main loop is at `0x103FB4`: `0x104774` updates everything once (buttons, sound, the scene, the menus), `0x1044F0` draws it. The mod stands in
front of `0x1044F0` and sends the game to `0x104774` again, with itself as the place to come back to, until there were enough updates. No step of the game is
left out, there are only more of them for each picture.

| Address | What |
|---|---|
| `0x6FBD28` | the fighters of a battle, 0 outside one |
| `*0x6FEC3C + 0x54` | the buttons as `nn::hid` gave them (`0x10A2E0`) |
| `0x6FE838` | bytes +0 and +3: a multiplayer game is on (`0x108404`) |

The mod loader can switch it off (`battle_speed`).
