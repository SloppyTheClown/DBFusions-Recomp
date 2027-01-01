# Making a release

1. Put the new version into `VERSION`, e.g. `0.3.1`. The updater compares it with the release tags by
   [semantic versioning](https://semver.org): an alpha is older than the same version without `-alpha`.
   A build for testing that is not published has the last released version and a fourth number that counts up, e.g. `0.3.1.2`, the same for Windows, Linux and the 3DS.
   Releases for testers: "Dev releases" below.
2. `bash scripts/update_release.sh --public` builds the game, one program with the code of [all six versions](../versions/README.md), and the mod
   loader into `<parent>/_Releases/public/DragonBallFusions/`, about 15 minutes on a fast PC. Play it.
   Build the 3DS program first when it changed: `python -X utf8 console_updater/build.py`. The zip has it, the game's 3DS build never.
   Without `--public` it is our own build in `<parent>/_Releases/DragonBallFusions/`, which has "Save slot" in the game settings and keeps its
   settings in `Documents\DbFusions`; step 3 refuses that one. Neither build touches the other's folder, nor a copy that RecompLauncher installed.
   `python tests/retarget_test.py <folder of the maps>` checks the mods' addresses in the other versions.
   `python tests/test_add_to_steam.py` and, on Linux or in WSL, `python3 tests/test_add_to_steam_linux.py` check the Steam scripts on a copy of
   Steam's files.
3. `python scripts/release/make_public_zip.py` makes `<parent>/_Releases/public/DragonBallFusions-<version>-windows-x64.zip` and checks it: only the
   files on its list, no ROM, nothing with the name of a user of this PC.
   The zip has `recomplauncher.json` beside the program: [RecompLauncher](https://recomplauncher.com) reads from it which files to ask the player
   for, how to start the game, where the saves are and which settings to show. When an option, a setting or a folder of the program changes, change it
   too; `python tests/launcher_file_test.py` compares them. The launcher gives players only full releases, a pre-release has to be opened as a
   beta there.
4. The Linux AppImage, after step 2: `. scripts/test_env.sh; python scripts/linux/build.py; python scripts/linux/pack.py`. It is made on Windows ([scripts/linux](../scripts/linux/build.py))
   and lands beside the zip. Its `recomplauncher.json` is the same file with the Linux program. When libraries changed: `python scripts/release/make_crate_licences.py --linux`.
   Sign the zip once there is a key (below): `python scripts/release/sign.py <zip>` asks for the passphrase and writes `<zip>.sig` beside it.
5. Test the finished files, not the build folder: `python -X utf8 tests/release/run.py release <zip> <AppImage>` runs the scenarios of
   [tests/release/features](../tests/release/features) and writes `<parent>/_Releases/reports/<version>/report.html`; how to set it up is at the top of `run.py`.
   A person answers the scenarios marked `@person` with `run.py answer`. Then `python -X utf8 tests/release/publish_check.py <zip> <AppImage>` has to
   say YES: it refuses files that were not the ones tested, and every open or failed `@blocker` the maintainer has not let through with a reason.
   `run.py push` is the short one for before a push, `run.py build` for a test build, `tests/release/test_runner.py` tests the runner itself.
6. On GitHub, draft a release with the tag `v<version>`, as a full release: RecompLauncher treats a pre-release as a beta. Write what changed (players see that text in the
   update window) and attach the zip, its `.sig` and the AppImage. Publish it.
   The highlights picture shows features only, one box per category (several pictures may share one); bug fixes and layout fixes get none.
7. Afterwards: `run.py after <zip> <AppImage>` compares what players download with what was tested. `tests/release/old_saves.py` makes a save with the new
   release, which later ones have to load. When a library or its version changed, `tests/release/libraries.py changes` shows it, and `accept "<why>"` takes it.

## Dev releases
For contributors and testers, without the release tests. Work is pushed to the branch `dev`; `main` only gets what was released.

* The version is the last public release with `-dev-` and a number that counts up: `0.3.2-dev-1`, `0.3.2-dev-2`. After the public release 0.3.3 it goes on with `0.3.3-dev-1`.
  It counts as newer than the release it is named after (`compare` in `runtime/update_files.rs`, `scripts/release/versions.py`), unlike in semantic versioning.
* On GitHub it is a **pre-release**. That keeps it away from players: the program offers it only to who chose "dev builds too" in Settings > Misc > Updates or runs a dev build already,
  and the updater up to 0.3.2, which knows no such choice, takes it for older than 0.3.2. RecompLauncher leaves pre-releases out too, its Updates tab has them by hand.

1. On `dev`: `python scripts/release/dev_release.py next` writes the next number into `VERSION`.
2. Build and pack as in steps 2 to 4 below "Making a release" (the Linux AppImage may be left out: its users then see no update). Start the game once from the finished zip.
3. Commit and push `dev`. With a key for updates in `runtime/update_keys.txt` the zip has to be signed like any other.
4. `python scripts/release/dev_release.py publish <notes.md> <zip> [<zip>.sig] [<AppImage>]` checks branch, version and files and publishes it.
5. At most 9 dev releases at a time, older ones are deleted on GitHub (the tag may stay): the updater up to 0.3.2 reads only the 10 newest releases.

A public release: merge `dev` into `main`, put the plain version into `VERSION`, go through "Making a release", then bring `main` back into `dev`.
DBFusions-Studio is released the same way, with the same script and `--repo`.

## The updater before 0.3.3
It takes the first attached `.zip` whose name contains `windows`, checks it against the SHA-256 GitHub
gives for it, and replaces the program and `tools\`. It never touches `roms\`, `documents\`, `logs\` or `save_backups\`.

## The key for updates

The SHA-256 comes from the same place as the file, so it is no help when somebody gets into the GitHub account. A signature is: the key for it is only at the
maintainer's. Programs that know a public key (`runtime/update_keys.txt`) install nothing without a right signature; those that know none go by the SHA-256.

Once, by the maintainer, in a terminal of their own:

```powershell
C:\Windows\System32\OpenSSH\ssh-keygen.exe -t ed25519 -C "dbfusions releases" -f <a folder outside the repository>\dbfusions_release
```

* Choose a long passphrase. Make a second key the same way as a spare and keep it somewhere else (a USB stick in a drawer): when the first is lost, players' programs
  still take updates signed with the second. Without a spare they would have to download the next version by hand.
* The files **without** `.pub` never go to GitHub, into a chat, a cloud folder or a release. Whoever has one and the passphrase can update every player's program.
* Add the line in each `.pub` file to `runtime/update_keys.txt`, and `FUSIONS_SIGNING_KEY = <path of the key>` to `local_settings.txt`, which git ignores.
* The first release with the keys is still installed by its SHA-256, as older programs know no key. From the next one on the `.sig` is needed:
  without it nobody's program updates. `tests/release` refuses a release whose signature is missing or wrong.
* A key that may have been seen by others: take its line out, put a new one in, sign that release with the spare.
