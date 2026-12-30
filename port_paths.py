"""Where things are: the one place the Python scripts of this repo take their folders from.

Every setting can be given as an environment variable or in local_settings.txt; scripts/test_env.sh has the same ones for the shell scripts.
A script in a subfolder starts with
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))     (parents[2] two folders down)
    import port_paths
after which it can import the scripts of the folders in MODULES too.
"""
import os
import sys
from pathlib import Path


PORT = Path(__file__).resolve().parent
# your own folders, NAME=folder on each line, not in git; scripts/test_env.sh and tests/work_folder.ps1 read it too
LOCAL_SETTINGS = PORT / 'local_settings.txt'
_local = dict(line.strip().split('=', 1) for line in LOCAL_SETTINGS.read_text(encoding='utf-8').splitlines()
              if '=' in line and not line.startswith('#')) if LOCAL_SETTINGS.is_file() else {}


def setting(name, default):
    return Path(os.environ.get(name) or _local.get(name) or default)


WORKSPACE = setting('FUSIONS_ROOT', PORT.parent)            # holds Roms/ and the folders below unless they are set
DECOMP = setting('FUSIONS_DECOMP', WORKSPACE / 'DBFusions-Decomp')      # checkout of DBFusions-Decomp
ROMS = WORKSPACE / 'Roms'                                   # your own dump: see README.md
ANALYSIS = WORKSPACE / 'Analysis'                           # lists made from the game, never published
RELEASE = WORKSPACE / '_Releases/DragonBallFusions'         # our own build, made by scripts/update_release.sh
PUBLIC_RELEASE = WORKSPACE / '_Releases/public/DragonBallFusions'   # what players get, the same with --public
WORK = setting('RECOMP_WORK', WORKSPACE / 'Build/port')          # builds and run data; a local disk, several GB
ASSETS = setting('FUSIONS_ASSETS', WORKSPACE / 'Build/assets')     # changed game files and test packages; a local disk

GAME = setting('GAME', ROMS / 'Dragon Ball Fusions (USA) (Decrypted).3ds')
GAME_UPDATE = setting('GAME_UPDATE', ROMS / 'UPDATE/Dragon Ball Fusions + Update v2.2.0 + Online Multiplayer (USA) Decrypted.cia')
GAME_CODE = ROMS / 'extracted/2.2.0/exefs/code.bin'
OLD_SAVE = WORKSPACE / 'Tools/azahar/save_backups/2026-12-18_020914/data/00000001'     # 277 characters; tests only

MODULES = ('glue', 'loader', 'modkit', 'cheats', 'mods/character_limit', 'scripts/release', 'tests')
for folder in MODULES:
    if str(PORT / folder) not in sys.path:
        sys.path.append(str(PORT / folder))
