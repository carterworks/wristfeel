#!/usr/bin/env bash
# Runs the game on recorded movies with --sound-log and --wav and compares both
# with the reference captures (tests/game_sound/compare_sound.c).
set -u
game=$1 compare=$2 rom=$3 refs=$4 work=$5 wavs=$6
shift 6

fail() { echo "FAIL: check-game-sound $*"; exit 1; }

[ -x "$game" ] || fail "missing $game"
[ -x "$compare" ] || fail "missing $compare"
mkdir -p "$work" "$wavs"
n=0 writes=0 differing=0 min_corr=
for movie in "$@"; do
  ref=$refs/$movie
  [ -f "$ref/ym.log" ] && [ -f "$ref/audio.wav" ] || fail "$movie has no reference capture in $ref (./dev ref-sound MOVIE=$movie)"
  frames=$(awk '/^# frames:/ { print $3; exit }' "movies/$movie.txt")
  [ -n "$frames" ] || frames=3000
  dir=$work/$movie
  rm -rf "$dir"
  mkdir -p "$dir"
  if ! "$game" --rom "$rom" --movie "movies/$movie.txt" --frames "$frames" \
      --sound-log "$dir/sound.log" --wav "$dir/audio.wav" >"$dir/game.out" 2>&1; then
    tail -5 "$dir/game.out"
    fail "$movie: the game stopped early"
  fi
  "$compare" --movie "$movie" --frames "$frames" --ref-log "$ref/ym.log" --log "$dir/sound.log" \
    --ref-wav "$ref/audio.wav" --wav "$dir/audio.wav" >"$dir/compare.txt" 2>&1
  status=$?
  cat "$dir/compare.txt"
  [ "$status" = 0 ] || fail "$movie differs from the reference capture"
  cp "$dir/audio.wav" "$wavs/$movie.wav"
  line=$(grep '^movie ' "$dir/compare.txt")
  w=$(sed -n 's/.* writes=\([0-9]*\) differing=.*/\1/p' <<<"$line")
  d=$(sed -n 's/.* differing=\([0-9]*\)$/\1/p' <<<"$line")
  c=$(sed -n 's/.* correlation=\([0-9.]*\) .*/\1/p' <<<"$line")
  writes=$((writes + w))
  differing=$((differing + d))
  if [ -z "$min_corr" ] || awk -v a="$c" -v b="$min_corr" 'BEGIN { exit !(a < b) }'; then min_corr=$c; fi
  n=$((n + 1))
done

# Determinism: nothing in the sound path may read a clock or host state, so a
# second run of the last movie must write the same log and WAV byte for byte.
dir=$work/$movie
"$game" --rom "$rom" --movie "movies/$movie.txt" --frames "$frames" \
  --sound-log "$dir/sound2.log" --wav "$dir/audio2.wav" >/dev/null 2>&1 || fail "$movie second run stopped early"
cmp -s "$dir/sound.log" "$dir/sound2.log" || fail "$movie sound log differs between two runs"
cmp -s "$dir/audio.wav" "$dir/audio2.wav" || fail "$movie WAV differs between two runs"
echo "determinism: $movie run twice, sound log and WAV identical"
rm -f "$dir/sound2.log" "$dir/audio2.wav"

echo "PASS: check-game-sound movies=$n writes=$writes differing=$differing min_correlation=$min_corr"
