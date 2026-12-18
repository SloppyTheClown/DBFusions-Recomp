# Rebuilds _Releases/DragonBallFusions from the current decomp checkout: bash scripts/update_release.sh   (about 6 min)
#   --files   only refresh the launchers and copies, don't rebuild the program
# The functions put in are those of the two lists that were run and compared against the original (glue/functions/).
# The result contains the game: private, never shared or committed.
set -e
here=$(cygpath -m "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)")
. "$here/test_env.sh"
release=$FUSIONS_ROOT/_Releases/DragonBallFusions
built=$RECOMP_WORK/port/target/release/dragon-ball-fusions.exe
lists=$port/glue/functions
mkdir -p "$release/game" "$RECOMP_WORK/overrides"
if [ "$1" != --files ]; then
  [ -f "$RECOMP_FUSIONS" ] || (unset CC; bash "$port/recompiler/build_tool.sh")
  cat "$lists/called_leaf_functions.txt" "$lists/called_caller_functions.txt" > "$RECOMP_WORK/overrides_list.txt"
  python -X utf8 "$port/glue/make_glue.py" "$RECOMP_WORK/overrides/glue.c" \
    --list "$RECOMP_WORK/overrides_list.txt" --keep-going > "$RECOMP_WORK/overrides.log" 2>&1 \
    || { tail -5 "$RECOMP_WORK/overrides.log"; exit 1; }
  echo "building, log: $RECOMP_WORK/port_ours.log"
  RECOMP_OVERRIDES=$RECOMP_WORK/overrides bash "$here/port.sh" > "$RECOMP_WORK/port_ours.log" 2>&1 \
    || { tail -5 "$RECOMP_WORK/port_ours.log" | cut -c1-400; exit 1; }
fi
grep -q FUSIONS_OVERRIDE_LOG "$built" || { echo "our functions are not in $built"; exit 1; }
for name in DragonBallFusions DragonBallFusions_Original; do
  cp "$built" "$release/game/$name.exe" || { echo "could not replace $name.exe: close the game first"; exit 1; }
done
# the update is found because it sits beside the game
for file in "$GAME" "$GAME_UPDATE"; do
  copy=$release/game/$(basename "$file")
  [ "$(stat -c %s "$copy" 2>/dev/null)" = "$(stat -c %s "$file")" ] || cp "$file" "$copy"
done
count=$(sed -n 's/^wrote \([0-9]*\) overrides.*/\1/p' "$RECOMP_WORK/overrides.log")
repo=$FUSIONS_DECOMP
state="$(git -C "$repo" log -1 --format='%h %s'), plus $(git -C "$repo" status --short | wc -l) uncommitted files"
python -X utf8 "$here/release/make_files.py" "$release" "${count:?no count in overrides.log}" "$state"
cat "$release/BUILD.txt"; ls -la "$release" "$release/game"
