#!/usr/bin/env bash
# usage: check_sdl_audio.sh PROBE GAME ROM MOVIE FRAMES WORK
set -u
probe=$1 game=$2 rom=$3 movie=$4 frames=$5 work=$6

fail() { echo "FAIL: check-sdl-audio $*"; exit 1; }
without_devices="$(dirname "${BASH_SOURCE[0]}")/../sdl/without_devices.sh"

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

field() { grep -o "\b$1=[-0-9.]*" "$report" | head -n 1 | cut -d= -f2; }

ran=$(field frames)
[ -n "$ran" ] || fail "the probe printed no report"
[ "$ran" = "$frames" ] || fail "ran $ran frames, wanted $frames"
[ "$(field submitted)" = "$(field expected)" ] ||
  fail "the game submitted $(field submitted) audio frames, the 48 kHz clock gives $(field expected)"
[ "$(field bad_sizes)" = 0 ] || fail "$(field bad_sizes) game frames did not submit 801 or 802 audio frames"
[ "$(field dropped_frames)" = 0 ] || fail "the back end dropped $(field dropped_frames) game frames of audio"
refills=$(field refills_after_start) stalls=$(field host_stall_refills)
[ "$refills" = "$stalls" ] ||
  fail "the queue ran dry $refills times after start-up, $((refills - stalls)) of them without a host stall longer than the queue"
min=$(field min) max=$(field max) growth=$(field growth) cap=$(field cap)
[ "$min" -gt 0 ] || fail "the queue was empty after a paced frame"
[ "$max" -lt "$cap" ] || fail "the queue reached the drop cap ($max >= $cap)"
# One device buffer: the queue level is sampled against a device that drains
# 1024 frames at a time, so a smaller drift is sampling, not growth.
awk -v g="$growth" 'BEGIN { exit !(g > -1024 && g < 1024) }' ||
  fail "the queue level moved by $growth frames between the first and last ten seconds"

spread=
if grep -q '^sdl-audio minute=' "$report"; then
  spread=$(grep '^sdl-audio minute=' "$report" | grep -o 'queue_mean=[0-9]*' | cut -d= -f2 |
    sort -n | awk 'NR == 1 { lo = $1 } { hi = $1 } END { print hi - lo }')
  [ "$spread" -lt 1024 ] || fail "the per-minute mean queue level spread over $spread frames"
fi
pacing() { grep '^sdl-audio pacing' "$report" | grep -o "\b$1=[-0-9.]*" | cut -d= -f2; }

echo "PASS: check-sdl-audio no_audio=video-only no_video=explained frames=$ran submitted=$(field submitted) refills_after_start=$refills host_stall_refills=$stalls min_queue=$min max_queue=$max growth=$growth${spread:+ minute_mean_spread=$spread} host_hz=$(field host_hz) interval_mean_ms=$(pacing interval_mean_ms) interval_worst_ms=$(pacing interval_worst_ms) work_mean_ms=$(pacing work_mean_ms) work_worst_ms=$(pacing work_worst_ms)"
