#!/usr/bin/env bash
# The SDL game must play a movie typed as key events like the headless game plays it, read every
# key and controller button, and quit cleanly. No window opens and no real device is touched.
set -euo pipefail
cd "$(dirname "$0")/../.."
[ -n "${SDL_VIDEODRIVER:-}" ] || SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy exec tests/sdl/without_devices.sh "$0"

fail() { echo "FAIL: sdl $*"; exit 1; }
run=build/run/sdl
frames=1400
game=(build/tests/ristar-sdl --rom rom/ristar.md --session-dir "$run/sessions")
rm -rf "$run"
mkdir -p "$run"

build/ristar-headless --rom rom/ristar.md --movie movies/level1.txt --frames $frames --out "$run/headless" > /dev/null &
SDL_INPUT_MOVIE=movies/level1.txt "${game[@]}" --frames $frames --out "$run/typed" 2> "$run/typed.log" &
"${game[@]}" --frames $frames --out "$run/idle" 2> "$run/idle.log" &
wait
[ "$(grep -vc '^#' "$run/typed/hashes.txt")" = $frames ] || fail "the SDL run did not finish: $(tail -1 "$run/typed.log")"
cmp "$run/headless/hashes.txt" "$run/typed/hashes.txt" || fail "typed keys play differently from the movie"
! cmp -s "$run/idle/hashes.txt" "$run/typed/hashes.txt" || fail "the comparison does not notice missing keys"

mkfifo "$run/stalled"
SDL_AUDIODRIVER=disk SDL_DISKAUDIOFILE=$run/stalled "${game[@]}" --frames 20 2> "$run/stalled.log" || fail "stalled sound: exit status $?"
grep -q "'disk' .* failed: opening the audio device did not return in time (3 s); sound is off" "$run/stalled.log" \
  || fail "stalled sound: $(cat "$run/stalled.log")"

while IFS='|' read -r quit frames want; do
  SDL_INPUT_QUIT=$quit "${game[@]}" --frames 80 --out "$run/$quit" 2> "$run/$quit.log" > /dev/null \
    || fail "$quit: exit status $?"
  [ "$(grep -vc '^#' "$run/$quit/hashes.txt")" = "$frames" ] || fail "$quit: did not stop after $frames frames"
  [ "$(tail -n 1 "$run/$quit.log")" = "ristar: exit: $want" ] || fail "$quit: $(tail -n 1 "$run/$quit.log")"
done <<END
escape|80|reached --frames 80
ctrlq|41|Ctrl+Q
close|41|window closed
quit|41|the desktop asked the game to quit (SDL_QUIT)
END

# A reset vector that leads nowhere: the last line must say why the game stopped.
cp rom/ristar.md "$run/broken.md"
printf "\0\0\3\1" | dd of="$run/broken.md" bs=1 seek=4 conv=notrunc status=none
status=0
"${game[@]}" --rom "$run/broken.md" --frames 80 2> "$run/broken.log" > /dev/null || status=$?
[ $status = 3 ] || fail "a trap: exit status $status"
grep -q "^ristar: exit: TRAP UNKNOWN TARGET 000301 from 000000 kind r; inputs recorded in .*; report in " "$run/broken.log" || fail "a trap: $(tail -n 1 "$run/broken.log")"
rm "$run/broken.md"

build/tests/ristar-sdl buttons > "$run/buttons.log" 2>&1 || { cat "$run/buttons.log"; fail "buttons"; }
build/tests/ristar-sdl controller "$run/controller.err" > "$run/controller.log" 2> "$run/controller.err" \
  || { cat "$run/controller.log"; fail "controller"; }
echo "PASS: sdl"
