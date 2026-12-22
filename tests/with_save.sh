# bash with_save.sh <mode> <dll> <name> <frames> <mash until> [in=...]: continue the late save of the repacked file set (a copy), see later_scenes.sh
. "$(dirname "${BASH_SOURCE[0]}")/../scripts/test_env.sh"
export FUSIONS_OVERRIDE=$1 FUSIONS_OVERRIDE_LOG=$RECOMP_WORK/stats_save_$1_$3.txt; n=$4
at=$(for i in 1 2 3 4 5 6 7 8 9 10 11; do echo $((n*i/12)); done | paste -sd,),$((n-5))
MSYS2_ARG_CONV_EXCL="*" python -X utf8 "$port/tests/port_drive.py" $n 100 mash=$5 at=$at dll=$2 $6 "save_$1_$3=-@${FUSIONS_ASSETS:?source scripts/test_env.sh first}/mods/repack" 2>&1 | tail -2 | sed 's/\[2026.*cheats[^|]*|//' | cut -c1-300
