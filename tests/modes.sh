# modes.sh <dll> <name> <mode[:stop]>...   runs the game to the first field once per mode, then sums the statistics
#   mode: original | check | ours | sabotage; :stop = force a stop in every <stop>th call of a callee
#   e.g. bash modes.sh <folder>/00040000001AA900.dll wide original check ours ours:3 sabotage
# Statistics per function: $RECOMP_WORK/stats_<name>_<mode><stop>.txt. Settings: test_env.sh.
. "$(dirname "${BASH_SOURCE[0]}")/../scripts/test_env.sh"
mkdir -p "$RECOMP_WORK"; dll=${1:?dll}; name=${2:?name}; shift 2; stats=()
for m in "$@"; do
  mode=${m%%:*}; stop=${m#*:}; [ "$stop" = "$m" ] && stop=
  run=${name}_$mode$stop; export FUSIONS_OVERRIDE=$mode FUSIONS_OVERRIDE_STOP=$stop FUSIONS_OVERRIDE_LOG=$RECOMP_WORK/stats_$run.txt
  rm -f "$FUSIONS_OVERRIDE_LOG"; rrun "$run" "$dll" 40001 40000
  grep "glue:\|panick\|abort\|undefined instr" "$RECOMP_WORK/run_$run/log.txt" | head -5 | cut -c1-200
  stats+=("$FUSIONS_OVERRIDE_LOG")
done
python "$(cygpath -m "$(dirname "${BASH_SOURCE[0]}")")/stats.py" "${stats[@]}"
