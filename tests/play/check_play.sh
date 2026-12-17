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
  grep -q '^finalized=1$' "$file" 2>/dev/null && return 0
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
    grep -q '^finalized=1$' "$out/$name.timeline" 2>/dev/null && exit 0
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
    printf 'wrapper_pid=%s\n' "$(timeline_raw_value "$file" wrapper_pid)"
    printf 't2_pid=%s\n' "$(timeline_raw_value "$file" t2_pid)"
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

print_stuck_table() {
  local name="$1" timeline="$2"
  local phase1 records kind a b c d scpath raw sc
  phase1="$(python3 - "$name" "$timeline" "$root/build/ristar" <<'PYSTUCK1'
import errno
import os
import posixpath
import sys

case_name, timeline, game_bin = sys.argv[1], sys.argv[2], sys.argv[3]
marker = ("PLAY_CHECK_TIMELINE=" + timeline).encode()

def ureason(exc):
    code = getattr(exc, "errno", None)
    return "unreadable:" + errno.errorcode.get(code, str(code) if code else "error")

def read_bytes(path):
    try:
        with open(path, "rb") as handle:
            return True, handle.read()
    except OSError as exc:
        return False, ureason(exc)

def read_text(path):
    ok, data = read_bytes(path)
    if not ok:
        return None, data
    return data.decode("utf-8", "replace"), None

def parse_stat(path):
    ok, data = read_bytes(path)
    if not ok:
        return {"state": data, "ppid": data, "threads": data, "starttime": None}
    text = data.decode("utf-8", "replace")
    left = text.find("(")
    right = text.rfind(")")
    if left < 0 or right < 0:
        bad = "unreadable:malformed"
        return {"state": bad, "ppid": bad, "threads": bad, "starttime": None}
    rest = text[right + 1:].split()
    try:
        state = rest[0]
        ppid = int(rest[1])
        threads = int(rest[17])
        starttime = int(rest[19])
    except (IndexError, ValueError):
        bad = "unreadable:malformed"
        return {"state": bad, "ppid": bad, "threads": bad, "starttime": None}
    return {"state": state, "ppid": ppid, "threads": threads, "starttime": starttime}

def proc_name(pid):
    try:
        target = os.readlink("/proc/%d/exe" % pid)
        return os.path.basename(target)
    except OSError as exc:
        return ureason(exc)

def proc_comm(pid, tid=None):
    path = "/proc/%d/comm" % pid if tid is None else "/proc/%d/task/%d/comm" % (pid, tid)
    text, err = read_text(path)
    if err:
        return err
    return text.strip().replace("\n", " ")

try:
    uptime = float(open("/proc/uptime").read().split()[0])
    hz = os.sysconf("SC_CLK_TCK")
except Exception:
    uptime = None
    hz = None

pids = []
for entry in os.listdir("/proc"):
    if entry.isdigit():
        pids.append(int(entry))
stats = {}
children = {}
for pid in pids:
    info = parse_stat("/proc/%d/stat" % pid)
    stats[pid] = info
    ppid = info.get("ppid")
    if isinstance(ppid, int):
        children.setdefault(ppid, []).append(pid)

selected = set()
for pid in pids:
    ok, data = read_bytes("/proc/%d/environ" % pid)
    if ok and marker in data.split(b"\0"):
        selected.add(pid)

extra_seeds = set()
wrapper_hint = None
t2_hint = None
try:
    for line in open(timeline, "r", errors="replace"):
        if "=" in line:
            k, v = line.strip().split("=", 1)
            if k in ("wrapper_pid", "t2_pid") and v.isdigit():
                extra_seeds.add(int(v))
                if k == "wrapper_pid":
                    wrapper_hint = int(v)
                else:
                    t2_hint = int(v)
except OSError:
    pass
for seed in extra_seeds:
    cur = seed
    seen = set()
    while cur > 1 and cur in stats and cur not in seen:
        seen.add(cur)
        ok, cmd = read_bytes("/proc/%d/cmdline" % cur)
        args = [a.decode("utf-8", "replace") for a in cmd.split(b"\0") if a] if ok else []
        if any("check_play.sh" in a for a in args):
            break
        selected.add(cur)
        if args and posixpath.basename(args[0]) in ("timeout", "gtimeout"):
            break
        ppid = stats[cur].get("ppid")
        if not isinstance(ppid, int) or ppid == cur:
            break
        cur = ppid

expanded = set(selected)
queue = list(selected)
while queue:
    parent = queue.pop()
    for child in children.get(parent, []):
        if child not in expanded:
            expanded.add(child)
            queue.append(child)
selected = expanded

if not selected:
    print("GAME\tcheck-play stuck: case=%s game_process=none" % case_name)
    raise SystemExit(0)

ordered = sorted(selected)[:64]

def depth_of(pid):
    depth = 0
    seen = set()
    cur = pid
    while cur not in seen:
        seen.add(cur)
        info = stats.get(cur)
        if not info:
            break
        ppid = info.get("ppid")
        if not isinstance(ppid, int) or ppid not in selected:
            break
        if ppid == cur:
            break
        depth += 1
        cur = ppid
    return depth

game_pid = None
game_candidates = []
game_base = os.path.basename(game_bin)
for pid in ordered:
    name = proc_name(pid)
    comm = proc_comm(pid)
    if name == game_base or comm == game_base:
        game_candidates.append(pid)
if game_candidates:
    game_pid = max(game_candidates, key=lambda p: (depth_of(p), p))

for pid in ordered:
    info = stats.get(pid, {})
    ppid = info.get("ppid", "unreadable:missing")
    state = info.get("state", "unreadable:missing")
    threads = info.get("threads", "unreadable:missing")
    starttime = info.get("starttime")
    if isinstance(starttime, int) and uptime is not None and hz:
        age = max(0, int(uptime - starttime / float(hz)))
    else:
        age = "unreadable:missing"
    print("PROC\tcheck-play stuck-proc: case=%s pid=%d ppid=%s exe=%s comm=%s state=%s threads=%s age_s=%s" % (
        case_name, pid, ppid, proc_name(pid), proc_comm(pid), state, threads, age))

if game_pid is not None:
    target = game_pid
elif t2_hint is not None and t2_hint in selected:
    target = t2_hint
elif wrapper_hint is not None and wrapper_hint in selected:
    target = wrapper_hint
else:
    target = max(ordered, key=lambda p: (depth_of(p), p))

try:
    tids = sorted(int(x) for x in os.listdir("/proc/%d/task" % target) if x.isdigit())
except OSError as exc:
    tids = []
    failed_task = ureason(exc)
else:
    failed_task = None

if failed_task:
    bad_state = stats.get(target, {}).get("state", failed_task)
    print("THREAD\t%d\t%d\t%s\t%s" % (target, target, failed_task, bad_state))
else:
    for tid in tids[:24]:
        tstat = parse_stat("/proc/%d/task/%d/stat" % (target, tid))
        tstate = tstat.get("state", "unreadable:missing")
        comm = proc_comm(target, tid)
        print("THREAD\t%d\t%d\t%s\t%s" % (target, tid, comm, tstate))

fd_dir = "/proc/%d/fd" % target
fd_entries = []
try:
    fd_entries = sorted(int(x) for x in os.listdir(fd_dir) if x.isdigit())
except OSError as exc:
    fd_error = ureason(exc)
else:
    fd_error = None

kinds = {}
devices = set()
if fd_error:
    print("FD\tcheck-play stuck-fds: pid=%d count=%s kinds=%s devices=%s" % (
        target, fd_error, fd_error, fd_error))
else:
    import stat as statmod
    for fd in fd_entries:
        path = "%s/%d" % (fd_dir, fd)
        try:
            link = os.readlink(path)
        except OSError:
            link = None
        if link and link.startswith("/dev/"):
            devices.add(link)
        kind = "other"
        try:
            mode = os.stat(path).st_mode
            if statmod.S_ISSOCK(mode):
                kind = "socket"
            elif statmod.S_ISFIFO(mode):
                kind = "fifo"
            elif statmod.S_ISCHR(mode):
                kind = "chr"
            elif statmod.S_ISBLK(mode):
                kind = "blk"
            elif statmod.S_ISREG(mode):
                kind = "reg"
            elif statmod.S_ISDIR(mode):
                kind = "dir"
        except OSError:
            if link:
                if link.startswith("socket:"):
                    kind = "socket"
                elif link.startswith("pipe:"):
                    kind = "pipe"
                elif link.startswith("/dev/"):
                    kind = "chr"
        kinds[kind] = kinds.get(kind, 0) + 1
    kind_text = ",".join("%s:%d" % (k, kinds[k]) for k in sorted(kinds)) or "none"
    device_list = sorted(devices)[:12]
    device_text = ",".join(device_list) if device_list else "none"
    print("FD\tcheck-play stuck-fds: pid=%d count=%d kinds=%s devices=%s" % (
        target, len(fd_entries), kind_text, device_text))

if game_pid is None:
    print("GAME\tcheck-play stuck: case=%s game_process=none" % case_name)
PYSTUCK1
  )"
  records=
  while IFS=$'\t' read -r kind a b c d; do
    case "$kind" in
      PROC|FD|GAME)
        records+="${kind}"$'\t'"$a"$'\n' ;;
      THREAD)
        scpath="/proc/$a/task/$b/syscall"
        raw=
        if [ ! -e "$scpath" ]; then
          sc="unreadable:ENOENT"
        elif IFS= read -r raw <"$scpath" 2>/dev/null; then
          if [ -n "$raw" ]; then
            sc=ok
          else
            sc="unreadable:empty"
          fi
        else
          sc="unreadable:EPERM"
        fi
        records+="THREAD"$'\t'"$a"$'\t'"$b"$'\t'"$c"$'\t'"$d"$'\t'"$sc"$'\t'"$raw"$'\n' ;;
    esac
  done <<<"$phase1"
  printf '%s' "$records" | python3 -c '
import errno
import os
import sys

NAME = {
    0: "read", 1: "write", 2: "open", 3: "close", 4: "stat", 5: "fstat",
    7: "poll", 8: "lseek", 9: "mmap", 10: "mprotect", 11: "munmap",
    12: "brk", 16: "ioctl", 19: "readv", 20: "writev", 21: "access",
    23: "select", 35: "nanosleep", 39: "getpid", 41: "socket", 42: "connect",
    43: "accept", 44: "sendto", 45: "recvfrom", 49: "bind", 50: "listen",
    53: "socketpair", 54: "setsockopt", 55: "getsockopt", 56: "clone",
    59: "execve", 61: "wait4", 62: "kill", 72: "fcntl", 73: "flock",
    74: "fsync", 78: "getdents", 89: "readlink", 202: "futex",
    218: "set_tid_address", 219: "restart_syscall", 230: "clock_nanosleep",
    231: "exit_group", 232: "epoll_wait", 233: "epoll_ctl", 234: "tgkill",
    247: "waitid", 257: "openat", 262: "newfstatat", 270: "pselect6",
    271: "ppoll", 281: "epoll_pwait", 288: "accept4", 291: "epoll_create1",
    293: "pipe2", 318: "getrandom", 332: "statx", 435: "clone3",
    441: "epoll_pwait2",
}

def ureason(exc):
    code = getattr(exc, "errno", None)
    return "unreadable:" + errno.errorcode.get(code, str(code) if code else "error")

for line in sys.stdin:
    parts = line.rstrip("\n").split("\t")
    if len(parts) < 2:
        continue
    kind = parts[0]
    if kind in ("PROC", "FD", "GAME"):
        print(parts[1])
    elif kind == "THREAD":
        if len(parts) < 7:
            continue
        pid, tid, comm, state, status, raw = parts[1:7]
        sc = "-"
        fd_value = "-"
        if status == "ok":
            stripped = raw.strip()
            if stripped == "running" or stripped.startswith("running"):
                sc = "running"
            else:
                fields = stripped.split()
                if not fields:
                    sc = "unreadable:empty"
                else:
                    try:
                        number = int(fields[0])
                        sc = NAME.get(number, str(number))
                    except ValueError:
                        sc = "unreadable:" + fields[0]
                    if len(fields) > 1:
                        try:
                            arg0 = int(fields[1], 0)
                        except ValueError:
                            arg0 = None
                        if arg0 is not None and 0 <= arg0 < 4096:
                            fd_path = "/proc/%s/fd/%d" % (pid, arg0)
                            if os.path.exists(fd_path) or os.path.islink(fd_path):
                                try:
                                    fd_value = os.readlink(fd_path)
                                except OSError as exc:
                                    fd_value = ureason(exc)
        else:
            sc = status
        print("check-play stuck-thread: pid=%s tid=%s comm=%s state=%s syscall=%s fd=%s" % (
            pid, tid, comm, state, sc, fd_value))

' 2>/dev/null || true
}

report_stuck_case() {
  local name="$1" timeline="$2" precaptured_file="${3:-}"
  timeline_finalize "$name"
  print_timeline_line "$name"
  if [ -n "$precaptured_file" ] && [ -f "$precaptured_file" ]; then
    cat "$precaptured_file"
    rm -f "$precaptured_file"
  else
    print_stuck_table "$name" "$timeline"
  fi
}

report_missing_timeline_and_stuck() {
  local name="$1"
  print_timeline_line_missing "$name"
  print_stuck_table "$name" "$out/$name.timeline"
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
# empty /dev/input, /dev/null over every hidraw node, empty USB device trees,
# whose enumeration wakes sleeping hubs for seconds), so the controller line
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
    for tree in /sys/bus/usb/devices /dev/bus/usb; do
      [ -d "$tree" ] || continue
      mount -t tmpfs tmpfs "$tree" || exit 1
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
  report_missing_timeline_and_stuck "weston-$name"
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
  local name="$1" runtime="$2" sig="$3" pid session precaptured_file=
  (
    bare_play "$name" "$runtime" "$launcher" LD_PRELOAD="$no_core_dump" -- --frames 0 --session-dir "$out/sessions-$name"
  ) &
  pid=$!
  session=
  local wait_started=$SECONDS
  for _ in $(seq 550); do
    session="$(sed -n 's/^ristar: session: recording inputs to //p' "$out/$name.log" 2>/dev/null)"
    [ -n "$session" ] && break
    if [ -z "$precaptured_file" ] && [ $((SECONDS - wait_started)) -ge 55 ]; then
      precaptured_file="$out/$name.stuck.precapture"
      print_stuck_table "$name" "$out/$name.timeline" >"$precaptured_file"
    fi
    sleep 0.1
  done
  if [ -z "$session" ]; then
    report_stuck_case "$name" "$out/$name.timeline" "$precaptured_file"
    pkill -KILL -f -- "--session-dir $out/sessions-$name"
    wait "$pid"
    fail "case $name: the game never named its session file within 55 s"
  fi
  rm -f "$out/$name.stuck.precapture"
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
    report_stuck_case "$name" "$out/$name.timeline"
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
  report_missing_timeline_and_stuck xwayland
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
