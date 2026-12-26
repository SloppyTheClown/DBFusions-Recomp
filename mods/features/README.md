# Features

The additions of the port that the mod loader can switch off, one by one: `skip_cutscenes`, `skip_notifications`,
`character_search`, `added_characters`, `custom_colours`, `body_types`, `pose_options`, `battle_speed`.

The loader keeps the choice in `features.json` in the data folder (`loader/features.rs`), the port passes it to the game's code
as `FUSIONS_OFF`, and `features.c` answers the mods that ask. A mod package can need one (`"type": "feature"`), then it's on as
long as that mod is.

A new one: a name in `FEATURES` (`loader/features.rs`), and `fusions_feature_off("name")` in the mod's `enabled()`.
