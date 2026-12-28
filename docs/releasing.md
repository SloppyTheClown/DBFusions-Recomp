# Making a release

1. Put the new version into `VERSION`, e.g. `0.3.1`. The updater compares it with the release tags by
   [semantic versioning](https://semver.org): an alpha is older than the same version without `-alpha`.
2. `bash scripts/update_release.sh --public` builds the game, one program with the code of [all six versions](../versions/README.md), and the mod
   loader into `<parent>/_Releases/DragonBallFusions/`, about 15 minutes on a fast PC. Play it.
   Build the 3DS program first when it changed: `python -X utf8 console_updater/build.py`. The zip has it, the game's 3DS build never.
   Without `--public` it is our own build, which has "Save slot" in the game settings; step 3 refuses that one.
   `python tests/retarget_test.py <folder of the maps>` checks the mods' addresses in the other versions.
   `python tests/test_add_to_steam.py` and, on Linux or in WSL, `python3 tests/test_add_to_steam_linux.py` check the Steam scripts on a copy of
   Steam's files.
3. `python scripts/release/make_public_zip.py` makes `<parent>/_Releases/public/DragonBallFusions-<version>-windows-x64.zip` and checks it: only the
   files on its list, no ROM, nothing with the name of a user of this PC.
   The zip has `recomplauncher.json` beside the program: [RecompLauncher](https://recomplauncher.com) reads from it which files to ask the player
   for, how to start the game, where the saves are and which settings to show. When an option, a setting or a folder of the program changes, change it
   too; `python tests/launcher_file_test.py` compares them. The launcher gives players only full releases, a pre-release has to be opened as a
   beta there.
4. On GitHub, draft a release with the tag `v<version>`, as a full release: RecompLauncher treats a pre-release as a beta. Write what changed (players see that text in the
   update window) and attach the zip. Publish it.

The updater in older versions takes the first attached `.zip` whose name contains `windows`, checks it against the SHA-256 GitHub
gives for it, and replaces the program and `tools\`. It never touches `roms\`, `documents\`, `logs\` or `save_backups\`.
