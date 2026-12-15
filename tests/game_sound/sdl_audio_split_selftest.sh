#!/usr/bin/env bash
set -u
dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$dir/sdl_audio_assert.sh"
check="$dir/check_sdl_audio.sh"
probe_script="$dir/probe_sdl_audio_timing.sh"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

fail() { echo "FAIL: check-sdl-audio-split case=$1 $2"; exit 1; }

R1_FIRST='sdl-audio frames=3600 seconds=61.515 host_hz=58.5223 submitted=2883714 expected=2883714 bad_sizes=0 dropped_frames=28 silence_added=4541 refills_after_start=1 host_stall_refills=1'
R1_QUEUE='sdl-audio queue after warm-up of 60 frames: min=379 at_frame=678 max=12783 below_one_buffer=43 first_10s_mean=2554 last_10s_mean=10586 growth=8032 cap=12000'
R1="$R1_FIRST
$R1_QUEUE"

R2_FIRST='sdl-audio frames=3600 submitted=2883714 expected=2883714 bad_sizes=0 dropped_frames=0 refills_after_start=0 host_stall_refills=0'
R2_QUEUE='sdl-audio queue after warm-up of 60 frames: min=1624 max=2947 growth=3 cap=12000'
R2="$R2_FIRST
$R2_QUEUE"

R3_FIRST="$R2_FIRST"
R3_QUEUE='sdl-audio queue after warm-up of 60 frames: min=0 max=2947 growth=3 cap=12000'
R3="$R3_FIRST
$R3_QUEUE"

printf '%s\n' "$R1" > "$work/R1.txt"
printf '%s\n' "$R2" > "$work/R2.txt"
printf '%s\n' "$R3" > "$work/R3.txt"

for name in R1 R2 R3; do
  out=$(sdl_audio_content_assertions "$work/$name.txt" 3600)
  rc=$?
  if [ "$rc" -ne 0 ] || [ -n "$out" ]; then
    fail 1 "expected content assertions to hold on $name, got exit $rc and '$out'"
  fi
done

failed_ids() {
  printf '%s\n' "$1" | awk 'NF { ids = ids ? ids "," $1 : $1 } END { print ids }'
}

out=$(sdl_audio_timing_assertions "$work/R1.txt")
rc=$?
ids=$(failed_ids "$out")
if [ "$rc" -eq 0 ] || [ "$ids" != "A10,A13,A14" ]; then
  fail 2 "expected timing failed ids A10,A13,A14, got '$ids' (exit $rc)"
fi

out=$(sdl_audio_timing_assertions "$work/R2.txt")
rc=$?
ids=$(failed_ids "$out")
if [ "$rc" -ne 0 ] || [ -n "$ids" ]; then
  fail 3 "expected timing failed ids none, got '$ids' (exit $rc)"
fi

out=$(sdl_audio_timing_assertions "$work/R3.txt")
rc=$?
ids=$(failed_ids "$out")
if [ "$rc" -eq 0 ] || [ "$ids" != "A12" ]; then
  fail 4 "expected timing failed ids A12, got '$ids' (exit $rc)"
fi

sed 's/submitted=2883714/submitted=2883713/' "$work/R2.txt" > "$work/R2-submitted.txt"
out=$(sdl_audio_content_assertions "$work/R2-submitted.txt" 3600)
rc=$?
expected='the game submitted 2883713 audio frames, the 48 kHz clock gives 2883714'
if [ "$rc" -eq 0 ] || [ "$out" != "$expected" ]; then
  fail 5 "expected content failure '$expected', got exit $rc and '$out'"
fi

sed 's/bad_sizes=0/bad_sizes=3/' "$work/R2.txt" > "$work/R2-bad-sizes.txt"
out=$(sdl_audio_content_assertions "$work/R2-bad-sizes.txt" 3600)
rc=$?
expected='3 game frames did not submit 801 or 802 audio frames'
if [ "$rc" -eq 0 ] || [ "$out" != "$expected" ]; then
  fail 6 "expected content failure '$expected', got exit $rc and '$out'"
fi

sed 's/frames=3600/frames=3599/' "$work/R2.txt" > "$work/R2-frames.txt"
out=$(sdl_audio_content_assertions "$work/R2-frames.txt" 3600)
rc=$?
expected='ran 3599 frames, wanted 3600'
if [ "$rc" -eq 0 ] || [ "$out" != "$expected" ]; then
  fail 7 "expected content failure '$expected', got exit $rc and '$out'"
fi

: > "$work/empty.txt"
out=$(sdl_audio_content_assertions "$work/empty.txt" 3600)
rc=$?
expected='the probe printed no report'
if [ "$rc" -eq 0 ] || [ "$out" != "$expected" ]; then
  fail 8 "expected content failure '$expected', got exit $rc and '$out'"
fi

sed 's/refills_after_start=0 host_stall_refills=0/refills_after_start=2 host_stall_refills=1/' "$work/R2.txt" > "$work/R2-refills.txt"
out=$(sdl_audio_timing_assertions "$work/R2-refills.txt")
rc=$?
ids=$(failed_ids "$out")
if [ "$rc" -eq 0 ] || [ "$ids" != "A11" ]; then
  fail 9 "expected timing failed ids A11, got '$ids' (exit $rc)"
fi

timing_texts=(
  'the back end dropped $(field dropped_frames) game frames of audio'
  'the queue ran dry $refills times after start-up, $((refills - stalls)) of them without a host stall longer than the queue'
  'the queue was empty after a paced frame'
  'the queue reached the drop cap ($max >= $cap)'
  'the queue level moved by $growth frames between the first and last ten seconds'
  'the per-minute mean queue level spread over $spread frames'
)
for text in "${timing_texts[@]}"; do
  if grep -qF -- "$text" "$check"; then
    fail 10 "expected check_sdl_audio.sh to contain no timing FAIL text, found '$text'"
  fi
done
if ! grep -qF -- 'sdl_audio_content_assertions' "$check"; then
  fail 10 "expected check_sdl_audio.sh to call sdl_audio_content_assertions, got none"
fi
if ! grep -qF -- 'sdl_audio_content_assertions' "$probe_script"; then
  fail 10 "expected probe_sdl_audio_timing.sh to call sdl_audio_content_assertions, got none"
fi
if ! grep -qF -- 'sdl_audio_timing_assertions' "$probe_script"; then
  fail 10 "expected probe_sdl_audio_timing.sh to call sdl_audio_timing_assertions, got none"
fi

echo "PASS: check-sdl-audio-split cases=10"
