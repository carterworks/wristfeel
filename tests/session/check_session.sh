#!/usr/bin/env bash
# usage: check_session.sh <headless> <sdl unpaced> <sdl paced> <rom> <movie> <work dir> <long frames> <paced frames> <no-core-dump library> [part]
#        check_session.sh --list-cases [part]
set -uo pipefail

if [ "${1:-}" = "--list-cases" ]; then
  list_part="${2:-all}"
  case "$list_part" in
    all|full) list=(long paced stall asleep ctrlq close mixed sigint sigterm sigsegv sigkill) ;;
    playback) list=(long mixed) ;;
    pacing) list=(paced stall asleep) ;;
    exit) list=(ctrlq close) ;;
    signals) list=(sigint sigterm sigsegv sigkill) ;;
    *) echo "unknown session part $list_part" >&2; exit 2 ;;
  esac
  printf '%s\n' "${list[@]}"
  exit 0
fi

headless=$1
unpaced=$2
paced=$3
rom=$4
movie=$5
work=$6
long_frames=$7
paced_frames=$8
no_core_dump=$(realpath "$9")
part=${10:-all}
if [ "$part" = all ]; then
  label=check-session
else
  label="check-session-$part"
fi

export SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy

fail() {
  echo "FAIL: $label $*"
  exit 1
}

for f in "$headless" "$unpaced" "$paced"; do
  [ -x "$f" ] || fail "missing $f"
done
rm -rf "$work"
mkdir -p "$work"
cases=0
replayed_frames=0

complete_hashes() {
  grep -E '^[0-9]+( [0-9a-f]{8}){6}$' "$1"
}

session_of() {
  sed -n 's/^ristar: session: recording inputs to //p' "$work/$1.err" | tail -n 1
}

last_line() {
  tail -n 1 "$work/$1.err"
}

start_session() {
  local name=$1 binary=$2
  shift 2
  mkdir -p "$work/$name"
  "$binary" --rom "$rom" --session-dir "$work/$name/sessions" --out "$work/$name/run" "$@" \
    >"$work/$name.out" 2>"$work/$name.err"
}

# Replays the session movie in the headless binary for as many frames as the
# session itself wrote and compares every one of them.
replay_matches() {
  local name=$1 session=$2 frames
  complete_hashes "$work/$name/run/hashes.txt" >"$work/$name/session.hashes"
  frames=$(wc -l <"$work/$name/session.hashes")
  [ "$frames" -gt 0 ] || { echo "the session wrote no complete frame hash"; return 1; }
  rm -rf "$work/$name/replay"
  if ! "$headless" --rom "$rom" --movie "$session" --frames "$frames" --out "$work/$name/replay" \
      >"$work/$name/replay.log" 2>&1; then
    echo "the headless replay stopped early: $(tail -n 1 "$work/$name/replay.log")"
    return 1
  fi
  complete_hashes "$work/$name/replay/hashes.txt" >"$work/$name/replay.hashes"
  if ! cmp -s "$work/$name/session.hashes" "$work/$name/replay.hashes"; then
    local first
    first=$(diff "$work/$name/session.hashes" "$work/$name/replay.hashes" | grep -m1 '^[<>]')
    echo "replay differs from the session; first differing line: $first"
    return 1
  fi
  echo "$frames"
}

check_replay() {
  local name=$1 what=$2 session frames
  session=$(session_of "$name")
  [ -n "$session" ] && [ -f "$session" ] || fail "case $name: no session file named on stderr: $(cat "$work/$name.err")"
  frames=$(replay_matches "$name" "$session") || fail "case $name: $frames"
  echo "$frames" >"$work/$name.frames"
  echo "case $name: $what; $(basename "$session"): headless replay equals the session on all $frames frames"
}

expect_status() {
  local name=$1 got=$2 want=$3
  [ "$got" = "$want" ] || fail "case $name: exit status $got, expected $want; stderr ends: $(tail -n 3 "$work/$name.err")"
}

expect_last_line() {
  local name=$1 want=$2 got
  got=$(last_line "$name")
  case "$got" in
    "$want") ;;
    *) fail "case $name: last line is '$got', expected '$want'" ;;
  esac
}

expect_trailer_frames() {
  local name=$1 want=$2 session got
  session=$(session_of "$name")
  got=$(sed -n 's/^# frames: //p' "$session")
  [ "$got" = "$want" ] || fail "case $name: the session file ends with '# frames: $got', expected $want"
}

wait_for_frame() {
  local name=$1 pid=$2 frame=$3 session
  for _ in $(seq 600); do
    kill -0 "$pid" 2>/dev/null || return 1
    session=$(session_of "$name")
    if [ -n "$session" ] && awk -v f="$frame" '!/^#/ && $1 >= f { found = 1 } END { exit !found }' "$session" 2>/dev/null; then
      return 0
    fi
    sleep 0.05
  done
  return 1
}

audio_log_of() {
  local session
  session=$(session_of "$1")
  echo "${session%.movie}.audio"
}

expect_audio_totals() {
  local name=$1 exit_reason=$2 log
  log=$(audio_log_of "$name")
  [ -f "$log" ] || fail "case $name: no audio log $log next to the session"
  grep -q '^# totals: [0-9]* frames timed, ' "$log" || fail "case $name: $log has no totals line: $(tail -n 3 "$log")"
  grep -qxF "# exit: $exit_reason" "$log" || fail "case $name: $log does not end with '# exit: $exit_reason': $(tail -n 2 "$log")"
}

kill_case() {
  local name=$1 sig=$2 want_status=$3 pid status session
  shift 3
  mkdir -p "$work/$name"
  # The crash cases must not reach the system's crash handler (a core_pattern
  # pipe ignores ulimit -c 0); the library marks the game not dumpable.
  (
    SDL_INPUT_MOVIE=$movie LD_PRELOAD=$no_core_dump exec "$unpaced" --rom "$rom" --session-dir "$work/$name/sessions" \
      --out "$work/$name/run" --frames 0 >"$work/$name.out" 2>"$work/$name.err"
  ) &
  pid=$!
  wait_for_frame "$name" "$pid" 1000 || { kill -9 "$pid" 2>/dev/null; fail "case $name: the game never reached frame 1000: $(tail -n 3 "$work/$name.err")"; }
  kill "-$sig" "$pid"
  { wait "$pid"; } 2>"$work/$name.notice"
  status=$?
  if [ "$sig" = SEGV ]; then
    grep -q 'Segmentation fault' "$work/$name.notice" || fail "case $name: the shell's notice of the crash was not captured: $(cat "$work/$name.notice")"
    grep -q 'core dumped' "$work/$name.notice" && fail "case $name: the crash dumped a core: $(cat "$work/$name.notice")"
  fi
  expect_status "$name" "$status" "$want_status"
  session=$(session_of "$name")
  case "$sig" in
    KILL)
      grep -q '^ristar: exit:' "$work/$name.err" && fail "case $name: a SIGKILLed game cannot print an exit line, yet one is there"
      ;;
    *)
      [[ "$(last_line "$name")" =~ ^"ristar: exit: signal SIG$sig at frame "[0-9]+"; inputs recorded in $session"$ ]] ||
        fail "case $name: last line is '$(last_line "$name")'"
      grep -q "^# exit: signal SIG$sig" "$session" || fail "case $name: the session file has no '# exit: signal SIG$sig' line"
      ;;
  esac
  check_replay "$name" "kill -$sig at frame >= 1000, exit status $status${*:+, $*}"
}

case_long() {
SDL_INPUT_MOVIE=$movie start_session long "$unpaced" --frames "$long_frames"
expect_status long "$?" 0
expect_last_line long "ristar: exit: reached --frames $long_frames"
expect_trailer_frames long "$long_frames"
check_replay long "$movie injected as key events, $long_frames frames, unpaced"

expect_audio_totals long "reached --frames $long_frames"
}

case_paced() {
SDL_INPUT_MOVIE=$movie SDL_INPUT_WINDOW_NOISE=300 start_session paced "$paced" --frames "$paced_frames"
expect_status paced "$?" 0
# Real pacing on a busy machine may let the device run dry; the exit line
# then says so, which is the behaviour under test, not a failure.
[[ "$(last_line paced)" =~ ^"ristar: exit: reached --frames $paced_frames"(\;\ [0-9]+\ audio\ refills?,\ see\ .*\.audio)?$ ]] ||
  fail "case paced: last line is '$(last_line paced)'"
grep -q 'window_events=[1-9]' "$work/paced.out" || fail "case paced: no window event was pushed: $(cat "$work/paced.out")"
check_replay paced "real pacing on the dummy audio queue, focus loss, hide, resize and expose every 300 frames"

expect_audio_totals paced "reached --frames $paced_frames"
if grep -q ' audio refill' "$work/paced.err"; then
  grep -q '^frame [0-9]* audio refill' "$(audio_log_of paced)" ||
    fail "case paced: the exit line counts refills the audio log does not list"
fi
}

case_stall() {
# A 300 ms stall on the game's thread with the shipped pacing: the dummy sound
# device drains its 64 ms cushion, so the next submit refills it.
SDL_INPUT_MOVIE=$movie SDL_INPUT_STALL=200:300 start_session stall "$paced" --frames 400
expect_status stall "$?" 0
stall_log=$(audio_log_of stall)
refill_lines=$(grep -c '^frame [0-9]* audio refill: the device ran dry; queue 0 -> [0-9]*$' "$stall_log")
[ "$refill_lines" -ge 1 ] || fail "case stall: no refill line in $stall_log: $(cat "$stall_log")"
expect_last_line stall "ristar: exit: reached --frames 400; $refill_lines audio refill$([ "$refill_lines" = 1 ] || echo s), see $stall_log"
grep -q '^frame 20[0-9] over budget: [0-9.]* ms, mostly window event burst' "$stall_log" ||
  fail "case stall: the 300 ms stall is not named as an over-budget frame spent in event pumping: $(cat "$stall_log")"
expect_audio_totals stall "reached --frames 400"
check_replay stall "300 ms stall at frame 200 under real pacing: $refill_lines refill line(s), exit line names $(basename "$stall_log")"
}

case_asleep() {
# The same gap with the game's thread asleep inside its own frame work while
# the audio thread drains the queue, as when another program takes the CPU:
# the log must call it "not running", not game work.
SDL_INPUT_MOVIE=$movie SDL_INPUT_GAME_SLEEP=430:300 start_session asleep "$paced" --frames 600
expect_status asleep "$?" 0
asleep_log=$(audio_log_of asleep)
grep -q '^frame 43[0-9] over budget: [0-9.]* ms, mostly not running (another program had the CPU) (game [0-9.]*, not running [0-9][0-9][0-9]\.' "$asleep_log" ||
  fail "case asleep: the 300 ms sleep is not an over-budget frame spent not running in $asleep_log: $(cat "$asleep_log")"
grep -q '^frame [0-9]* audio refill' "$asleep_log" || fail "case asleep: no refill line in $asleep_log: $(cat "$asleep_log")"
[[ "$(last_line asleep)" =~ ^"ristar: exit: reached --frames 600; "[0-9]+" audio refill"s?", see $asleep_log"$ ]] ||
  fail "case asleep: last line is '$(last_line asleep)'"
expect_audio_totals asleep "reached --frames 600"
check_replay asleep "300 ms asleep in the game's frame work at frame 430: $(grep -m1 '^frame 43[0-9] over budget' "$asleep_log" | cut -d'(' -f1)"
}

case_ctrlq() {
SDL_INPUT_MOVIE=$movie SDL_INPUT_QUIT=ctrlq@700 start_session ctrlq "$unpaced" --frames 0
expect_status ctrlq "$?" 0
expect_last_line ctrlq "ristar: exit: Ctrl+Q"
expect_trailer_frames ctrlq 701
check_replay ctrlq "Ctrl+Q at frame 700"
}

case_close() {
SDL_INPUT_MOVIE=$movie SDL_INPUT_QUIT=close@900 start_session close "$unpaced" --frames 0
expect_status close "$?" 0
expect_last_line close "ristar: exit: window closed"
expect_trailer_frames close 901
check_replay close "window closed at frame 900"
}

case_mixed() {
# Keyboard first, then a pad: from the pad's first input on, the game must see
# the pad alone (the held Right key is dropped, a later Return does not pause),
# and the session must hold exactly that.
cat >"$work/mixed-keys.movie" <<'EOF'
0 .
420 S
430 .
700 S
710 .
1000 S
1010 .
1300 S
1310 .
1900 R
2050 RS
2060 R
2100 RB
2110 R
2500 .
EOF
cat >"$work/mixed-pad.movie" <<'EOF'
0 .
1950 B
1960 .
2000 R
2200 RC
2210 R
2400 .
EOF
mixed_frames=2600
SDL_INPUT_MOVIE=$work/mixed-keys.movie SDL_INPUT_PAD_MOVIE=$work/mixed-pad.movie \
  start_session mixed "$unpaced" --frames "$mixed_frames"
expect_status mixed "$?" 0
expect_last_line mixed "ristar: exit: reached --frames $mixed_frames"
grep -q 'pad_movie=yes pad_changes=[1-9]' "$work/mixed.out" || fail "case mixed: the pad script did not run: $(cat "$work/mixed.out")"
switch_lines=$(grep -c '^ristar: controller in use, keyboard game keys ignored (--keyboard-too to keep both)$' "$work/mixed.err")
[ "$switch_lines" = 1 ] || fail "case mixed: the switch line was printed $switch_lines time(s): $(cat "$work/mixed.err")"
if ! seen=$(python3 - "$work/mixed-keys.movie" "$work/mixed-pad.movie" "$(session_of mixed)" "$mixed_frames" <<'EOF'
import sys

def expand(path, frames):
    buttons, current, changes = [], ".", []
    for line in open(path):
        parts = line.split()
        if line.startswith("#") or len(parts) != 2:
            continue
        changes.append((int(parts[0]), "".join(sorted(parts[1].replace(".", "")))))
    changes.sort()
    for frame in range(frames):
        while changes and changes[0][0] <= frame:
            current = changes.pop(0)[1]
        buttons.append(current)
    return buttons

keys_path, pad_path, session_path, frames = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4])
keys, pad, session = expand(keys_path, frames), expand(pad_path, frames), expand(session_path, frames)
switch = next(f for f, b in enumerate(pad) if b)
expected = keys[:switch] + pad[switch:]
wrong = [f for f in range(frames) if session[f] != expected[f]]
if wrong:
    f = wrong[0]
    print(f"frame {f}: the session holds '{session[f] or '.'}', expected '{expected[f] or '.'}' "
          f"(keyboard '{keys[f] or '.'}', pad '{pad[f] or '.'}', pad first used at frame {switch}); {len(wrong)} frame(s) differ")
    sys.exit(1)
ignored = sum(1 for f in range(switch, frames) if keys[f] and keys[f] != pad[f])
print(f"keyboard until frame {switch}, pad alone after it ({ignored} later frames where the keyboard "
      f"asked for something else, Return at frame 2050 among them)")
EOF
); then
  fail "case mixed: $seen"
fi
check_replay mixed "keyboard then pad: $seen; switch line once"
}

case_sigint() {
kill_case sigint INT 130
}

case_sigterm() {
kill_case sigterm TERM 143
}

case_sigsegv() {
kill_case sigsegv SEGV 139 "default action re-raised, no core dumped"
}

case_sigkill() {
kill_case sigkill KILL 137 "no exit line possible, the file holds every change up to the kill"
}

# The cases are independent (each has its own directories under $work).  The
# unpaced cases assert that their audio queue never ran dry, so a second CPU-bound
# game beside them can fail them on a busy machine: they run one at a time.  The
# paced cases mostly sleep in real time; they run one at a time beside them.  Each
# case's lines are printed in this order when all are done.  A part runs only its
# area's cases; the union of the parts is the full case list.
case "$part" in
  all) case_names=(long paced stall asleep ctrlq close mixed sigint sigterm sigsegv sigkill) ;;
  playback) case_names=(long mixed) ;;
  pacing) case_names=(paced stall asleep) ;;
  exit) case_names=(ctrlq close) ;;
  signals) case_names=(sigint sigterm sigsegv sigkill) ;;
  *) fail "unknown part $part" ;;
esac
unpaced_lane=()
paced_lane=()
for name in "${case_names[@]}"; do
  case "$name" in
    paced|asleep|stall) paced_lane+=("$name") ;;
    *) unpaced_lane+=("$name") ;;
  esac
done
run_lane() {
  local name
  for name in "$@"; do
    ( "case_$name" ) >"$work/case-$name.log" 2>&1
  done
}
if [ "${SERIAL:-}" = 1 ]; then
  run_lane "${case_names[@]}"
else
  lane_pids=()
  if [ "${#unpaced_lane[@]}" -gt 0 ]; then
    run_lane "${unpaced_lane[@]}" &
    lane_pids+=("$!")
  fi
  if [ "${#paced_lane[@]}" -gt 0 ]; then
    run_lane "${paced_lane[@]}" &
    lane_pids+=("$!")
  fi
  for lane_pid in "${lane_pids[@]}"; do wait "$lane_pid"; done
fi
for name in "${case_names[@]}"; do
  cat "$work/case-$name.log"
  if grep -q '^FAIL: ' "$work/case-$name.log" || ! [ -f "$work/$name.frames" ]; then
    grep -q '^FAIL: ' "$work/case-$name.log" || echo "FAIL: $label case $name ended without a result"
    exit 1
  fi
  cases=$((cases + 1))
  replayed_frames=$((replayed_frames + $(cat "$work/$name.frames")))
done

if [[ " ${case_names[*]} " == *" long "* ]]; then
  long_session=$(session_of long)
  altered="$work/altered.movie"
  awk '!/^#/ && $2 != "." && !done && $1 > 1000 { $1 = $1 + 1; done = 1 } { print }' "$long_session" >"$altered"
  changed=$(diff "$long_session" "$altered" | grep '^>' | sed 's/^> //')
  [ -n "$changed" ] || fail "negative control: could not alter a recorded frame"
  mkdir -p "$work/altered/run"
  cp "$work/long/run/hashes.txt" "$work/altered/run/hashes.txt"
  if result=$(replay_matches altered "$altered"); then
    fail "negative control: the session movie with one change moved by a frame ('$changed') still replays equal, so the comparison proves nothing"
  fi
  echo "negative control: one recorded change moved by a frame ('$changed'): $result"
fi

echo "PASS: $label cases=$cases replayed_frames=$replayed_frames"
