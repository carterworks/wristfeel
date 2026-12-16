#!/usr/bin/env bash
set -uo pipefail

printf 'timeline_exec' >/proc/self/comm 2>/dev/null || true

game="$1"
shift
timeline="${PLAY_CHECK_TIMELINE:-}"
control="${PLAY_CHECK_TIMELINE_CONTROL:-}"

if [ -n "$timeline" ] && ! grep -q '^wrapper_pid=' "$timeline" 2>/dev/null; then
  printf 'wrapper_pid=%s\n' "$$" >>"$timeline"
fi

case_name=
if [ -n "$timeline" ]; then
  base="${timeline##*/}"
  case_name="${base%.timeline}"
fi

control_mode=
control_case=
control_extra=
if [ -n "$control" ]; then
  IFS=: read -r control_mode control_case control_extra <<<"$control" || true
fi

if [ "$control_mode" = dev_shell ] && [ "$control_case" = "$case_name" ]; then
  fifo="${TMPDIR:-/tmp}/play-timeline-sleep.$$"
  mkfifo "$fifo"
  exec 3<>"$fifo"
  rm -f "$fifo"
  read -t 70 -u 3 _ || true
  exec 3>&-
fi

if [ -n "$timeline" ] && ! grep -q '^t2=' "$timeline" 2>/dev/null; then
  printf 't2=%s\n' "$(date +%s%3N)" >>"$timeline"
  printf 't2_pid=%s\n' "$$" >>"$timeline"
fi

if [ "$control_mode" = game_start ] && [ "$control_case" = "$case_name" ] && [ -n "$control_extra" ]; then
  exec "$control_extra" "$@"
fi

exec "$game" "$@"
