#!/usr/bin/env bash
# Checks that check-game-sound fails when a movie job dies before writing its
# result, fails on an empty movie list, and still passes with no fault injected.
set -u
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
cd "$root" || exit 1
game=$1 compare=$2 rom=$3 refs=$4 work=$5
shift 5
movies=("$@")
[ "${#movies[@]}" -gt 0 ] || { echo "FAIL: check-game-sound-control no movies to run"; exit 1; }
check=$root/tests/game_sound/check.sh
fault_movie=${movies[0]}

rm -rf "$work"
mkdir -p "$work/bin"
fault_compare=$work/bin/compare-kills-job
cat >"$fault_compare" <<'EOF'
#!/usr/bin/env bash
movie=
prev=
for arg in "$@"; do
  if [ "$prev" = "--movie" ]; then movie=$arg; fi
  prev=$arg
done
if [ "$movie" = "${GS_CONTROL_FAULT_MOVIE:-}" ]; then
  kill -9 "$PPID"
  exit 0
fi
exec "$GS_CONTROL_REAL_COMPARE" "$@"
EOF
chmod +x "$fault_compare"
export GS_CONTROL_FAULT_MOVIE=$fault_movie
export GS_CONTROL_REAL_COMPARE=$(cd "$(dirname "$compare")" && pwd)/$(basename "$compare")

first_failure=
part_failed() {
  local part=$1 expected=$2 last=$3
  [ -n "$first_failure" ] || first_failure="$part expected $expected got $last"
}

run_part() {
  local name=$1 compare_used=$2 expected=$3
  shift 3
  local out=$work/$name.out rc last
  bash "$check" "$game" "$compare_used" "$rom" "$refs" "$work/$name-work" "$work/$name-wavs" "$@" >"$out" 2>&1
  rc=$?
  last=$(tail -n 1 "$out")
  if [ "$name" = clean ]; then
    if [ "$rc" = 0 ] && [[ "$last" == "PASS: check-game-sound"* ]]; then
      echo "ok $name: exit=0 last=$last"
    else
      echo "bad $name: exit=$rc last=$last"
      part_failed "$name" "$expected" "$last"
    fi
  else
    if [ "$rc" != 0 ] && [[ "$last" == "FAIL: check-game-sound"* ]]; then
      echo "ok $name: exit=$rc last=$last"
    else
      echo "bad $name: exit=$rc last=$last"
      part_failed "$name" "$expected" "$last"
    fi
  fi
}

run_part killed_job "$fault_compare" "exit!=0 and last line starting 'FAIL: check-game-sound'" "${movies[@]}"
run_part empty_list "$compare" "exit!=0 and last line starting 'FAIL: check-game-sound'"
run_part clean "$compare" "exit=0 and last line starting 'PASS: check-game-sound'" "${movies[@]}"

if [ -n "$first_failure" ]; then
  echo "FAIL: check-game-sound-control $first_failure"
  exit 1
fi
echo "PASS: check-game-sound-control killed_job=fail empty_list=fail clean=pass"
