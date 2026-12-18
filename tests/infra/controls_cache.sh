#!/usr/bin/env bash
# controls_cache.sh: controls for the reference-capture cache key, entry key
# check, empty plans/movie lists and one-line failure output.  Every control
# uses a private cache under build/work and copies the tools it alters.
set -uo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
work=$root/build/work/controls-cache
tools_list="ref_pictures.py frame_pictures.py capture_cache.py run_jobs.py slot_pool.py"
controls=0
failed=0

rm -rf "$work"
mkdir -p "$work"

copy_tools() {
  local dest=$1 tool
  mkdir -p "$dest"
  for tool in $tools_list; do
    cp "$root/tools/$tool" "$dest/$tool"
  done
}

make_tiny_scratch() {
  local scratch=$1 movie=$2
  copy_tools "$scratch/tools"
  mkdir -p "$scratch/movies"
  printf '# frames: 30\n0 .\n' >"$scratch/movies/$movie.txt"
  printf '%s 0 0\n' "$movie" >"$scratch/floors.txt"
}

run_refpix() {
  local cwd=$1 tools=$2 cache=$3 movie=$4 out=$5 err=$6
  shift 6
  (cd "$cwd" && python3 "$tools/ref_pictures.py" --game "$root/build/ristar-headless" \
    --reference "$root/build/oracle/refemu" --rom "$root/rom/ristar.md" \
    --work work --cache "$cache" --movie "$movie" "$@") >"$out" 2>"$err"
}

record() {
  local n=$1 name=$2 passed=$3 expected=$4 got=$5
  controls=$((controls + 1))
  if [ "$passed" = 1 ]; then
    echo "control $n $name: ok"
  else
    echo "FAIL: check-capture-cache-controls control=$n expected $expected got $got"
    failed=$((failed + 1))
  fi
}

# Control 1: the real caller, capture() changed to frames // 2 in a scratch copy.
dir=$work/c1
scratch=$dir/scratch
cache=$dir/cache
copy_tools "$scratch/tools"
ln -s "$root/movies" "$scratch/movies"
cp "$root/tests/ref_pictures/floors.txt" "$scratch/floors.txt"
cp "$root/tests/ref_pictures/floors_sound.txt" "$scratch/floors_sound.txt"
run_refpix "$scratch" "$root/tools" "$cache" sound_test "$dir/fill.out" "$dir/fill.err" \
  --floors held=floors.txt --floors sound=floors_sound.txt
python3 - "$scratch/tools/ref_pictures.py" <<'EOF'
import sys
from pathlib import Path
path = Path(sys.argv[1])
text = path.read_text()
old = "self.frames, self.ref_dir)"
assert text.count(old) == 1
path.write_text(text.replace(old, "self.frames // 2, self.ref_dir)"))
EOF
run_refpix "$scratch" "$scratch/tools" "$cache" sound_test "$dir/out" "$dir/err" \
  --floors held=floors.txt --floors sound=floors_sound.txt
rc=$?
entries=$(find "$cache" -name key.txt | wc -l)
capture_line=$(grep '^reference captures:' "$dir/err" | tail -n 1)
last_line=$(tail -n 1 "$dir/out")
passed=0
if [ "$rc" -ne 0 ] && [ "$entries" -eq 2 ] &&
  grep -q '^FAIL: check-ref-pictures' "$dir/out"; then
  passed=1
fi
record 1 half_capture_real_caller "$passed" "cache miss (new entry stored) and FAIL" \
  "rc=$rc entries=$entries ${capture_line:-no-capture-line} last=\"${last_line}\""

# Control 2: a comment-only change in tools/frame_pictures.py gives a miss.
dir=$work/c2
scratch=$dir/scratch
cache=$dir/cache
make_tiny_scratch "$scratch" tiny
run_refpix "$scratch" "$root/tools" "$cache" tiny "$dir/fill.out" "$dir/fill.err" \
  --floors held=floors.txt --floors sound=floors.txt
printf '\n# comment change\n' >>"$scratch/tools/frame_pictures.py"
run_refpix "$scratch" "$scratch/tools" "$cache" tiny "$dir/out" "$dir/err" \
  --floors held=floors.txt --floors sound=floors.txt
rc=$?
capture_line=$(grep '^reference captures:' "$dir/err" | tail -n 1)
last_line=$(tail -n 1 "$dir/out")
passed=0
if [ "$rc" -eq 0 ] && grep -q 'captured=1' "$dir/err" &&
  [[ "$last_line" == "PASS: check-ref-pictures"* ]]; then
  passed=1
fi
record 2 frame_pictures_comment_miss "$passed" "miss (captured=1) and PASS" \
  "rc=$rc ${capture_line:-no-capture-line} last=\"${last_line}\""

# Control 3: unchanged tools and inputs hit the private cache.
dir=$work/c3
scratch=$dir/scratch
cache=$dir/cache
make_tiny_scratch "$scratch" tiny
run_refpix "$scratch" "$root/tools" "$cache" tiny "$dir/fill.out" "$dir/fill.err" \
  --floors held=floors.txt --floors sound=floors.txt
run_refpix "$scratch" "$root/tools" "$cache" tiny "$dir/out" "$dir/err" \
  --floors held=floors.txt --floors sound=floors.txt
rc=$?
capture_line=$(grep '^reference captures:' "$dir/err" | tail -n 1)
last_line=$(tail -n 1 "$dir/out")
passed=0
if [ "$rc" -eq 0 ] && grep -q 'hit=1' "$dir/err" &&
  [[ "$last_line" == "PASS: check-ref-pictures"* ]]; then
  passed=1
fi
record 3 unchanged_hit "$passed" "hit=1 and PASS" \
  "rc=$rc ${capture_line:-no-capture-line} last=\"${last_line}\""

# Control 4: an entry directory copied under another key is damage, not a hit.
dir=$work/c4
scratch=$dir/scratch
cache=$dir/cache
make_tiny_scratch "$scratch" tiny
run_refpix "$scratch" "$root/tools" "$cache" tiny "$dir/fill.out" "$dir/fill.err" \
  --floors held=floors.txt --floors sound=floors.txt
entry_a=$(dirname "$(find "$cache" -name key.txt -print -quit)")
printf '\n# comment change\n' >>"$scratch/tools/frame_pictures.py"
run_refpix "$scratch" "$scratch/tools" "$cache" tiny "$dir/fill-b.out" "$dir/fill-b.err" \
  --floors held=floors.txt --floors sound=floors.txt
entry_b=$(dirname "$(find "$cache" -name key.txt | grep -v "^$entry_a/key.txt$" | head -n 1)")
rm -rf "$entry_b"
cp -r "$entry_a" "$entry_b"
run_refpix "$scratch" "$scratch/tools" "$cache" tiny "$dir/out" "$dir/err" \
  --floors held=floors.txt --floors sound=floors.txt
rc=$?
capture_line=$(grep '^reference captures:' "$dir/err" | tail -n 1)
last_line=$(tail -n 1 "$dir/out")
passed=0
if [ "$rc" -eq 0 ] && grep -q 'damaged=1' "$dir/err" &&
  grep -q 'captured=1' "$dir/err" && ! grep -q 'hit=' "$dir/err" &&
  [[ "$last_line" == "PASS: check-ref-pictures"* ]]; then
  passed=1
fi
record 4 misplaced_entry_not_hit "$passed" "damaged=1, captured=1, no hit and PASS" \
  "rc=$rc ${capture_line:-no-capture-line} last=\"${last_line}\""

# Control 5: an empty plan fails with the plan's path and status 1.
dir=$work/c5
mkdir -p "$dir"
plan=$dir/empty-plan.txt
: >"$plan"
printf 'tiny 0 0\n' >"$dir/floors.txt"
(cd "$dir" && python3 "$root/tools/ref_pictures.py" --game "$root/build/ristar-headless" \
  --reference "$root/build/oracle/refemu" --rom "$root/rom/ristar.md" \
  --floors held="$dir/floors.txt" --floors sound="$dir/floors.txt" \
  --work "$dir/work" --cache "$dir/cache" --plan "$plan") >"$dir/out" 2>"$dir/err"
rc=$?
expected="FAIL: check-ref-pictures the plan $plan has no entry"
last_line=$(tail -n 1 "$dir/out")
passed=0
if [ "$rc" -eq 1 ] && grep -qxF "$expected" "$dir/out" && ! grep -q '^PASS:' "$dir/out"; then
  passed=1
fi
record 5 empty_plan_fails "$passed" "\"$expected\" with rc=1" \
  "rc=$rc last=\"${last_line}\""

# Control 6: a comment-only plan fails the same way.
dir=$work/c6
mkdir -p "$dir"
plan=$dir/comments-plan.txt
printf '# only comments\n\n# no entries\n' >"$plan"
printf 'tiny 0 0\n' >"$dir/floors.txt"
(cd "$dir" && python3 "$root/tools/ref_pictures.py" --game "$root/build/ristar-headless" \
  --reference "$root/build/oracle/refemu" --rom "$root/rom/ristar.md" \
  --floors held="$dir/floors.txt" --floors sound="$dir/floors.txt" \
  --work "$dir/work" --cache "$dir/cache" --plan "$plan") >"$dir/out" 2>"$dir/err"
rc=$?
expected="FAIL: check-ref-pictures the plan $plan has no entry"
last_line=$(tail -n 1 "$dir/out")
passed=0
if [ "$rc" -eq 1 ] && grep -qxF "$expected" "$dir/out" && ! grep -q '^PASS:' "$dir/out"; then
  passed=1
fi
record 6 comment_only_plan_fails "$passed" "\"$expected\" with rc=1" \
  "rc=$rc last=\"${last_line}\""

# Control 7: an empty movie list fails in every mode that can produce one.
dir=$work/c7
scratch=$dir/scratch
mkdir -p "$scratch/movies"
printf '# frames: 30\n0 .\n' >"$scratch/movies/m1.txt"
printf '# frames: 20\n0 .\n' >"$scratch/movies/m2.txt"
printf '# no movies\n' >"$dir/empty-floors.txt"
printf 'm1 30 30\n' >"$dir/floors-m1.txt"
printf 'm1 sound 30 30 30\n' >"$dir/plan-sound.txt"
printf 'm1 held 30 30 30\n' >"$dir/plan-held.txt"
case_failures=""
check_empty_case() {
  local name=$1
  shift
  (cd "$scratch" && python3 "$root/tools/ref_pictures.py" --game "$root/build/ristar-headless" \
    --reference "$root/build/oracle/refemu" --rom "$root/rom/ristar.md" \
    --work "$dir/work-$name" --cache "$dir/cache-$name" "$@") >"$dir/$name.out" 2>"$dir/$name.err"
  local rc=$? last
  last=$(tail -n 1 "$dir/$name.out")
  if [ "$rc" -eq 0 ] || ! grep -q '^FAIL: check-ref-pictures' "$dir/$name.out" ||
    grep -q '^PASS:' "$dir/$name.out"; then
    case_failures="$case_failures $name(rc=$rc,last=\"$last\")"
  fi
}
check_empty_case empty-floors \
  --floors held="$dir/empty-floors.txt" --floors sound="$dir/empty-floors.txt"
check_empty_case config-filtered \
  --floors held="$dir/floors-m1.txt" --floors sound="$dir/empty-floors.txt" --config sound
check_empty_case plan-config-empty \
  --floors held="$dir/empty-floors.txt" --floors sound="$dir/empty-floors.txt" \
  --plan "$dir/plan-sound.txt" --config held
check_empty_case plan-movie-not-listed \
  --floors held="$dir/floors-m1.txt" --floors sound="$dir/empty-floors.txt" \
  --plan "$dir/plan-held.txt" --config held --movie m2
passed=0
if [ -z "$case_failures" ]; then
  passed=1
fi
record 7 empty_movie_list_fails "$passed" "FAIL in every empty-movie-list mode" \
  "${case_failures:-all modes failed}"

# Control 8: a two-line trap message gives exactly one FAIL line with both parts.
dir=$work/c8
scratch=$dir/scratch
make_tiny_scratch "$scratch" tiny
cat >"$dir/game-trap" <<EOF
#!/bin/sh
echo 'TRAP pc=0044AE: missing knowledge' >&2
echo 'ristar: trap report written to $dir/trap.trap' >&2
exit 3
EOF
chmod +x "$dir/game-trap"
(cd "$scratch" && python3 "$root/tools/ref_pictures.py" --game "$dir/game-trap" \
  --reference "$root/build/oracle/refemu" --rom "$root/rom/ristar.md" \
  --floors held=floors.txt --floors sound=floors.txt \
  --work work --cache "$dir/cache") >"$dir/out" 2>"$dir/err"
rc=$?
fail_lines=$(grep -c '^FAIL:' "$dir/out")
fail_line=$(grep '^FAIL:' "$dir/out" | head -n 1)
passed=0
if [ "$rc" -ne 0 ] && [ "$fail_lines" -eq 1 ] &&
  printf '%s\n' "$fail_line" | grep -q 'TRAP pc=0044AE' &&
  printf '%s\n' "$fail_line" | grep -q 'ristar: trap report written to'; then
  passed=1
fi
record 8 trap_failure_one_line "$passed" "one FAIL line with TRAP and trap report" \
  "rc=$rc fail_lines=$fail_lines fail_line=\"${fail_line}\""

copy_plan_tree() {
  local tree=$1
  mkdir -p "$tree/tools" "$tree/tests/infra" "$tree/tests/ref_pictures" "$tree/movies"
  cp "$root/tools/core_plan.py" "$tree/tools/core_plan.py"
}

# Control 9: core_plan.py plan fails for a planned prefix whose movie is absent from the map.
dir=$work/p1-absent
tree=$dir/tree
copy_plan_tree "$tree"
printf '# frames: 600\n0 .\n' >"$tree/movies/absent.txt"
printf '# frames: 600\n0 .\n' >"$tree/movies/known.txt"
printf 'known held 600 e600\n' >"$tree/tests/infra/equal_frames.txt"
printf 'known 0 0\n' >"$tree/tests/ref_pictures/floors.txt"
printf '# none\n' >"$tree/tests/ref_pictures/floors_sound.txt"
printf 'absent held 300\n' >"$dir/core.txt"
(cd "$tree" && python3 tools/core_plan.py plan --seed 1 --core "$dir/core.txt" --pinned none \
  --configs held --out "$dir/plan.txt") >"$dir/out" 2>&1
rc=$?
lines=$(wc -l <"$dir/out")
last_line=$(tail -n 1 "$dir/out")
passed=0
if [ "$rc" -eq 1 ] && [ "$lines" -eq 1 ] && grep -q '^FAIL:' "$dir/out"; then
  passed=1
fi
record 9 plan_absent_from_map_fails "$passed" "one FAIL line with rc=1" \
  "rc=$rc lines=$lines last=\"${last_line}\""

# Control 10: core_plan.py plan fails when the map entry is shorter than the prefix.
dir=$work/p1-short
tree=$dir/tree
copy_plan_tree "$tree"
printf '# frames: 1200\n0 .\n' >"$tree/movies/known.txt"
printf 'known held 300 e300\n' >"$tree/tests/infra/equal_frames.txt"
printf 'known 0 0\n' >"$tree/tests/ref_pictures/floors.txt"
printf '# none\n' >"$tree/tests/ref_pictures/floors_sound.txt"
printf 'known held 900\n' >"$dir/core.txt"
(cd "$tree" && python3 tools/core_plan.py plan --seed 1 --core "$dir/core.txt" --pinned none \
  --configs held --out "$dir/plan.txt") >"$dir/out" 2>&1
rc=$?
lines=$(wc -l <"$dir/out")
last_line=$(tail -n 1 "$dir/out")
passed=0
if [ "$rc" -eq 1 ] && [ "$lines" -eq 1 ] && grep -q '^FAIL:' "$dir/out"; then
  passed=1
fi
record 10 plan_longer_than_map_fails "$passed" "one FAIL line with rc=1" \
  "rc=$rc lines=$lines last=\"${last_line}\""

# Control 11: a trap-only pin passes even with no map entry, and is named.
dir=$work/p1-trap
tree=$dir/tree
copy_plan_tree "$tree"
printf '# frames: 900\n0 .\n' >"$tree/movies/trapmovie.txt"
printf 'known held 600 e600\n' >"$tree/tests/infra/equal_frames.txt"
printf 'known 0 0\n' >"$tree/tests/ref_pictures/floors.txt"
printf '# none\n' >"$tree/tests/ref_pictures/floors_sound.txt"
printf '# no core\n' >"$dir/core.txt"
printf 'trapmovie sound 900 trap-only\n' >"$dir/pinned.txt"
(cd "$tree" && python3 tools/core_plan.py plan --seed 1 --core "$dir/core.txt" \
  --pinned "$dir/pinned.txt" --configs sound --out "$dir/plan.txt") >"$dir/out" 2>&1
rc=$?
plan_line=$(grep '^trapmovie sound 900 ' "$dir/plan.txt" 2>/dev/null || true)
passed=0
if [ "$rc" -eq 0 ] && printf '%s\n' "$plan_line" | grep -q 'trap-only'; then
  passed=1
fi
record 11 trap_only_pin_passes_named "$passed" "rc=0 and trap-only in the plan line" \
  "rc=$rc plan_line=\"${plan_line}\""

# Control 12: map equal frames lowered below the floor file fail the plan.
dir=$work/p2-low
tree=$dir/tree
copy_plan_tree "$tree"
printf '# frames: 1200\n0 .\n' >"$tree/movies/known.txt"
printf 'known held 1200 e500 x700\n' >"$tree/tests/infra/equal_frames.txt"
printf 'known 1000 1000\n' >"$tree/tests/ref_pictures/floors.txt"
printf '# none\n' >"$tree/tests/ref_pictures/floors_sound.txt"
printf 'known held 600\n' >"$dir/core.txt"
(cd "$tree" && python3 tools/core_plan.py plan --seed 1 --core "$dir/core.txt" --pinned none \
  --configs held --out "$dir/plan.txt") >"$dir/out" 2>&1
rc=$?
lines=$(wc -l <"$dir/out")
last_line=$(tail -n 1 "$dir/out")
passed=0
if [ "$rc" -eq 1 ] && [ "$lines" -eq 1 ] && grep -q '^FAIL:' "$dir/out"; then
  passed=1
fi
record 12 map_below_floor_fails "$passed" "one FAIL line with rc=1" \
  "rc=$rc lines=$lines last=\"${last_line}\""

# Control 13: a movie in the floor files and absent from the map fails the plan.
dir=$work/p2-gone
tree=$dir/tree
copy_plan_tree "$tree"
printf '# frames: 1200\n0 .\n' >"$tree/movies/known.txt"
printf 'known held 1200 e1200\n' >"$tree/tests/infra/equal_frames.txt"
printf 'known 500 500\ngone 500 500\n' >"$tree/tests/ref_pictures/floors.txt"
printf '# none\n' >"$tree/tests/ref_pictures/floors_sound.txt"
printf 'known held 300\n' >"$dir/core.txt"
(cd "$tree" && python3 tools/core_plan.py plan --seed 1 --core "$dir/core.txt" --pinned none \
  --configs held --out "$dir/plan.txt") >"$dir/out" 2>&1
rc=$?
lines=$(wc -l <"$dir/out")
last_line=$(tail -n 1 "$dir/out")
passed=0
if [ "$rc" -eq 1 ] && [ "$lines" -eq 1 ] && grep -q '^FAIL:' "$dir/out"; then
  passed=1
fi
record 13 floor_movie_missing_from_map_fails "$passed" "one FAIL line with rc=1" \
  "rc=$rc lines=$lines last=\"${last_line}\""

# Control 14: the real planner succeeds after the seven new movies are mapped.
dir=$work/p3-real
mkdir -p "$dir"
(cd "$root" && python3 tools/core_plan.py plan --seed 1 --out "$dir/plan.txt") >"$dir/out" 2>&1
rc=$?
missing=""
for movie in play_bonus_treasure play_round1_2 play_round1_boss play_round2_1 \
  play_continue_yes play_continue_no play_continue_timeout; do
  for config in held sound; do
    grep -q "^$movie $config " "$root/tests/infra/equal_frames.txt" ||
      missing="$missing $movie/$config"
  done
done
last_line=$(tail -n 1 "$dir/out")
passed=0
if [ "$rc" -eq 0 ] && [ -z "$missing" ]; then
  passed=1
fi
record 14 new_movies_mapped_plan_ok "$passed" "rc=0 and all seven movies in both configs" \
  "rc=$rc missing=\"${missing}\" last=\"${last_line}\""

# Control 15: over planner seeds 1..500 no plan has one window costing over budget.
dir=$work/p4-budget
tree=$dir/tree
copy_plan_tree "$tree"
cp "$root/tests/infra/equal_frames.txt" "$tree/tests/infra/equal_frames.txt"
cp "$root/tests/infra/core_strata.txt" "$tree/tests/infra/core_strata.txt"
cp "$root/tests/infra/core_segments.txt" "$tree/tests/infra/core_segments.txt"
cp "$root/tests/infra/pinned.txt" "$tree/tests/infra/pinned.txt"
cp "$root/tests/ref_pictures/floors.txt" "$tree/tests/ref_pictures/floors.txt"
cp "$root/tests/ref_pictures/floors_sound.txt" "$tree/tests/ref_pictures/floors_sound.txt"
cp -r "$root/movies/." "$tree/movies/"
mkdir -p "$dir/plans"
bad=0
first_bad=""
for seed in $(seq 1 500); do
  (cd "$tree" && python3 tools/core_plan.py plan --seed "$seed" \
    --out "$dir/plans/$seed.txt") >"$dir/out" 2>&1
  summary=$(grep '^plan:' "$dir/out" | tail -n 1)
  sample=$(printf '%s\n' "$summary" | sed -n 's/.* sample=\([0-9]*\) windows.*/\1/p')
  extra=$(printf '%s\n' "$summary" | sed -n 's/.*(+\([0-9]*\) frames).*/\1/p')
  if [ "$sample" = 1 ] && [ "${extra:-0}" -gt 12000 ]; then
    bad=$((bad + 1))
    [ -n "$first_bad" ] || first_bad="seed=$seed extra=$extra"
  fi
done
passed=0
if [ "$bad" -eq 0 ]; then
  passed=1
fi
record 15 first_window_within_budget "$passed" "0 of 500 plans with a single window over budget" \
  "bad=$bad/500 ${first_bad:-none}"

# Control 16: an independent counter over 200 plan outputs matches the printed stats.
dir=$work/p5
tree=$dir/tree
copy_plan_tree "$tree"
mkdir -p "$tree/movies" "$dir/plans"
printf '# frames: 2400\n0 .\n' >"$tree/movies/a.txt"
printf '# frames: 1200\n0 .\n' >"$tree/movies/b.txt"
printf 'a held 2400 e2400\na sound 2400 e2400\nb held 1200 e1200\nb sound 1200 e1200\n' \
  >"$tree/tests/infra/equal_frames.txt"
printf '# none\n' >"$tree/tests/ref_pictures/floors.txt"
printf '# none\n' >"$tree/tests/ref_pictures/floors_sound.txt"
printf 'a held 1200\nb sound 600\n' >"$dir/core.txt"
for seed in $(seq 1 200); do
  (cd "$tree" && python3 tools/core_plan.py plan --seed "$seed" --core "$dir/core.txt" \
    --pinned none --configs held,sound --sample-frames 2000 \
    --out "$dir/plans/$seed.txt") >"$dir/out-$seed" 2>&1
done
stats_out=$dir/stats.out
if python3 - "$tree" "$dir" "$dir/core.txt" >"$stats_out" 2>&1 <<'EOF'
import re
import sys
from pathlib import Path

tree = Path(sys.argv[1])
work = Path(sys.argv[2])
core_file = Path(sys.argv[3])
window = 600
budget = 2000
marks = {}
canvas_configs = set()
for line in (tree / "tests/infra/equal_frames.txt").read_text().splitlines():
    text = line.split("#", 1)[0].strip()
    if not text:
        continue
    movie, config, length, rle = text.split()
    marks[(movie, config)] = length
    canvas_configs.add(config)

def movie_frames(movie):
    for line in (tree / "movies" / f"{movie}.txt").read_text().splitlines():
        if line.startswith("# frames:"):
            return int(line.split()[2])
    return 3000

corpus = {(movie, config): movie_frames(movie) for movie, config in marks}
base = {}
for line in core_file.read_text().splitlines():
    text = line.split("#", 1)[0].strip()
    if not text:
        continue
    movie, config, frames = text.split()
    base[(movie, config)] = int(frames)
windows = []
for (movie, config), length in sorted(corpus.items()):
    for index in range((length + window - 1) // window):
        if (index + 1) * window <= base.get((movie, config), 0):
            continue
        end = min((index + 1) * window, length)
        windows.append((movie, config, index, end))
never = [w for w in windows
         if max(0, w[3] - base.get((w[0], w[1]), 0)) > budget]
counts = [0] * len(windows)
for seed in range(1, 201):
    prefix = {}
    for line in (work / "plans" / f"{seed}.txt").read_text().splitlines():
        if line.startswith("#") or not line.strip():
            continue
        fields = line.split("#", 1)[0].split()
        prefix[(fields[0], fields[1])] = int(fields[2])
    for pos, (movie, config, index, end) in enumerate(windows):
        if end <= prefix.get((movie, config), 0):
            counts[pos] += 1
if counts:
    worst_pos = min(range(len(counts)), key=lambda pos: (counts[pos], pos))
    k = counts[worst_pos]
    median = sorted(counts)[len(counts) // 2]
    worst = windows[worst_pos]
else:
    k = 0
    median = 0
    worst = ("-", "-", 0, 0)
print(f"counter k={k} m={median} n={len(never)} worst={worst[0]}/{worst[1]}/{worst[2]}")
summary = (work / "out-1").read_text()
match = re.search(
    r"worst_window=(under 1/200|[0-9]+/200) \(([^)]+)\) "
    r"median_window=([0-9]+)/200 never_sampled=([0-9]+)", summary)
if not match:
    print("tool fields missing")
    sys.exit(1)
fraction, worst_path, tool_median, tool_never = match.groups()
tool_k = 0 if fraction == "under 1/200" else int(fraction.split("/")[0])
print(f"tool k={tool_k} m={tool_median} n={tool_never} worst={worst_path}")
expected_path = f"{worst[0]}/{worst[1]}/{worst[2]}"
if (tool_k, int(tool_median), int(tool_never), worst_path) != (
        k, median, len(never), expected_path):
    print("mismatch")
    sys.exit(1)
EOF
then
  passed=1
else
  passed=0
fi
got=$(tail -n 2 "$stats_out" | tr '\n' ' ')
record 16 measured_stats_match_counter "$passed" "tool k,m,n match the independent 200-plan counter" \
  "rc=$? got=\"${got}\""

# Control 17: the plan output has neither false claim word.
(cd "$tree" && python3 tools/core_plan.py plan --seed 1 --core "$dir/core.txt" \
  --pinned none --configs held,sound --sample-frames 2000 \
  --out "$dir/grep-plan.txt") >"$dir/grep.out" 2>&1
rc=$?
probability=no
every=no
grep -qi 'probability' "$dir/grep.out" && probability=yes
grep -qi 'every window' "$dir/grep.out" && every=yes
passed=0
if [ "$rc" -eq 0 ] && [ "$probability" = no ] && [ "$every" = no ]; then
  passed=1
fi
record 17 no_false_claim_words "$passed" "output has no probability or every window" \
  "rc=$rc probability=$probability every_window=$every"

make_sampled_plan_tree() {
  local dir=$1 tree=$1/tree
  copy_plan_tree "$tree"
  copy_tools "$tree/tools"
  mkdir -p "$dir/bin" "$tree/movies"
  cp "$root/tests/infra/fake_capture.py" "$dir/bin/fake-ref"
  cp "$root/tests/infra/fake_capture.py" "$dir/bin/fake-game"
  chmod +x "$dir/bin/fake-ref" "$dir/bin/fake-game"
  printf 'fake rom\n' >"$dir/rom.bin"
  printf '# frames: 20\n0 .\n' >"$tree/movies/m1.txt"
  printf 'm1 held 20 e20\nm1 sound 20 e20\n' >"$tree/tests/infra/equal_frames.txt"
  printf 'm1 20 20\n' >"$tree/tests/ref_pictures/floors.txt"
  printf 'm1 20 20\n' >"$tree/tests/ref_pictures/floors_sound.txt"
  printf '# no core\n' >"$dir/core.txt"
}

run_fake_refpix() {
  local tree=$1 dir=$2 plan=$3 name=$4 diff=${5:-}
  (
    cd "$tree" || exit 1
    if [ -n "$diff" ]; then
      export FAKE_DIFF="$diff"
    fi
    python3 tools/ref_pictures.py --game "$dir/bin/fake-game" \
      --reference "$dir/bin/fake-ref" --rom "$dir/rom.bin" \
      --floors held="$tree/tests/ref_pictures/floors.txt" \
      --floors sound="$tree/tests/ref_pictures/floors_sound.txt" \
      --work "$dir/work-$name" --cache "$dir/cache-$name" --plan "$plan"
  ) >"$dir/$name.out" 2>"$dir/$name.err"
}

# Control 18: failing sampled ref-pictures FAIL line carries replay fields; replay
# reproduces the plan bytes and result line; samples.txt gains one line per run.
dir=$work/p6-c18
make_sampled_plan_tree "$dir"
tree=$dir/tree
plan=$dir/plan.txt
(cd "$tree" && python3 tools/core_plan.py plan --seed 1 --core "$dir/core.txt" \
  --pinned none --configs held,sound --sample-frames 2000 \
  --out "$plan") >"$dir/plan.err" 2>&1
run_fake_refpix "$tree" "$dir" "$plan" fail1 3
rc=$?
fail_line=$(grep '^FAIL:' "$dir/fail1.out" | head -n 1)
samples=$tree/build/test-times/samples.txt
lines1=$(wc -l <"$samples" 2>/dev/null || echo 0)
rseed=$(printf '%s\n' "$fail_line" | sed -n 's/.*replay="SAMPLE_SEED=\([0-9]*\) .*/\1/p')
(cd "$tree" && SAMPLE_SEED="$rseed" python3 tools/core_plan.py plan \
  --core "$dir/core.txt" --pinned none --configs held,sound --sample-frames 2000 \
  --out "$dir/plan-replay.txt") >"$dir/plan-replay.err" 2>&1
plan_same=1
cmp -s "$plan" "$dir/plan-replay.txt" && plan_same=0
run_fake_refpix "$tree" "$dir" "$dir/plan-replay.txt" replay 3
rc2=$?
replay_line=$(grep '^FAIL:' "$dir/replay.out" | head -n 1)
lines2=$(wc -l <"$samples" 2>/dev/null || echo 0)
passed=0
if [ "$rc" -ne 0 ] && [ "$rc2" -ne 0 ] && [ "$plan_same" -eq 0 ] &&
  [ "$replay_line" = "$fail_line" ] && [ "$lines1" -eq 1 ] && [ "$lines2" -eq 2 ] &&
  printf '%s\n' "$fail_line" | grep -q 'seed=1 ' &&
  printf '%s\n' "$fail_line" | grep -q 'replayed=40 of 40' &&
  printf '%s\n' "$fail_line" | grep -q 'worst_window=200/200' &&
  printf '%s\n' "$fail_line" | grep -q 'replay="SAMPLE_SEED=1 ./dev check-ref-pictures"'; then
  passed=1
fi
record 18 failing_replay_fields_and_samples "$passed" \
  "FAIL fields, identical replay plan/line, samples=1 then 2" \
  "rc=$rc/$rc2 plan_same=$plan_same lines=$lines1/$lines2 fail_line=\"${fail_line}\""

# Control 19: a passing sampled ref-pictures PASS line carries the four fields.
dir=$work/p6-c19
make_sampled_plan_tree "$dir"
tree=$dir/tree
plan=$dir/plan.txt
(cd "$tree" && python3 tools/core_plan.py plan --seed 1 --core "$dir/core.txt" \
  --pinned none --configs held,sound --sample-frames 2000 \
  --out "$plan") >"$dir/plan.err" 2>&1
run_fake_refpix "$tree" "$dir" "$plan" pass1
rc=$?
pass_line=$(tail -n 1 "$dir/pass1.out")
samples=$tree/build/test-times/samples.txt
lines=$(wc -l <"$samples" 2>/dev/null || echo 0)
passed=0
if [ "$rc" -eq 0 ] && [ "$lines" -eq 1 ] &&
  printf '%s\n' "$pass_line" | grep -q '^PASS: check-ref-pictures' &&
  printf '%s\n' "$pass_line" | grep -q 'seed=1 ' &&
  printf '%s\n' "$pass_line" | grep -q 'replayed=40 of 40' &&
  printf '%s\n' "$pass_line" | grep -q 'worst_window=200/200' &&
  printf '%s\n' "$pass_line" | grep -q 'replay="SAMPLE_SEED=1 ./dev check-ref-pictures"' &&
  grep -q 'check-ref-pictures .*seed=1.*replayed=40 of 40.*PASS' "$samples"; then
  passed=1
fi
record 19 passing_fields_and_samples "$passed" \
  "PASS fields and one samples.txt line" \
  "rc=$rc lines=$lines pass_line=\"${pass_line}\""

make_hand_tree() {
  local dir=$1 tree=$1/tree
  mkdir -p "$tree/tools" "$tree/tests/verify" "$tree/tests/infra" \
    "$tree/tests/ref_pictures" "$tree/movies" "$tree/rom" "$tree/build/gen" \
    "$tree/build/gen-decomp" "$dir/bin"
  cp "$root/tools/core_plan.py" "$tree/tools/core_plan.py"
  cp "$root/tools/run_jobs.py" "$tree/tools/run_jobs.py"
  cp "$root/tools/slot_pool.py" "$tree/tools/slot_pool.py"
  cat >"$tree/tools/hand_accept.py" <<'EOF'
class AcceptError(Exception):
    pass
def check_shipped(quiet=True):
    return {}
def names_check(lines):
    return []
def read_readability_debt():
    return {}
def relative(path):
    return path
def function_dir(address):
    return ""
def run_verify_leaf(address, directory, label):
    return "ok"
EOF
  cp "$root/tests/verify/check_hand.py" "$tree/tests/verify/check_hand.py"
  printf '# frames: 20\n0 .\n' >"$tree/movies/m1.txt"
  printf 'm1 sound 20 e20\n' >"$tree/tests/infra/equal_frames.txt"
  printf '# none\n' >"$tree/tests/ref_pictures/floors.txt"
  printf 'm1 20 20\n' >"$tree/tests/ref_pictures/floors_sound.txt"
  cp "$root/tests/infra/fake_capture.py" "$dir/bin/ristar-headless"
  chmod +x "$dir/bin/ristar-headless"
  cp "$dir/bin/ristar-headless" "$tree/build/ristar-headless"
  cp "$dir/bin/ristar-headless" "$tree/build/ristar-decomp-headless"
  printf '#!/bin/sh\nexit 0\n' >"$tree/build/ristar-trace"
  chmod +x "$tree/build/ristar-trace"
  cp "$tree/build/ristar-trace" "$tree/build/ristar-decomp-trace"
  : >"$tree/build/gen/deferred.txt"
  : >"$tree/build/ristar-trace-defer.set"
  : >"$tree/build/gen-decomp/deferred.txt"
  : >"$tree/build/ristar-decomp-trace-defer.set"
  printf 'trace-compare:\n\t@mkdir -p build/trace/$(MOVIE)-defer/rig build/trace/$(MOVIE)-defer/game\n\t@printf "h\\n0 0\\n" | tee build/trace/$(MOVIE)-defer/rig/hashes.txt >build/trace/$(MOVIE)-defer/game/hashes.txt\n\t@echo "trace: identical"\n\t@echo "PASS: trace-compare"\n' \
    >"$tree/Makefile"
  printf 'dummy rom\n' >"$tree/rom/ristar.md"
  printf '# no core\n' >"$dir/hand-core.txt"
}

# Control 20: a passing sampled check-hand PASS line carries the four fields.
dir=$work/p6-c20
make_hand_tree "$dir"
tree=$dir/tree
hand_plan=$dir/hand-plan.txt
(cd "$tree" && python3 tools/core_plan.py plan --title check-hand --seed 1 \
  --core "$dir/hand-core.txt" --pinned none --configs sound --sample-frames 2000 \
  --out "$hand_plan") >"$dir/hand-plan.err" 2>&1
(cd "$tree" && python3 tests/verify/check_hand.py --plan "$hand_plan") \
  >"$dir/hand-pass.out" 2>&1
rc=$?
hand_pass=$(tail -n 1 "$dir/hand-pass.out")
hand_samples=$tree/build/test-times/samples.txt
hand_lines=$(wc -l <"$hand_samples" 2>/dev/null || echo 0)
passed=0
if [ "$rc" -eq 0 ] && [ "$hand_lines" -eq 1 ] &&
  printf '%s\n' "$hand_pass" | grep -q '^PASS: check-hand' &&
  printf '%s\n' "$hand_pass" | grep -q 'seed=1 ' &&
  printf '%s\n' "$hand_pass" | grep -q 'replayed=20 of 20' &&
  printf '%s\n' "$hand_pass" | grep -q 'worst_window=200/200' &&
  printf '%s\n' "$hand_pass" | grep -q 'replay="SAMPLE_SEED=1 ./dev check-hand"' &&
  grep -q 'check-hand .*seed=1.*replayed=20 of 20.*PASS' "$hand_samples"; then
  passed=1
fi
record 20 hand_passing_fields_and_samples "$passed" \
  "check-hand PASS fields and one samples.txt line" \
  "rc=$rc lines=$hand_lines pass_line=\"${hand_pass}\""

# Control 21: a failing sampled check-hand FAIL line has the replay fields, replays
# to the same plan bytes and result line, and samples.txt gains one line per run.
dir=$work/p6-c21
make_hand_tree "$dir"
tree=$dir/tree
hand_plan=$dir/hand-plan.txt
(cd "$tree" && python3 tools/core_plan.py plan --title check-hand --seed 1 \
  --core "$dir/hand-core.txt" --pinned none --configs sound --sample-frames 2000 \
  --out "$hand_plan") >"$dir/hand-plan.err" 2>&1
printf 'broken\n' >"$tree/build/ristar-trace-defer.set"
(cd "$tree" && python3 tests/verify/check_hand.py --plan "$hand_plan") \
  >"$dir/hand-fail1.out" 2>&1
rc=$?
hand_fail=$(grep '^FAIL:' "$dir/hand-fail1.out" | head -n 1)
hand_samples=$tree/build/test-times/samples.txt
hlines1=$(wc -l <"$hand_samples" 2>/dev/null || echo 0)
rseed=$(printf '%s\n' "$hand_fail" | sed -n 's/.*replay="SAMPLE_SEED=\([0-9]*\) .*/\1/p')
(cd "$tree" && SAMPLE_SEED="$rseed" python3 tools/core_plan.py plan --title check-hand \
  --core "$dir/hand-core.txt" --pinned none --configs sound --sample-frames 2000 \
  --out "$dir/hand-plan-replay.txt") >"$dir/hand-plan-replay.err" 2>&1
hplan_same=1
cmp -s "$hand_plan" "$dir/hand-plan-replay.txt" && hplan_same=0
(cd "$tree" && python3 tests/verify/check_hand.py --plan "$dir/hand-plan-replay.txt") \
  >"$dir/hand-fail2.out" 2>&1
rc2=$?
hand_replay=$(grep '^FAIL:' "$dir/hand-fail2.out" | head -n 1)
hlines2=$(wc -l <"$hand_samples" 2>/dev/null || echo 0)
passed=0
if [ "$rc" -ne 0 ] && [ "$rc2" -ne 0 ] && [ "$hplan_same" -eq 0 ] &&
  [ "$hand_replay" = "$hand_fail" ] && [ "$hlines1" -eq 1 ] && [ "$hlines2" -eq 2 ] &&
  printf '%s\n' "$hand_fail" | grep -q 'seed=1 ' &&
  printf '%s\n' "$hand_fail" | grep -q 'replayed=20 of 20' &&
  printf '%s\n' "$hand_fail" | grep -q 'worst_window=200/200' &&
  printf '%s\n' "$hand_fail" | grep -q 'replay="SAMPLE_SEED=1 ./dev check-hand"'; then
  passed=1
fi
record 21 hand_failing_replay_fields_and_samples "$passed" \
  "check-hand FAIL fields, identical replay plan/line, samples=1 then 2" \
  "rc=$rc/$rc2 plan_same=$hplan_same lines=$hlines1/$hlines2 fail_line=\"${hand_fail}\""

make_cov_tree() {
  local dir=$1 tree=$1/tree
  mkdir -p "$tree/tools" "$tree/build/gen" "$tree/rom" "$tree/movies"
  cp "$root/tools/segment_coverage.py" "$tree/tools/segment_coverage.py"
  cp "$root/tools/capture_cache.py" "$tree/tools/capture_cache.py"
  cp "$root/tools/run_jobs.py" "$tree/tools/run_jobs.py"
  cp "$root/tools/slot_pool.py" "$tree/tools/slot_pool.py"
  printf 'trace-v1\n' >"$tree/build/ristar-trace"
  printf '{"functions": []}\n' >"$tree/build/gen/functions.json"
  printf 'dummy rom\n' >"$tree/rom/ristar.md"
  printf '# frames: 600\n0 .\n' >"$tree/movies/m.txt"
  printf 'm held 600\nm sound 600\n' >"$tree/selection.txt"
}

seed_cov_measurement() {
  local tree=$1
  (
    cd "$tree" || exit 1
    env -u RISTAR_COVERAGE_LATEST python3 - <<'EOF'
import sys
sys.path.insert(0, "tools")
import segment_coverage as sc
for config in ("held", "sound"):
    _, key_text = sc.key_for("m", config, 600)
    data = sc.encode([{"pcs": set(), "indirect": set(), "branches": set()}], [set()])
    sc.keep_latest("m", config, key_text, data)
EOF
  )
}

run_cov_check() {
  local tree=$1 out=$2
  (
    cd "$tree" || exit 1
    env -u RISTAR_COVERAGE_LATEST python3 tools/segment_coverage.py check \
      --selection selection.txt --configs held,sound --movies m
  ) >"$out" 2>&1
}

# Control 22: a measurement made by another trace binary is refused stale.
dir=$work/p3-s1-bin
make_cov_tree "$dir"
tree=$dir/tree
seed_cov_measurement "$tree"
printf 'x' >>"$tree/build/ristar-trace"
run_cov_check "$tree" "$dir/out"
rc=$?
stale_line=$(grep '^stale: m ' "$dir/out" | head -n 1)
passed=0
if [ "$rc" -ne 0 ] && [ -n "$stale_line" ] &&
  grep -q 'run ./dev core-measure' "$dir/out"; then
  passed=1
fi
record 22 coverage_other_binary_stale "$passed" "stale line for m and rc!=0" \
  "rc=$rc stale=\"${stale_line}\" last=\"$(tail -n 1 "$dir/out")\""

# Control 23: a changed segment_coverage.py misses the stored measurement.
dir=$work/p3-s1-tool
make_cov_tree "$dir"
tree=$dir/tree
seed_cov_measurement "$tree"
printf '\n# tool change\n' >>"$tree/tools/segment_coverage.py"
run_cov_check "$tree" "$dir/out"
rc=$?
stale_line=$(grep '^stale: m ' "$dir/out" | head -n 1)
passed=0
if [ "$rc" -ne 0 ] && [ -n "$stale_line" ] &&
  grep -q 'run ./dev core-measure' "$dir/out"; then
  passed=1
fi
record 23 coverage_changed_tool_stale "$passed" "stale line for m and rc!=0" \
  "rc=$rc stale=\"${stale_line}\" last=\"$(tail -n 1 "$dir/out")\""

# Control 24: the unchanged binary and tool are accepted.
dir=$work/p3-s1-ok
make_cov_tree "$dir"
tree=$dir/tree
seed_cov_measurement "$tree"
run_cov_check "$tree" "$dir/out"
rc=$?
last_line=$(tail -n 1 "$dir/out")
passed=0
if [ "$rc" -eq 0 ] && [[ "$last_line" == "PASS: check-core-selection"* ]] &&
  ! grep -q '^stale:' "$dir/out"; then
  passed=1
fi
record 24 coverage_unchanged_accepted "$passed" "PASS: check-core-selection and no stale" \
  "rc=$rc last=\"${last_line}\""

# Control 25: the default latest directory stays inside the checkout even when
# RISTAR_COVERAGE_LATEST names a path outside it.
dir=$work/p3-s1-path
make_cov_tree "$dir"
tree=$dir/tree
latest=$(cd "$tree" && RISTAR_COVERAGE_LATEST="$work/outside-shared" \
  python3 -c 'import sys; sys.path.insert(0, "tools"); import segment_coverage as sc; print(sc.LATEST)')
expected="$tree/build/cache/coverage-latest"
passed=0
if [ "$latest" = "$expected" ]; then
  passed=1
fi
record 25 coverage_default_inside_checkout "$passed" "$expected" "latest=$latest"

# Control 26: the bonus-area pin is the two time_attack prefixes that execute it.
pinned_file=$root/tests/infra/pinned.txt
passed=0
if grep -Eq '^time_attack held 3000 .*0049B2.*004982' "$pinned_file" &&
  grep -Eq '^time_attack sound 3000 .*0049B2.*004982' "$pinned_file" &&
  ! grep -q '^user_round1_clear ' "$pinned_file"; then
  passed=1
fi
record 26 bonus_pin_replays_transfer "$passed" \
  "time_attack held/sound 3000 pins and no user_round1_clear pin" \
  "pins=$(grep -E '^(time_attack|user_round1_clear) ' "$pinned_file" | tr '\n' '|')"

# Control 27: a pin past its movie without trap-only-beyond fails the plan.
dir=$work/p3-s3-pin
tree=$dir/tree
copy_plan_tree "$tree"
printf '# frames: 600\n0 .\n' >"$tree/movies/known.txt"
printf 'known sound 600 e600\n' >"$tree/tests/infra/equal_frames.txt"
printf '# none\n' >"$tree/tests/ref_pictures/floors.txt"
printf 'known 600 600\n' >"$tree/tests/ref_pictures/floors_sound.txt"
printf '# no core\n' >"$dir/core.txt"
printf 'known sound 900 attract-loop trap UNKNOWN TARGET 03469C\n' >"$dir/pinned.txt"
(cd "$tree" && python3 tools/core_plan.py plan --seed 1 --core "$dir/core.txt" \
  --pinned "$dir/pinned.txt" --configs sound --out "$dir/plan.txt") >"$dir/out" 2>&1
rc=$?
last_line=$(tail -n 1 "$dir/out")
passed=0
if [ "$rc" -eq 1 ] && [ "$(wc -l <"$dir/out")" -eq 1 ] && grep -q '^FAIL:' "$dir/out"; then
  passed=1
fi
record 27 pin_past_movie_needs_marker "$passed" "one FAIL line with rc=1" \
  "rc=$rc last=\"${last_line}\""

# Control 28: losing 5 equal frames inside the movie is not paid by frames after it.
dir=$work/p3-s3-floor
scratch=$dir/scratch
copy_tools "$scratch/tools"
mkdir -p "$scratch/movies" "$dir/bin"
cp "$root/tests/infra/fake_capture.py" "$dir/bin/fake-ref"
cp "$root/tests/infra/fake_capture.py" "$dir/bin/fake-game"
chmod +x "$dir/bin/fake-ref" "$dir/bin/fake-game"
printf 'fake rom\n' >"$dir/rom.bin"
printf '# frames: 3000\n0 .\n' >"$scratch/movies/pinmovie.txt"
printf 'pinmovie 3000 3000\n' >"$dir/floors.txt"
printf 'pinmovie held 4000 3000 3000  # pinned trap-only-beyond\n' >"$dir/plan.txt"
(cd "$scratch" && FAKE_DIFF=3,7,11,15,19 python3 tools/ref_pictures.py \
  --game "$dir/bin/fake-game" --reference "$dir/bin/fake-ref" --rom "$dir/rom.bin" \
  --floors held="$dir/floors.txt" --work "$dir/work" --cache "$dir/cache" \
  --config held --plan "$dir/plan.txt") >"$dir/out" 2>"$dir/err"
rc=$?
result_line=$(grep '^pinmovie held: ' "$dir/out" | head -n 1)
passed=0
if [ "$rc" -ne 0 ] && grep -q '^FAIL: check-ref-pictures' "$dir/out" &&
  printf '%s\n' "$result_line" | grep -q 'movie=3000 equal=2995 (floor 3000) beyond=1000 no_trap=yes'; then
  passed=1
fi
record 28 beyond_pin_floor_own_frames "$passed" \
  "FAIL and movie=3000 equal=2995 beyond=1000 line" \
  "rc=$rc line=\"${result_line}\" last=\"$(tail -n 1 "$dir/out")\""

# Control 29: the idle past-movie pin carries the literal marker.
passed=0
if grep -Eq '^idle sound 20100 .*trap-only-beyond' "$root/tests/infra/pinned.txt"; then
  passed=1
fi
record 29 idle_pin_marked_beyond "$passed" "idle sound 20100 with trap-only-beyond" \
  "idle_line=\"$(grep '^idle ' "$root/tests/infra/pinned.txt" | head -n 1)\""

# Control 30: a failing sampled ref-pictures prints ready pin lines after FAIL.
dir=$work/p3-s6-pin
make_sampled_plan_tree "$dir"
tree=$dir/tree
plan=$dir/plan.txt
(cd "$tree" && python3 tools/core_plan.py plan --seed 1 --core "$dir/core.txt" \
  --pinned none --configs held,sound --sample-frames 2000 \
  --out "$plan") >"$dir/plan.err" 2>&1
run_fake_refpix "$tree" "$dir" "$plan" failpin 3
rc=$?
fail_no=$(grep -n '^FAIL:' "$dir/failpin.out" | head -n 1 | cut -d: -f1)
held_pin=$(grep -n '^pin: m1 held 20 ' "$dir/failpin.out" | head -n 1 | cut -d: -f1)
sound_pin=$(grep -n '^pin: m1 sound 20 ' "$dir/failpin.out" | head -n 1 | cut -d: -f1)
passed=0
if [ "$rc" -ne 0 ] && [ -n "$fail_no" ] && [ -n "$held_pin" ] && [ -n "$sound_pin" ] &&
  [ "$held_pin" -gt "$fail_no" ] && [ "$sound_pin" -gt "$fail_no" ]; then
  passed=1
fi
record 30 failing_prints_pin_lines "$passed" \
  "FAIL then pin lines for m1 held/sound 20" \
  "rc=$rc fail=$fail_no held=$held_pin sound=$sound_pin out=\"$(tail -n 3 "$dir/failpin.out" | tr '\n' '|')\""

# Control 31: core_plan.py pin appends once and refuses duplicates, unknown
# movies, and a past-map frame count without trap-only-beyond.
dir=$work/p3-s6-cmd
tree=$dir/tree
copy_plan_tree "$tree"
printf '# frames: 600\n0 .\n' >"$tree/movies/known.txt"
printf 'known held 600 e600\n' >"$tree/tests/infra/equal_frames.txt"
printf 'known 0 0\n' >"$tree/tests/ref_pictures/floors.txt"
printf '# none\n' >"$tree/tests/ref_pictures/floors_sound.txt"
printf '# pins\n' >"$tree/tests/infra/pinned.txt"
(cd "$tree" && python3 tools/core_plan.py pin known held 300 test trap reason) \
  >"$dir/append.out" 2>&1
rc1=$?
line1=$(grep -v '^#' "$tree/tests/infra/pinned.txt" | head -n 1)
(cd "$tree" && python3 tools/core_plan.py pin known held 300 another reason) \
  >"$dir/duplicate.out" 2>&1
rc2=$?
(cd "$tree" && python3 tools/core_plan.py pin ghost held 300 test trap) \
  >"$dir/unknown.out" 2>&1
rc3=$?
(cd "$tree" && python3 tools/core_plan.py pin known held 900 past map) \
  >"$dir/beyond.out" 2>&1
rc4=$?
count_lines=$(grep -vc '^#' "$tree/tests/infra/pinned.txt")
passed=0
if [ "$rc1" -eq 0 ] && [ "$line1" = "known held 300 test trap reason" ] &&
  [ "$rc2" -ne 0 ] && [ "$rc3" -ne 0 ] && [ "$rc4" -ne 0 ] &&
  [ "$count_lines" -eq 1 ]; then
  passed=1
fi
record 31 pin_command_appends_refuses "$passed" \
  "append once, duplicate/unknown/past-map refused, one pin line" \
  "rc=$rc1/$rc2/$rc3/$rc4 lines=$count_lines line1=\"${line1}\""

# Control 32: a planned prefix is served from the cached longer whole capture:
# the whole-movie entry holds the frames the prefix needs, so the prefix run has
# hit=1 and no captured= and prints the same result line as a fresh prefix capture.
dir=$work/c32
tree=$dir/tree
copy_tools "$tree/tools"
mkdir -p "$dir/bin" "$tree/movies" "$tree/tests/ref_pictures"
cp "$root/tests/infra/fake_capture.py" "$dir/bin/fake-ref"
cp "$root/tests/infra/fake_capture.py" "$dir/bin/fake-game"
chmod +x "$dir/bin/fake-ref" "$dir/bin/fake-game"
printf 'fake rom\n' >"$dir/rom.bin"
printf '# frames: 20\n0 .\n' >"$tree/movies/m1.txt"
printf 'm1 0 0\n' >"$tree/tests/ref_pictures/floors.txt"
printf 'm1 0 0\n' >"$tree/tests/ref_pictures/floors_sound.txt"
printf 'm1 held 10 8 8\n' >"$dir/plan.txt"
(
  cd "$tree" || exit 1
  FAKE_DIFF=3,7,15 python3 tools/ref_pictures.py --game "$dir/bin/fake-game" \
    --reference "$dir/bin/fake-ref" --rom "$dir/rom.bin" \
    --floors held=tests/ref_pictures/floors.txt \
    --floors sound=tests/ref_pictures/floors_sound.txt \
    --work "$dir/work-whole" --cache "$dir/cache"
) >"$dir/whole.out" 2>"$dir/whole.err"
whole_rc=$?
(
  cd "$tree" || exit 1
  FAKE_DIFF=3,7 python3 tools/ref_pictures.py --game "$dir/bin/fake-game" \
    --reference "$dir/bin/fake-ref" --rom "$dir/rom.bin" \
    --floors held=tests/ref_pictures/floors.txt \
    --floors sound=tests/ref_pictures/floors_sound.txt \
    --work "$dir/work-prefix" --cache "$dir/cache" \
    --config held --plan "$dir/plan.txt"
) >"$dir/prefix.out" 2>"$dir/prefix.err"
prefix_rc=$?
(
  cd "$tree" || exit 1
  FAKE_DIFF=3,7 python3 tools/ref_pictures.py --game "$dir/bin/fake-game" \
    --reference "$dir/bin/fake-ref" --rom "$dir/rom.bin" \
    --floors held=tests/ref_pictures/floors.txt \
    --floors sound=tests/ref_pictures/floors_sound.txt \
    --work "$dir/work-cold-prefix" --cache "$dir/cache-cold" \
    --config held --plan "$dir/plan.txt"
) >"$dir/cold-prefix.out" 2>"$dir/cold-prefix.err"
cold_rc=$?
prefix_result=$(grep '^m1 held: ' "$dir/prefix.out" | head -n 1)
cold_result=$(grep '^m1 held: ' "$dir/cold-prefix.out" | head -n 1)
prefix_captures=$(grep '^reference captures:' "$dir/prefix.err" | tail -n 1)
cold_captures=$(grep '^reference captures:' "$dir/cold-prefix.err" | tail -n 1)
key_args=$(grep -h '^args ' "$dir"/cache/*/*/key.txt | head -n 1)
passed=0
if [ "$whole_rc" -eq 0 ] && [ "$prefix_rc" -eq 0 ] && [ "$cold_rc" -eq 0 ] &&
  [ -n "$prefix_result" ] && [ "$prefix_result" = "$cold_result" ] &&
  grep -q 'hit=1' "$dir/prefix.err" && ! grep -q 'captured=' "$dir/prefix.err" &&
  grep -q 'captured=1' "$dir/cold-prefix.err" &&
  printf '%s\n' "$key_args" | grep -q -- '--frames 20 '; then
  passed=1
fi
record 32 prefix_from_longer_whole_capture "$passed" \
  "prefix hit=1 captured=0, same result line as fresh prefix capture, key frames=20" \
  "rc=$whole_rc/$prefix_rc/$cold_rc result=\"$prefix_result\" vs \"$cold_result\" ${prefix_captures:-no-prefix-line} ${cold_captures:-no-cold-line} key=\"$key_args\""

# Control 33: core_plan --range splits a floor by frame range and ref_pictures
# compares only that range; a tail range whose needed frames are missing from a
# cached whole-movie hashes entry captures in parallel, and a repeat is a hit.
dir=$work/c33
tree=$dir/tree
copy_tools "$tree/tools"
mkdir -p "$dir/bin" "$tree/movies" "$tree/tests/ref_pictures" "$dir/plan-tree/tools" "$dir/plan-tree/tests/infra" "$dir/plan-tree/tests/ref_pictures" "$dir/plan-tree/movies"
cp "$root/tests/infra/fake_capture.py" "$dir/bin/fake-ref"
cp "$root/tests/infra/fake_capture.py" "$dir/bin/fake-game"
chmod +x "$dir/bin/fake-ref" "$dir/bin/fake-game"
printf 'fake rom\n' >"$dir/rom.bin"
printf '# frames: 20\n0 .\n' >"$tree/movies/m1.txt"
printf 'm1 0 0\n' >"$tree/tests/ref_pictures/floors.txt"
printf 'm1 0 0\n' >"$tree/tests/ref_pictures/floors_sound.txt"
printf 'm1 held 10 8 8\n' >"$dir/early-plan.txt"
printf 'm1 held 20 9 10 10\n' >"$dir/late-plan.txt"
(
  cd "$tree" || exit 1
  FAKE_DIFF=3,7 python3 tools/ref_pictures.py --game "$dir/bin/fake-game" \
    --reference "$dir/bin/fake-ref" --rom "$dir/rom.bin" \
    --floors held=tests/ref_pictures/floors.txt --floors sound=tests/ref_pictures/floors_sound.txt \
    --work "$dir/work-early" --cache "$dir/cache" --config held --plan "$dir/early-plan.txt"
) >"$dir/early.out" 2>"$dir/early.err"
early_rc=$?
(
  cd "$tree" || exit 1
  FAKE_DIFF=3,7,15 python3 tools/ref_pictures.py --game "$dir/bin/fake-game" \
    --reference "$dir/bin/fake-ref" --rom "$dir/rom.bin" \
    --floors held=tests/ref_pictures/floors.txt --floors sound=tests/ref_pictures/floors_sound.txt \
    --work "$dir/work-late1" --cache "$dir/cache" --config held --plan "$dir/late-plan.txt"
) >"$dir/late1.out" 2>"$dir/late1.err"
late1_rc=$?
(
  cd "$tree" || exit 1
  FAKE_DIFF=3,7,15 python3 tools/ref_pictures.py --game "$dir/bin/fake-game" \
    --reference "$dir/bin/fake-ref" --rom "$dir/rom.bin" \
    --floors held=tests/ref_pictures/floors.txt --floors sound=tests/ref_pictures/floors_sound.txt \
    --work "$dir/work-late2" --cache "$dir/cache" --config held --plan "$dir/late-plan.txt"
) >"$dir/late2.out" 2>"$dir/late2.err"
late2_rc=$?
cp "$root/tools/core_plan.py" "$dir/plan-tree/tools/core_plan.py"
printf '# frames: 20\n0 .\n' >"$dir/plan-tree/movies/known.txt"
printf 'known held 20 e8 w2 e10\n' >"$dir/plan-tree/tests/infra/equal_frames.txt"
printf '# none\n' >"$dir/plan-tree/tests/ref_pictures/floors.txt"
printf '# none\n' >"$dir/plan-tree/tests/ref_pictures/floors_sound.txt"
printf 'known held 20\n' >"$dir/core.txt"
(cd "$dir/plan-tree" && python3 tools/core_plan.py plan --seed 1 --core "$dir/core.txt" \
  --pinned none --sample-frames 0 --configs held --range 0:10 --out "$dir/early-plan.txt") \
  >"$dir/early-plan.out" 2>&1
plan_early_rc=$?
(cd "$dir/plan-tree" && python3 tools/core_plan.py plan --seed 1 --core "$dir/core.txt" \
  --pinned none --sample-frames 0 --configs held --range 10:20 --out "$dir/late-plan.txt") \
  >"$dir/late-plan.out" 2>&1
plan_late_rc=$?
early_line=$(grep '^m1 held: ' "$dir/late1.out" | head -n 1)
late2_same=1
cmp -s "$dir/late1.out" "$dir/late2.out" && late2_same=0
plan_early_line=$(grep '^known ' "$dir/early-plan.txt" | head -n 1 | awk '{print $1,$2,$3,$4,$5}')
plan_late_line=$(grep '^known ' "$dir/late-plan.txt" | head -n 1 | awk '{print $1,$2,$3,$4,$5,$6}')
passed=0
if [ "$early_rc" -eq 0 ] && [ "$late1_rc" -eq 0 ] && [ "$late2_rc" -eq 0 ] &&
  [ "$late2_same" -eq 0 ] && grep -q 'captured=1' "$dir/late1.err" &&
  grep -q 'frames-missing-range=1' "$dir/late1.err" &&
  grep -q 'hit=1' "$dir/late2.err" && ! grep -q 'captured=' "$dir/late2.err" &&
  grep -q 'PASS: check-ref-pictures held=m1:9/10' "$dir/late1.out" &&
  grep -q 'range=10-20' "$dir/late1.out" &&
  [ "$plan_early_rc" -eq 0 ] && [ "$plan_late_rc" -eq 0 ] &&
  [ "$plan_early_line" = "known held 10 8 10" ] &&
  [ "$plan_late_line" = "known held 20 10 10 10" ]; then
  passed=1
fi
record 33 range_plan_partial_capture "$passed" \
  "ranges plan 8/10 + 10/10, partial capture then hit, result 9/10" \
  "rc=$early_rc/$late1_rc/$late2_rc result=\"$early_line\" plans=\"$plan_early_line\" / \"$plan_late_line\""

if [ "$failed" -gt 0 ]; then
  echo "FAIL: check-capture-cache-controls controls=$controls failed=$failed"
  exit 1
fi
echo "PASS: check-capture-cache-controls controls=$controls"
