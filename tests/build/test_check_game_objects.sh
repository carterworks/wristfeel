#!/usr/bin/env bash
# test_check_game_objects.sh - proves that check_game_objects.sh can fail.
#
# Every scenario builds a tiny program in a scratch directory and runs the same
# check the game build runs, with a scratch object root instead of the game one.
#
# usage: test_check_game_objects.sh <checker> <cc> <scratch-dir>
set -u

checker=$1
cc=$2
scratch_prefix=$3

scratch=$(mktemp -d "${scratch_prefix}.XXXXXX") || exit 1
keep_scratch=1
trap 'if [ "$keep_scratch" -eq 0 ]; then rm -rf "$scratch"; fi' EXIT
mkdir -p "$scratch/src" "$scratch/src/oracle" "$scratch/obj" "$scratch/bin" "$scratch/oracle"
mkdir -p "$scratch/oracle-obj"

cat > "$scratch/src/clean.c" <<'EOF'
int selftest_add(int left, int right) { return left + right; }
int main(void) { return selftest_add(1, 2); }
EOF

cat > "$scratch/src/extra.c" <<'EOF'
int selftest_extra(void) { return 3; }
EOF

cat > "$scratch/src/evil.c" <<'EOF'
int m68k_pulse_reset(void) { return 0; }
int selftest_core_entry(void) { return 0; }
EOF

cat > "$scratch/src/leaky.c" <<'EOF'
int selftest_leaky(void) { return 4; }
EOF

cat > "$scratch/src/broken.c" <<'EOF'
int selftest_broken(void) { return 5; }
EOF

cat > "$scratch/src/oracle/embedded.c" <<'EOF'
int selftest_embedded(void) { return 6; }
EOF

cat > "$scratch/src/oracle_core.c" <<'EOF'
int selftest_core_entry(void) { return 0; }
EOF

set -e
"$cc" -O1 -g -MMD -MF "$scratch/obj/clean.d" -c "$scratch/src/clean.c" -o "$scratch/obj/clean.o"
"$cc" -O1 -g -MMD -MF "$scratch/obj/extra.d" -c "$scratch/src/extra.c" -o "$scratch/obj/extra.o"
"$cc" -O1 -g -MMD -MF "$scratch/obj/evil.d" -c "$scratch/src/evil.c" -o "$scratch/obj/evil.o"
"$cc" -O1 -g -MMD -MF "$scratch/obj/leaky.d" -c "$scratch/src/leaky.c" -o "$scratch/obj/leaky.o"
"$cc" -O1 -g -MMD -MF "$scratch/oracle/embedded.d" -c "$scratch/src/oracle/embedded.c" \
  -o "$scratch/oracle/embedded.o"
"$cc" -O1 -g -c "$scratch/src/oracle_core.c" -o "$scratch/oracle-obj/core.o"
"$cc" -O1 -g "$scratch/obj/clean.o" -o "$scratch/bin/clean"
"$cc" -O1 -g "$scratch/obj/clean.o" "$scratch/obj/extra.o" -o "$scratch/bin/extra"
"$cc" -O1 -g "$scratch/obj/clean.o" "$scratch/obj/evil.o" -o "$scratch/bin/evil"
"$cc" -O1 -g "$scratch/obj/clean.o" "$scratch/obj/leaky.o" -o "$scratch/bin/leaky"
set +e

printf ' %s/src/../../oracle/m68k/m68kcpu.c\n' "$scratch" >> "$scratch/obj/leaky.d"
printf '%s\n' "$scratch/obj/broken.o: $scratch/src/broken.c" > "$scratch/obj/broken.d"
printf 'this is not an object file\n' > "$scratch/obj/broken.o"

check() {
  "$checker" \
    --object-root "$scratch/obj/=$scratch/src/" \
    --source-tree "$scratch/src" \
    --allow-symbol _start --allow-symbol _init --allow-symbol _fini \
    --allow-symbol data_start --allow-symbol register_tm_clones \
    --allow-symbol deregister_tm_clones --allow-symbol frame_dummy \
    --allow-symbol __do_global_dtors_aux \
    "$@"
}

scenarios_failed=0

expect() {
  local name=$1 want_status=$2 pattern=$3
  shift 3
  local out status last

  out=$(check "$@" 2>&1)
  status=$?
  last=$(printf '%s\n' "$out" | tail -n 1)

  if [ "$status" -ne "$want_status" ]; then
    printf 'NOT OK %s: exit status %d, want %d\n' "$name" "$status" "$want_status"
    printf '%s\n' "$out"
    scenarios_failed=$((scenarios_failed + 1))
    return
  fi
  if ! printf '%s\n' "$out" | grep -q -- "$pattern"; then
    printf 'NOT OK %s: no line matching "%s"\n' "$name" "$pattern"
    printf '%s\n' "$out"
    scenarios_failed=$((scenarios_failed + 1))
    return
  fi
  case "$want_status" in
    0) case "$last" in
         "PASS: check-game-objects "*) ;;
         *) printf 'NOT OK %s: last line was "%s"\n' "$name" "$last"
            scenarios_failed=$((scenarios_failed + 1)); return ;;
       esac ;;
    *) case "$last" in
         "FAIL: check-game-objects "*) ;;
         *) printf 'NOT OK %s: last line was "%s"\n' "$name" "$last"
            scenarios_failed=$((scenarios_failed + 1)); return ;;
       esac ;;
  esac
  printf 'ok %s\n' "$name"
}

expect forbidden-object-dir 1 'object .*embedded\.o is under a forbidden directory' \
  --binary "$scratch/bin/clean" "$scratch/obj/clean.o" "$scratch/oracle/embedded.o"

expect unlisted-symbol 1 'defines selftest_extra, which no game object linked into it defines' \
  --binary "$scratch/bin/extra" "$scratch/obj/clean.o"

expect forbidden-symbol 1 'defines forbidden oracle symbol selftest_core_entry' \
  --oracle-object "$scratch/oracle-obj/core.o" \
  --binary "$scratch/bin/evil" "$scratch/obj/clean.o" "$scratch/obj/evil.o"

expect forbidden-fixed-symbol 1 'defines forbidden oracle symbol m68k_pulse_reset' \
  --binary "$scratch/bin/evil" "$scratch/obj/clean.o" "$scratch/obj/evil.o"

expect missing-binary 1 'missing binary' \
  --binary "$scratch/bin/nosuch" "$scratch/obj/clean.o"

expect oracle-dependency 1 'mentions oracle code' \
  --binary "$scratch/bin/leaky" "$scratch/obj/clean.o" "$scratch/obj/leaky.o"

expect symbol-tool-failure 1 'failed for object' \
  --binary "$scratch/bin/clean" "$scratch/obj/clean.o" "$scratch/obj/broken.o"

expect clean 0 '^PASS: check-game-objects binaries=1 objects=1 symbols=[0-9]*$' \
  --binary "$scratch/bin/clean" "$scratch/obj/clean.o"

if [ "$scenarios_failed" -ne 0 ]; then
  printf 'FAIL: check-game-objects-selftest %d scenarios not ok, scratch kept in %s\n' \
    "$scenarios_failed" "$scratch"
  exit 1
fi
keep_scratch=0
printf 'PASS: check-game-objects-selftest\n'
