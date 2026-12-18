# timing_sweep.sh <dll> <mode> <runs> [seed]   many short runs (2500 frames, 6 at a time, about 0.4 s each) with random timing
# Finds crashes that need a certain timing: each run forces a stop in every 4th..14th callee call, from a random one on.
# Always run it for `original` too: a crash there is not ours. Prints the crashing <stop>:<first>; repeat one with
#   FUSIONS_OVERRIDE_STOP=<stop> FUSIONS_OVERRIDE_STOP_ONLY=<first>-4294967295
# This found the variadic-return bug of 2026-12-16 (24 of 400), which full runs with fixed spacing hit once in 40.
. "$(dirname "${BASH_SOURCE[0]}")/../scripts/test_env.sh"
mkdir -p "$RECOMP_WORK"; dll=${1:?dll}; mode=${2:?mode}; runs=${3:?runs}; seed=${4:-1}; out=$RECOMP_WORK/sweep_$mode.txt; : > "$out"
for k in $(python -c "
import random, sys
random.seed($seed)
print(*[f'{random.randint(4, 14)}:{random.randint(0, 20000)}' for _ in range($runs)])"); do
  ( run=sweep_${mode}_${k%%:*}_${k#*:}
    export FUSIONS_OVERRIDE=$mode FUSIONS_OVERRIDE_STOP=${k%%:*} FUSIONS_OVERRIDE_STOP_ONLY=${k#*:}-4294967295
    unset FUSIONS_OVERRIDE_LOG; rrun "$run" "$dll" 2500 2500 > /dev/null 2>&1; log=$RECOMP_WORK/run_$run/log.txt
    echo "$k $(grep -a -c 'frames in' "$log") $(grep -a -m1 'panick\|abort\|fatal' "$log" | cut -c40-160)" >> "$out"; rm -rf "$RECOMP_WORK/run_$run" ) &
  while [ "$(jobs -r | wc -l)" -ge 6 ]; do wait -n; done
done; wait
echo "$mode: $(wc -l < "$out") runs, $(grep -vc '^[0-9:]* 1 *$' "$out") bad"; grep -v '^[0-9:]* 1 *$' "$out" | head
