#!/usr/bin/env bash
set -uo pipefail

launcher="$1"
weston="$2"
root="$3"
no_core_dump="$4"

control_dir="$root/build/play-check-control"
out="$control_dir/out"
standin="$control_dir/quiet-game.py"
mkdir -p "$control_dir"
cat >"$standin" <<'EOF'
#!/usr/bin/env python3
import time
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
  local fail_line fail_ln prev reported=
  fail_line="$(grep '^FAIL: check-play ' "$log" | tail -n 1)"
  fail_ln="$(grep -n '^FAIL: check-play ' "$log" | tail -n 1 | cut -d: -f1)"
  if [ -n "$fail_ln" ] && [ "$fail_ln" -gt 1 ]; then
    prev="$(sed -n "$((fail_ln - 1))p" "$log")"
  else
    prev=
  fi
  case "$prev" in
    "check-play timeline case=$case_name "*" stuck_in=$mode") reported="$prev" ;;
  esac
  if [ "$rc" != 0 ] && [ -n "$reported" ] && [ "$fail_line" = "$expected_fail" ]; then
    echo "PASS: check-play-timeline-control planted=$mode reported=$reported fail_line_unchanged=yes"
    return 0
  fi
  local fail_ok=no
  [ "$fail_line" = "$expected_fail" ] && fail_ok=yes
  echo "FAIL: check-play-timeline-control planted=$mode rc=$rc reported=${reported:-none} fail_line_unchanged=$fail_ok"
  return 1
}

status=0
run_plant game_start i_sigsegv "game_start:i_sigsegv:$standin" \
  "FAIL: check-play case i_sigsegv: the game never named its session file within 55 s" || status=1
run_plant dev_shell i_sigterm "dev_shell:i_sigterm" \
  "FAIL: check-play case i_sigterm: the game never named its session file within 55 s" || status=1
exit "$status"
