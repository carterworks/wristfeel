#!/usr/bin/env bash
# usage: check_movie.sh MOVIE CONFIG FRAMES GAME RIG CYCLES DEFER ROM DIR
# One movie in one configuration of check-movies: the game and the rig run the
# same frames and must agree on every column of every frame.
set -u
movie=$1 config=$2 frames=$3 game=$4 rig=$5 cycles=$6 defer=$7 rom=$8 dir=$9
case $config in held) flag=--z80-held ;; *) flag= ;; esac
mkdir -p "$dir/game" "$dir/rig"
if ! "$game" --rom "$rom" --movie "movies/$movie.txt" --frames "$frames" $flag \
    --out "$dir/game" >"$dir/game.log" 2>&1; then
  echo "FAIL: check-movies $movie $config game stopped early:"
  tail -5 "$dir/game.log"; exit 1
fi
if ! "$rig" --cycles "$cycles" --defer "$defer" --rom "$rom" \
    --movie "movies/$movie.txt" --frames "$frames" $flag \
    --out "$dir/rig" >"$dir/rig.log" 2>&1; then
  echo "FAIL: check-movies $movie $config rig stopped early:"
  tail -5 "$dir/rig.log"; exit 1
fi
if ! python3 tools/compare_runs.py "$dir/game" "$dir/rig" \
    --require fb,ram,vram,cram,vsram,regs --name "game-rig-$movie-$config" \
    >"$dir/compare.txt" 2>&1; then
  cat "$dir/compare.txt"
  echo "FAIL: check-movies $movie $config game differs from rig"; exit 1
fi
if ! awk -v want="$frames" '/^fb:/ { if ($2 != "compared=" want) exit 1 }' "$dir/compare.txt"; then
  echo "FAIL: check-movies $movie $config compared fewer than $frames frames"
  cat "$dir/compare.txt"; exit 1
fi
echo "check-movies $movie $config frames=$frames equal"
