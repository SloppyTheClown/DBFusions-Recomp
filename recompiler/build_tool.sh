# builds recomp_fusions.exe on a copy of 3dsrecomp that ends functions at overridden addresses (split_at_overrides.py)
# and puts it in $RECOMP_WORK/t_split; about a minute. Then: RECOMP_FUSIONS=$RECOMP_WORK/t_split/release/recomp_fusions.exe
set -e
: "${RECOMP_WORK:?}"
here=$(cygpath -m "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"); refs=${FUSIONS_ROOT:-$here/../..}/References
split=$RECOMP_WORK/3dsrecomp_split
# made again when what it is made with changed
[ -f "$split/Cargo.toml" ] && [ -z "$(find "$here/split_at_overrides.py" "$here/added" -type f -newer "$split/src/discover.rs" -print -quit)" ] || rm -rf "${split:?}"
[ -d "$split" ] || python "$here/split_at_overrides.py" "$refs/3dsrecomp" "$RECOMP_WORK/3dsrecomp_split"
mkdir -p "$RECOMP_WORK/tool_split"
cp -r "$here/src" "$here/Cargo.lock" "$RECOMP_WORK/tool_split/"
sed "s#\.\./\.\./References/3dsrecomp#$RECOMP_WORK/3dsrecomp_split#; s#\.\./\.\./References/zakuro#$refs/zakuro#" "$here/Cargo.toml" > "$RECOMP_WORK/tool_split/Cargo.toml"
cargo build --release --manifest-path "$RECOMP_WORK/tool_split/Cargo.toml" --target-dir "$RECOMP_WORK/t_split"
