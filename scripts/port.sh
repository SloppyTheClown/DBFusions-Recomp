# Builds the standalone program: bash port.sh. Output: $RECOMP_WORK/port/target/release/dragon-ball-fusions.exe
# It holds the code of every version of the game in PORT_VERSIONS (v2.2.0 (USA) and test_env.sh's OTHER_VERSIONS), what they
# share only once, and takes that of the player's version when a game starts (versions/README.md).
# RECOMP_OVERRIDES=<dir> puts our decompiled functions in v2.2.0 (USA), whose addresses they have. The mods in mods/ always are
# in, for the other versions with their addresses moved. The result holds game code: never share or commit it.
set -e
. "$(dirname "${BASH_SOURCE[0]}")/test_env.sh"
out=${RECOMP_PORT:-$RECOMP_WORK/port}
# a tool older than its sources would leave out what they add
[ -f "$RECOMP_FUSIONS" ] && [ -z "$(find "$port"/recompiler/{src,added,*.py,Cargo.toml} -type f -newer "$RECOMP_FUSIONS" -print -quit)" ] \
  || (unset CC; bash "$port/recompiler/build_tool.sh")
mkdir -p "$out" "$VERSION_MAPS"
list=$out/versions.tsv; : > "$list"
for version in ${PORT_VERSIONS:-2.2.0 $OTHER_VERSIONS}; do
  code=$(version_code "$version"); exheader=$(version_exheader "$version"); map=-
  mods=$out/mods_$version  # the generator takes one folder for each version
  mkdir -p "$mods"; rm -f "$mods"/*.c
  if [ "$version" = 2.2.0 ]; then
    # the American v2.2.0 has room for more characters: its code is compiled with the raised limit, and the program changes the
    # player's the same way when a game starts (loader/character_limit.rs)
    python -X utf8 "$port/mods/character_limit/build_code.py" > "$RECOMP_WORK/limit_code.log" || { tail -5 "$RECOMP_WORK/limit_code.log"; exit 1; }
    code=$RECOMP_WORK/limit/code/code.bin; exheader=$GAME_EXHEADER
    [ -z "$RECOMP_OVERRIDES" ] || cp "$RECOMP_OVERRIDES"/*.c "$mods/"
    cp "$port"/mods/*/*.c "$mods/"
  elif [ -f "$code" ] && [ -f "$exheader" ] && [ -f "$(version_rom "$version")" ]; then
    map=$VERSION_MAPS/map_$version.tsv
    [ -f "$map" ] || bash "$port/versions/make_maps.sh" "$version"
    python -X utf8 "$port/versions/retarget.py" "$map" "$mods" "$port"/mods/*/*.c
  else
    echo "left out, its files are not there: $version"; continue
  fi
  printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$version" "$(version_rom "$version")" "$code" "$exheader" "$mods" "$map" >> "$list"
done
export ZAKURO_CHECKOUT=$RECOMP_WORK/zakuro  # a copy with our changes, runtime/zakuro_patches
python -X utf8 "$port/runtime/fix_zakuro.py" "$FUSIONS_ROOT/References/zakuro" "$ZAKURO_CHECKOUT" \
  "$port/cheats/lua"
trim_zig_cache
"$RECOMP_FUSIONS" port "$list" "$out"
# the dependency versions Zakuro itself was released with; Cargo drops what it does not need
[ -f "$out/Cargo.lock" ] || cp "$ZAKURO_CHECKOUT/Cargo.lock" "$out/Cargo.lock"
python -X utf8 "$port/runtime/fix_gilrs.py" "$out" "$RECOMP_WORK/gilrs-core"  # controller input under Steam
unset CC  # Cargo's own C dependencies use MSVC, not Zig
release_flags
(cd "$out" && cargo build -j "${PORT_JOBS:-24}" --release --target-dir "$out/target")
ls -la "$out/target/release/dragon-ball-fusions.exe"
