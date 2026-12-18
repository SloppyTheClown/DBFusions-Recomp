# Helpers to build and run the recompiled game with overrides. Source it from Git Bash: . test_env.sh
#   rbuild <override dir> <output dir>          recompile the game with the *.c overrides of a directory (about 2 min)
#   rrun <name> <dll> <frames> <dump frames>    run it, output in $RECOMP_WORK/run_<name>
# Settings, each can be set beforehand. Paths in the form F:/... (port_paths.py has them for the Python scripts)
: "${FUSIONS_ROOT:=$(cygpath -m "$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)")}"
port=$(cygpath -m "$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)")   # this repo
: "${FUSIONS_DECOMP:=$FUSIONS_ROOT/DBFusions-Decomp}"       # checkout of DBFusions-Decomp
: "${RECOMP_WORK:=F:/Builds/FusionsRecomp}"   # built tools, run data, Zig's cache; a local disk, not the Z: share
: "${RECOMP_FUSIONS:=$RECOMP_WORK/t_split/release/recomp_fusions.exe}"           # made by build_tool.sh; overrides with calls need this patched build
: "${ZAKURO_BOOT:=$RECOMP_WORK/t_zakuro/release/examples/boot.exe}"               # Zakuro's example `boot`
: "${ZIG:=$RECOMP_WORK/zig/zig-x86_64-windows-0.17.0/zig.exe}"                    # Zig 0.17.0
: "${GAME:=$FUSIONS_ROOT/Roms/Dragon Ball Fusions (USA) (Decrypted).3ds}"
: "${GAME_CODE:=$FUSIONS_ROOT/Roms/extracted/2.2.0/exefs/code.bin}"
: "${GAME_EXHEADER:=$FUSIONS_ROOT/Roms/extracted/2.2.0/exheader.bin}"
: "${GAME_UPDATE:=$FUSIONS_ROOT/Roms/UPDATE/Dragon Ball Fusions + Update v2.2.0 + Online Multiplayer (USA) Decrypted.cia}"
export FUSIONS_ROOT FUSIONS_DECOMP RECOMP_WORK ZIG CC="$ZIG cc" ZIG_GLOBAL_CACHE_DIR="$RECOMP_WORK/zigcache" ZIG_LOCAL_CACHE_DIR="$RECOMP_WORK/zigcache"

rbuild() {
    RECOMP_OVERRIDES="$1" "$RECOMP_FUSIONS" build "$GAME" "$GAME_CODE" "$GAME_EXHEADER" "$2" > "$2.log" 2>&1
    echo "build exit $?"
    grep -v Compiled "$2.log" | tail -6 | cut -c1-600
}

rrun() {
    local out="$RECOMP_WORK/run_${1:?name}" w
    rm -rf "$out"; mkdir -p "$out/data"; w=$(cygpath -w "$out")
    TMP="$w" TEMP="$w" ZAKURO_UPDATE="$GAME_UPDATE" ZAKURO_RECOMPILED="$(cygpath -w "$2")" ZAKURO_DATA="$w\\data" \
    ZAKURO_RASTERIZER=hardware ZAKURO_MASH_BUTTONS=1 ZAKURO_DUMP_AT="$4" \
    RUST_LOG=info,cranelift_jit=off,wgpu_core=warn,wgpu_hal=warn \
    timeout --foreground -s KILL "${RRUN_TIMEOUT:-280}" "$ZAKURO_BOOT" "$GAME" "$3" > "$out/log.txt" 2>&1
    echo "run $1 exit $?"
    grep -A3 -e '--- result' "$out/log.txt" | cut -c1-160
}
