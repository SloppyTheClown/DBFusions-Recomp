# bash later_scenes.sh <original|ours|check> <dll> <frames past the state> <state>...: button mashing from saved states, log per function in stats_later_<mode>_<state>.txt
export FUSIONS_OVERRIDE=$1; dll=$2; n=$3; shift 3
. "$(dirname "${BASH_SOURCE[0]}")/../scripts/test_env.sh"
drive=$port/tests/port_drive.py
for s in "$@"; do
  FUSIONS_OVERRIDE_LOG=$RECOMP_WORK/stats_later_${FUSIONS_OVERRIDE}_$s.txt python -X utf8 $drive $n 100 mash=99999 at=$((n/6)),$((n/3)),$((n/2)),$((n*2/3)),$((n-5)) \
    load=$RECOMP_WORK/drive/d_$s.st nosave=1 dll=$dll "later_${FUSIONS_OVERRIDE}_$s=-@-" 2>&1 | cut -c1-420 &
done; wait
