# Making a release

1. Put the new version into `VERSION`, e.g. `0.1.1-alpha`. The updater compares it with the release tags by
   [semantic versioning](https://semver.org): an alpha is older than the same version without `-alpha`.
2. `bash scripts/update_release.sh` builds the game, one program with the code of [all six versions](../versions/README.md), and the mod
   loader into `<parent>/_Releases/DragonBallFusions/`, about 15 minutes on a fast PC. Play it.
   `python tests/retarget_test.py <folder of the maps>` checks the mods' addresses in the other versions.
   `python tests/test_add_to_steam.py` and, on Linux or in WSL, `python3 tests/test_add_to_steam_linux.py` check the Steam scripts on a copy of
   Steam's files.
3. `python scripts/release/make_public_zip.py` makes `<parent>/_Releases/public/DragonBallFusions-<version>-windows-x64.zip` and checks it: only the
   files on its list, no ROM, nothing with the name of a user of this PC.
4. On GitHub, draft a release with the tag `v<version>`, mark an alpha as a pre-release, write what changed (players see that text in the
   update window) and attach the zip. Publish it.

The updater in older versions takes the first attached `.zip` whose name contains `windows`, checks it against the SHA-256 GitHub
gives for it, and replaces the program and `tools\`. It never touches `roms\`, `documents\`, `logs\` or `save_backups\`.
