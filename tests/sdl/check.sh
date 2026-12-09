#!/usr/bin/env bash
set -euo pipefail

headless=$1
sdl=$2
buttons=$3
rom=$4
movie=$5
rundir=$6
frames=${7:-1400}

export SDL_VIDEODRIVER=${SDL_VIDEODRIVER:-dummy}
export SDL_AUDIODRIVER=${SDL_AUDIODRIVER:-dummy}

fail() {
  echo "FAIL: sdl-input $*"
  exit 1
}

frame_count() {
  awk '!/^#/ {n++} END {print n+0}' "$1"
}

mkdir -p "$rundir"

echo "sdl-input: SDL_VIDEODRIVER=$SDL_VIDEODRIVER SDL_AUDIODRIVER=$SDL_AUDIODRIVER"
echo "sdl-input: injecting movies/level1.txt (${frames} frames) as SDL keyboard events"

rm -rf "$rundir/sdl-input-headless" "$rundir/sdl-input-sdl" "$rundir/sdl-input-noinput"
if ! "$headless" --rom "$rom" --movie "$movie" --frames "$frames" \
     --out "$rundir/sdl-input-headless" > /dev/null; then
  fail "headless run failed"
fi
if ! SDL_INPUT_MOVIE="$movie" "$sdl" --rom "$rom" --frames "$frames" \
     --out "$rundir/sdl-input-sdl" > "$rundir/sdl-input-sdl.log"; then
  fail "SDL run failed"
fi
cat "$rundir/sdl-input-sdl.log"
if grep -q 'key_events=0' "$rundir/sdl-input-sdl.log"; then
  fail "the SDL run pushed no key events"
fi

headless_frames=$(frame_count "$rundir/sdl-input-headless/hashes.txt")
sdl_frames=$(frame_count "$rundir/sdl-input-sdl/hashes.txt")
[ "$headless_frames" = "$frames" ] || fail "headless run wrote $headless_frames frames, expected $frames"
[ "$sdl_frames" = "$frames" ] || fail "SDL run wrote $sdl_frames frames, expected $frames"
if ! cmp -s "$rundir/sdl-input-headless/hashes.txt" "$rundir/sdl-input-sdl/hashes.txt"; then
  echo "frame  headless                          sdl"
  { diff <(grep -v '^#' "$rundir/sdl-input-headless/hashes.txt") \
         <(grep -v '^#' "$rundir/sdl-input-sdl/hashes.txt") || true; } | head -4
  fail "SDL frame hashes differ from the headless run"
fi
echo "hashes: $sdl_frames of $sdl_frames frames equal (fb ram vram cram vsram regs)"

control_frames=$frames
[ "$control_frames" -le 1400 ] || control_frames=1400
if ! "$sdl" --rom "$rom" --frames "$control_frames" --out "$rundir/sdl-input-noinput" \
     > "$rundir/sdl-input-noinput.log" 2>&1; then
  fail "SDL run without key events failed"
fi
control_count=$(frame_count "$rundir/sdl-input-noinput/hashes.txt")
[ "$control_count" = "$control_frames" ] || fail "no-input run wrote $control_count frames, expected $control_frames"
if cmp -s <(awk -v n="$control_frames" '!/^#/ && $1 < n' "$rundir/sdl-input-sdl/hashes.txt") \
          <(awk '!/^#/' "$rundir/sdl-input-noinput/hashes.txt"); then
  fail "the SDL run matches the movie run without any key event, so the hashes do not test input"
fi
echo "control: $control_frames frames without key events differ, so the comparison is sensitive to input"
if [ "$control_frames" != "$frames" ]; then
  echo "control: limited because the no-input attract demo hits UNKNOWN TARGET 057BDC at frame 3578,"
  echo "control: in the headless binary as well, so it is not an SDL input difference"
fi

if ! "$buttons" > "$rundir/sdl-input-buttons.log" 2>&1; then
  cat "$rundir/sdl-input-buttons.log"
  fail "per-button test failed"
fi
cat "$rundir/sdl-input-buttons.log"

for kind in escape close quit; do
  dir="$rundir/sdl-input-$kind"

  rm -rf "$dir"
  if ! SDL_INPUT_QUIT="$kind@40" "$sdl" --rom "$rom" --frames 0 --out "$dir" \
       > "$rundir/sdl-input-$kind.log" 2>&1; then
    cat "$rundir/sdl-input-$kind.log"
    fail "$kind at frame 40 did not exit with status 0"
  fi
  n=$(frame_count "$dir/hashes.txt")
  [ "$n" = 41 ] || fail "$kind at frame 40 wrote $n frames, expected 41"
  echo "quit $kind at frame 40: exit status 0, frames=$n"
done

echo "PASS: sdl-input frames=$frames"
