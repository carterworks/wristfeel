#!/usr/bin/env bash
# Runs the game on recorded movies with --sound-log and --wav and compares both
# with the reference captures (tests/game_sound/compare_sound.c).  The movies and
# the determinism rerun are independent processes and run in parallel
# (tools/run_jobs.py); their reports are printed in movie order.
set -u
if [ "${1:-}" = "--one" ]; then
  shift
  game=$1 compare=$2 rom=$3 refs=$4 work=$5 movie=$6 frames=$7
  ref=$refs/$movie
  dir=$work/$movie
  mkdir -p "$dir"
  if ! "$game" --rom "$rom" --movie "movies/$movie.txt" --frames "$frames" \
      --sound-log "$dir/sound.log" --wav "$dir/audio.wav" >"$dir/game.out" 2>&1; then
    tail -5 "$dir/game.out"
    echo "FAIL: check-game-sound $movie: the game stopped early"
    exit 1
  fi
  "$compare" --movie "$movie" --frames "$frames" --ref-log "$ref/ym.log" --log "$dir/sound.log" \
    --ref-wav "$ref/audio.wav" --wav "$dir/audio.wav" >"$dir/compare.txt" 2>&1
  status=$?
  cat "$dir/compare.txt"
  [ "$status" = 0 ] || { echo "FAIL: check-game-sound $movie differs from the reference capture"; exit 1; }
  exit 0
fi
if [ "${1:-}" = "--again" ]; then
  shift
  game=$1 rom=$2 dir=$3 movie=$4 frames=$5
  mkdir -p "$dir"
  "$game" --rom "$rom" --movie "movies/$movie.txt" --frames "$frames" \
    --sound-log "$dir/sound2.log" --wav "$dir/audio2.wav" >/dev/null 2>&1 ||
    { echo "FAIL: check-game-sound $movie second run stopped early"; exit 1; }
  exit 0
fi

game=$1 compare=$2 rom=$3 refs=$4 work=$5 wavs=$6
shift 6
self=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check.sh
tools=$(cd "$(dirname "${BASH_SOURCE[0]}")/../../tools" && pwd)

fail() { echo "FAIL: check-game-sound $*"; exit 1; }

[ "$#" -gt 0 ] || fail "no movies listed"
[ -x "$game" ] || fail "missing $game"
[ -x "$compare" ] || fail "missing $compare"
mkdir -p "$work" "$wavs"
frames_of() {
  local frames
  frames=$(awk '/^# frames:/ { print $3; exit }' "movies/$1.txt")
  echo "${frames:-3000}"
}
jobs=$work/jobs.txt
: >"$jobs"
for movie in "$@"; do
  ref=$refs/$movie
  [ -f "$ref/ym.log" ] && [ -f "$ref/audio.wav" ] || fail "$movie has no reference capture in $ref (./dev ref-sound MOVIE=$movie)"
  frames=$(frames_of "$movie")
  rm -rf "${work:?}/$movie"
  echo "$movie 200 $frames -- bash $self --one $game $compare $rom $refs $work $movie $frames" >>"$jobs"
done
# Determinism: nothing in the sound path may read a clock or host state, so a
# second run of the last movie must write the same log and WAV byte for byte.
last=$movie
echo "determinism-$last 200 $(frames_of "$last") -- bash $self --again $game $rom $work/determinism-$last $last $(frames_of "$last")" >>"$jobs"
rm -rf "${work:?}/determinism-$last"
runner_out=$work/run_jobs.out
python3 "$tools/run_jobs.py" --log-dir "$work/logs" "$jobs" >"$runner_out" 2>&1
runner_status=$?
grep -v '^run_jobs: FAILED' "$runner_out" || true
if [ "$runner_status" != 0 ]; then
  failed=$(sed -n 's/^run_jobs: FAILED \([^ ]*\) exit=.*/\1/p' "$runner_out" | tr '\n' ' ')
  failed=${failed% }
  if [ -n "$failed" ]; then
    fail "job(s) failed: $failed"
  fi
  fail "job runner exited $runner_status"
fi
for movie in "$@" "determinism-$last"; do
  grep -q '^FAIL:' "$work/logs/$movie.log" && exit 1
done

n=0 writes=0 differing=0 min_corr=
worst_write_68000=0 worst_write_z80fm=0
worst_dac_drift=0 worst_dac_unmatched=0.000000
worst_level=0.00 worst_envelope=
worst_lag=0
for movie in "$@"; do
  dir=$work/$movie
  cp "$dir/audio.wav" "$wavs/$movie.wav"
  line=$(grep '^movie ' "$dir/compare.txt" 2>/dev/null || true)
  [ -n "$line" ] || fail "$movie has no movie result line in $dir/compare.txt"
  w=$(sed -n 's/.* writes=\([0-9]*\) differing=.*/\1/p' <<<"$line")
  d=$(sed -n 's/.* differing=\([0-9]*\)$/\1/p' <<<"$line")
  c=$(sed -n 's/.* correlation=\([0-9.]*\) .*/\1/p' <<<"$line")
  w68000=$(sed -n 's/.*68000 writes=[0-9]* (differing [0-9]*, beyond [0-9]* mclk [0-9]*, worst \([+-][0-9]*\)).*/\1/p' <<<"$line")
  wfm=$(sed -n 's/.*Z80 FM writes=[0-9]* (differing [0-9]*, beyond [0-9]*, worst \([+-][0-9]*\)).*/\1/p' <<<"$line")
  drift=$(sed -n 's/.* max_drift=\([0-9]*\).*/\1/p' <<<"$line")
  unmatched=$(sed -n 's/.* unmatched=\([0-9]*\).*/\1/p' <<<"$line")
  refdac=$(sed -n 's/.* DAC bytes ours=[0-9]* reference=\([0-9]*\).*/\1/p' <<<"$line")
  level=$(sed -n 's/.* level=\([+-][0-9.]*\)dB .*/\1/p' <<<"$line")
  envelope=$(sed -n 's/.* envelope=\([0-9.]*\) .*/\1/p' <<<"$line")
  lag=$(sed -n 's/.* lag=\([+-][0-9]*\) .*/\1/p' <<<"$line")
  writes=$((writes + w))
  differing=$((differing + d))
  if [ -z "$min_corr" ] || awk -v a="$c" -v b="$min_corr" 'BEGIN { exit !(a < b) }'; then min_corr=$c; fi
  w68000=$((w68000 < 0 ? -w68000 : w68000))
  wfm=$((wfm < 0 ? -wfm : wfm))
  lag=$((lag < 0 ? -lag : lag))
  [ "$w68000" -gt "$worst_write_68000" ] && worst_write_68000=$w68000
  [ "$wfm" -gt "$worst_write_z80fm" ] && worst_write_z80fm=$wfm
  [ "$drift" -gt "$worst_dac_drift" ] && worst_dac_drift=$drift
  [ "$lag" -gt "$worst_lag" ] && worst_lag=$lag
  frac=$(awk -v u="$unmatched" -v r="$refdac" 'BEGIN { if (r == 0) r = 1; printf "%.6f", u / r }')
  if awk -v a="$frac" -v b="$worst_dac_unmatched" 'BEGIN { exit !(a > b) }'; then worst_dac_unmatched=$frac; fi
  level_abs=$(awk -v x="$level" 'BEGIN { if (x < 0) x = -x; printf "%.2f", x }')
  if awk -v a="$level_abs" -v b="$worst_level" 'BEGIN { exit !(a > b) }'; then worst_level=$level_abs; fi
  if [ -z "$worst_envelope" ] || awk -v a="$envelope" -v b="$worst_envelope" 'BEGIN { exit !(a < b) }'; then worst_envelope=$envelope; fi
  n=$((n + 1))
done
[ "$n" = "$#" ] || fail "compared $n movies, expected $#"

dir=$work/$last
again=$work/determinism-$last
cmp -s "$dir/sound.log" "$again/sound2.log" || fail "$last sound log differs between two runs"
cmp -s "$dir/audio.wav" "$again/audio2.wav" || fail "$last WAV differs between two runs"
echo "determinism: $last run twice, sound log and WAV identical"
rm -rf "$again"

echo "PASS: check-game-sound movies=$n writes=$writes differing=$differing min_correlation=$min_corr write_offset_68000_mclk=$worst_write_68000/112005 write_offset_z80fm_mclk=$worst_write_z80fm/112005 dac_drift=$worst_dac_drift/80 dac_unmatched_fraction=$worst_dac_unmatched/0.08 correlation=$min_corr/0.85 level_db=$worst_level/0.5 envelope=$worst_envelope/0.99 lag_samples=$worst_lag/no-limit"
