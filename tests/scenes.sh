# scenes.sh <mode> <dll> <tag> <frames past the state> <parallel> <state>...   button mashing from saved states, stats in new_stats/<tag>_<mode>_<state>.txt
# A run that hits a fatal error still ends with exit 0, so its line starts with FATAL
mode=$1 dll=$2 tag=$3 more=$4 par=$5; shift 5
. "$(dirname "${BASH_SOURCE[0]}")/../scripts/test_env.sh"
mkdir -p $RECOMP_WORK/new_stats; export FUSIONS_OVERRIDE=$mode mode dll tag more port
one() { s=$1; f=$RECOMP_WORK/drive/d_$s.st; [ -f $f ] || f=$RECOMP_WORK/drive/$s.st
  export FUSIONS_OVERRIDE_LOG=$RECOMP_WORK/new_stats/${tag}_${mode}_$s.txt; rm -f $FUSIONS_OVERRIDE_LOG
  # the program counts frames from the game's start, so find out where the state is first
  python -X utf8 $port/tests/port_drive.py 1 30 load=$f nosave=1 "nwp_${tag}_$s=-@-" >/dev/null 2>&1
  a=$(sed -n 's/^loaded the state at frame \([0-9]*\).*/\1/p' $RECOMP_WORK/drive/d_nwp_${tag}_$s/log.txt); [ -n "$a" ] || { echo "$s: state does not load"; return; }
  n=$((a+more)); python -X utf8 $port/tests/port_drive.py $n ${LIMIT:-80} mash=999999 at=$((a+more/3)),$((a+more*2/3)),$((n-5)) load=$f nosave=1 dll=$dll "nw_${tag}_${mode}_$s=-@-" 2>&1 | sed 's/exit \([0-9]*\) .*outcome:/exit \1 outcome:/' | cut -c1-250 | sed '/fatal errors/s/^/FATAL /'; }
export -f one; printf '%s\n' "$@" | xargs -P $par -I{} bash -c 'one {}'
