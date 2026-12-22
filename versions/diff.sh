# How functions of v2.2.0 (USA) differ in another version: bash versions/diff.sh <version> <address> ...   (diff_function.py)
. "$(dirname "${BASH_SOURCE[0]}")/../scripts/test_env.sh"
version=$1; shift
python -X utf8 "$port/versions/diff_function.py" "$(version_code 2.2.0)" "$(version_exheader 2.2.0)" "$VERSION_MAPS/functions_2.2.0.csv" \
  "$(version_code "$version")" "$(version_exheader "$version")" "$VERSION_MAPS/functions_$version.csv" "$VERSION_MAPS/map_$version.tsv" "$@"
