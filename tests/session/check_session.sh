#!/usr/bin/env bash
# usage: check_session.sh <headless> <sdl unpaced> <sdl paced> <rom> <movie> <work dir> <long frames> <paced frames> <no-core-dump library>
set -uo pipefail

headless=$1
unpaced=$2
paced=$3
rom=$4
movie=$5
work=$6
long_frames=$7
paced_frames=$8
no_core_dump=$(realpath "$9")

export SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy

fail() {
  echo "FAIL: check-session $*"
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
  replayed_frames=$((replayed_frames + frames))
  cases=$((cases + 1))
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

SDL_INPUT_MOVIE=$movie start_session long "$unpaced" --frames "$long_frames"
expect_status long "$?" 0
expect_last_line long "ristar: exit: reached --frames $long_frames"
expect_trailer_frames long "$long_frames"
check_replay long "$movie injected as key events, $long_frames frames, unpaced"

SDL_INPUT_MOVIE=$movie SDL_INPUT_WINDOW_NOISE=300 start_session paced "$paced" --frames "$paced_frames"
expect_status paced "$?" 0
expect_last_line paced "ristar: exit: reached --frames $paced_frames"
grep -q 'window_events=[1-9]' "$work/paced.out" || fail "case paced: no window event was pushed: $(cat "$work/paced.out")"
check_replay paced "real pacing on the dummy audio queue, focus loss, hide, resize and expose every 300 frames"

SDL_INPUT_MOVIE=$movie SDL_INPUT_QUIT=ctrlq@700 start_session ctrlq "$unpaced" --frames 0
expect_status ctrlq "$?" 0
expect_last_line ctrlq "ristar: exit: Ctrl+Q"
expect_trailer_frames ctrlq 701
check_replay ctrlq "Ctrl+Q at frame 700"

SDL_INPUT_MOVIE=$movie SDL_INPUT_QUIT=close@900 start_session close "$unpaced" --frames 0
expect_status close "$?" 0
expect_last_line close "ristar: exit: window closed"
expect_trailer_frames close 901
check_replay close "window closed at frame 900"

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

kill_case sigint INT 130
kill_case sigterm TERM 143
kill_case sigsegv SEGV 139 "default action re-raised, no core dumped"
kill_case sigkill KILL 137 "no exit line possible, the file holds every change up to the kill"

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

echo "PASS: check-session cases=$cases replayed_frames=$replayed_frames"
