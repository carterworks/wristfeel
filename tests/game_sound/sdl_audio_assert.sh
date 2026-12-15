sdl_audio_content_assertions() {
  local report=$1
  local wanted=${2:-}
  local field
  field() { grep -o "\b$1=[-0-9.]*" "$report" | head -n 1 | cut -d= -f2; }

  local ran
  ran=$(field frames)
  if [ -z "$ran" ]; then
    printf '%s\n' "the probe printed no report"
    return 1
  fi
  if [ -z "$wanted" ]; then
    wanted=$ran
  fi
  if [ "$ran" != "$wanted" ]; then
    printf 'ran %s frames, wanted %s\n' "$ran" "$wanted"
    return 1
  fi
  local submitted expected
  submitted=$(field submitted)
  expected=$(field expected)
  if [ "$submitted" != "$expected" ]; then
    printf 'the game submitted %s audio frames, the 48 kHz clock gives %s\n' "$submitted" "$expected"
    return 1
  fi
  local bad_sizes
  bad_sizes=$(field bad_sizes)
  if [ "$bad_sizes" != 0 ]; then
    printf '%s game frames did not submit 801 or 802 audio frames\n' "$bad_sizes"
    return 1
  fi
  return 0
}

sdl_audio_timing_assertions() {
  local report=$1
  local field
  field() { grep -o "\b$1=[-0-9.]*" "$report" | head -n 1 | cut -d= -f2; }

  local failed=0
  local dropped
  dropped=$(field dropped_frames)
  if [ "$dropped" != 0 ]; then
    printf 'A10 the back end dropped %s game frames of audio\n' "$dropped"
    failed=1
  fi
  local refills stalls
  refills=$(field refills_after_start)
  stalls=$(field host_stall_refills)
  if [ "$refills" != "$stalls" ]; then
    printf 'A11 the queue ran dry %s times after start-up, %s of them without a host stall longer than the queue\n' \
      "$refills" "$((refills - stalls))"
    failed=1
  fi
  local min max growth cap
  min=$(field min) max=$(field max) growth=$(field growth) cap=$(field cap)
  if ! [ "$min" -gt 0 ]; then
    printf '%s\n' "A12 the queue was empty after a paced frame"
    failed=1
  fi
  if ! [ "$max" -lt "$cap" ]; then
    printf 'A13 the queue reached the drop cap (%s >= %s)\n' "$max" "$cap"
    failed=1
  fi
  if ! awk -v g="$growth" 'BEGIN { exit !(g > -1024 && g < 1024) }'; then
    printf 'A14 the queue level moved by %s frames between the first and last ten seconds\n' "$growth"
    failed=1
  fi
  local spread
  if grep -q '^sdl-audio minute=' "$report"; then
    spread=$(grep '^sdl-audio minute=' "$report" | grep -o 'queue_mean=[0-9]*' | cut -d= -f2 |
      sort -n | awk 'NR == 1 { lo = $1 } { hi = $1 } END { print hi - lo }')
    if ! [ "$spread" -lt 1024 ]; then
      printf 'A15 the per-minute mean queue level spread over %s frames\n' "$spread"
      failed=1
    fi
  fi
  return "$failed"
}
