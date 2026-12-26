# After one `rbuild <mods> <out>` (scripts/test_env.sh): compiles only the mods again and links a DLL that boot.exe can use.
#   bash quick_dll.sh <out> <new dll> [mods folder]     a few seconds; a mod that overrides a NEW address needs rbuild again
# rbuild's own DLL runs nothing in boot.exe: it holds several versions and waits for recomp_select(number), called here at loading.
set -e
. "$(dirname "${BASH_SOURCE[0]}")/../scripts/test_env.sh"
out=$(cygpath -m "$1"); dll=$(cygpath -m "$2"); mods=${3:-$port/mods}; code=$out/code
[ -d "$code/hand/0" ] || { echo "quick_dll: no $code/hand/0, run rbuild first"; exit 1; }
work=$dll.d; mkdir -p "$work"
cat > "$work/select.c" <<'C'
int _fltused = 1;
void recomp_select(unsigned number);
__attribute__((constructor)) static void first(void) { recomp_select(0); }
C
new=$(cat "$mods"/*/*.c | grep -oh '^RECOMP_OVERRIDE(0x[0-9A-Fa-f]*' | sort -u | md5sum); old=$(cat "$code"/hand/0/*.c | grep -oh '^RECOMP_OVERRIDE(0x[0-9A-Fa-f]*' | sort -u | md5sum)
[ "$new" = "$old" ] || { echo "quick_dll: the overridden addresses changed, run rbuild again"; exit 1; }
for file in "$mods"/*/*.c; do
  name=$(basename "$file"); [ -f "$code/hand/0/$name" ] || { echo "quick_dll: $name is new, run rbuild again"; exit 1; }
  cmp -s "$file" "$code/hand/0/$name" || { cp "$file" "$code/hand/0/$name"
    # as recomp_fusions does it: this header renames our functions, a file without it gets it too
    first=; grep -q 'include "overrides.h"' "$file" || first="-include hand/0/overrides.h"
    (cd "$code" && "$ZIG" cc -O2 -ffp-contract=off -fno-math-errno -w -I . -I hand/0 $first -c "hand/0/$name" -o "hand/0/${name%.c}.o") || { echo "/* failed */" >> "$code/hand/0/$name"; exit 1; }
    echo "compiled $name"; }
done
"$ZIG" cc -O2 -c "$work/select.c" -o "$work/select.o"
(cd "$code" && find . -name '*.o' > "$work/objects.rsp" && echo "\"$work/select.o\"" >> "$work/objects.rsp" && "$ZIG" cc -shared -o "$dll" "@$work/objects.rsp")
ls -la "$dll"
