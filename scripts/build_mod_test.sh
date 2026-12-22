# Builds _Releases/DragonBallFusions_ModTest: the PC port with the mod-related functions in it.   bash scripts/build_mod_test.sh
#   --files   only rewrite the launcher and README, don't rebuild the program
# The functions are glue/functions/mod_functions.txt, taken from the decomp where they match and from
# Analysis/coverage where they only behave like the original. The playable build (update_release.sh) is not touched.
# The result contains game code: private, never shared or committed.
set -e
here=$(cygpath -m "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)")
. "$here/test_env.sh"
release=$FUSIONS_ROOT/_Releases/DragonBallFusions_ModTest
export RECOMP_PORT=$RECOMP_WORK/port_mod PORT_VERSIONS=2.2.0
built=$RECOMP_PORT/target/release/dragon-ball-fusions.exe
mkdir -p "$release" "$RECOMP_WORK/mod_ov"
if [ "$1" != --files ]; then
  # a function can be replaced once: those the port's own mods replace (RECOMP_OVERRIDE(0x00499828) in mods/*/*.c) stay theirs
  taken=$(grep -oh '^RECOMP_OVERRIDE(0x[0-9A-Fa-f]*' "$port"/mods/*/*.c | sed 's/.*0x//' | paste -sd,)
  python -X utf8 "$port/glue/make_glue.py" "$RECOMP_WORK/mod_ov/mod.c" --coverage "$FUSIONS_ROOT/Analysis/coverage" \
    --taken "${taken:?no overrides found in mods}" \
    --list "$port/glue/functions/mod_functions.txt" --keep-going \
    --check-only "$(grep -o '^[0-9A-Fa-f]*' "$port/glue/functions/mod_functions_off.txt" | paste -sd,)" \
    > "$RECOMP_WORK/mod_glue.log" 2>&1 || { tail -5 "$RECOMP_WORK/mod_glue.log"; exit 1; }
  tail -1 "$RECOMP_WORK/mod_glue.log"
  RECOMP_OVERRIDES=$RECOMP_WORK/mod_ov bash "$here/port.sh" > "$RECOMP_WORK/port_mod.log" 2>&1 \
    || { tail -5 "$RECOMP_WORK/port_mod.log" | cut -c1-400; exit 1; }
  grep -q FUSIONS_OVERRIDE_LOG "$built" || { echo "our functions are not in $built"; exit 1; }
  cp "$built" "$release/DragonBallFusions_ModTest.exe" || { echo "close the test game first"; exit 1; }
fi
count=$(sed -n 's/^wrote \([0-9]*\) overrides.*/\1/p' "$RECOMP_WORK/mod_glue.log")
off=$(grep -c "^check only" "$RECOMP_WORK/mod_glue.log" || true)
python -X utf8 "$here/release/make_mod_test_files.py" "$release" "${count:?no count in mod_glue.log}" "$off"
ls -la "$release"
