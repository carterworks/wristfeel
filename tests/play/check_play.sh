#!/usr/bin/env bash
# usage: check_play.sh <launcher> <weston> <out dir> <no-core-dump library>
set -uo pipefail

launcher="$1"
weston="$2"
out="$3"
no_core_dump="$4"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
frames=240

fail() {
  echo "FAIL: check-play $*"
  exit 1
}

timeline_raw_value() {
  local file="$1" key="$2" value
  [ -f "$file" ] || { echo never; return; }
  value="$(sed -n "s/^$key=//p" "$file" 2>/dev/null | head -n 1)"
  [ -n "$value" ] || value=never
  printf '%s\n' "$value"
}

timeline_elapsed() {
  local base="$1" value="$2" diff
  if [ "$base" = never ] || [ "$value" = never ]; then
    echo never
    return
  fi
  diff=$((value - base))
  printf '%d.%03d\n' $((diff / 1000)) $((diff % 1000))
}

timeline_delta() {
  local from="$1" to="$2" diff
  if [ "$from" = never ] || [ "$to" = never ]; then
    echo never
    return
  fi
  diff=$((to - from))
  printf '%d.%03ds\n' $((diff / 1000)) $((diff % 1000))
}

timeline_init() {
  local name="$1" file="$out/$1.timeline"
  : >"$file"
  printf 'case=%s\n' "$name" >>"$file"
}

timeline_append_now() {
  local file="$1" key="$2"
  if grep -q "^$key=" "$file" 2>/dev/null; then
    return 0
  fi
  printf '%s=%s\n' "$key" "$(date +%s%3N)" >>"$file"
}

scan_log_timestamps() {
  local name="$1" log="$out/$1.log" file="$out/$1.timeline" now=
  [ -f "$file" ] || return 0
  if ! grep -q '^t3=' "$file" 2>/dev/null && grep -q '^ristar:' "$log" 2>/dev/null; then
    now="$(date +%s%3N)"
    printf 't3=%s\n' "$now" >>"$file"
  fi
  if ! grep -q '^t4=' "$file" 2>/dev/null && grep -q '^ristar: session: recording inputs to ' "$log" 2>/dev/null; then
    if ! grep -q '^t3=' "$file" 2>/dev/null; then
      [ -n "$now" ] || now="$(date +%s%3N)"
      printf 't3=%s\n' "$now" >>"$file"
    fi
    [ -n "$now" ] || now="$(date +%s%3N)"
    printf 't4=%s\n' "$now" >>"$file"
  fi
}

watch_log_timestamps() {
  local name="$1"
  trap 'scan_log_timestamps "$name"; exit 0' TERM
  while :; do
    scan_log_timestamps "$name"
    grep -q '^t4=' "$out/$name.timeline" 2>/dev/null && exit 0
    sleep 0.05
  done
}

timeline_finalize() {
  local name="$1" file="$out/$1.timeline" tmp="$out/$1.timeline.tmp"
  [ -f "$file" ] || return 0
  grep -q '^finalized=1$' "$file" 2>/dev/null && return 0
  local t0 t1 t2 t3 t4
  t0="$(timeline_raw_value "$file" t0)"
  t1="$(timeline_raw_value "$file" t1)"
  t2="$(timeline_raw_value "$file" t2)"
  t3="$(timeline_raw_value "$file" t3)"
  t4="$(timeline_raw_value "$file" t4)"
  {
    printf 'case=%s\n' "$name"
    printf 't0=%s\n' "$(timeline_elapsed "$t0" "$t0")"
    printf 't1=%s\n' "$(timeline_elapsed "$t0" "$t1")"
    printf 't2=%s\n' "$(timeline_elapsed "$t0" "$t2")"
    printf 't3=%s\n' "$(timeline_elapsed "$t0" "$t3")"
    printf 't4=%s\n' "$(timeline_elapsed "$t0" "$t4")"
    printf 'launcher=%s\n' "$(timeline_delta "$t0" "$t1")"
    printf 'dev_shell=%s\n' "$(timeline_delta "$t1" "$t2")"
    printf 'game_first_line=%s\n' "$(timeline_delta "$t2" "$t3")"
    printf 'session_line=%s\n' "$(timeline_delta "$t3" "$t4")"
    printf 'finalized=1\n'
  } >"$tmp"
  mv "$tmp" "$file"
}

timeline_field() {
  local name="$1" key="$2" file="$out/$1.timeline" value
  value="$(sed -n "s/^$key=//p" "$file" 2>/dev/null | head -n 1)"
  printf '%s' "${value:-never}"
}

print_timeline_line() {
  local name="$1" launcher dev_shell game_first_line session_line t1 t2 t3 stuck_in
  timeline_finalize "$name"
  launcher="$(timeline_field "$name" launcher)"
  dev_shell="$(timeline_field "$name" dev_shell)"
  game_first_line="$(timeline_field "$name" game_first_line)"
  session_line="$(timeline_field "$name" session_line)"
  t1="$(timeline_field "$name" t1)"
  t2="$(timeline_field "$name" t2)"
  t3="$(timeline_field "$name" t3)"
  if [ "$t1" = never ]; then
    stuck_in=launcher
  elif [ "$t2" = never ]; then
    stuck_in=dev_shell
  elif [ "$t3" = never ]; then
    stuck_in=game_start
  else
    stuck_in=game_after_first_line
  fi
  printf 'check-play timeline case=%s launcher=%s dev_shell=%s game_first_line=%s session_line=%s stuck_in=%s\n' \
    "$name" "$launcher" "$dev_shell" "$game_first_line" "$session_line" "$stuck_in"
}

print_timeline_line_missing() {
  local name="$1"
  printf 'check-play timeline case=%s launcher=never dev_shell=never game_first_line=never session_line=never stuck_in=launcher\n' "$name"
}

[ -x "$launcher" ] || fail "no launcher at $launcher"
[ -f "$no_core_dump" ] || fail "no library at $no_core_dump"
[ -x "$weston" ] || fail "no weston at $weston (RISTAR_WESTON comes from the dev shell in flake.nix)"
command -v unshare >/dev/null || fail "unshare (util-linux) is not on PATH"

# The test displays must never reach the owner's desktop: a private /tmp hides the
# real /tmp/.X11-unix, and a private network namespace hides the abstract X
# sockets that libxcb tries before the filesystem ones. Mounting needs root in a
# user namespace, and the launcher must then run as the real uid again, hence two
# nested namespaces. The owner's game controllers are hidden the same way (an
# empty /dev/input, /dev/null over every hidraw node), so the controller line
# the game prints does not depend on what is plugged in.
if [ "${PLAY_CHECK_INSIDE:-}" != 1 ]; then
  if ! make -q --no-print-directory -C "$root" translate || ! make -q --no-print-directory -C "$root" build/ristar; then
    fail "build/ristar is missing or out of date; run ./dev build first (this check starts the game, it does not build it)"
  fi
  mkdir -p "$out"
  rm -rf "${out:?}"/*
  exec unshare --user --map-root-user --mount --net -- sh -c '
    mount -t tmpfs tmpfs /tmp || exit 1
    mount -t tmpfs tmpfs /dev/input || exit 1
    for node in /dev/hidraw*; do
      [ -e "$node" ] || continue
      mount --bind /dev/null "$node" || exit 1
    done
    PLAY_CHECK_INSIDE=1 exec unshare --user --map-user="$1" --map-group="$2" -- bash "$3" "$4" "$5" "$6" "$7"
  ' sh "$(id -u)" "$(id -g)" "${BASH_SOURCE[0]}" "$launcher" "$weston" "$out" "$no_core_dump"
fi

mkdir -m 1777 /tmp/.X11-unix
cases=0
weston_pids=()
trap 'for p in "${weston_pids[@]}"; do kill "$p" 2>/dev/null; done; wait 2>/dev/null' EXIT

new_runtime_dir() {
  local dir
  dir="$(mktemp -d /tmp/runtime.XXXXXX)"
  chmod 700 "$dir"
  echo "$dir"
}

start_weston() {
  local runtime="$1" socket="$2" name="$3"
  shift 3
  XDG_RUNTIME_DIR="$runtime" "$weston" --backend=headless --socket="$socket" --idle-time=0 \
    --width=960 --height=672 "$@" >"$out/weston-$name.log" 2>&1 &
  weston_pids+=("$!")
  for _ in $(seq 100); do
    [ -S "$runtime/$socket" ] && return 0
    sleep 0.1
  done
  print_timeline_line_missing "weston-$name"
  fail "weston ($name) did not create $runtime/$socket; see $out/weston-$name.log"
}

bare_play() {
  local name="$1" runtime="$2" program="$3"
  shift 3
  local assignments=() watcher rc=0
  : >"$out/$name.log"
  timeline_init "$name"
  assignments+=("PLAY_CHECK_TIMELINE=$out/$name.timeline")
  [ -z "${PLAY_CHECK_TIMELINE_CONTROL:-}" ] || assignments+=("PLAY_CHECK_TIMELINE_CONTROL=$PLAY_CHECK_TIMELINE_CONTROL")
  [ -z "${RISTAR_HEAVY_LOCK_HELD:-}" ] || assignments+=("RISTAR_HEAVY_LOCK_HELD=$RISTAR_HEAVY_LOCK_HELD")
  while [ "$#" -gt 0 ] && [ "$1" != -- ]; do
    assignments+=("$1")
    shift
  done
  [ "$#" = 0 ] || shift
  watch_log_timestamps "$name" &
  watcher=$!
  timeline_append_now "$out/$name.timeline" t0
  env -i HOME="$HOME" PATH="$PATH" XDG_RUNTIME_DIR="$runtime" "${assignments[@]}" \
    timeout 60 "$program" "$@" >"$out/$name.log" 2>&1 || rc=$?
  kill "$watcher" 2>/dev/null || true
  wait "$watcher" 2>/dev/null || true
  timeline_finalize "$name"
  return "$rc"
}

play_frames() {
  local name="$1" runtime="$2"
  shift 2
  bare_play "$name" "$runtime" "$launcher" "$@" -- --frames "$frames" --out "$out/$name.run" \
    --session-dir "$out/sessions"
}

expect_last_line() {
  local name="$1" want="$2" got
  got="$(tail -n 1 "$out/$name.log")"
  [ "$got" = "$want" ] || fail "case $name: the last line is '$got', expected '$want'; output in $out/$name.log"
}

expect_last_line_matches() {
  local name="$1" pattern="$2" got
  got="$(tail -n 1 "$out/$name.log")"
  [[ "$got" =~ $pattern ]] || fail "case $name: the last line is '$got', expected to match '$pattern'"
}

# The session file name ends in the game's pid, so the kill reaches exactly the
# game this case started and nothing else on the machine.
# The no-core-dump library (tests/sdl/no_core_dump.c) keeps the crashes these
# cases cause away from the system's crash handler; ulimit -c 0 cannot, because
# this machine's core_pattern pipes to systemd-coredump.
kill_game_case() {
  local name="$1" runtime="$2" sig="$3" pid session
  (
    bare_play "$name" "$runtime" "$launcher" LD_PRELOAD="$no_core_dump" -- --frames 0 --session-dir "$out/sessions-$name"
  ) &
  pid=$!
  session=
  for _ in $(seq 550); do
    session="$(sed -n 's/^ristar: session: recording inputs to //p' "$out/$name.log" 2>/dev/null)"
    [ -n "$session" ] && break
    sleep 0.1
  done
  if [ -z "$session" ]; then
    pkill -KILL -f -- "--session-dir $out/sessions-$name"
    wait "$pid"
    print_timeline_line "$name"
    fail "case $name: the game never named its session file within 55 s"
  fi
  sleep 2
  game_pid="${session##*-}"
  game_pid="${game_pid%.movie}"
  if [ "$sig" = SEGV ]; then
    # The kernel hands a process that is not dumpable to root: its /proc files
    # stop belonging to the user who started it.
    [ "$(stat -c %u "/proc/$game_pid/maps")" != "$(id -u)" ] ||
      fail "case $name: the game $game_pid is still dumpable (did it load $no_core_dump?), so its crash would dump a core"
  fi
  kill "-$sig" "$game_pid" || fail "case $name: no game process $game_pid to signal"
  wait "$pid"
  case_status=$?
  case_session="$session"
}

expect_status() {
  local name="$1" got="$2" want="$3"
  if [ "$got" = 124 ] && [ "$got" != "$want" ]; then
    print_timeline_line "$name"
  fi
  [ "$got" = "$want" ] || fail "case $name: exit status $got, expected $want; output in $out/$name.log:
$(tail -25 "$out/$name.log")"
}

expect_line() {
  local name="$1" text="$2"
  grep -Fq -- "$text" "$out/$name.log" || fail "case $name: output lacks '$text'; output in $out/$name.log:
$(tail -25 "$out/$name.log")"
}

expect_no_line() {
  local name="$1" text="$2"
  ! grep -Fq -- "$text" "$out/$name.log" || fail "case $name: output has '$text' but must not; see $out/$name.log"
}

expect_frames() {
  local name="$1" hashes="$out/$1.run/hashes.txt" count distinct
  [ -f "$hashes" ] || fail "case $name: the game wrote no $hashes"
  count="$(grep -vc '^#' "$hashes")"
  distinct="$(grep -v '^#' "$hashes" | cut -d' ' -f2 | sort -u | wc -l)"
  [ "$count" = "$frames" ] || fail "case $name: $count frames presented, expected $frames"
  [ "$distinct" -gt 1 ] || fail "case $name: all $count frames have the same picture"
  echo "  $name: $count frames presented, $distinct distinct pictures"
}

pass_case() {
  cases=$((cases + 1))
  echo "case $1: ok"
}

rt_wayland="$(new_runtime_dir)"
start_weston "$rt_wayland" wayland-3 wayland
play_frames a_wayland "$rt_wayland"
expect_status a_wayland "$?" 0
expect_line a_wayland "display: Wayland wayland-3 (found in $rt_wayland"
expect_frames a_wayland
pass_case a_wayland

expect_line a_wayland "ristar: no controller seen by SDL (keyboard only)"
expect_line a_wayland "ristar: session: recording inputs to $out/sessions/"
expect_no_line a_wayland "play: to report it"
expect_last_line a_wayland "ristar: exit: reached --frames $frames"
pass_case a_start_and_exit_lines

python3 "$root/tests/play/keys_match.py" "$root/src/platform/backend_sdl.c" "$out/a_wayland.log" ||
  fail "case keys: the printed key map does not match src/platform/backend_sdl.c"
pass_case keys

expect_line a_wayland "audio: none found"
pass_case e_no_audio_route

rt_none="$(new_runtime_dir)"
python3 -c 'import socket, sys; socket.socket(socket.AF_UNIX).bind(sys.argv[1])' "$rt_none/wayland-0"
bare_play d_no_display "$rt_none" "$launcher"
expect_status d_no_display "$?" 3
for text in "no usable display found" "WAYLAND_DISPLAY (unset), DISPLAY (unset)" \
  "$rt_none/wayland-*" "$rt_none/wayland-0: socket, nothing listens on it" "/tmp/.X11-unix/X*" \
  "SDL refused what was found" "WAYLAND_DISPLAY=wayland-1 ./play" "DISPLAY=:0 ./play"; do
  expect_line d_no_display "$text"
done
pass_case d_no_display

play_frames e_audio_fails "$rt_wayland" SDL_AUDIODRIVER=no-such-driver
expect_status e_audio_fails "$?" 0
expect_line e_audio_fails "audio: SDL_AUDIODRIVER=no-such-driver (set by you)"
expect_line e_audio_fails "no sound: the game could not open audio"
expect_frames e_audio_fails
pass_case e_audio_fails

play_frames c_explicit_wayland "$rt_wayland" WAYLAND_DISPLAY=wayland-9
[ "$?" != 0 ] || fail "case c_explicit_wayland: a wrong explicit WAYLAND_DISPLAY was replaced by discovery"
expect_line c_explicit_wayland "display: set by you: WAYLAND_DISPLAY=wayland-9"
expect_line c_explicit_wayland "SDL could not open the display you chose"
expect_no_line c_explicit_wayland "found in"
pass_case c_explicit_wayland

python3 -c '
import socket, struct, sys
listener = socket.socket(socket.AF_UNIX)
listener.bind(sys.argv[1])
listener.listen(8)
reason = b"check-play refuses every client"
padding = b"\0" * (-len(reason) % 4)
while True:
    client = listener.accept()[0]
    setup = client.recv(4096)
    order = "<" if setup[:1] == b"l" else ">"
    client.sendall(struct.pack(order + "BBHHH", 0, len(reason), 11, 0, (len(reason) + len(padding)) // 4)
                   + reason + padding)
    client.close()
' /tmp/.X11-unix/X0 &
refusing_x=$!
weston_pids+=("$refusing_x")
# Xwayland skips a display whose lock file names a live process; without it
# weston would unlink the refusing socket and take :0 itself.
printf '%10d\n' "$refusing_x" >/tmp/.X0-lock
for _ in $(seq 50); do
  [ -S /tmp/.X11-unix/X0 ] && break
  sleep 0.1
done
rt_xwayland_server="$(new_runtime_dir)"
start_weston "$rt_xwayland_server" wayland-4 xwayland --xwayland
for _ in $(seq 100); do
  [ -S /tmp/.X11-unix/X1 ] && break
  sleep 0.1
done
if [ ! -S /tmp/.X11-unix/X1 ]; then
  print_timeline_line_missing xwayland
  fail "weston did not create the Xwayland socket /tmp/.X11-unix/X1"
fi
rt_x_only="$(new_runtime_dir)"

play_frames g_retry_next "$rt_x_only"
expect_status g_retry_next "$?" 0
expect_line g_retry_next "display: X11 :0 (found in /tmp/.X11-unix"
expect_line g_retry_next "did not work"
expect_line g_retry_next "trying X11 :1"
expect_frames g_retry_next
pass_case g_retry_next

kill "$refusing_x"
wait "$refusing_x" 2>/dev/null
rm -f /tmp/.X11-unix/X0
play_frames b_x11 "$rt_x_only"
expect_status b_x11 "$?" 0
expect_line b_x11 "display: X11 :1 (found in /tmp/.X11-unix"
expect_no_line b_x11 "did not work"
expect_frames b_x11
pass_case b_x11

play_frames c_explicit_display "$rt_wayland" DISPLAY=:1
expect_status c_explicit_display "$?" 0
expect_line c_explicit_display "display: set by you: DISPLAY=:1"
expect_no_line c_explicit_display "found in"
expect_frames c_explicit_display
pass_case c_explicit_display

# The SIGSEGV of 2026-12-09 22:34 (build/ristar pid 2729214): SDL3 crashes in
# Wayland_InitMouse when the Wayland socket accepts a connection and closes it
# without announcing wl_shm. ./play must report it and go on to the next display.
rt_crash="$(new_runtime_dir)"
python3 -c '
import socket, sys
listener = socket.socket(socket.AF_UNIX)
listener.bind(sys.argv[1])
listener.listen(8)
while True:
    listener.accept()[0].close()
' "$rt_crash/wayland-0" &
weston_pids+=("$!")
for _ in $(seq 50); do
  [ -S "$rt_crash/wayland-0" ] && break
  sleep 0.1
done
start_weston "$rt_crash" wayland-1 crash
play_frames h_sdl_crash_retry "$rt_crash" LD_PRELOAD="$no_core_dump"
expect_status h_sdl_crash_retry "$?" 0
expect_line h_sdl_crash_retry "display: Wayland wayland-0 (found in $rt_crash"
expect_line h_sdl_crash_retry "ristar: exit: signal SIGSEGV during start-up"
expect_line h_sdl_crash_retry "did not work (SDL crashed while starting the display (ristar: exit: signal SIGSEGV during start-up)); trying Wayland wayland-1"
expect_frames h_sdl_crash_retry
expect_last_line h_sdl_crash_retry "ristar: exit: reached --frames $frames"
pass_case h_sdl_crash_retry

kill_game_case i_sigterm "$rt_wayland" TERM
[ "$case_status" != 0 ] || fail "case i_sigterm: ./play exited 0 after the game was terminated"
expect_line i_sigterm "play: the inputs of this session are in $case_session"
expect_line i_sigterm "play: to report it, send that file"
expect_last_line_matches i_sigterm "^ristar: exit: signal SIGTERM at frame [0-9]+; inputs recorded in $case_session\$"
grep -q '^# exit: signal SIGTERM' "$case_session" || fail "case i_sigterm: $case_session has no exit trailer"
pass_case i_sigterm

kill_game_case i_sigsegv "$rt_wayland" SEGV
[ "$case_status" != 0 ] || fail "case i_sigsegv: ./play exited 0 after the game crashed"
expect_line i_sigsegv "play: the inputs of this session are in $case_session"
expect_last_line_matches i_sigsegv "^ristar: exit: signal SIGSEGV at frame [0-9]+; inputs recorded in $case_session\$"
expect_no_line i_sigsegv "Segmentation fault"
expect_no_line h_sdl_crash_retry "Segmentation fault"
pass_case i_sigsegv

kill_game_case i_sigkill "$rt_wayland" KILL
[ "$case_status" != 0 ] || fail "case i_sigkill: ./play exited 0 after the game was killed"
expect_line i_sigkill "play: the inputs of this session are in $case_session"
expect_last_line i_sigkill "play: the game ended without an exit line: killed by SIGKILL (status 137)"
[ "$(grep -vc '^#' "$case_session")" -ge 1 ] || fail "case i_sigkill: $case_session holds no input line"
pass_case i_sigkill

fake_root="$(mktemp -d /tmp/fakeroot.XXXXXX)"
cp "$launcher" "$fake_root/play"
mkdir "$fake_root/rom"
bare_play f_rom_missing "$rt_wayland" "$fake_root/play"
expect_status f_rom_missing "$?" 4
expect_line f_rom_missing "no ROM at $fake_root/rom/ristar.md"
expect_line f_rom_missing "cf0215feddd38f19cd2d27bfa96dd4d742ba8bf7"
expect_line f_rom_missing "Nothing is downloaded"
pass_case f_rom_missing

printf 'not a cartridge\n' >"$fake_root/rom/ristar.md"
bare_play f_rom_wrong "$rt_wayland" "$fake_root/play"
expect_status f_rom_wrong "$?" 4
expect_line f_rom_wrong "is not the expected ROM"
expect_line f_rom_wrong "its SHA-1 is      $(sha1sum "$fake_root/rom/ristar.md" | cut -d' ' -f1)"
pass_case f_rom_wrong

slowest="$(awk -F= '
  FNR == 1 && NR > 1 { submit() }
  $1 == "case" { case_name = $2 }
  $1 == "dev_shell" { ds = $2 }
  $1 == "game_first_line" { gf = $2 }
  END { if (NR > 0) submit(); if (seen) print best_case, best_ds, best_gf }
  function submit() {
    if (case_name == "" || ds == "" || gf == "") return
    if (ds ~ /never/ || gf ~ /never/) return
    sub(/s$/, "", ds)
    sub(/s$/, "", gf)
    total = ds + gf
    if (!seen || total > best) {
      seen = 1
      best = total
      best_case = case_name
      best_ds = ds
      best_gf = gf
    }
  }
' "$out"/*.timeline 2>/dev/null)"
if [ -n "$slowest" ]; then
  IFS=' ' read -r slow_case slow_ds slow_gf <<<"$slowest"
  echo "check-play timeline slowest: case=$slow_case dev_shell=${slow_ds}s game_first_line=${slow_gf}s"
fi
echo "PASS: check-play cases=$cases"
