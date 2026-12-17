#!/usr/bin/env bash
# Controls for the runner itself (tools/test_suite.py, tools/stamp_inputs.py,
# tools/test_times.py): each builds fake checks in a scratch tree under
# build/work and runs the real runner on them.
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
work=$root/build/work/controls_suite
controls=0
control=0

mkdir -p "$work"
export RISTAR_SLOT_POOL=$work/pool
unset RISTAR_POOL_INHERITED FULL SERIAL ONLY SEED VERIFY_SEED VERIFY_SEED_FILE VERIFY_SEED_INDEX \
  MOVIE MOVIES REFRESH SAMPLE_SEED RISTAR_CHECK_GEN RISTAR_JOBS

fail() { echo "FAIL: check-test-suite-controls control=$control $*"; exit 1; }
ok() { controls=$((controls + 1)); echo "control $controls $1: ok"; }

suite() {
  local dir=$1
  shift
  python3 "$root/tools/test_suite.py" "$@" --root "$dir" --table "$dir/checks.txt" \
    --inputs "$dir/inputs.txt" --times-dir "$dir/times" --baseline "$dir/none.txt" --budget 0
}

mk_fake() {
  local dir=$1 name=$2 pass=$3
  rm -rf "$dir"
  mkdir -p "$dir"
  printf '%s:\n\t@echo run >> runs.txt; echo "%s"\n' "$name" "$pass" >"$dir/Makefile"
}

# --- STEP 1: MF1a narrowed runs write no stamp and full runs never honour one

control=1
mk_fake "$work/c1" check-a "PASS: check-a"
printf 'check-a 1 10 demo plain\n' >"$work/c1/checks.txt"
printf 'check-a a.txt\n' >"$work/c1/inputs.txt"
printf 'ok\n' >"$work/c1/a.txt"
ONLY=check-a suite "$work/c1" demo >"$work/c1/narrowed.out" ||
  fail "expected narrowed run to pass, got $(tail -n 1 "$work/c1/narrowed.out")"
suite "$work/c1" demo >"$work/c1/full.out" ||
  fail "expected full run to pass, got $(tail -n 1 "$work/c1/full.out")"
if grep -q 'inputs unchanged since its last PASS' "$work/c1/full.out"; then
  fail "expected full run after narrowed run to run the check, got '$(grep 'inputs unchanged' "$work/c1/full.out" | head -n 1)'"
fi
runs=$(wc -l <"$work/c1/runs.txt")
[ "$runs" = 2 ] || fail "expected the check to run twice (narrowed then full), got runs=$runs"
ok "narrowed then full runs the check"

control=2
mk_fake "$work/c2" check-a "PASS: check-a"
printf 'check-a 1 10 demo plain\n' >"$work/c2/checks.txt"
printf 'check-a a.txt\n' >"$work/c2/inputs.txt"
printf 'ok\n' >"$work/c2/a.txt"
suite "$work/c2" demo >"$work/c2/first.out" || fail "expected first full run to pass, got $(tail -n 1 "$work/c2/first.out")"
suite "$work/c2" demo >"$work/c2/second.out" || fail "expected second full run to pass, got $(tail -n 1 "$work/c2/second.out")"
grep -q 'check-a: inputs unchanged since its last PASS' "$work/c2/second.out" ||
  fail "expected the second full run to be served from the stamp, got $(cat "$work/c2/second.out")"
runs=$(wc -l <"$work/c2/runs.txt")
[ "$runs" = 1 ] || fail "expected the stamped check to run once, got runs=$runs"
ok "full then full unchanged is served from the stamp"

control=3
mk_fake "$work/c3" check-a "PASS: check-a"
printf 'check-a 1 10 demo plain\n' >"$work/c3/checks.txt"
printf 'check-a a.txt\n' >"$work/c3/inputs.txt"
printf 'ok\n' >"$work/c3/a.txt"
suite "$work/c3" demo >"$work/c3/full.out" || fail "expected full run to pass, got $(tail -n 1 "$work/c3/full.out")"
stamp_before=$(sha256sum "$work/c3/build/test-stamps/check-a")
ONLY=check-a suite "$work/c3" demo >"$work/c3/narrow1.out" ||
  fail "expected first narrowed run to pass, got $(tail -n 1 "$work/c3/narrow1.out")"
if grep -q 'inputs unchanged since its last PASS' "$work/c3/narrow1.out"; then
  fail "expected narrowed run after full run to run the check, got '$(grep 'inputs unchanged' "$work/c3/narrow1.out" | head -n 1)'"
fi
ONLY=check-a suite "$work/c3" demo >"$work/c3/narrow2.out" ||
  fail "expected second narrowed run to pass, got $(tail -n 1 "$work/c3/narrow2.out")"
if grep -q 'inputs unchanged since its last PASS' "$work/c3/narrow2.out"; then
  fail "expected second narrowed run with the same variable set to run the check, got '$(grep 'inputs unchanged' "$work/c3/narrow2.out" | head -n 1)'"
fi
runs=$(wc -l <"$work/c3/runs.txt")
[ "$runs" = 3 ] || fail "expected full and two narrowed runs to run the check 3 times, got runs=$runs"
[ -f "$work/c3/build/test-stamps/check-a" ] || fail "expected narrowed run to delete nothing, got no stamp left"
stamp_after=$(sha256sum "$work/c3/build/test-stamps/check-a")
[ "$stamp_before" = "$stamp_after" ] || fail "expected narrowed run to leave the full stamp unchanged, got '$stamp_before' -> '$stamp_after'"
ok "full then the same narrowed variable set runs"

# --- STEP 2: MF1b a check marked random is never stamped

control=4
mk_fake "$work/c4" check-rand "PASS: check-rand"
printf 'check-rand 1 10 demo plain random\n' >"$work/c4/checks.txt"
printf 'check-rand a.txt\n' >"$work/c4/inputs.txt"
printf 'ok\n' >"$work/c4/a.txt"
suite "$work/c4" demo >"$work/c4/first.out" ||
  fail "expected first random-check run to pass, got $(tail -n 1 "$work/c4/first.out")"
suite "$work/c4" demo >"$work/c4/second.out" ||
  fail "expected second random-check run to pass, got $(tail -n 1 "$work/c4/second.out")"
if grep -q 'inputs unchanged since its last PASS' "$work/c4/second.out"; then
  fail "expected random check to run every time, got '$(grep 'inputs unchanged' "$work/c4/second.out" | head -n 1)'"
fi
runs=$(wc -l <"$work/c4/runs.txt")
[ "$runs" = 2 ] || fail "expected random check to run twice, got runs=$runs"
[ -e "$work/c4/build/test-stamps/check-rand" ] &&
  fail "expected random check to write no stamp, got $(cat "$work/c4/build/test-stamps/check-rand")"
if grep -q '^check-verify-leaf ' "$root/tests/infra/check_inputs.txt"; then
  fail "expected check-verify-leaf not in check_inputs.txt, got '$(grep '^check-verify-leaf ' "$root/tests/infra/check_inputs.txt")'"
fi
ok "random check runs every time and writes no stamp; check-verify-leaf not stamped"

# --- STEP 3: a PASS that checked nothing is a FAIL

control=5
mk_fake "$work/c5" check-x "PASS: x accepted=0 mutants_rejected=0/0"
printf 'check-x 1 10 demo plain nonzero=accepted,mutants_rejected\n' >"$work/c5/checks.txt"
printf '# none\n' >"$work/c5/inputs.txt"
if suite "$work/c5" demo >"$work/c5/out" 2>&1; then
  fail "expected suite to fail on zero counts, got '$(tail -n 1 "$work/c5/out")'"
fi
grep -qF 'FAIL: check-x passed but checked nothing: accepted=0' "$work/c5/out" ||
  fail "expected 'FAIL: check-x passed but checked nothing: accepted=0', got '$(tail -n 1 "$work/c5/out")'"
ok "zero declared counts fail the suite"

control=6
mk_fake "$work/c6" check-x "PASS: x accepted=3 mutants_rejected=5/5"
printf 'check-x 1 10 demo plain nonzero=accepted,mutants_rejected\n' >"$work/c6/checks.txt"
printf '# none\n' >"$work/c6/inputs.txt"
suite "$work/c6" demo >"$work/c6/out" 2>&1 ||
  fail "expected suite to pass with non-zero counts, got '$(tail -n 1 "$work/c6/out")'"
grep -q 'passed but checked nothing' "$work/c6/out" &&
  fail "expected non-zero counts to pass, got '$(grep 'passed but checked nothing' "$work/c6/out")'"
ok "non-zero declared counts pass the suite"

control=7
mk_fake "$work/c7" check-x "PASS: x accepted=3"
printf 'check-x 1 10 demo plain nonzero=accepted,mutants_rejected\n' >"$work/c7/checks.txt"
printf '# none\n' >"$work/c7/inputs.txt"
if suite "$work/c7" demo >"$work/c7/out" 2>&1; then
  fail "expected suite to fail on a missing declared field, got '$(tail -n 1 "$work/c7/out")'"
fi
grep -qF 'FAIL: check-x passed but checked nothing: mutants_rejected=missing' "$work/c7/out" ||
  fail "expected 'FAIL: check-x passed but checked nothing: mutants_rejected=missing', got '$(tail -n 1 "$work/c7/out")'"
ok "a missing declared count field fails the suite"

# --- STEP 4: FULL accepts 1/yes/true, empty/0 uses stamps, anything else fails

control=8
mk_fake "$work/c8" check-a "PASS: check-a"
printf 'check-a 1 10 demo plain\n' >"$work/c8/checks.txt"
printf 'check-a a.txt\n' >"$work/c8/inputs.txt"
printf 'ok\n' >"$work/c8/a.txt"
suite "$work/c8" demo >"$work/c8/first.out" || fail "expected first run to pass, got $(tail -n 1 "$work/c8/first.out")"
expected_runs=1
for value in 1 yes true; do
  FULL=$value suite "$work/c8" demo >"$work/c8/full-$value.out" ||
    fail "expected FULL=$value run to pass, got $(tail -n 1 "$work/c8/full-$value.out")"
  if grep -q 'inputs unchanged since its last PASS' "$work/c8/full-$value.out"; then
    fail "expected FULL=$value to run the check, got '$(grep 'inputs unchanged' "$work/c8/full-$value.out" | head -n 1)'"
  fi
  expected_runs=$((expected_runs + 1))
  runs=$(wc -l <"$work/c8/runs.txt")
  [ "$runs" = "$expected_runs" ] || fail "expected FULL=$value to run the check, got runs=$runs want $expected_runs"
done
ok "FULL=1, FULL=yes and FULL=true run every check"

control=9
mk_fake "$work/c9" check-a "PASS: check-a"
printf 'check-a 1 10 demo plain\n' >"$work/c9/checks.txt"
printf 'check-a a.txt\n' >"$work/c9/inputs.txt"
printf 'ok\n' >"$work/c9/a.txt"
suite "$work/c9" demo >"$work/c9/first.out" || fail "expected first run to pass, got $(tail -n 1 "$work/c9/first.out")"
for value in "" 0; do
  FULL=$value suite "$work/c9" demo >"$work/c9/stamp-$value.out" ||
    fail "expected FULL=$value run to pass, got $(tail -n 1 "$work/c9/stamp-$value.out")"
  grep -q 'inputs unchanged since its last PASS' "$work/c9/stamp-$value.out" ||
    fail "expected FULL=$value to use the stamp, got $(tail -n 1 "$work/c9/stamp-$value.out")"
done
runs=$(wc -l <"$work/c9/runs.txt")
[ "$runs" = 1 ] || fail "expected FULL empty and 0 to use the stamp, got runs=$runs"
ok "FULL empty and FULL=0 use stamps"

control=10
mk_fake "$work/c10" check-a "PASS: check-a"
printf 'check-a 1 10 demo plain\n' >"$work/c10/checks.txt"
printf 'check-a a.txt\n' >"$work/c10/inputs.txt"
printf 'ok\n' >"$work/c10/a.txt"
if FULL=maybe suite "$work/c10" demo >"$work/c10/out" 2>&1; then
  fail "expected FULL=maybe to stop, got '$(tail -n 1 "$work/c10/out")'"
fi
grep -qF 'FAIL: FULL has the unknown value maybe' "$work/c10/out" ||
  fail "expected 'FAIL: FULL has the unknown value maybe', got '$(tail -n 1 "$work/c10/out")'"
[ ! -e "$work/c10/runs.txt" ] || fail "expected FULL=maybe to stop before running checks, got runs=$(wc -l <"$work/c10/runs.txt")"
ok "FULL with an unknown value stops"

# --- STEP 5: the pictures suite holds only the core-selection check and replays no frame; the whole corpus is ./dev suites-record WHOLE_CORPUS=1 or ./dev check-ref-pictures-corpus

control=11
real_table=$root/tests/infra/checks.txt
suites_of() { awk -v n="$1" '!/^#/ && $1 == n { print $4; exit }' "$real_table"; }
corpus_suites=$(suites_of check-ref-pictures-corpus)
core_suites=$(suites_of check-core-selection)
sampled_suites=$(suites_of check-ref-pictures-smoke-sample)
case ",$corpus_suites," in *",pictures,"*)
  fail "expected check-ref-pictures-corpus out of pictures (soak only), got suites='$corpus_suites'"; esac
case ",$corpus_suites," in *",soak,"*) ;; *)
  fail "expected check-ref-pictures-corpus in soak, got suites='$corpus_suites'"; esac
case ",$core_suites," in *",pictures,"*) ;; *)
  fail "expected check-core-selection in pictures, got suites='$core_suites'"; esac
case ",$core_suites," in *",exact,"*)
  fail "expected check-core-selection not in exact, got suites='$core_suites'"; esac
case ",$sampled_suites," in *",exact,"*) ;; *)
  fail "expected check-ref-pictures-smoke-sample in exact, got suites='$sampled_suites'"; esac
rm -rf "$work/c11"
mkdir -p "$work/c11"
printf 'check-pic:\n\t@echo run >> pic-runs.txt; echo "PASS: check-pic pic=2"\ncheck-ex:\n\t@echo run >> ex-runs.txt; echo "PASS: check-ex ex=2"\ncheck-fast:\n\t@echo run >> fast-runs.txt; echo "PASS: check-fast fast=2"\n' >"$work/c11/Makefile"
printf 'check-pic 1 10 pictures plain nonzero=pic\ncheck-ex 1 10 exact plain nonzero=ex\ncheck-fast 1 10 fast plain nonzero=fast\n' >"$work/c11/checks.txt"
printf '# none\n' >"$work/c11/inputs.txt"
python3 "$root/tools/test_suite.py" pictures --root "$work/c11" --table "$work/c11/checks.txt" \
  --inputs "$work/c11/inputs.txt" --times-dir "$work/c11/times" \
  --baseline "$work/c11/none.txt" >"$work/c11/pictures.out" 2>&1 ||
  fail "expected pictures suite to pass, got $(tail -n 1 "$work/c11/pictures.out")"
grep -q '^PASS: pictures' "$work/c11/pictures.out" ||
  fail "expected PASS: pictures, got '$(tail -n 1 "$work/c11/pictures.out")'"
grep -q 'budget=300 s' "$work/c11/pictures.out" ||
  fail "expected the 300-second budget line, got '$(grep 'total:' "$work/c11/pictures.out" | head -n 1)'"
[ -e "$work/c11/pic-runs.txt" ] || fail "expected pictures suite to run check-pic, got no run"
[ ! -e "$work/c11/ex-runs.txt" ] || fail "expected pictures suite not to run check-ex, got $(wc -l <"$work/c11/ex-runs.txt") run(s)"
rm -f "$work/c11"/*-runs.txt
suite "$work/c11" test >"$work/c11/test.out" 2>&1 ||
  fail "expected test suite over scratch table to pass, got $(tail -n 1 "$work/c11/test.out")"
[ -e "$work/c11/fast-runs.txt" ] || fail "expected test suite to run check-fast, got no run"
[ ! -e "$work/c11/pic-runs.txt" ] || fail "expected test suite not to run pictures check, got $(wc -l <"$work/c11/pic-runs.txt") run(s)"
ok "pictures suite runs core selection only with the 300 s budget; test leaves it out; soak keeps the whole corpus"

# --- STEP 6: the last line says ran, unchanged, sampled and not_run

control=12
rm -rf "$work/c12"
mkdir -p "$work/c12"
printf 'check-stamped:\n\t@echo run >> stamped-runs.txt; echo "PASS: check-stamped ok=1"\ncheck-run:\n\t@echo run >> run-runs.txt; echo "PASS: check-run ok=1"\ncheck-sampled:\n\t@echo run >> sampled-runs.txt; echo "PASS: check-sampled seed=424242 ok=1"\n' >"$work/c12/Makefile"
printf 'check-stamped 1 10 demo plain\ncheck-run 1 10 demo plain\ncheck-sampled 1 10 demo plain\n' >"$work/c12/checks.txt"
printf 'check-stamped a.txt\n' >"$work/c12/inputs.txt"
printf 'ok\n' >"$work/c12/a.txt"
suite "$work/c12" demo >"$work/c12/first.out" || fail "expected first run to pass, got $(tail -n 1 "$work/c12/first.out")"
suite "$work/c12" demo >"$work/c12/second.out" || fail "expected second run to pass, got $(tail -n 1 "$work/c12/second.out")"
expected="PASS: demo checks=3 ran=2 unchanged=1 sampled=1 (check-sampled seed=424242) not_run=none"
actual=$(tail -n 1 "$work/c12/second.out")
[ "$actual" = "$expected" ] || fail "expected '$expected', got '$actual'"
ok "last line gives exact counts, sampled seed and not_run=none"

control=13
rm -rf "$work/c13"
mkdir -p "$work/c13"
printf 'check-fast:\n\t@echo run >> fast-runs.txt; echo "PASS: check-fast ok=1"\ncheck-web:\n\t@echo run >> web-runs.txt; echo "PASS: check-web ok=1"\ncheck-pics:\n\t@echo run >> pics-runs.txt; echo "PASS: check-pics ok=1"\n' >"$work/c13/Makefile"
printf 'check-fast 1 10 fast plain\ncheck-web 1 10 web plain\ncheck-pics 1 10 pictures plain\n' >"$work/c13/checks.txt"
printf '# none\n' >"$work/c13/inputs.txt"
suite "$work/c13" test >"$work/c13/out" 2>&1 ||
  fail "expected test suite to pass, got $(tail -n 1 "$work/c13/out")"
line=$(tail -n 1 "$work/c13/out")
case "$line" in
  *"test-pictures (core-selection check only, replays no frame; the core parts and the sample are in the exact and exact-smoke-* suites; the whole corpus is ./dev suites-record WHOLE_CORPUS=1 or ./dev check-ref-pictures-corpus)"*) ;;
  *) fail "expected not_run to name test-pictures with the true text, got '$line'" ;;
esac
case "$line" in
  *"test-web (analyze rewrites build/gen/used_ops.txt; run ./dev test-web)"*) ;;
  *) fail "expected not_run to name test-web with the reason, got '$line'" ;;
esac
case "$line" in
  *"soak (optional long checks; run ./dev soak)"*) ;;
  *) fail "expected not_run to name soak, got '$line'" ;;
esac
[ ! -e "$work/c13/web-runs.txt" ] || fail "expected test not to run check-web, got run"
[ ! -e "$work/c13/pics-runs.txt" ] || fail "expected test not to run pictures check, got run"
ok "test's last line names every suite it leaves out"

control=14
rm -rf "$work/c14"
mkdir -p "$work/c14"
printf 'check-bad:\n\t@echo "FAIL: check-bad"; exit 1\n' >"$work/c14/Makefile"
printf 'check-bad 1 10 fast plain\n' >"$work/c14/checks.txt"
printf '# none\n' >"$work/c14/inputs.txt"
if suite "$work/c14" test >"$work/c14/out" 2>&1; then
  fail "expected failing check to fail the suite, got '$(tail -n 1 "$work/c14/out")'"
fi
line=$(tail -n 1 "$work/c14/out")
case "$line" in
  "FAIL: test check-bad checks=1 ran=1 unchanged=0 sampled=0 not_run="*) ;;
  *) fail "expected FAIL line with counts and not_run, got '$line'" ;;
esac
ok "FAIL line keeps its form plus the counts"

# --- STEP 7: every stamped input list covers flake.nix and flake.lock

control=15
rm -rf "$work/c15"
mkdir -p "$work/c15/build/tests"
for item in mk tools db rom src; do ln -s "$root/$item" "$work/c15/$item"; done
mkdir -p "$work/c15/tests"
ln -s "$root/tests/hand" "$work/c15/tests/hand"
if [ -d "$root/build/tests/hand" ]; then
  ln -s "$root/build/tests/hand" "$work/c15/build/tests/hand"
else
  mkdir -p "$work/c15/build/tests/hand"
fi
cp "$root/flake.nix" "$work/c15/flake.nix"
cp "$root/flake.lock" "$work/c15/flake.lock"
printf 'check-fake:\n\t@echo run >> runs.txt; echo "PASS: check-fake ok=1"\n' >"$work/c15/Makefile"
printf 'check-fake 1 10 demo plain\n' >"$work/c15/checks.txt"
awk '$1 == "check-hand-helpers" { $1 = "check-fake"; print }' "$root/tests/infra/check_inputs.txt" \
  >"$work/c15/inputs.txt"
suite "$work/c15" demo >"$work/c15/first.out" ||
  fail "expected first flake control run to pass, got $(tail -n 1 "$work/c15/first.out")"
suite "$work/c15" demo >"$work/c15/second.out" ||
  fail "expected second flake control run to pass, got $(tail -n 1 "$work/c15/second.out")"
grep -q 'inputs unchanged since its last PASS' "$work/c15/second.out" ||
  fail "expected unchanged scratch tree to be served from stamp, got $(tail -n 1 "$work/c15/second.out")"
printf '\n# changed\n' >>"$work/c15/flake.nix"
suite "$work/c15" demo >"$work/c15/third.out" ||
  fail "expected run after flake change to pass, got $(tail -n 1 "$work/c15/third.out")"
if grep -q 'inputs unchanged since its last PASS' "$work/c15/third.out"; then
  fail "expected changed flake.nix to invalidate the stamp, got '$(grep 'inputs unchanged' "$work/c15/third.out" | head -n 1)'"
fi
runs=$(wc -l <"$work/c15/runs.txt")
[ "$runs" = 2 ] || fail "expected changed flake.nix to invalidate the stamp and run, got runs=$runs"
missing=$(awk '!/^#/ && NF && ($0 !~ /(^|[[:space:]])flake\.nix([[:space:]]|$)/ || $0 !~ /(^|[[:space:]])flake\.lock([[:space:]]|$)/) { print $1 }' \
  "$root/tests/infra/check_inputs.txt" | tr '\n' ' ')
[ -z "$missing" ] || fail "expected every check_inputs.txt line to list flake.nix and flake.lock, missing on: $missing"
ok "changing flake.nix invalidates a stamp; every check_inputs.txt line lists flake.nix and flake.lock"

# --- STEP 8: the time table prints load_start and load_end, no load correction

control=16
mk_fake "$work/c16" check-a "PASS: check-a ok=1"
printf 'check-a 1 10 demo plain\n' >"$work/c16/checks.txt"
printf '# none\n' >"$work/c16/inputs.txt"
suite "$work/c16" demo >"$work/c16/out" ||
  fail "expected budget line control run to pass, got $(tail -n 1 "$work/c16/out")"
total=$(grep "demo total:" "$work/c16/out" | head -n 1)
case "$total" in
  *"load_start="*) ;;
  *) fail "expected the budget line to contain load_start=, got '$total'" ;;
esac
case "$total" in
  *"load_end="*) ;;
  *) fail "expected the budget line to contain load_end=, got '$total'" ;;
esac
ok "the budget line prints load_start= and load_end="

# --- STEP 9: soak writes build/test-times/soak.txt when it ends

control=17
rm -rf "$work/c17"
mkdir -p "$work/c17"
printf 'check-a:\n\t@echo "PASS: check-a ok=1"\ncheck-b:\n\t@echo "PASS: check-b ok=1"\n' >"$work/c17/Makefile"
printf 'check-a 1 10 soak plain\ncheck-b 1 10 soak plain\n' >"$work/c17/checks.txt"
printf '# none\n' >"$work/c17/inputs.txt"
suite "$work/c17" soak >"$work/c17/pass.out" 2>&1 ||
  fail "expected soak control to pass, got $(tail -n 1 "$work/c17/pass.out")"
last=$(tail -n 1 "$work/c17/pass.out")
case "$last" in
  "PASS: soak checks=2 "*) ;;
  *) fail "expected PASS: soak checks=2 ..., got '$last'" ;;
esac
soak_file=$work/c17/times/soak.txt
[ -f "$soak_file" ] || fail "expected soak.txt at build/test-times/soak.txt, got missing"
lines=$(wc -l <"$soak_file")
[ "$lines" = 3 ] || fail "expected soak.txt to have 3 lines, got $lines: $(cat "$soak_file")"
first=$(sed -n '1p' "$soak_file")
[[ "$first" =~ ^commit=[0-9a-f]{40}\ dirty=(yes|no)$ ]] ||
  fail "expected commit=<sha> dirty=<yes|no>, got '$first'"
second=$(sed -n '2p' "$soak_file")
[[ "$second" =~ ^date=[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$ ]] ||
  fail "expected date=<UTC ISO time>, got '$second'"
third=$(sed -n '3p' "$soak_file")
[ "$third" = "$last" ] || fail "expected soak.txt last line '$last', got '$third'"
rm -rf "$work/c17b"
mkdir -p "$work/c17b"
printf 'check-bad:\n\t@echo "FAIL: check-bad"; exit 1\n' >"$work/c17b/Makefile"
printf 'check-bad 1 10 soak plain\n' >"$work/c17b/checks.txt"
printf '# none\n' >"$work/c17b/inputs.txt"
if suite "$work/c17b" soak >"$work/c17b/fail.out" 2>&1; then
  fail "expected failing soak control to fail, got $(tail -n 1 "$work/c17b/fail.out")"
fi
fail_last=$(tail -n 1 "$work/c17b/fail.out")
[ -f "$work/c17b/times/soak.txt" ] ||
  fail "expected failing soak to write soak.txt, got missing"
[ "$(sed -n '3p' "$work/c17b/times/soak.txt")" = "$fail_last" ] ||
  fail "expected failing soak.txt last line '$fail_last', got '$(sed -n '3p' "$work/c17b/times/soak.txt")'"
ok "soak writes commit, dirty, date and its final line to soak.txt on PASS and FAIL"


# --- STEP 10: suites-record one suite after another, budget and whole corpus

control=18
rm -rf "$work/c18"
mkdir -p "$work/c18"
printf 'check-ok:\n\t@echo "PASS: check-ok ok=1"\ncheck-bad:\n\t@echo "FAIL: check-bad"; exit 1\n' >"$work/c18/Makefile"
printf 'check-ok 1 10 pass-suite plain\ncheck-bad 1 10 fail-suite plain\n' >"$work/c18/checks.txt"
printf '# none\n' >"$work/c18/inputs.txt"
if python3 "$root/tools/test_suite.py" suites-record --root "$work/c18" --table "$work/c18/checks.txt" \
    --inputs "$work/c18/inputs.txt" --times-dir "$work/c18/times" --baseline "$work/c18/none.txt" \
    >"$work/c18/fail.out" 2>&1; then
  fail "expected suites-record to fail on a failing check, got '$(tail -n 1 "$work/c18/fail.out")'"
fi
last=$(tail -n 1 "$work/c18/fail.out")
case "$last" in
  "FAIL: suites-record suites=2 checks=2 distinct=2 executed=2 listed=2 budget=300 over_300=none failed=fail-suite unchanged=0 whole_corpus=not_run hand_corpus=not_run total_s="*) ;;
  *) fail "expected FAIL: suites-record naming fail-suite, got '$last'" ;;
esac
grep -q '^suites-record: table written to ' "$work/c18/fail.out" || fail "suites-record did not print its table path"
[ -f "$work/c18/build/test-times/suites-record.txt" ] || fail "suites-record did not write build/test-times/suites-record.txt"
grep -q '^pass-suite 1 ' "$work/c18/build/test-times/suites-record.txt" || fail "suites-record table has no pass-suite row"
grep -q '^fail-suite 1 ' "$work/c18/build/test-times/suites-record.txt" || fail "suites-record table has no fail-suite row"
ok "suites-record runs suites one after another, writes the table under build/ and names a failing suite with exit 1"

control=19
rm -rf "$work/c19" "$work/c19b"
mkdir -p "$work/c19" "$work/c19b"
printf 'check-slow:\n\t@sleep 0.2; echo "PASS: check-slow ok=1"\n' >"$work/c19/Makefile"
printf 'check-slow 1 10 slow-suite plain\n' >"$work/c19/checks.txt"
printf '# none\n' >"$work/c19/inputs.txt"
if python3 "$root/tools/test_suite.py" suites-record --root "$work/c19" --table "$work/c19/checks.txt" \
    --inputs "$work/c19/inputs.txt" --times-dir "$work/c19/times" --baseline "$work/c19/none.txt" \
    --budget 0.001 >"$work/c19/out" 2>&1; then
  fail "expected an explicit budget other than 300 to fail the record"
fi
last=$(tail -n 1 "$work/c19/out")
case "$last" in
  "FAIL: suites-record suites=1 checks=1 distinct=1 executed=1 listed=1 budget=300 over_300=none failed=budget unchanged=0 whole_corpus=not_run hand_corpus=not_run total_s="*) ;;
  *) fail "expected a fixed budget=300 FAIL naming failed=budget, got '$last'" ;;
esac
grep -q 'budget 0.001 asked; the record judges against 300 fixed' "$work/c19/out" ||
  fail "expected the fixed-budget diagnostic, got $(head -n 2 "$work/c19/out")"
cat >"$work/c19b/oldstart.py" <<'PY'
import pathlib, time
p = pathlib.Path("times/slow-suite.start")
p.parent.mkdir(parents=True, exist_ok=True)
p.write_text("%.3f 0 0.00\n" % (time.time() - 301))
PY
printf 'check-slow:\n\t@python3 oldstart.py; echo "PASS: check-slow ok=1"\n' >"$work/c19b/Makefile"
printf 'check-slow 1 10 slow-suite plain\n' >"$work/c19b/checks.txt"
printf '# none\n' >"$work/c19b/inputs.txt"
if python3 "$root/tools/test_suite.py" suites-record --root "$work/c19b" --table "$work/c19b/checks.txt" \
    --inputs "$work/c19b/inputs.txt" --times-dir "$work/c19b/times" --baseline "$work/c19b/none.txt" \
    >"$work/c19b/out" 2>&1; then
  fail "expected a suite over 300 s to fail the record"
fi
last=$(tail -n 1 "$work/c19b/out")
case "$last" in
  "FAIL: suites-record suites=1 checks=1 distinct=1 executed=1 listed=1 budget=300 over_300=slow-suite failed=none unchanged=0 whole_corpus=not_run hand_corpus=not_run total_s="*) ;;
  *) fail "expected over_300=slow-suite under fixed budget=300, got '$last'" ;;
esac
ok "suites-record refuses a budget other than 300 and names a suite over 300 s in over_300"

control=20
rm -rf "$work/c20"
mkdir -p "$work/c20"
printf 'check-ok:\n\t@echo "PASS: check-ok ok=1"\ncheck-ref-pictures-corpus:\n\t@echo "FAIL: check-ref-pictures-corpus stand-in"; exit 1\n' >"$work/c20/Makefile"
printf 'check-ok 1 10 pass-suite plain\n' >"$work/c20/checks.txt"
printf '# none\n' >"$work/c20/inputs.txt"
python3 "$root/tools/test_suite.py" suites-record --root "$work/c20" --table "$work/c20/checks.txt" \
  --inputs "$work/c20/inputs.txt" --times-dir "$work/c20/times" --baseline "$work/c20/none.txt" \
  >"$work/c20/without.out" 2>&1 || fail "suites-record without WHOLE_CORPUS failed: $(tail -n 1 "$work/c20/without.out")"
last=$(tail -n 1 "$work/c20/without.out")
case "$last" in
  "PASS: suites-record suites=1 checks=1 distinct=1 executed=1 listed=1 budget=300 over_300=none unchanged=0 whole_corpus=not_run hand_corpus=not_run total_s="*) ;;
  *) fail "expected whole_corpus=not_run, got '$last'" ;;
esac
if python3 "$root/tools/test_suite.py" suites-record --whole-corpus --root "$work/c20" --table "$work/c20/checks.txt" \
    --inputs "$work/c20/inputs.txt" --times-dir "$work/c20/times" --baseline "$work/c20/none.txt" \
    >"$work/c20/whole.out" 2>&1; then
  fail "expected failing whole-corpus stand-in to fail suites-record"
fi
last=$(tail -n 1 "$work/c20/whole.out")
case "$last" in
  "FAIL: suites-record suites=1 checks=1 distinct=1 executed=1 listed=1 budget=300 over_300=none failed=none unchanged=0 whole_corpus=FAIL hand_corpus=not_run total_s="*) ;;
  *) fail "expected whole_corpus=FAIL on a failing stand-in, got '$last'" ;;
esac
ok "suites-record says whole_corpus=not_run without the argument and FAIL whole_corpus=FAIL with a failing stand-in"

run_helper_control() {
  local label=$1
  shift
  local out
  if ! out=$("$@" 2>&1); then
    fail "$label: $(printf '%s\n' "$out" | tail -n 8 | tr '\n' ' ')"
  fi
  ok "$label ($(printf '%s\n' "$out" | tail -n 1))"
}

control=21
run_helper_control "smoke inputs cover src movies oracle tests/ref_pictures and random is never stamped" \
  python3 "$root/tests/infra/check_control_inputs.py" --root "$root"

control=22
run_helper_control "the four whole-corpus texts say suites-record WHOLE_CORPUS=1, core-selection, replays no frame" \
  python3 "$root/tests/infra/check_control_texts.py" --root "$root"

control=23
run_helper_control "the gate rule, stamp rule heading and record shape are the same in AGENTS, the brief and the notes" \
  python3 "$root/tests/infra/check_control_gate.py" --root "$root"

control=24
run_helper_control "the seeded sample draws only windows past the nine core part files" \
  python3 "$root/tests/infra/check_control_sample.py" --root "$root"

control=25
run_helper_control "the core part files equal core_segments.txt; a dropped or duplicated segment fails naming it" \
  python3 "$root/tests/infra/check_control_core_parts.py" --root "$root"

control=26
run_helper_control "the record ignores a stamp, counts executed=listed, fails a non-300 budget, and random planted stamps still run" \
  python3 "$root/tests/infra/check_control_record.py" --root "$root"

control=27
run_helper_control "a check exiting 0 without a last PASS: line fails its suite; a PASS with another name passes" \
  python3 "$root/tests/infra/check_control_verdict.py" --root "$root"

control=28
run_helper_control "the verify-leaf wrapper fails on count mismatches and a missing log with a FAIL: last line" \
  python3 "$root/tests/infra/check_control_verify.py" --root "$root"

control=29
run_helper_control "check-ref-pictures-corpus prints the map note before its PASS line" \
  python3 "$root/tests/infra/check_control_corpus_recipe.py" --root "$root"

control=30
run_helper_control "HAND_CORPUS=1 and WHOLE_CORPUS=1 stand-ins and invalid values behave as the gate rule says" \
  python3 "$root/tests/infra/check_control_hand.py" --root "$root"

control=31
run_helper_control "the display lock reads memory again after the pool share and kills its child on SIGTERM" \
  python3 "$root/tests/infra/check_control_display_lock.py" --root "$root"

control=32
run_helper_control "./dev takes the heavy lock and the test-* memory cap for suites-record" \
  python3 "$root/tests/infra/check_control_dev.py" --root "$root"

control=33
run_helper_control "quiet-machine counts executing programs, not command-line text, and leaves no process" \
  python3 "$root/tests/infra/check_control_quiet.py" --root "$root"

control=34
rm -rf "$work/c34" "$work/c34b"
mkdir -p "$work/c34" "$work/c34b"
cat >"$work/c34/oldstart.py" <<'PY'
import pathlib, time
p = pathlib.Path("times/zz-over.start")
p.parent.mkdir(parents=True, exist_ok=True)
p.write_text("%.3f 0 0.00\n" % (time.time() - 301))
PY
printf 'check-good:\n\t@echo "PASS: check-good ok=1"\ncheck-bad:\n\t@echo "FAIL: check-bad broken"; exit 1\ncheck-slow:\n\t@python3 oldstart.py; echo "PASS: check-slow ok=1"\ncheck-ref-pictures-corpus:\n\t@echo ran >> whole-ran.txt; echo "PASS: check-ref-pictures-corpus ok=1"\n' >"$work/c34/Makefile"
printf 'check-good 1 10 aa-good plain\ncheck-bad 1 10 mm-fail plain\ncheck-slow 1 10 zz-over plain\n' >"$work/c34/checks.txt"
printf '# none\n' >"$work/c34/inputs.txt"
if python3 "$root/tools/test_suite.py" suites-record --whole-corpus 1 --root "$work/c34" \
    --table "$work/c34/checks.txt" --inputs "$work/c34/inputs.txt" \
    --times-dir "$work/c34/times" --baseline "$work/c34/none.txt" \
    >"$work/c34/out" 2>&1; then
  fail "expected the record with a failing middle suite and an over-budget last suite to fail"
fi
last=$(tail -n 1 "$work/c34/out")
case "$last" in
  "FAIL: suites-record "*) ;;
  *) fail "expected FAIL: suites-record, got '$last'" ;;
esac
for phrase in "suites=3" "over_300=zz-over" "failed=mm-fail" "whole_corpus=PASS"; do
  case "$last" in *"$phrase"*) ;; *) fail "record last line lacks '$phrase': $last" ;; esac
done
table=$work/c34/build/test-times/suites-record.txt
[ -f "$table" ] || fail "record with failures wrote no table"
for suite in aa-good mm-fail zz-over check-ref-pictures-corpus; do
  grep -q "^$suite 1 " "$table" || fail "table has no row for $suite: $(cat "$table")"
done
grep -q '^mm-fail 1 1 .*over=no FAIL failures=check-bad ' "$table" ||
  fail "table does not name check-bad as mm-fail's failure: $(grep '^mm-fail' "$table")"
grep -q '^zz-over 1 1 .*over=yes FAIL failures=budget ' "$table" ||
  fail "table does not name budget as zz-over's failure: $(grep '^zz-over' "$table")"
grep -q '^aa-good 1 .*over=no PASS ' "$table" ||
  fail "aa-good row is not PASS: $(grep '^aa-good' "$table")"
[ -f "$work/c34/whole-ran.txt" ] || fail "whole-corpus stand-in did not run after the failing suite"
cat >"$work/c34b/Makefile" <<'EOF'
build:
	@echo "FAIL: build broken"; exit 1
check-ok:
	@echo "PASS: check-ok ok=1"
EOF
printf 'build 1 10 bb-suite first\ncheck-ok 1 10 bb-suite plain\n' >"$work/c34b/checks.txt"
printf '# none\n' >"$work/c34b/inputs.txt"
if python3 "$root/tools/test_suite.py" suites-record --root "$work/c34b" \
    --table "$work/c34b/checks.txt" --inputs "$work/c34b/inputs.txt" \
    --times-dir "$work/c34b/times" --baseline "$work/c34b/none.txt" \
    >"$work/c34b/out" 2>&1; then
  fail "expected a suite whose build failed to fail the record"
fi
grep -q 'not_run:build_failed' "$work/c34b/out" ||
  fail "build failure was not printed as not_run:build_failed: $(tail -n 2 "$work/c34b/out")"
grep -q '^bb-suite 2 1 .*FAIL failures=build,not_run:build_failed ' \
    "$work/c34b/build/test-times/suites-record.txt" ||
  fail "build-failed table row lacks not_run:build_failed: $(cat "$work/c34b/build/test-times/suites-record.txt")"
ok "suites-record continues past failures, prints the whole table naming checks and causes, still runs the whole corpus, and marks a build-failed suite not_run:build_failed"

control=35
run_helper_control "landing-record forces both corpora, same stand-ins and fields, and catches ignoring them" \
  python3 "$root/tests/infra/check_control_landing_record.py" --root "$root"

control=36
run_helper_control "check-movies-long-floor prints its own PASS name and catches a missing label" \
  python3 "$root/tests/infra/check_control_floor_name.py" --root "$root"

control=37
run_helper_control "every planted case of check-play-timeline-control runs in exactly one exclusive part, the whole check in soak only" \
  python3 "$root/tests/infra/check_control_timeline_parts.py" --root "$root"

echo "PASS: check-test-suite-controls controls=$controls"
