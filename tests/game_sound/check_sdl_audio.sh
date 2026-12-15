#!/usr/bin/env bash
# usage: check_sdl_audio.sh PROBE GAME ROM MOVIE FRAMES WORK
set -u
probe=$1 game=$2 rom=$3 movie=$4 frames=$5 work=$6

fail() { echo "FAIL: check-sdl-audio $*"; exit 1; }
without_devices="$(dirname "${BASH_SOURCE[0]}")/../sdl/without_devices.sh"
source "$(dirname "${BASH_SOURCE[0]}")/sdl_audio_assert.sh"

mkdir -p "$work"

no_audio_err=$work/no-audio.err
SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=no-such-driver "$without_devices" "$game" --rom "$rom" --movie "$movie" \
  --frames 120 > /dev/null 2> "$no_audio_err" ||
  fail "without an audio device the game exited with status $? instead of running video only: $(tail -n 1 "$no_audio_err")"
[ "$(grep -c 'audio unavailable: .*; sound is off, video only' "$no_audio_err")" = 1 ] && grep -q "no-such-driver" "$no_audio_err" ||
  fail "without an audio device the game did not print one line naming the driver and that sound is off: $(cat "$no_audio_err")"
echo "sdl-audio no audio device: $(cat "$no_audio_err")"

no_video_err=$work/no-video.err
if SDL_VIDEODRIVER=no-such-driver SDL_AUDIODRIVER=dummy "$without_devices" "$game" --rom "$rom" --movie "$movie" \
    --frames 1 > /dev/null 2> "$no_video_err"; then
  fail "the game reported success without a video device"
fi
for word in DISPLAY= WAYLAND_DISPLAY= XDG_RUNTIME_DIR= ./play; do
  grep -qF -- "$word" "$no_video_err" || fail "without a video device the error does not mention $word: $(cat "$no_video_err")"
done
echo "sdl-audio no video device:"; sed 's/^/  /' "$no_video_err"
report=$work/sdl-audio.txt
SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy "$without_devices" "$probe" --rom "$rom" --movie "$movie" \
  --frames "$frames" > "$report" 2> "$work/sdl-audio.err" || fail "the game exited with status $?: $(tail -n 1 "$work/sdl-audio.err")"
grep '^sdl-audio' "$report"

if ! content_failure=$(sdl_audio_content_assertions "$report" "$frames"); then
  fail "$content_failure"
fi
field() { grep -o "\b$1=[-0-9.]*" "$report" | head -n 1 | cut -d= -f2; }
ran=$(field frames)
echo "PASS: check-sdl-audio no_audio=video-only no_video=explained frames=$ran submitted=$(field submitted) expected=$(field expected) bad_sizes=0 timing=not-checked-here(see probe-sdl-audio-timing)"
