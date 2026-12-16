#!/usr/bin/env bash
set -uo pipefail

wrapped="$1"
scripted="$2"
plain="$3"
rom="$4"
work="$5"
no_core_dump="$6"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
deadline_ms="$(sed -n 's/.*AUDIO_PROBE_DEADLINE_MS[[:space:]]*=[[:space:]]*\([0-9][0-9]*\).*/\1/p' \
  "$root/src/platform/backend_sdl.c" | head -n 1)"
if [ -z "$deadline_ms" ]; then
  echo "FAIL: check-audio-bounded cannot read AUDIO_PROBE_DEADLINE_MS from src/platform/backend_sdl.c"
  exit 1
fi
deadline_s=$((deadline_ms / 1000))
timeout_init_line="ristar: audio unavailable: no audio driver could start: starting the audio driver did not return in time (${deadline_s} s); sound is off, video only"
timeout_open_line="ristar: audio unavailable: audio driver 'alsa' failed: opening the audio device did not return in time (${deadline_s} s); sound is off, video only"
fail_line="ristar: audio unavailable: audio driver 'no-such-driver' (SDL_AUDIODRIVER) failed: Audio target 'no-such-driver' not available; sound is off, video only"
plant_timeout_line="ristar: audio unavailable: audio driver 'disk' (SDL_AUDIODRIVER) failed: opening the audio device did not return in time (${deadline_s} s); sound is off, video only"

mkdir -p "$work"
work="$(cd "$work" && pwd)"
home="$work/home"
rm -rf "$home"
mkdir -p "$home"
child_pids=()
exits_ok=0
exits_total=0
exit_worst_ms=0
first_at=
unavailable_at=
session_at=

fail() {
  echo "FAIL: check-audio-bounded $*"
  exit 1
}

kill_tree() {
  local p="$1" c
  for c in $(pgrep -P "$p" 2>/dev/null || true); do
    kill -KILL "$c" 2>/dev/null || true
  done
  kill -KILL "$p" 2>/dev/null || true
}

cleanup() {
  local p
  for p in "${child_pids[@]:-}"; do
    [ -n "$p" ] || continue
    kill_tree "$p"
  done
}
trap cleanup EXIT

now_ms() {
  date +%s%3N
}

alive() {
  local stat rest
  if ! { IFS= read -r stat <"/proc/$1/stat"; } 2>/dev/null; then
    return 1
  fi
  rest="${stat##*) }"
  [ "${rest%% *}" != "Z" ]
}

make_runtime() {
  local dir="$1"
  rm -rf "$dir"
  mkdir -p "$dir"
  chmod 700 "$dir"
}

consider_log() {
  local log="$1" now="$2"
  if [ -z "$first_at" ] && grep -q '^ristar:' "$log" 2>/dev/null; then
    first_at="$now"
  fi
  if [ -z "$unavailable_at" ] && grep -q '^ristar: audio unavailable: ' "$log" 2>/dev/null; then
    unavailable_at="$now"
  fi
  if [ -z "$session_at" ] && grep -q '^ristar: session: recording inputs to ' "$log" 2>/dev/null; then
    session_at="$now"
  fi
}

launch_bg() {
  local log="$1"
  shift
  local assigns=()
  while [ "$#" -gt 0 ] && [ "$1" != "--" ]; do
    assigns+=("$1")
    shift
  done
  shift
  env -i HOME="$home" PATH="$PATH" "${assigns[@]}" "$@" >"$log" 2>&1 &
  launch_pid=$!
  child_pids+=("$launch_pid")
}

probe_processes_for() {
  python3 - "$1" <<'PY'
import os
import sys

target = sys.argv[1].encode()
found = []
for entry in os.listdir("/proc"):
    if not entry.isdigit():
        continue
    try:
        data = open("/proc/%s/cmdline" % entry, "rb").read()
    except OSError:
        continue
    args = data.split(b"\0")
    for i in range(len(args) - 2):
        if args[i] == b"--internal-audio-probe" and args[i + 1] == b"3" and args[i + 2] == target:
            found.append(int(entry))
            break
print(" ".join(str(p) for p in found))
PY
}

require_probe_gone() {
  local name="$1" game_pid="$2" at="$3" found
  while [ "$(now_ms)" -lt $((at + 1000)) ]; do
    sleep 0.05
  done
  found="$(probe_processes_for "$game_pid")"
  [ -z "$found" ] ||
    fail "$name: probe process(es) '$found' for game $game_pid exist one second after the line"
}

game_call_count() {
  local log="$1" pid="$2"
  if [ ! -f "$log" ]; then
    echo 0
    return
  fi
  grep -Ec "^audio-wrap: pid=$pid call=" "$log" || true
}

check_timeout_line() {
  local name="$1" started="$2" log="$3" expected="$4"
  local elapsed count got
  [ -n "$unavailable_at" ] || fail "$name: no audio unavailable line; see $log"
  elapsed=$((unavailable_at - started))
  [ "$elapsed" -ge $((deadline_ms - 100)) ] ||
    fail "$name: audio unavailable line after ${elapsed} ms, before $((deadline_ms - 100)) ms; see $log"
  [ "$elapsed" -le $((deadline_ms + 1500)) ] ||
    fail "$name: audio unavailable line after ${elapsed} ms, limit $((deadline_ms + 1500)) ms; see $log"
  count="$(grep -c '^ristar: audio unavailable: ' "$log" || true)"
  [ "$count" = 1 ] || fail "$name: $count audio unavailable lines, expected 1; see $log"
  grep -Fxq "$expected" "$log" ||
    fail "$name: audio unavailable line is '$(grep '^ristar: audio unavailable: ' "$log" | head -n 1)', expected '$expected'; see $log"
}

check_exit_latency() {
  local name="$1" action_at="$2" latency
  latency=$((exit_at - action_at))
  [ "$latency" -ge 0 ] || latency=0
  [ "$latency" -le 5000 ] || fail "$name: exit took ${latency} ms after the way out, limit 5000 ms"
  if [ "$latency" -gt "$exit_worst_ms" ]; then exit_worst_ms="$latency"; fi
}

run_never_frames() {
  local mode="$1"
  local name="never_${mode}_frames"
  local expected
  if [ "$mode" = init ]; then expected="$timeout_init_line"; else expected="$timeout_open_line"; fi
  local bin="$wrapped" rt="$work/rt-$name" log="$work/$name.log" calls="$work/$name.calls"
  local out="$work/$name.run" sessions="$work/sessions-$name"
  local started pid status now limit count game_pid
  make_runtime "$rt"
  rm -rf "$out" "$sessions" "$calls"
  mkdir -p "$out" "$sessions"
  started="$(now_ms)"
  first_at= unavailable_at= session_at=
  launch_bg "$log" XDG_RUNTIME_DIR="$rt" SDL_VIDEODRIVER=dummy \
    AUDIO_WRAP_MODE="never_$mode" AUDIO_WRAP_LOG="$calls" -- \
    "$bin" --rom "$rom" --frames 5 --out "$out" --session-dir "$sessions"
  pid="$launch_pid"
  game_pid="$pid"
  limit=$((started + deadline_ms + 6000))
  while alive "$pid"; do
    now="$(now_ms)"
    consider_log "$log" "$now"
    if [ "$now" -ge "$limit" ]; then
      kill_tree "$pid"
      wait "$pid" 2>/dev/null || true
      fail "$name: did not exit within $((deadline_ms + 6000)) ms"
    fi
    sleep 0.02
  done
  wait "$pid"
  status=$?
  exit_at="$(now_ms)"
  consider_log "$log" "$exit_at"
  check_timeout_line "$name" "$started" "$log" "$expected"
  [ "$status" = 0 ] || fail "$name: exit status $status, expected 0"
  grep -Fxq 'ristar: exit: reached --frames 5' "$log" ||
    fail "$name: missing exit line 'ristar: exit: reached --frames 5'; see $log"
  count="$(grep -vc '^#' "$out/hashes.txt" 2>/dev/null || true)"
  [ "${count:-0}" = 5 ] || fail "$name: wrote ${count:-0} frames, expected 5"
  check_exit_latency "$name" "$unavailable_at"
  require_probe_gone "$name" "$game_pid" "$unavailable_at"
  [ "$(game_call_count "$calls" "$game_pid")" = 0 ] ||
    fail "$name: the game process made audio calls; see $calls"
  rm -rf "$rt"
  exits_ok=$((exits_ok + 1))
  exits_total=$((exits_total + 1))
}

run_never_quit() {
  local mode="$1" kind="$2"
  local name="never_${mode}_$kind"
  local expected
  if [ "$mode" = init ]; then expected="$timeout_init_line"; else expected="$timeout_open_line"; fi
  local bin="$scripted" rt="$work/rt-$name" log="$work/$name.log" calls="$work/$name.calls"
  local out="$work/$name.run" sessions="$work/sessions-$name" want_line
  local started pid status now limit count game_pid
  case "$kind" in
    ctrlq) want_line='ristar: exit: Ctrl+Q' ;;
    close) want_line='ristar: exit: window closed' ;;
    *) fail "$name: bad quit kind $kind" ;;
  esac
  make_runtime "$rt"
  rm -rf "$out" "$sessions" "$calls"
  mkdir -p "$out" "$sessions"
  started="$(now_ms)"
  first_at= unavailable_at= session_at=
  launch_bg "$log" XDG_RUNTIME_DIR="$rt" SDL_VIDEODRIVER=dummy \
    AUDIO_WRAP_MODE="never_$mode" AUDIO_WRAP_LOG="$calls" SDL_INPUT_QUIT="$kind@5" -- \
    "$bin" --rom "$rom" --frames 0 --out "$out" --session-dir "$sessions"
  pid="$launch_pid"
  game_pid="$pid"
  limit=$((started + deadline_ms + 6000))
  while alive "$pid"; do
    now="$(now_ms)"
    consider_log "$log" "$now"
    if [ "$now" -ge "$limit" ]; then
      kill_tree "$pid"
      wait "$pid" 2>/dev/null || true
      fail "$name: did not exit within $((deadline_ms + 6000)) ms"
    fi
    sleep 0.02
  done
  wait "$pid"
  status=$?
  exit_at="$(now_ms)"
  consider_log "$log" "$exit_at"
  check_timeout_line "$name" "$started" "$log" "$expected"
  [ "$status" = 0 ] || fail "$name: exit status $status, expected 0"
  grep -Fxq "$want_line" "$log" || fail "$name: missing exit line '$want_line'; see $log"
  count="$(grep -vc '^#' "$out/hashes.txt" 2>/dev/null || true)"
  [ "${count:-0}" -ge 1 ] || fail "$name: wrote no frames before quitting"
  check_exit_latency "$name" "$unavailable_at"
  require_probe_gone "$name" "$game_pid" "$unavailable_at"
  [ "$(game_call_count "$calls" "$game_pid")" = 0 ] ||
    fail "$name: the game process made audio calls; see $calls"
  rm -rf "$rt"
  exits_ok=$((exits_ok + 1))
  exits_total=$((exits_total + 1))
}

run_never_signal() {
  local mode="$1" sig="$2"
  local name="never_${mode}_${sig}"
  local expected
  if [ "$mode" = init ]; then expected="$timeout_init_line"; else expected="$timeout_open_line"; fi
  local bin="$wrapped" rt="$work/rt-$name" log="$work/$name.log" calls="$work/$name.calls"
  local sessions="$work/sessions-$name" started pid status now limit game_pid
  local signaled=0 signal_at= session_path=
  local -a preload=()
  make_runtime "$rt"
  rm -rf "$sessions" "$calls"
  mkdir -p "$sessions"
  if [ "$sig" = SEGV ]; then preload=(LD_PRELOAD="$no_core_dump"); fi
  started="$(now_ms)"
  first_at= unavailable_at= session_at=
  launch_bg "$log" XDG_RUNTIME_DIR="$rt" SDL_VIDEODRIVER=dummy \
    AUDIO_WRAP_MODE="never_$mode" AUDIO_WRAP_LOG="$calls" "${preload[@]}" -- \
    "$bin" --rom "$rom" --frames 0 --session-dir "$sessions"
  pid="$launch_pid"
  game_pid="$pid"
  limit=$((started + deadline_ms + 6000))
  while alive "$pid"; do
    now="$(now_ms)"
    consider_log "$log" "$now"
    if [ -z "$session_path" ] && grep -q '^ristar: session: recording inputs to ' "$log" 2>/dev/null; then
      session_path="$(sed -n 's/^ristar: session: recording inputs to //p' "$log" | tail -n 1)"
    fi
    if [ "$signaled" = 0 ] && [ -n "$session_path" ] && [ -n "$session_at" ] &&
      [ $((now - session_at)) -ge 500 ]; then
      game_pid="${session_path##*-}"
      game_pid="${game_pid%.movie}"
      kill -"$sig" "$game_pid" 2>/dev/null || fail "$name: no game process $game_pid to signal"
      signaled=1
      signal_at="$now"
    fi
    if [ "$signaled" = 1 ] && [ $((now - signal_at)) -gt 5000 ]; then
      kill_tree "$pid"
      wait "$pid" 2>/dev/null || true
      fail "$name: did not exit within 5000 ms of SIG$sig"
    fi
    if [ "$now" -ge "$limit" ]; then
      kill_tree "$pid"
      wait "$pid" 2>/dev/null || true
      fail "$name: did not exit within $((deadline_ms + 6000)) ms"
    fi
    sleep 0.02
  done
  wait "$pid"
  status=$?
  exit_at="$(now_ms)"
  consider_log "$log" "$exit_at"
  check_timeout_line "$name" "$started" "$log" "$expected"
  [ "$signaled" = 1 ] || fail "$name: session file never appeared, so no signal was sent; see $log"
  check_exit_latency "$name" "$signal_at"
  [ -f "$session_path" ] || fail "$name: session file $session_path is missing"
  case "$sig" in
    TERM)
      [ "$status" = 143 ] || fail "$name: exit status $status after SIGTERM, expected 143"
      grep -Eq "^ristar: exit: signal SIGTERM at frame [0-9]+; inputs recorded in $session_path\$" "$log" ||
        fail "$name: SIGTERM exit line missing or wrong; see $log"
      grep -q '^# exit: signal SIGTERM' "$session_path" ||
        fail "$name: session file has no SIGTERM exit trailer"
      ;;
    SEGV)
      [ "$status" = 139 ] || fail "$name: exit status $status after SIGSEGV, expected 139"
      grep -Eq "^ristar: exit: signal SIGSEGV at frame [0-9]+; inputs recorded in $session_path\$" "$log" ||
        fail "$name: SIGSEGV exit line missing or wrong; see $log"
      ! grep -q 'Segmentation fault' "$log" || fail "$name: output mentions Segmentation fault"
      grep -q '^# exit: signal SIGSEGV' "$session_path" ||
        fail "$name: session file has no SIGSEGV exit trailer"
      ;;
    KILL)
      [ "$status" = 137 ] || fail "$name: exit status $status after SIGKILL, expected 137"
      ! grep -q '^ristar: exit:' "$log" || fail "$name: SIGKILLed game printed an exit line"
      [ "$(grep -vc '^#' "$session_path")" -ge 1 ] ||
        fail "$name: session file holds no input line after SIGKILL"
      ;;
    *) fail "$name: bad signal $sig" ;;
  esac
  require_probe_gone "$name" "$game_pid" "$unavailable_at"
  [ "$(game_call_count "$calls" "$game_pid")" = 0 ] ||
    fail "$name: the game process made audio calls; see $calls"
  rm -rf "$rt"
  exits_ok=$((exits_ok + 1))
  exits_total=$((exits_total + 1))
}

run_late() {
  local name="late" rt="$work/rt-late" log="$work/late.log" calls="$work/late.calls"
  local out="$work/late.run" sessions="$work/sessions-late"
  local started pid status now limit game_pid count
  make_runtime "$rt"
  rm -rf "$out" "$sessions" "$calls"
  mkdir -p "$out" "$sessions"
  started="$(now_ms)"
  first_at= unavailable_at= session_at=
  launch_bg "$log" XDG_RUNTIME_DIR="$rt" SDL_VIDEODRIVER=dummy \
    AUDIO_WRAP_MODE=late AUDIO_WRAP_DELAY_MS=$((deadline_ms + 500)) AUDIO_WRAP_LOG="$calls" -- \
    "$wrapped" --rom "$rom" --movie "$root/movies/idle.txt" --frames 120 --out "$out" \
    --session-dir "$sessions"
  pid="$launch_pid"
  game_pid="$pid"
  limit=$((started + deadline_ms + 12000))
  while alive "$pid"; do
    now="$(now_ms)"
    consider_log "$log" "$now"
    if [ "$now" -ge "$limit" ]; then
      kill_tree "$pid"
      wait "$pid" 2>/dev/null || true
      fail "$name: did not exit within $((deadline_ms + 12000)) ms"
    fi
    sleep 0.02
  done
  wait "$pid"
  status=$?
  exit_at="$(now_ms)"
  consider_log "$log" "$exit_at"
  check_timeout_line "$name" "$started" "$log" "$timeout_open_line"
  [ "$status" = 0 ] || fail "$name: exit status $status, expected 0"
  grep -Fxq 'ristar: exit: reached --frames 120' "$log" ||
    fail "$name: missing exit line 'ristar: exit: reached --frames 120'; see $log"
  count="$(grep -vc '^#' "$out/hashes.txt" 2>/dev/null || true)"
  [ "${count:-0}" = 120 ] || fail "$name: wrote ${count:-0} frames, expected 120"
  require_probe_gone "$name" "$game_pid" "$unavailable_at"
  [ "$(game_call_count "$calls" "$game_pid")" = 0 ] ||
    fail "$name: the game process made audio calls; see $calls"
  [ -f "$calls" ] && grep -Eq '^audio-wrap: pid=[0-9]+ call=SDL_OpenAudioDevice ' "$calls" ||
    fail "$name: the probe never reached the audio open; see $calls"
  rm -rf "$rt"
}

run_intime() {
  local name="intime" rt="$work/rt-intime" log="$work/intime.log" calls="$work/intime.calls"
  local out="$work/intime.run" started pid status now limit game_pid count summary
  make_runtime "$rt"
  rm -rf "$out" "$calls" "$work/sessions-intime"
  mkdir -p "$out"
  started="$(now_ms)"
  first_at= unavailable_at= session_at=
  launch_bg "$log" XDG_RUNTIME_DIR="$rt" SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy \
    AUDIO_WRAP_LOG="$calls" -- \
    "$wrapped" --rom "$rom" --movie "$root/movies/idle.txt" --frames 30 --out "$out" \
    --session-dir "$work/sessions-intime"
  pid="$launch_pid"
  game_pid="$pid"
  limit=$((started + 15000))
  while alive "$pid"; do
    now="$(now_ms)"
    if [ "$now" -ge "$limit" ]; then
      kill_tree "$pid"
      wait "$pid" 2>/dev/null || true
      fail "$name: did not exit within 15000 ms"
    fi
    sleep 0.02
  done
  wait "$pid"
  status=$?
  exit_at="$(now_ms)"
  [ "$status" = 0 ] || fail "$name: exit status $status, expected 0"
  grep -Fxq 'ristar: exit: reached --frames 30' "$log" ||
    fail "$name: missing exit line 'ristar: exit: reached --frames 30'; see $log"
  count="$(grep -vc '^#' "$out/hashes.txt" 2>/dev/null || true)"
  [ "${count:-0}" = 30 ] || fail "$name: wrote ${count:-0} frames, expected 30"
  ! grep -q '^ristar: audio unavailable: ' "$log" || fail "$name: an audio unavailable line was printed; see $log"
  ! grep -q '^audio-wrap:' "$log" || fail "$name: the wrapper printed to stderr; see $log"
  [ -f "$calls" ] || fail "$name: no audio call log at $calls"
  summary="$(python3 - "$calls" "$game_pid" 2>&1 <<'PY'
import re
import sys

log, game_pid = sys.argv[1], int(sys.argv[2])
calls_by_pid = {}
for line in open(log, "r", errors="replace"):
    match = re.match(r"^audio-wrap: pid=(\d+) call=([A-Za-z0-9_]+)(?: (.*?))? at=\d+$", line.strip())
    if not match:
        continue
    pid = int(match.group(1))
    name = match.group(2)
    fields = match.group(3) or ""
    if name == "SDL_InitSubSystem":
        text = "SDL_InitSubSystem"
    elif name == "SDL_OpenAudioDevice":
        text = "SDL_OpenAudioDevice " + fields
    else:
        text = name
    calls_by_pid.setdefault(pid, []).append(text)

others = sorted(pid for pid in calls_by_pid if pid != game_pid)
if len(others) != 1:
    print("in_time: expected one probe pid beside game pid %d, found %s" % (game_pid, others))
    sys.exit(1)
probe_pid = others[0]
probe_calls = calls_by_pid[probe_pid]
expected_probe = [
    "SDL_InitSubSystem",
    "SDL_OpenAudioDevice freq=48000 format=32784 channels=2 samples=1024",
]
if probe_calls != expected_probe:
    print("in_time: probe calls are %r, expected %r" % (probe_calls, expected_probe))
    sys.exit(1)
game_calls = calls_by_pid.get(game_pid, [])
if not game_calls:
    print("in_time: the game process made no audio calls")
    sys.exit(1)
startup = []
for call in game_calls:
    if call.startswith("SDL_QueueAudio") or call.startswith("SDL_GetQueuedAudioSize"):
        break
    startup.append(call)
expected_startup = [
    "SDL_InitSubSystem",
    "SDL_OpenAudioDevice freq=48000 format=32784 channels=2 samples=1024",
    "SDL_PauseAudioDevice",
]
if startup != expected_startup:
    print("in_time: game start-up calls are %r, expected %r" % (startup, expected_startup))
    sys.exit(1)
queued = len([c for c in game_calls if c == "SDL_QueueAudio"])
if queued <= 0:
    print("in_time: the game submitted no sound")
    sys.exit(1)
print("probe_calls=%d game_startup=%d queued=%d" % (len(probe_calls), len(startup), queued))
PY
)" || fail "$summary"
  rm -rf "$rt"
}

run_fail_in_time() {
  local name="fail_in_time" rt="$work/rt-fail" log="$work/fail_in_time.log" calls="$work/fail_in_time.calls"
  local out="$work/fail_in_time.run" sessions="$work/sessions-fail"
  local started pid status now limit game_pid count
  make_runtime "$rt"
  rm -rf "$out" "$sessions" "$calls"
  mkdir -p "$out" "$sessions"
  started="$(now_ms)"
  first_at= unavailable_at= session_at=
  launch_bg "$log" XDG_RUNTIME_DIR="$rt" SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=no-such-driver \
    AUDIO_WRAP_LOG="$calls" -- \
    "$wrapped" --rom "$rom" --frames 5 --out "$out" --session-dir "$sessions"
  pid="$launch_pid"
  game_pid="$pid"
  limit=$((started + deadline_ms + 6000))
  while alive "$pid"; do
    now="$(now_ms)"
    consider_log "$log" "$now"
    if [ "$now" -ge "$limit" ]; then
      kill_tree "$pid"
      wait "$pid" 2>/dev/null || true
      fail "$name: did not exit within $((deadline_ms + 6000)) ms"
    fi
    sleep 0.02
  done
  wait "$pid"
  status=$?
  exit_at="$(now_ms)"
  consider_log "$log" "$exit_at"
  [ "$status" = 0 ] || fail "$name: exit status $status, expected 0"
  grep -Fxq 'ristar: exit: reached --frames 5' "$log" ||
    fail "$name: missing exit line 'ristar: exit: reached --frames 5'; see $log"
  count="$(grep -vc '^#' "$out/hashes.txt" 2>/dev/null || true)"
  [ "${count:-0}" = 5 ] || fail "$name: wrote ${count:-0} frames, expected 5"
  [ "$(grep -c '^ristar: audio unavailable: ' "$log" || true)" = 1 ] ||
    fail "$name: expected exactly one audio unavailable line; see $log"
  grep -Fxq "$fail_line" "$log" ||
    fail "$name: audio unavailable line is '$(grep '^ristar: audio unavailable: ' "$log" | head -n 1)', expected '$fail_line'; see $log"
  [ "$(game_call_count "$calls" "$game_pid")" = 0 ] ||
    fail "$name: the game process made audio calls; see $calls"
  [ -f "$calls" ] && grep -Eq '^audio-wrap: pid=[0-9]+ call=SDL_InitSubSystem ' "$calls" ||
    fail "$name: the probe made no init call; see $calls"
  rm -rf "$rt"
}

run_refused() {
  local name="refused" rt="$work/rt-refused" out="$work/refused.out" err="$work/refused.err"
  local expected="$work/refused.expected" status
  make_runtime "$rt"
  rm -f "$out" "$err" "$expected"
  env -i HOME="$home" PATH="$PATH" XDG_RUNTIME_DIR="$rt" \
    "$plain" --internal-audio-probe 3 1 >"$out" 2>"$err"
  status=$?
  [ "$status" = 2 ] || fail "$name: exit status $status, expected 2"
  [ ! -s "$out" ] || fail "$name: stdout is not empty; see $out"
  cat >"$expected" <<'EOF'
unknown option --internal-audio-probe
usage: ristar [options]
  --rom FILE          cartridge image (default rom/ristar.md)
  --movie FILE        input movie
  --out DIR           write per-frame hashes, frames and states
  --frames N          stop after N frames (0 = unlimited)
  --frame-every K     write every K-th frame as a PPM
  --state-every K     write every K-th frame state
  --trace-hash FILE   per-instruction trace hash
  --trace-dump FILE   per-instruction trace dump
  --trace-from N      first traced instruction
  --trace-count N     number of traced instructions
  --scale N           window scale (default 3)
  --wav FILE          write the game's audio as a 48 kHz stereo WAV
  --sound-log FILE    write every YM2612 and PSG write with its master-clock time
  --session-dir DIR   record the session's inputs there (default: local/sessions/ in the repository)
  --keyboard-too      keep the keyboard's game keys after a controller is used
ristar: exit: bad command line (the option list is above)
EOF
  cmp -s "$expected" "$err" ||
    fail "$name: stderr differs from a bad command line: $(diff -u "$expected" "$err" | head -n 8 | tr '\n' ' ')"
  rm -rf "$rt"
}

run_plant_control() {
  local name="plant_p0" rt="$work/rt-plant-p0" log="$work/plant-p0.log"
  local fifo="$work/plant.fifo" out="$work/plant-p0.run" sessions="$work/sessions-plant-p0"
  local cat_pid status started now limit count
  make_runtime "$rt"
  rm -rf "$out" "$sessions" "$fifo" "$log"
  mkdir -p "$out" "$sessions"
  mkfifo "$fifo"
  exec 8<>"$fifo"
  cat <"$fifo" >/dev/null &
  cat_pid=$!
  child_pids+=("$cat_pid")
  started="$(now_ms)"
  first_at= unavailable_at= session_at=
  launch_bg "$log" XDG_RUNTIME_DIR="$rt" SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=disk \
    SDL_AUDIO_DISK_OUTPUT_FILE="$fifo" -- \
    "$plain" --rom "$rom" --frames 5 --out "$out" --session-dir "$sessions"
  local pid="$launch_pid"
  limit=$((started + 15000))
  while alive "$pid"; do
    now="$(now_ms)"
    if [ "$now" -ge "$limit" ]; then
      kill_tree "$pid"
      wait "$pid" 2>/dev/null || true
      exec 8>&-
      kill_tree "$cat_pid"
      fail "$name: did not exit within 15000 ms"
    fi
    sleep 0.02
  done
  wait "$pid"
  status=$?
  exec 8>&-
  kill_tree "$cat_pid"
  wait "$cat_pid" 2>/dev/null || true
  [ "$status" = 0 ] || fail "$name: exit status $status, expected 0"
  grep -Fxq 'ristar: exit: reached --frames 5' "$log" ||
    fail "$name: missing exit line 'ristar: exit: reached --frames 5'; see $log"
  count="$(grep -vc '^#' "$out/hashes.txt" 2>/dev/null || true)"
  [ "${count:-0}" = 5 ] || fail "$name: wrote ${count:-0} frames, expected 5"
  ! grep -q '^ristar: audio unavailable: ' "$log" ||
    fail "$name: audio unavailable line printed with a FIFO reader; see $log"
  rm -f "$fifo"
  rm -rf "$rt"
}

run_plant_timeout() {
  local name="plant_p1" rt="$work/rt-plant-p1" log="$work/plant-p1.log"
  local fifo="$work/plant.fifo" out="$work/plant-p1.run" sessions="$work/sessions-plant-p1"
  local started pid status now limit count game_pid
  make_runtime "$rt"
  rm -rf "$out" "$sessions" "$fifo" "$log"
  mkdir -p "$out" "$sessions"
  mkfifo "$fifo"
  started="$(now_ms)"
  first_at= unavailable_at= session_at=
  launch_bg "$log" XDG_RUNTIME_DIR="$rt" SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=disk \
    SDL_AUDIO_DISK_OUTPUT_FILE="$fifo" -- \
    "$plain" --rom "$rom" --frames 5 --out "$out" --session-dir "$sessions"
  pid="$launch_pid"
  game_pid="$pid"
  limit=$((started + deadline_ms + 6000))
  while alive "$pid"; do
    now="$(now_ms)"
    consider_log "$log" "$now"
    if [ "$now" -ge "$limit" ]; then
      kill_tree "$pid"
      wait "$pid" 2>/dev/null || true
      fail "$name: did not exit within $((deadline_ms + 6000)) ms"
    fi
    sleep 0.02
  done
  wait "$pid"
  status=$?
  exit_at="$(now_ms)"
  consider_log "$log" "$exit_at"
  check_timeout_line "$name" "$started" "$log" "$plant_timeout_line"
  [ "$status" = 0 ] || fail "$name: exit status $status, expected 0"
  grep -Fxq 'ristar: exit: reached --frames 5' "$log" ||
    fail "$name: missing exit line 'ristar: exit: reached --frames 5'; see $log"
  count="$(grep -vc '^#' "$out/hashes.txt" 2>/dev/null || true)"
  [ "${count:-0}" = 5 ] || fail "$name: wrote ${count:-0} frames, expected 5"
  require_probe_gone "$name" "$game_pid" "$unavailable_at"
  ! grep -q '^CRITICAL:' "$log" || fail "$name: the probe's output reached the game log; see $log"
  rm -f "$fifo"
  rm -rf "$rt"
}

run_plant_signal() {
  local sig="$1"
  local name="plant_$sig" rt="$work/rt-plant-$sig" log="$work/plant-$sig.log"
  local fifo="$work/plant.fifo" sessions="$work/sessions-plant-$sig"
  local expected="$work/plant-$sig.expected" status pid now signal_at probe_found
  local started limit game_pid
  local -a preload=()
  make_runtime "$rt"
  rm -rf "$sessions" "$fifo" "$log" "$expected"
  mkdir -p "$sessions"
  mkfifo "$fifo"
  if [ "$sig" = SEGV ]; then preload=(LD_PRELOAD="$no_core_dump"); fi
  first_at= unavailable_at= session_at=
  launch_bg "$log" XDG_RUNTIME_DIR="$rt" SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=disk \
    SDL_AUDIO_DISK_OUTPUT_FILE="$fifo" "${preload[@]}" -- \
    "$plain" --rom "$rom" --frames 5 --session-dir "$sessions"
  pid="$launch_pid"
  game_pid="$pid"
  sleep 1
  alive "$game_pid" || fail "$name: game exited before the signal during the wait"
  probe_found="$(probe_processes_for "$game_pid")"
  [ -n "$probe_found" ] || fail "$name: no probe process for game $game_pid during the wait"
  signal_at="$(now_ms)"
  kill -"$sig" "$game_pid" 2>/dev/null || fail "$name: cannot signal game process $game_pid"
  while [ "$(now_ms)" -lt $((signal_at + 2000)) ]; do
    probe_found="$(probe_processes_for "$game_pid")"
    if [ -z "$probe_found" ] && ! alive "$game_pid"; then break; fi
    sleep 0.05
  done
  probe_found="$(probe_processes_for "$game_pid")"
  [ -z "$probe_found" ] || fail "$name: probe process(es) '$probe_found' remain 2 s after SIG$sig"
  alive "$game_pid" && fail "$name: game $game_pid is still alive 2 s after SIG$sig"
  wait "$game_pid"
  status=$?
  case "$sig" in
    TERM)
      [ "$status" = 143 ] || fail "$name: exit status $status after SIGTERM, expected 143"
      printf 'ristar: exit: signal SIGTERM during start-up\n' >"$expected"
      ;;
    SEGV)
      [ "$status" = 139 ] || fail "$name: exit status $status after SIGSEGV, expected 139"
      printf 'ristar: exit: signal SIGSEGV during start-up\n' >"$expected"
      ;;
    KILL)
      [ "$status" = 137 ] || fail "$name: exit status $status after SIGKILL, expected 137"
      : >"$expected"
      ;;
    *) fail "$name: bad signal $sig" ;;
  esac
  cmp -s "$expected" "$log" ||
    fail "$name: output differs from a base start killed with SIG$sig: $(diff -u "$expected" "$log" | head -n 8 | tr '\n' ' ')"
  rm -f "$fifo"
  rm -rf "$rt"
}

run_plant_group() {
  local name="plant_group" rt="$work/rt-plant-group" log="$work/plant-group.log"
  local fifo="$work/plant.fifo" sessions="$work/sessions-plant-group"
  local expected="$work/plant-group.expected" status pid now signal_at probe_found pgrp
  local game_pid
  make_runtime "$rt"
  rm -rf "$sessions" "$fifo" "$log" "$expected"
  mkdir -p "$sessions"
  mkfifo "$fifo"
  first_at= unavailable_at= session_at=
  setsid env -i HOME="$home" PATH="$PATH" XDG_RUNTIME_DIR="$rt" SDL_VIDEODRIVER=dummy \
    SDL_AUDIODRIVER=disk SDL_AUDIO_DISK_OUTPUT_FILE="$fifo" \
    "$plain" --rom "$rom" --frames 5 --session-dir "$sessions" >"$log" 2>&1 &
  pid=$!
  child_pids+=("$pid")
  game_pid="$pid"
  sleep 1
  alive "$game_pid" || fail "$name: game exited before SIGTERM to the process group"
  pgrp="$(awk '{print $5}' "/proc/$game_pid/stat" 2>/dev/null || true)"
  [ "$pgrp" = "$game_pid" ] || fail "$name: game process group is '$pgrp', expected $game_pid"
  probe_found="$(probe_processes_for "$game_pid")"
  [ -n "$probe_found" ] || fail "$name: no probe process for game $game_pid during the wait"
  signal_at="$(now_ms)"
  kill -TERM -- -"$game_pid" 2>/dev/null || fail "$name: cannot signal process group $game_pid"
  while [ "$(now_ms)" -lt $((signal_at + 2000)) ]; do
    probe_found="$(probe_processes_for "$game_pid")"
    if [ -z "$probe_found" ] && ! alive "$game_pid"; then break; fi
    sleep 0.05
  done
  probe_found="$(probe_processes_for "$game_pid")"
  [ -z "$probe_found" ] || fail "$name: probe process(es) '$probe_found' remain 2 s after group SIGTERM"
  alive "$game_pid" && fail "$name: game $game_pid is still alive 2 s after group SIGTERM"
  wait "$game_pid"
  status=$?
  [ "$status" = 143 ] || fail "$name: exit status $status after group SIGTERM, expected 143"
  [ "$(grep -c '^ristar: exit: ' "$log" || true)" -le 1 ] ||
    fail "$name: more than one exit line; see $log"
  ! grep -q '^ristar: audio unavailable: ' "$log" ||
    fail "$name: an audio unavailable line was printed; see $log"
  printf 'ristar: exit: signal SIGTERM during start-up\n' >"$expected"
  cmp -s "$expected" "$log" ||
    fail "$name: output differs from a base group SIGTERM: $(diff -u "$expected" "$log" | head -n 8 | tr '\n' ' ')"
  rm -f "$fifo"
  rm -rf "$rt"
}

[ -x "$wrapped" ] || fail "no wrapped binary at $wrapped"
[ -x "$scripted" ] || fail "no scripted binary at $scripted"
[ -x "$plain" ] || fail "no game binary at $plain"
[ -f "$rom" ] || fail "no ROM at $rom"
[ -f "$no_core_dump" ] || fail "no no-core-dump library at $no_core_dump"
[ -f "$root/movies/idle.txt" ] || fail "no idle movie at $root/movies/idle.txt"

for mode in init open; do
  run_never_frames "$mode"
  run_never_quit "$mode" ctrlq
  run_never_quit "$mode" close
  run_never_signal "$mode" TERM
  run_never_signal "$mode" SEGV
  run_never_signal "$mode" KILL
done
run_late
run_intime
run_fail_in_time
run_refused
run_plant_control
run_plant_timeout
run_plant_signal TERM
run_plant_signal KILL
run_plant_signal SEGV
run_plant_group

[ "$exits_ok" = "$exits_total" ] || fail "exits $exits_ok/$exits_total"
[ "$exits_total" = 12 ] || fail "wrong exit count $exits_total/12"
echo "check-audio-bounded exits=$exits_ok/$exits_total exit_worst_ms=$exit_worst_ms deadline_ms=$deadline_ms"
echo "PASS: check-audio-bounded deadline_ms=$deadline_ms never_exits=$exits_ok/$exits_total late=ok in_time=ok fail_in_time=ok refused=ok plant=p0,p1,p2,p3,p4,p5 exit_worst_ms=$exit_worst_ms"
