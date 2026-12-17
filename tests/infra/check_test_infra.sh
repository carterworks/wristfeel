#!/usr/bin/env bash
# check-test-infra: negative controls for the test-speed machinery
# (docs/notes/test_speed.md section 4): the reference-capture cache, the parallel
# runner, planned prefixes, stamps, the suite budget and the machine-wide pool.
# Runs tools/ref_pictures.py and tools/test_suite.py on fake binaries
# (tests/infra/fake_capture.py), three tiny movies and a demo Makefile in a sandbox
# under build/work/test-infra with a private slot pool, so it takes seconds.
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
work=$root/build/work/test-infra
sb=$work/sb
controls=0

fail() { echo "FAIL: check-test-infra $*"; exit 1; }
ok() { controls=$((controls + 1)); echo "ok $controls $*"; }

rm -rf "$work"
mkdir -p "$sb/movies" "$sb/bin"
export RISTAR_SLOT_POOL=$work/pool
unset RISTAR_POOL_INHERITED FULL SERIAL SAMPLE_SEED \
  RISTAR_POOL_MEMORY_MB_FILE RISTAR_POOL_WAIT_SECONDS \
  RISTAR_DISPLAY_PAIR_LIMIT RISTAR_DISPLAY_DEAD_LIMIT RISTAR_DISPLAY_HOLDER_LIMIT \
  RISTAR_DISPLAY_HEAVY_SLEEP RISTAR_DEV_SRC RISTAR_POOL_SRC RISTAR_DISPLAY_WORK
cp "$root/tests/infra/fake_capture.py" "$sb/bin/fake-ref"
cp "$root/tests/infra/fake_capture.py" "$sb/bin/fake-game"
chmod +x "$sb/bin/fake-ref" "$sb/bin/fake-game"
printf 'fake rom\n' >"$sb/rom.bin"
printf '# frames: 40\n0 .\n10 R\n' >"$sb/movies/m1.txt"
printf '# frames: 30\n0 .\n5 A\n' >"$sb/movies/m2.txt"
printf '# frames: 20\n0 .\n' >"$sb/movies/m3.txt"
printf 'm1 40 40\nm2 30 30\nm3 20 20\n' >"$sb/floors.txt"

log=$work/runs.log
refs() { local n; n=$(grep -c '^fake-ref ' "$log" 2>/dev/null || true); : >"$log"; echo "${n:-0}"; }
pictures() {
  local dir=$1
  shift
  (cd "$dir" && FAKE_LOG=$log python3 "$root/tools/ref_pictures.py" --game bin/fake-game \
    --reference bin/fake-ref --rom rom.bin --floors held=floors.txt --floors sound=floors.txt \
    --work work --cache cache "$@")
}
entry_of() {
  local movie reference rom key
  movie=$(sha256sum "$sb/movies/$1.txt" | cut -d' ' -f1)
  reference=$(sha256sum "$sb/bin/fake-ref" | cut -d' ' -f1)
  rom=$(sha256sum "$sb/rom.bin" | cut -d' ' -f1)
  for key in "$sb"/cache/*/*/key.txt; do
    if grep -qx "file movie $movie" "$key" && grep -qx "file reference $reference" "$key" &&
      grep -qx "file rom $rom" "$key"; then
      dirname "$key"
      return
    fi
  done
}
flip_byte() { python3 - "$1" <<'EOF'
import sys
data = bytearray(open(sys.argv[1], "rb").read())
data[len(data) // 2] ^= 0x01
open(sys.argv[1], "wb").write(bytes(data))
EOF
}

: >"$log"
pictures "$sb" >"$work/cold.out" 2>"$work/cold.err" || fail "cold run: $(tail -3 "$work/cold.out")"
[ "$(refs)" = 3 ] || fail "cold run did not run the reference once per movie"
[[ "$(tail -n 1 "$work/cold.out")" == "PASS: check-ref-pictures"* ]] || fail "cold run did not pass"
ok "cold cache: the reference ran once per movie: $(tail -n 1 "$work/cold.out")"

pictures "$sb" >"$work/warm.out" 2>"$work/warm.err"
[ "$(refs)" = 0 ] || fail "warm run ran the reference"
cmp -s "$work/cold.out" "$work/warm.out" || fail "warm output differs from cold output"
ok "warm cache: no reference run, output byte-identical to the cold run ($(cat "$work/warm.err"))"

SERIAL=1 pictures "$sb" >"$work/serial.out" 2>/dev/null
cmp -s "$work/cold.out" "$work/serial.out" || fail "SERIAL=1 output differs from the parallel output"
REFRESH=1 SERIAL=1 pictures "$sb" >"$work/serial-refresh.out" 2>/dev/null
[ "$(refs)" = 3 ] || fail "REFRESH=1 did not run the reference on every movie"
cmp -s "$work/cold.out" "$work/serial-refresh.out" || fail "SERIAL=1 REFRESH=1 output differs"
ok "(g) SERIAL=1 and parallel give byte-identical output, warm and cold; (e-cache) REFRESH=1 runs the reference on every movie"

printf '# a changed byte\n' >>"$sb/movies/m2.txt"
pictures "$sb" >/dev/null 2>&1
[ "$(refs)" = 1 ] || fail "a changed movie byte did not miss for exactly that movie"
ok "(a) one byte of one movie changed: exactly that movie missed and was captured again"

printf '# rebuilt\n' >>"$sb/bin/fake-ref"
pictures "$sb" >/dev/null 2>&1
[ "$(refs)" = 3 ] || fail "a changed reference binary did not miss"
ok "(a) the reference binary changed: every movie missed"

printf 'another rom byte\n' >>"$sb/rom.bin"
pictures "$sb" >/dev/null 2>&1
[ "$(refs)" = 3 ] || fail "a changed ROM did not miss"
ok "(a) the ROM changed: every movie missed"

sed -i 's/^# frames: 30$/# frames: 31/' "$sb/movies/m2.txt"
sed -i 's/^m2 30 30$/m2 31 31/' "$sb/floors.txt"
pictures "$sb" >/dev/null 2>&1
[ "$(refs)" = 1 ] || fail "a changed capture configuration (frame count) did not miss"
ok "(a) the capture's configuration (frames) changed: that movie missed"

python3 - "$root/tools" <<'EOF' || fail "the key does not depend on the capture tool's own bytes"
import sys, tempfile, os
sys.path.insert(0, sys.argv[1])
from capture_cache import make_key
with tempfile.NamedTemporaryFile("w", delete=False) as tool:
    tool.write("version 1\n")
first = make_key("k", {"tool": tool.name}, [1])[0]
open(tool.name, "a").write("x")
second = make_key("k", {"tool": tool.name}, [1])[0]
os.unlink(tool.name)
assert first != second and make_key("k", {}, [1])[0] != make_key("k", {}, [2])[0]
EOF
ok "(a) the key changes with the capture tool's bytes and with the arguments"

m1=$(entry_of m1)
[ -n "$m1" ] || fail "no cache entry for m1"
flip_byte "$m1/data/hashes.txt.z"
pictures "$sb" >"$work/damaged.out" 2>"$work/damaged.err"
[ "$(refs)" = 1 ] || fail "a damaged hashes.txt was not captured again"
grep -q damaged "$work/damaged.out" "$work/damaged.err" || fail "the damaged entry was not reported"
[[ "$(tail -n 1 "$work/damaged.out")" == PASS* ]] || fail "the run after the damage did not pass"
m1=$(entry_of m1)
flip_byte "$m1/MANIFEST"
pictures "$sb" >/dev/null 2>&1
[ "$(refs)" = 1 ] || fail "a damaged MANIFEST was not detected"
m1=$(entry_of m1)
rm "$m1/data/hashes.txt.z"
pictures "$sb" >/dev/null 2>&1
[ "$(refs)" = 1 ] || fail "a missing stored file was not detected"
ok "(b) a flipped bit in a stored file, an edited MANIFEST and a missing file are each detected and captured again"

FAKE_DIFF=3,7 pictures "$sb" >"$work/game-change-warm.out" 2>/dev/null && fail "a game change passed with a warm cache"
[ "$(refs)" -ge 1 ] || fail "frames the cache lacked did not run the reference"
FAKE_DIFF=3,7 pictures "$sb" >"$work/game-change-warm2.out" 2>/dev/null && fail "a game change passed with the frames cached"
[ "$(refs)" = 0 ] || fail "the cached frames were not used"
FAKE_DIFF=3,7 REFRESH=1 pictures "$sb" >"$work/game-change-refresh.out" 2>/dev/null && fail "a game change passed with REFRESH=1"
refs >/dev/null
cmp -s "$work/game-change-warm.out" "$work/game-change-refresh.out" &&
  cmp -s "$work/game-change-warm2.out" "$work/game-change-refresh.out" ||
  fail "a game change gave different output with a warm cache and with REFRESH=1"
ok "(c) a game change that alters picture hashes fails identically with a warm cache, with its frames cached, and with REFRESH=1: $(tail -n 1 "$work/game-change-refresh.out")"

m3=$(entry_of m3)
frame=$(find "$m3/data/frames" -name '*.z' -print -quit)
[ -n "$frame" ] || fail "no stored frame for m3"
flip_byte "$frame"
FAKE_DIFF=3,7 pictures "$sb" >"$work/frame-damaged.out" 2>"$work/frame-damaged.err" || true
[ "$(refs)" = 1 ] || fail "a damaged stored frame was not captured again"
cmp -s "$work/frame-damaged.out" "$work/game-change-refresh.out" || fail "a damaged frame changed the result"
ok "(b) a damaged stored frame is detected when it is needed, captured again, and the result is unchanged"

python3 "$root/tools/capture_cache.py" verify "$sb/cache" >"$work/verify.out" || fail "verify: $(cat "$work/verify.out")"
m2=$(entry_of m2)
flip_byte "$(find "$m2/data" -name '*.z' -print -quit)"
if python3 "$root/tools/capture_cache.py" verify "$sb/cache" >"$work/verify2.out"; then fail "verify missed a damaged entry"; fi
ok "capture_cache.py verify: $(tail -n 1 "$work/verify.out"); after one flipped bit: $(tail -n 1 "$work/verify2.out")"

pictures "$sb" >/dev/null 2>&1
refs >/dev/null
cp -r "$sb" "$work/other"
rm -rf "$work/other/cache"
pictures "$sb" >"$work/h1.out" 2>/dev/null &
first=$!
pictures "$work/other" >"$work/h2.out" 2>/dev/null &
second=$!
REFRESH=1 pictures "$sb" --work work2 >"$work/h3.out" 2>/dev/null &
third=$!
wait "$first" && wait "$second" && wait "$third" || fail "concurrent runs failed"
cmp -s "$work/h1.out" "$work/h2.out" && cmp -s "$work/h1.out" "$work/h3.out" || fail "concurrent runs disagree"
python3 "$root/tools/capture_cache.py" verify "$sb/cache" >/dev/null || fail "concurrent runs damaged the shared cache"
python3 "$root/tools/capture_cache.py" verify "$work/other/cache" >/dev/null || fail "concurrent runs damaged the second checkout's cache"
ok "(h) two checkouts and a REFRESH=1 writer on the same cache at once: identical results, both caches verify"

cat >"$work/jobs.txt" <<'EOF'
# name weight cost -- command
slow 10 1 -- sleep 0.4; echo slow-done
quick 10 9 -- echo quick-done
broken 10 5 -- echo broken-output; exit 3
EOF
if python3 "$root/tools/run_jobs.py" --parallel 3 --log-dir "$work/jobs-par" "$work/jobs.txt" >"$work/jobs-par.out"; then
  fail "run_jobs passed with a failing job"
fi
if SERIAL=1 python3 "$root/tools/run_jobs.py" --parallel 3 --log-dir "$work/jobs-par" "$work/jobs.txt" >"$work/jobs-ser.out"; then
  fail "run_jobs SERIAL=1 passed with a failing job"
fi
expected="slow-done
quick-done
broken-output
run_jobs: FAILED broken exit=3 log=$work/jobs-par/broken.log"
[ "$(cat "$work/jobs-par.out")" = "$expected" ] || fail "run_jobs output: $(cat "$work/jobs-par.out")"
cmp -s "$work/jobs-par.out" "$work/jobs-ser.out" || fail "run_jobs SERIAL=1 output differs"
ok "(g) run_jobs prints in list order whatever the finishing order, names the failed job and its log, SERIAL=1 identical"

printf 'm1 held 20 20 20\n' >"$work/plan.txt"
pictures "$sb" --plan "$work/plan.txt" --config held >"$work/plan-clean.out" 2>/dev/null ||
  fail "a plan prefix with its floors failed on the unchanged game: $(tail -n 1 "$work/plan-clean.out")"
grep -q '^m1 held: frames=20 equal=20 ' "$work/plan-clean.out" || fail "the plan did not replay m1 for 20 frames: $(cat "$work/plan-clean.out")"
FAKE_DIFF=3 pictures "$sb" --plan "$work/plan.txt" --config held >"$work/plan-inside.out" 2>/dev/null &&
  fail "a game change inside a planned prefix passed"
FAKE_DIFF=30 pictures "$sb" --plan "$work/plan.txt" --config held >"$work/plan-outside.out" 2>/dev/null ||
  fail "a game change past the planned prefix failed the prefix"
ok "plan: a prefix replays only its frames against its floors; a change inside it fails ($(tail -n 1 "$work/plan-inside.out")), one past its end is not seen (what the sample and ./dev soak are for)"

suite=$work/suite
mkdir -p "$suite"
printf 'check-a:\n\t@cat a.txt; if grep -qx "ok.*" a.txt; then echo "PASS: check-a"; else echo "FAIL: check-a"; exit 1; fi\ncheck-b:\n\t@sleep 0.5; echo "PASS: check-b"\n' >"$suite/Makefile"
printf 'check-a 1 10 demo plain\ncheck-b 1 10 demo plain\n' >"$suite/checks.txt"
printf 'check-a a.txt tools/\n' >"$suite/inputs.txt"
printf 'ok\n' >"$suite/a.txt"
mkdir -p "$suite/tools"
printf 'tracked = 1\n' >"$suite/tools/tracked.py"
demo() {
  python3 "$root/tools/test_suite.py" demo --root "$suite" --table "$suite/checks.txt" --inputs "$suite/inputs.txt" \
    --times-dir "$suite/times" --baseline "$suite/none.txt" "$@"
}
demo >"$work/demo1.out" || fail "demo suite: $(tail -n 3 "$work/demo1.out")"
mkdir -p "$suite/tools/__pycache__"
printf 'cache\n' >"$suite/tools/__pycache__/x.pyc"
demo >"$work/demo2.out" || fail "demo suite, second run: $(tail -n 3 "$work/demo2.out")"
grep -q '^check-a: inputs unchanged since its last PASS' "$work/demo2.out" || fail "an unchanged check ran again or a Python cache file changed the stamp: $(cat "$work/demo2.out")"
grep -q '^check-b: inputs unchanged' "$work/demo2.out" && fail "a check without declared inputs was skipped"
printf 'tracked = 2\n' >"$suite/tools/tracked.py"
demo >"$work/demo-tools.out" || fail "demo suite after a tracked tools .py change failed"
grep -q 'inputs unchanged' "$work/demo-tools.out" && fail "a changed tracked .py under tools/ did not run its check: $(cat "$work/demo-tools.out")"
FULL=1 demo >"$work/demo3.out" || fail "FULL=1 demo suite failed"
grep -q 'inputs unchanged' "$work/demo3.out" && fail "FULL=1 skipped a stamped check"
printf 'ok2\n' >"$suite/a.txt"
demo >"$work/demo4.out" || fail "demo suite after an input change failed"
grep -q 'inputs unchanged' "$work/demo4.out" && fail "a changed input did not run its check"
printf 'bad\n' >"$suite/a.txt"
demo >"$work/demo5.out" && fail "a failing check passed its suite"
grep -q '^FAIL: demo check-a' "$work/demo5.out" || fail "the suite did not name the failing check: $(tail -n 2 "$work/demo5.out")"
printf 'ok2\n' >"$suite/a.txt"
demo >"$work/demo6.out" || fail "demo suite after the fix failed"
grep -q 'inputs unchanged' "$work/demo6.out" && fail "a FAIL left a stamp: the rerun after a failure was skipped"
ok "stamps: an unchanged check is skipped with its last output, Python cache files are ignored, a changed tracked .py or other input runs it, FULL=1 runs it, a FAIL leaves no stamp"

demo --budget 0.001 >"$work/demo-budget.out" && fail "a suite over its budget passed"
grep -q '^FAIL: demo budget [0-9]* > 0 ' "$work/demo-budget.out" || fail "no budget line: $(tail -n 2 "$work/demo-budget.out")"
FULL=1 SERIAL=1 demo >"$work/demo-serial.out" || fail "SERIAL=1 demo suite failed"
FULL=1 demo >"$work/demo-par.out" || fail "parallel demo suite failed"
sections() { sed -n '/^== check-a$/,/^== demo:/p' "$1" | grep -v '^== demo:' | grep -v '^measured: '; }
[ "$(sections "$work/demo-serial.out")" = "$(sections "$work/demo-par.out")" ] || fail "SERIAL=1 and parallel suite output differ"
ok "suite budget: '$(grep '^FAIL: demo budget' "$work/demo-budget.out")'; SERIAL=1 and parallel print the same checks' output"

python3 "$root/tests/infra/pool_control.py" "$root/tools" "$work/pool-test" ||
  fail "the machine-wide pool admitted more than its slots, kept a dead holder's share, or broke the backfill rule"
ok "machine-wide pool: six processes on two slots never run more than two at once; a killed holder's share returns within 5 s; a small job starts beside a waiting large one until the large one has waited the backfill bound"

if ! lock_out=$(bash "$root/tests/infra/control_display_lock.sh" 2>&1); then
  printf '%s\n' "$lock_out"
  fail "display lock control failed: $(printf '%s\n' "$lock_out" | tail -n 1)"
fi
printf '%s\n' "$lock_out"
ok "display lock deadlock control: $(printf '%s\n' "$lock_out" | tail -n 1)"

planted=$work/planted
mkdir -p "$planted"
python3 "$root/tests/infra/planted_variants.py" display-lock-dev "$planted/dev"
if planted_out=$(RISTAR_DEV_SRC="$planted/dev" \
    RISTAR_DISPLAY_WORK="$work/control-display-lock-planted-display" \
    RISTAR_DISPLAY_PAIR_LIMIT=2 RISTAR_DISPLAY_DEAD_LIMIT=2 RISTAR_DISPLAY_HOLDER_LIMIT=3 \
    RISTAR_DISPLAY_HEAVY_SLEEP=1 \
    bash "$root/tests/infra/control_display_lock.sh" 2>&1); then
  fail "planted display-lock outer-share fault passed control 19"
fi
grep -q '^FAIL: control-display-lock ' <<<"$planted_out" ||
  fail "planted display-lock fault did not make control 19 print FAIL: $(printf '%s\n' "$planted_out" | tail -n 3 | tr '\n' ' ')"
case "$planted_out" in
  *"heavy_first=fail"*) ;;
  *) fail "planted display-lock fault did not fail heavy-first: $(printf '%s\n' "$planted_out" | tail -n 1)" ;;
esac
ok "planted fault caught display-lock: $(printf '%s\n' "$planted_out" | tail -n 1)"

python3 "$root/tests/infra/planted_variants.py" pool-keeps-dead-share \
  "$root/tools/slot_pool.py" "$planted/slot_pool.py"
if planted_out=$(RISTAR_POOL_SRC="$planted/slot_pool.py" \
    RISTAR_DISPLAY_WORK="$work/control-display-lock-planted-pool" \
    RISTAR_DISPLAY_PAIR_LIMIT=5 RISTAR_DISPLAY_DEAD_LIMIT=2 RISTAR_DISPLAY_HOLDER_LIMIT=3 \
    RISTAR_DISPLAY_HEAVY_SLEEP=1 \
    bash "$root/tests/infra/control_display_lock.sh" 2>&1); then
  fail "planted pool dead-share fault passed control 19"
fi
grep -q '^FAIL: control-display-lock ' <<<"$planted_out" ||
  fail "planted pool dead-share fault did not make control 19 print FAIL: $(printf '%s\n' "$planted_out" | tail -n 3 | tr '\n' ' ')"
case "$planted_out" in
  *"dead_holder=fail"*) ;;
  *) fail "planted pool dead-share fault did not fail dead-holder: $(printf '%s\n' "$planted_out" | tail -n 1)" ;;
esac
ok "planted fault caught pool-dead-share: $(printf '%s\n' "$planted_out" | tail -n 1)"

if ! nested_out=$(python3 "$root/tests/infra/control_pool_deadlock.py" --work "$work/pool-deadlock" 2>&1); then
  fail "pool holder-with-child control: $(printf '%s\n' "$nested_out" | tail -n 4 | tr '\n' ' ')"
fi
ok "pool holder-with-child deadlock control: $(printf '%s\n' "$nested_out" | tail -n 1)"

echo "PASS: check-test-infra controls=$controls"
