# Where v2.2.0 (USA)'s functions and data are in the other versions: bash versions/make_maps.sh [version ...]
# Output: $VERSION_MAPS/map_<version>.tsv. Needs each version's code.bin and exheader.bin, as extracted from the game.
set -e
. "$(dirname "${BASH_SOURCE[0]}")/../scripts/test_env.sh"
here=$port/versions
mkdir -p "$VERSION_MAPS"
functions() {  # <version>: its functions, once
  [ -f "$VERSION_MAPS/functions_$1.csv" ] || "$RECOMP_FUSIONS" analyze "$(version_rom "$1")" "$(version_code "$1")" "$(version_exheader "$1")" \
    "$VERSION_MAPS/functions_$1.csv" > /dev/null
}
functions 2.2.0
for version in ${*:-$OTHER_VERSIONS}; do
  functions "$version"
  printf '%s: ' "$version"
  python -X utf8 "$here/map_addresses.py" "$(version_code 2.2.0)" "$(version_exheader 2.2.0)" "$VERSION_MAPS/functions_2.2.0.csv" \
    "$(version_code "$version")" "$(version_exheader "$version")" "$VERSION_MAPS/functions_$version.csv" "$VERSION_MAPS/map_$version.tsv"
done
