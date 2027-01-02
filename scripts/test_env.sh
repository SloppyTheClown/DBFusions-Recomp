# Helpers to build and run the recompiled game with overrides. Source it from Git Bash: . test_env.sh
#   rbuild <override dir> <output dir>          recompile v2.2.0 (USA) with the *.c overrides of a directory: <output dir>/all.dll
#       With mods/cheat_unlocks and others that override a function the character limit changes, set GAME_CODE to the code port.sh makes
#       ($RECOMP_WORK/limit/code/code.bin): otherwise the game loops for ever when a character joins
#   rrun <name> <dll> <frames> <dump frames>    run it, output in $RECOMP_WORK/run_<name>
# Settings, each can be set beforehand or in local_settings.txt (NAME=folder, not in git). Paths in the form F:/... (port_paths.py has them for the Python scripts)
: "${FUSIONS_ROOT:=$(cygpath -m "$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)")}"
port=$(cygpath -m "$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)")   # this repo
if [ -f "$port/local_settings.txt" ]; then
  while IFS='=' read -r name folder; do
    case $name in ''|\#*) continue ;; esac
    [ -n "${!name}" ] || printf -v "$name" %s "${folder%$'\r'}"
  done < "$port/local_settings.txt"
fi
: "${FUSIONS_DECOMP:=$FUSIONS_ROOT/DBFusions-Decomp}"       # checkout of DBFusions-Decomp
: "${RECOMP_WORK:=$FUSIONS_ROOT/Build/port}"   # built tools, run data, Zig's cache; about 10 GB, a local disk
: "${FUSIONS_ASSETS:=$FUSIONS_ROOT/Build/assets}"   # changed game files and test packages; a local disk
: "${RECOMP_FUSIONS:=$RECOMP_WORK/t_split/release/recomp_fusions.exe}"           # made by build_tool.sh; overrides with calls need this patched build
: "${ZAKURO_BOOT:=$RECOMP_WORK/t_zakuro/release/examples/boot.exe}"               # Zakuro's example `boot`
: "${ZIG:=$RECOMP_WORK/zig/zig-x86_64-windows-0.17.0/zig.exe}"                    # Zig 0.17.0
: "${GAME:=$FUSIONS_ROOT/Roms/Dragon Ball Fusions (USA) (Decrypted).3ds}"
# the Japanese game and update: the uncensoring takes files from them too
: "${GAME_JP:=$FUSIONS_ROOT/Roms/Dragon Ball Fusions (Japan).3ds}"
: "${GAME_JP_UPDATE:=$FUSIONS_ROOT/Roms/UPDATE/Dragon Ball Fusions Japan v2.2.0 v3152 Update Patch-decrypted.cia}"
: "${GAME_CODE:=$FUSIONS_ROOT/Roms/extracted/2.2.0/exefs/code.bin}"
: "${GAME_EXHEADER:=$FUSIONS_ROOT/Roms/extracted/2.2.0/exheader.bin}"
: "${GAME_UPDATE:=$FUSIONS_ROOT/Roms/UPDATE/Dragon Ball Fusions + Update v2.2.0 + Online Multiplayer (USA) Decrypted.cia}"
# the other versions of the game the port runs (versions/README.md), by the names their extracted code.bin folders have
: "${OTHER_VERSIONS:=eu-2.2.0 jp-2.2.0 1.0.0 eu-1.0.0 jp-1.0.0}"
: "${GAME_EU:=$FUSIONS_ROOT/Roms/Dragon Ball Fusions (Europe) (En,Fr,De,Es,It).3ds}"
: "${GAME_EU_UPDATE:=$FUSIONS_ROOT/Roms/UPDATE/Dragon Ball Fusions Europe v2.2.0 v1040 Update Patch-decrypted.cia}"
: "${VERSION_MAPS:=$RECOMP_WORK/versions}"   # address maps and what is made with them
: "${EXTRACTED:=$FUSIONS_ROOT/Roms/extracted}"
version_code() { echo "$EXTRACTED/$1/exefs/code.bin"; }
version_exheader() { echo "$EXTRACTED/$1/exheader.bin"; }
version_rom() { case $1 in eu-*) echo "$GAME_EU" ;; jp-*) echo "$GAME_JP" ;; *) echo "$GAME" ;; esac; }
export FUSIONS_ROOT FUSIONS_DECOMP RECOMP_WORK FUSIONS_ASSETS ZIG CC="$ZIG cc" ZIG_GLOBAL_CACHE_DIR="$RECOMP_WORK/zigcache" ZIG_LOCAL_CACHE_DIR="$RECOMP_WORK/zigcache"

# Rust writes the path of every source file into a program, and with it the name of the Windows user. Cargo reads this file
# when it runs in a folder below $RECOMP_WORK, so run it there. crt-static puts Microsoft's C runtime into the program: without it
# a PC that lacks VCRUNTIME140.dll (no Visual C++ package installed) can't start it.
release_flags() {
    local cargo work flags="'-Ctarget-feature=+crt-static', " from file="$RECOMP_WORK/.cargo/config.toml" text
    cargo=$(cygpath -m "${CARGO_HOME:-$USERPROFILE/.cargo}"); work=$(cygpath -m "$RECOMP_WORK")
    for from in "$cargo=cargo" "$work=port"; do
        flags="$flags'--remap-path-prefix=$from', '--remap-path-prefix=${from//\//\\}', "
    done
    text="# written by scripts/test_env.sh: no paths of this PC in the programs, C runtime built in
[build]
rustflags = [$flags]"
    mkdir -p "$RECOMP_WORK/.cargo"
    [ "$(cat "$file" 2>/dev/null)" = "$text" ] || printf '%s\n' "$text" > "$file"
}

# Zig never empties its cache: too big (ZIG_CACHE_MAX_GB, default 40) = emptied before a build; never stops the build
trim_zig_cache() { python -X utf8 "$port/scripts/trim_zig_cache.py" "$ZIG_LOCAL_CACHE_DIR" || true; }

rbuild() {
    mkdir -p "$2"
    trim_zig_cache
    printf '2.2.0\t%s\t%s\t%s\t%s\t-\n' "$GAME" "$GAME_CODE" "$GAME_EXHEADER" "$1" > "$2/versions.tsv"
    "$RECOMP_FUSIONS" build "$2/versions.tsv" "$2" > "$2.log" 2>&1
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
