# Achievements for RecompLauncher

RecompLauncher has achievements of its own, "Recomp Achievements" (open beta). It keeps, shows and counts them; the game only says what the player has done.

| File | What |
|---|---|
| `runtime/achievements.rs` | the connection to the launcher. Does nothing when the launcher didn't start the game (`RL_SESSION`) |
| `cheats/lua/achievements.lua` | looks at the save four times a second and names what is done. Changes nothing in the game |
| `docs/recomplauncher-achievements.json` | our list: which event is which achievement, with title, points and picture |
| `tests/achievements_test.py` | list and script against each other, and a run of the game with a stand-in for the launcher |

* **The list isn't in the program.** It goes to the launcher's website: the List Builder (https://recomplauncher.com/achievements/make), Import JSON, Save, Send for Review. It is live since 2026-12-30.
  A change of ours has to be imported there again.
* Never rename an event or give an id to another achievement: the launcher knows by them who has what.
* "Beaten" is every `progression` achievement and the `win` one, "Mastered" is all of them.
* **Ranked and Casual:** what happens while playing counts for rankings. After a cheat, the Save Editor or a loaded saved state the session is Casual, and what
  the save had when it was loaded is reported as earlier. Characters, trainings and clothing that cheats unlocked don't count.
* RetroAchievements has no 3DS support, so there was no list to take over. Titles and texts are ours.
* `RL_ACH_TEST=1` writes everything to the log instead, to try it without the launcher.
* A new one: find it in the save, `report("name")` in the script, a line in the list, run the test.
* The 3DS build leaves the script out.
