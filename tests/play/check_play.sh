#!/usr/bin/env bash
# usage: check_play.sh <launcher> <weston> <out dir>
set -uo pipefail

launcher="$1"
weston="$2"
out="$3"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
frames=240

fail() {
  echo "FAIL: check-play $*"
  exit 1
}

[ -x "$launcher" ] || fail "no launcher at $launcher"
[ -x "$weston" ] || fail "no weston at $weston (RISTAR_WESTON comes from the dev shell in flake.nix)"
command -v unshare >/dev/null || fail "unshare (util-linux) is not on PATH"

# The test displays must never reach the owner's desktop: a private /tmp hides the
# real /tmp/.X11-unix, and a private network namespace hides the abstract X
# sockets that libxcb tries before the filesystem ones. Mounting needs root in a
# user namespace, and the launcher must then run as the real uid again, hence two
# nested namespaces.
if [ "${PLAY_CHECK_INSIDE:-}" != 1 ]; then
  if ! make -q --no-print-directory -C "$root" translate || ! make -q --no-print-directory -C "$root" build/ristar; then
    fail "build/ristar is missing or out of date; run ./dev build first (this check starts the game, it does not build it)"
  fi
  mkdir -p "$out"
  rm -rf "${out:?}"/*
  exec unshare --user --map-root-user --mount --net -- sh -c '
    mount -t tmpfs tmpfs /tmp || exit 1
    PLAY_CHECK_INSIDE=1 exec unshare --user --map-user="$1" --map-group="$2" -- bash "$3" "$4" "$5" "$6"
  ' sh "$(id -u)" "$(id -g)" "${BASH_SOURCE[0]}" "$launcher" "$weston" "$out"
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
  fail "weston ($name) did not create $runtime/$socket; see $out/weston-$name.log"
}

bare_play() {
  local name="$1" runtime="$2" program="$3"
  shift 3
  local assignments=()
  [ -z "${RISTAR_HEAVY_LOCK_HELD:-}" ] || assignments+=("RISTAR_HEAVY_LOCK_HELD=$RISTAR_HEAVY_LOCK_HELD")
  while [ "$#" -gt 0 ] && [ "$1" != -- ]; do
    assignments+=("$1")
    shift
  done
  [ "$#" = 0 ] || shift
  env -i HOME="$HOME" PATH="$PATH" XDG_RUNTIME_DIR="$runtime" "${assignments[@]}" \
    timeout 60 "$program" "$@" >"$out/$name.log" 2>&1
}

play_frames() {
  local name="$1" runtime="$2"
  shift 2
  bare_play "$name" "$runtime" "$launcher" "$@" -- --frames "$frames" --out "$out/$name.run"
}

expect_status() {
  local name="$1" got="$2" want="$3"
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
[ -S /tmp/.X11-unix/X1 ] || fail "weston did not create the Xwayland socket /tmp/.X11-unix/X1"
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

echo "PASS: check-play cases=$cases"
