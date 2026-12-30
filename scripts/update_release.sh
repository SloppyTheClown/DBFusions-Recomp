# Rebuilds _Releases/DragonBallFusions from the current decomp checkout: bash scripts/update_release.sh   (about 6 min)
#   --files   only refresh the launchers and copies, don't rebuild the program
#   --public  build what goes to players: without what is only for us (loader/save_slots.rs). It goes to _Releases/public/DragonBallFusions,
#             our own build and its folder stay as they are
# The functions put in are those of the two lists that were run and compared against the original (glue/functions/).
# The result holds your ROMs: private, never shared or committed. scripts/release/make_public_zip.py makes the one without.
set -e
here=$(cygpath -m "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)")
. "$here/test_env.sh"
release=$FUSIONS_ROOT/_Releases/DragonBallFusions
[ "$1" != --public ] || release=$FUSIONS_ROOT/_Releases/public/DragonBallFusions
built=$RECOMP_WORK/port/target/release/dragon-ball-fusions.exe
loader=$RECOMP_WORK/loader/release/mod_loader.exe
lists=$port/glue/functions
mkdir -p "$release" "$RECOMP_WORK/overrides"
# read when the program is compiled; make_public_zip.py refuses a program built with it
unset FUSIONS_DEVELOPER
[ "$1" = --public ] || export FUSIONS_DEVELOPER=1
if [ "$1" != --files ]; then
  [ -f "$RECOMP_FUSIONS" ] || (unset CC; bash "$port/recompiler/build_tool.sh")
  cat "$lists/called_leaf_functions.txt" "$lists/called_caller_functions.txt" > "$RECOMP_WORK/overrides_list.txt"
  # a function can be replaced once: those that mods/*/*.c replace stay theirs
  taken=$(grep -oh '^RECOMP_OVERRIDE(0x[0-9A-Fa-f]*' "$port"/mods/*/*.c | sed 's/.*0x//' | paste -sd,)
  # and the decompiled ones that count characters have the game's own limit
  python -X utf8 "$port/mods/character_limit/build_code.py" > "$RECOMP_WORK/limit_code.log" || { tail -5 "$RECOMP_WORK/limit_code.log"; exit 1; }
  taken=${taken:?no overrides found in mods},$(paste -sd, "$RECOMP_WORK/limit/code/functions.txt")
  python -X utf8 "$port/glue/make_glue.py" "$RECOMP_WORK/overrides/glue.c" \
    --taken "$taken" --list "$RECOMP_WORK/overrides_list.txt" --keep-going > "$RECOMP_WORK/overrides.log" 2>&1 \
    || { tail -5 "$RECOMP_WORK/overrides.log"; exit 1; }
  python -X utf8 "$port/glue/find_lost_data.py" "$RECOMP_WORK/overrides/glue.c" || { echo "decompiled functions lost data, see above"; exit 1; }
  echo "building, log: $RECOMP_WORK/port_ours.log"
  RECOMP_OVERRIDES=$RECOMP_WORK/overrides bash "$here/port.sh" > "$RECOMP_WORK/port_ours.log" 2>&1 \
    || { tail -5 "$RECOMP_WORK/port_ours.log" | cut -c1-400; exit 1; }
  # the mod loader is a program of its own, from the copy of Zakuro that port.sh has just made
  (unset CC; release_flags; cd "$RECOMP_WORK/zakuro"; cargo build -j "${PORT_JOBS:-24}" --release -p zakuro --bin mod_loader \
    --target-dir "$RECOMP_WORK/loader") > "$RECOMP_WORK/mod_loader.log" 2>&1 \
    || { tail -5 "$RECOMP_WORK/mod_loader.log" | cut -c1-400; exit 1; }
fi
grep -q FUSIONS_OVERRIDE_LOG "$built" || { echo "our functions are not in $built"; exit 1; }
# the layout (user 2026-12-21): the game at the top, its .3ds and update in roms\, the rest in tools\ (make_files.py)
mkdir -p "$release/roms" "$release/tools" "$release/logs"
cp "$built" "$release/DragonBallFusions.exe" || { echo "could not replace DragonBallFusions.exe: close the game first"; exit 1; }
cp "$port/recomplauncher.json" "$release/"   # how RecompLauncher starts it (docs/releasing.md)
cp "$loader" "$release/tools/DBFusions Mod Loader.exe" || { echo "could not replace the mod loader: close it first"; exit 1; }
for version in 2.2.0 $OTHER_VERSIONS; do
  grep -q "^$version	" "$RECOMP_WORK/port/versions.tsv" || echo "not in this program: $version, that game will run slower and without mods"
done
# the update is found because it sits beside the game's .3ds; the Japanese pair is what the uncensoring reads from
# players bring their own: none in the public folder
for file in "$GAME" "$GAME_UPDATE" "$GAME_JP" "$GAME_JP_UPDATE"; do
  [ "$1" != --public ] || break
  [ -f "$file" ] || { echo "not there, left out: $file"; continue; }
  copy=$release/roms/$(basename "$file")
  [ "$(stat -c %s "$copy" 2>/dev/null)" = "$(stat -c %s "$file")" ] || cp "$file" "$copy"
done
# for a 3DS with console_updater/: the port sends the newest console build of this folder (console/README.md)
console=$(ls -t "$FUSIONS_ROOT"/_Releases/3DS_Test/*.cia 2>/dev/null | head -1)
if [ -n "$console" ] && [ "$1" != --public ]; then
  mkdir -p "$release/3ds"
  cmp -s "$console" "$release/3ds/$(basename "$console")" || cp -p "$console" "$release/3ds/"
fi
# the updater program itself (console_updater/build.py): the 3DS is offered a newer one. It has nothing of the game, so players get it too
updater=${UPDATER_BUILD:-F:/.LLMWorkspace/Builds/3ds_updater}/app/DBFusions_Updater.cia
if [ -f "$updater" ]; then
  mkdir -p "$release/3ds"
  cmp -s "$updater" "$release/3ds/DBFusions_Updater.cia" || cp -p "$updater" "$release/3ds/"
fi
count=$(sed -n 's/^wrote \([0-9]*\) overrides.*/\1/p' "$RECOMP_WORK/overrides.log")
repo=$FUSIONS_DECOMP
# a working copy of it on another drive has no git (Tools/common/local_work.py)
git -C "$repo" rev-parse > /dev/null 2>&1 || repo=$FUSIONS_ROOT/DBFusions-Decomp
state="$(git -C "$repo" log -1 --format='%h %s'), plus $(git -C "$repo" status --short | wc -l) uncommitted files"
python -X utf8 "$here/release/make_files.py" "$release" "${count:?no count in overrides.log}" "$state"
cat "$release/version.txt"; ls -la "$release" "$release/roms" "$release/tools"
