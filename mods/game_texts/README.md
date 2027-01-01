# Game texts (part of other mods)

Texts for our own menu lines in the language the game runs in. `body_types`, `pose_options` and `one_screen` need it, so every build with one of them
needs it too, also the one for the 3DS.

* `fusions_language`: finds the language by the game's own word for "Voice" (message 0x393408EA), because the game's setting isn't the same in the American,
  European and Japanese game. The American game has English, French and Spanish, the European one English, German, Spanish, French and Italian.
* `fusions_message`: a text of the game by its id, as 0x170598 finds it.
* `fusions_own_text`, `fusions_write_own`: picks ours for the language and writes it for the game (UTF-16). The American game's Spanish font has no
  upside-down exclamation mark, there it is left out as in the game's own texts.
* `fusions_write_message`: a text of the game without its reading aids (Japanese).

Our texts were not checked by native speakers.
