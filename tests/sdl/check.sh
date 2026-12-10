#!/usr/bin/env bash
set -euo pipefail

headless=$1
sdl=$2
buttons=$3
rom=$4
movie=$5
rundir=$6
frames=${7:-1400}
controller=$8
shipped=$9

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
sessions="$rundir/sdl-input-sessions"
if ! SDL_INPUT_MOVIE="$movie" "$sdl" --rom "$rom" --frames "$frames" --session-dir "$sessions" \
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
if ! "$sdl" --rom "$rom" --frames "$control_frames" --session-dir "$sessions" --out "$rundir/sdl-input-noinput" \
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

quit_case() {
  local kind=$1 frames_limit=$2 want_frames=$3 want_line=$4 dir="$rundir/sdl-input-$1" n last

  rm -rf "$dir"
  if ! SDL_INPUT_QUIT="$kind@40" "$sdl" --rom "$rom" --frames "$frames_limit" --session-dir "$sessions" \
       --out "$dir" > "$rundir/sdl-input-$kind.out" 2> "$rundir/sdl-input-$kind.log"; then
    cat "$rundir/sdl-input-$kind.out" "$rundir/sdl-input-$kind.log"
    fail "$kind at frame 40 did not exit with status 0"
  fi
  n=$(frame_count "$dir/hashes.txt")
  [ "$n" = "$want_frames" ] || fail "$kind at frame 40 wrote $n frames, expected $want_frames"
  last=$(tail -n 1 "$rundir/sdl-input-$kind.log")
  [ "$last" = "$want_line" ] || fail "$kind at frame 40: last line '$last', expected '$want_line'"
  echo "$kind at frame 40: exit status 0, frames=$n, last line: $last"
}

quit_case escape 80 80 "ristar: exit: reached --frames 80"
quit_case ctrlq 0 41 "ristar: exit: Ctrl+Q"
quit_case close 0 41 "ristar: exit: window closed"
quit_case quit 0 41 "ristar: exit: the desktop asked the game to quit (SDL_QUIT)"

if ! "$controller" "$rundir/sdl-controller.err" > "$rundir/sdl-controller.log" 2>&1; then
  cat "$rundir/sdl-controller.log"
  fail "controller test failed (its stderr: $rundir/sdl-controller.err)"
fi
cat "$rundir/sdl-controller.log"
controller_cases=$(sed -n 's/^controller: \([0-9]*\) cases$/\1/p' "$rundir/sdl-controller.log")
[ -n "$controller_cases" ] || fail "the controller test reported no case count"

virtual_in_test=$(nm -D --undefined-only "$controller" | grep -c 'SDL_JoystickAttachVirtual')
virtual_in_game=$(nm -D --undefined-only "$shipped" | grep -c 'SDL_JoystickAttachVirtual' || true)
[ "$virtual_in_test" -gt 0 ] || fail "the controller test does not import SDL_JoystickAttachVirtual*, so the nm check below proves nothing"
[ "$virtual_in_game" = 0 ] || fail "the shipped $shipped imports SDL_JoystickAttachVirtual*"
echo "virtual joystick: imported by $(basename "$controller") ($virtual_in_test symbol), not by $(basename "$shipped")"

echo "PASS: sdl-input frames=$frames controller_cases=$controller_cases"
