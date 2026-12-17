#!/usr/bin/env bash
set -uo pipefail

launcher="$1"
weston="$2"
root="$3"
no_core_dump="$4"
part="${5:-all}"

case "$part" in
  all) label=check-play-timeline-control ;;
  game-start) label=check-play-timeline-control-game-start ;;
  dev-shell) label=check-play-timeline-control-dev-shell ;;
  *) echo "FAIL: check-play-timeline-control unknown part $part"; exit 2 ;;
esac

control_dir="$root/build/play-check-control"
out="$control_dir/out"
standin="$control_dir/quiet-game.py"
mkdir -p "$control_dir"
cat >"$standin" <<'EOF'
#!/usr/bin/env python3
import time
with open("/proc/self/comm", "w") as handle:
    handle.write("quiet-game\n")
time.sleep(70)
EOF
chmod +x "$standin"

run_plant() {
  local mode="$1" case_name="$2" control_value="$3" expected_fail="$4"
  local log="$control_dir/$mode.out"
  PLAY_CHECK_TIMELINE_CONTROL="$control_value" \
    bash "$root/tests/play/check_play.sh" "$launcher" "$weston" "$out" "$no_core_dump" >"$log" 2>&1
  local rc=$?
  cat "$log"
  local fail_line fail_ln timeline_line timeline_ln reported= stuck_proc_ok=no stuck_thread_ok=no
  fail_line="$(grep '^FAIL: check-play ' "$log" | tail -n 1)"
  fail_ln="$(grep -n '^FAIL: check-play ' "$log" | tail -n 1 | cut -d: -f1)"
  timeline_line="$(grep '^check-play timeline case='"$case_name"' ' "$log" | tail -n 1)"
  timeline_ln="$(grep -n '^check-play timeline case='"$case_name"' ' "$log" | tail -n 1 | cut -d: -f1)"
  case "$timeline_line" in
    "check-play timeline case=$case_name "*" stuck_in=$mode") reported="$timeline_line" ;;
  esac
  local stuck_block=
  if [ -n "$timeline_ln" ] && [ -n "$fail_ln" ] && [ "$timeline_ln" -lt "$fail_ln" ]; then
    stuck_block="$(sed -n "$((timeline_ln + 1)),$((fail_ln - 1))p" "$log")"
  fi
  if [ "$mode" = game_start ]; then
    grep '^check-play stuck-proc: case='"$case_name"' ' <<<"$stuck_block" | grep -Fq 'quiet-game' && stuck_proc_ok=yes
    if grep '^check-play stuck-thread: ' <<<"$stuck_block" | grep -Fvq 'syscall=unreadable'; then
      grep '^check-play stuck-thread: .*syscall=[^ ]*' <<<"$stuck_block" | grep -Fvq 'syscall=unreadable' && stuck_thread_ok=yes
    fi
  else
    grep '^check-play stuck-proc: case='"$case_name"' ' <<<"$stuck_block" | grep -Fq 'timeline_exec' && stuck_proc_ok=yes
    stuck_thread_ok=yes
  fi
  if [ "$rc" != 0 ] && [ -n "$reported" ] && [ "$fail_line" = "$expected_fail" ] && [ "$stuck_proc_ok" = yes ] && [ "$stuck_thread_ok" = yes ]; then
    echo "PASS: $label planted=$mode reported=$reported fail_line_unchanged=yes"
    return 0
  fi
  local fail_ok=no
  [ "$fail_line" = "$expected_fail" ] && fail_ok=yes
  echo "FAIL: $label planted=$mode rc=$rc reported=${reported:-none} fail_line_unchanged=$fail_ok stuck_proc=$stuck_proc_ok stuck_thread=$stuck_thread_ok"
  return 1
}

run_game_start_part() {
  run_plant game_start i_sigsegv "game_start:i_sigsegv:$standin" \
    "FAIL: check-play case i_sigsegv: the game never named its session file within 55 s" || status=1
  sleep 60
}

run_dev_shell_part() {
  run_plant dev_shell i_sigterm "dev_shell:i_sigterm" \
    "FAIL: check-play case i_sigterm: the game never named its session file within 55 s" || status=1
}

status=0
case "$part" in
  all) run_game_start_part; run_dev_shell_part ;;
  game-start) run_game_start_part ;;
  dev-shell) run_dev_shell_part ;;
esac
exit "$status"
