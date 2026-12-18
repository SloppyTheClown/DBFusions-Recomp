# Builds the standalone v2.2.0 program: bash port.sh. Output: $RECOMP_WORK/port/target/release/dragon-ball-fusions.exe
# RECOMP_OVERRIDES=<dir> puts our decompiled functions in, the mods in mods/ always are. The result holds game code: never share or commit it.
set -e
. "$(dirname "${BASH_SOURCE[0]}")/test_env.sh"
out=${RECOMP_PORT:-$RECOMP_WORK/port}  # another folder for another GAME_CODE (mods/character_limit/mod_files.py exe)
together=$RECOMP_WORK/port_overrides  # the generator takes one folder
mkdir -p "$together"; rm -f "$together"/*.c
[ -z "$RECOMP_OVERRIDES" ] || cp "$RECOMP_OVERRIDES"/*.c "$together/"
cp "$port"/mods/*/*.c "$together/"
export RECOMP_OVERRIDES=$together
export ZAKURO_CHECKOUT=$RECOMP_WORK/zakuro  # a copy with our changes, listed in runtime/fix_zakuro.py
python -X utf8 "$port/runtime/fix_zakuro.py" "$FUSIONS_ROOT/References/zakuro" "$ZAKURO_CHECKOUT" \
  "$port/cheats/lua"
"$RECOMP_FUSIONS" port "$GAME" "$GAME_CODE" "$GAME_EXHEADER" "$out"
# the dependency versions Zakuro itself was released with; Cargo drops what it does not need
[ -f "$out/Cargo.lock" ] || cp "$ZAKURO_CHECKOUT/Cargo.lock" "$out/Cargo.lock"
python -X utf8 "$port/runtime/fix_gilrs.py" "$out" "$RECOMP_WORK/gilrs-core"  # controller input under Steam
unset CC  # Cargo's own C dependencies use MSVC, not Zig
cargo build --release --manifest-path "$out/Cargo.toml" --target-dir "$out/target"
ls -la "$out/target/release/dragon-ball-fusions.exe"
