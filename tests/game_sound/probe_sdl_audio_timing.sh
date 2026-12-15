#!/usr/bin/env bash
# usage: probe_sdl_audio_timing.sh PROBE GAME ROM MOVIE FRAMES WORK
set -u
probe=$1 game=$2 rom=$3 movie=$4 frames=$5 work=$6

without_devices="$(dirname "${BASH_SOURCE[0]}")/../sdl/without_devices.sh"
source "$(dirname "${BASH_SOURCE[0]}")/sdl_audio_assert.sh"

mkdir -p "$work"
report=$work/sdl-audio-timing.txt
load_before=$(cut -d' ' -f1 /proc/loadavg)
SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy "$without_devices" "$probe" --rom "$rom" --movie "$movie" \
  --frames "$frames" > "$report" 2> "$work/sdl-audio-timing.err" ||
  { echo "FAIL: probe-sdl-audio-timing invalid run: the game exited with status $?: $(tail -n 1 "$work/sdl-audio-timing.err")"; exit 1; }
load_after=$(cut -d' ' -f1 /proc/loadavg)

if ! content_failure=$(sdl_audio_content_assertions "$report" "$frames"); then
  echo "FAIL: probe-sdl-audio-timing invalid run: $content_failure"
  exit 1
fi

grep '^sdl-audio' "$report"

timing_failures=$(sdl_audio_timing_assertions "$report" || true)
failed=
if [ -n "$timing_failures" ]; then
  while IFS= read -r line; do
    [ -n "$line" ] || continue
    echo "probe-sdl-audio-timing: $line"
    id=${line%% *}
    failed=${failed:+$failed,}$id
  done <<< "$timing_failures"
fi
timing=ok
if [ -n "$failed" ]; then
  timing=degraded
fi
failed=${failed:--}

field() { grep -o "\b$1=[-0-9.]*" "$report" | head -n 1 | cut -d= -f2; }
pacing() { grep '^sdl-audio pacing' "$report" | grep -o "\b$1=[-0-9.]*" | cut -d= -f2; }

echo "PROBE: sdl-audio-timing timing=$timing failed=$failed load=$load_before/$load_after dropped_frames=$(field dropped_frames) refills_after_start=$(field refills_after_start) host_stall_refills=$(field host_stall_refills) min_queue=$(field min) max_queue=$(field max) cap=$(field cap) growth=$(field growth) host_hz=$(field host_hz) interval_mean_ms=$(pacing interval_mean_ms) interval_worst_ms=$(pacing interval_worst_ms) work_mean_ms=$(pacing work_mean_ms) work_worst_ms=$(pacing work_worst_ms)"

if [ "$timing" = degraded ] && [ "${STRICT:-}" = 1 ]; then
  exit 1
fi
exit 0
