#!/usr/bin/env bash
# check-trap-report: a real trap of the real game, provoked by binaries whose
# function table lacks one target (the database in the checkout is untouched),
# its report, the replay of its session, and trap-to-db on a scratch copy of
# the database without the matching edge.
set -uo pipefail

headless="$1" sdl="$2" real_headless="$3" rom="$4" movie="$5" work="$6" db="$7" tool="$8"
edge_kind="$9" edge_site="${10}" edge_target="${11}"
removed="$edge_kind $edge_site $edge_target"
trap_line="UNKNOWN TARGET $edge_target from $edge_site kind $edge_kind"
checks=0

fail() { echo "FAIL: check-trap-report $*"; exit 1; }
ok() { checks=$((checks + 1)); echo "ok $*"; }
field() { sed -n "s/^$1: //p" "$2" | head -n 1; }

rm -rf "$work/db" "$work/sessions" "$work/no-side" "$work/movies" "$work/replay" "$work/replay.trap" \
  "$work/regression" "$work/regression.trap" "$work/real" "$work/traps" "$work"/*.out "$work"/*.err
mkdir -p "$work/db" "$work/movies"
cp "$db"/* "$work/db/" 2>/dev/null
grep -qx "$removed" "$db/indirect.txt" || fail "the edge to remove, $removed, is not in $db/indirect.txt"
grep -vx "$removed" "$db/indirect.txt" >"$work/db/indirect.txt"
cmp -s "$work/db/indirect.txt" "$db/indirect.txt" && fail "removing $removed changed nothing"

# 1. The SDL binary (dummy drivers, the movie injected as key events) runs into the trap.
SDL_INPUT_MOVIE="$movie" "$sdl" --rom "$rom" --session-dir "$work/sessions" --frames 0 \
  >"$work/sdl.out" 2>"$work/sdl.err"
status=$?
[ "$status" = 3 ] || fail "the SDL run exited $status, expected 3 (trap); last lines: $(tail -n 3 "$work/sdl.err")"
grep -qx "$trap_line" "$work/sdl.err" || fail "the SDL run did not print '$trap_line'"
session=$(ls "$work/sessions"/*.movie 2>/dev/null | head -n 1)
[ -n "$session" ] || fail "no session file in $work/sessions"
report="${session%.movie}.trap"
[ -f "$report" ] || fail "no report $report next to the session"
exit_line=$(tail -n 1 "$work/sdl.err")
expected_exit="ristar: exit: TRAP $trap_line; inputs recorded in $session; report in $report"
[ "$exit_line" = "$expected_exit" ] || fail "last line '$exit_line', expected '$expected_exit'"
ok "sdl-trap: status 3, '$trap_line', exit line names the session and the report"

# 2. The report's fields.
[ "$(head -n 1 "$report")" = "# ristar trap report" ] || fail "the report's first line is not '# ristar trap report'"
[ "$(field trap "$report")" = "$trap_line" ] || fail "report trap: '$(field trap "$report")', expected '$trap_line'"
[ "$(field site "$report")" = "$edge_site" ] || fail "report site: $(field site "$report")"
[ "$(field target "$report")" = "$edge_target" ] || fail "report target: $(field target "$report")"
[ "$(field kind "$report")" = "$edge_kind" ] || fail "report kind: $(field kind "$report")"
frame=$(field frame "$report")
recorded=$(sed -n 's/^# frames: //p' "$session")
[ -n "$frame" ] && [ "$frame" = "$recorded" ] ||
  fail "report frame '$frame' is not the session's completed frame count '$recorded'"
[ "$(field session "$report")" = "$(realpath "$session")" ] || fail "report session: $(field session "$report")"
side="$(dirname "$sdl")/build-id.txt"
[ -f "$side" ] || fail "no build-id.txt beside $sdl"
side_line=$(head -n 1 "$side")
[ -n "$side_line" ] || fail "empty side file $side"
build=$(field build "$report")
[ "$build" = "$side_line" ] || fail "report build identity: '$build', side file '$side_line'"
functions=$(field functions "$report")
[ "$functions" -gt 1000 ] 2>/dev/null || fail "report functions: '$functions'"
[ "$(field 'db edges' "$report")" = "$(grep -c . "$db/indirect.txt")" ] ||
  fail "report db edges $(field 'db edges' "$report"), $db/indirect.txt has $(grep -c . "$db/indirect.txt")"
grep -Eq '^scene: scene_id FFE57D=[0-9A-F]{2} scene_act FFE5A2=[0-9A-F]{2} scene_loaded_id FFE5BE=[0-9A-F]{2}$' "$report" ||
  fail "report scene line: $(grep '^scene:' "$report")"
grep -Eq "^  pc $edge_target  sr [0-9A-F]{4}\$" "$report" || fail "report pc line: $(grep '^  pc' "$report")"
grep -Eq '^  d0 [0-9A-F]{8} d1' "$report" && grep -Eq '^  a0 [0-9A-F]{8} .* a7 [0-9A-F]{8}$' "$report" ||
  fail "report registers"
grep -Eq '^  [0-9A-F]{6}:[0-9A-F]{8}( [0-9A-F]{6}:[0-9A-F]{8}){7}$' "$report" || fail "report stack line"
transfers=$(sed -n '/^transfers/,$p' "$report" | tail -n +2)
[ "$(printf '%s\n' "$transfers" | grep -c .)" = 32 ] || fail "report has $(printf '%s\n' "$transfers" | grep -c .) transfers, expected 32"
[ "$(printf '%s\n' "$transfers" | tail -n 1)" = "  $edge_kind $edge_site -> $edge_target" ] ||
  fail "the last transfer is '$(printf '%s\n' "$transfers" | tail -n 1)', expected the trapping one"
ok "report: trap, site, target, kind, frame $frame = session frames, session, build '$build', functions $functions, db edges, scene, registers, stack, 32 transfers ending with the trap"

# 2b. Without the side file the report names the unknown fallback and the game still writes the report.
mv "$side" "$side.away"
SDL_INPUT_MOVIE="$movie" "$sdl" --rom "$rom" --session-dir "$work/no-side" --frames 0 \
  >"$work/noside.out" 2>"$work/noside.err"
status=$?
mv "$side.away" "$side"
[ "$status" = 3 ] || fail "the run without side file exited $status, expected 3: $(tail -n 3 "$work/noside.err")"
nosession=$(ls "$work/no-side"/*.movie 2>/dev/null | head -n 1)
[ -n "$nosession" ] || fail "no session file in $work/no-side"
noreport="${nosession%.movie}.trap"
[ -f "$noreport" ] || fail "the game wrote no report without the side file"
unknown="unknown (no build-id.txt beside the binary)"
nobuild=$(field build "$noreport")
[ "$nobuild" = "$unknown" ] || fail "report build without side file: '$nobuild', expected '$unknown'"
ok "moved side file: report build '$unknown' and the game still wrote the report"

# 3. The headless replay of the session traps in the same frame with the same state; its report is next to --out.
"$headless" --rom "$rom" --movie "$session" --frames $((frame + 100)) --out "$work/replay" \
  >"$work/replay.out" 2>"$work/replay.err"
status=$?
[ "$status" = 3 ] || fail "the replay exited $status, expected 3"
[ "$(head -n 1 "$work/replay.err")" = "$trap_line" ] || fail "the replay printed '$(head -n 1 "$work/replay.err")'"
[ -f "$work/replay.trap" ] || fail "the replay wrote no $work/replay.trap"
grep -qx "ristar: trap report written to $work/replay.trap" "$work/replay.err" || fail "the replay did not name its report"
[ "$(field frame "$work/replay.trap")" = "$frame" ] || fail "the replay trapped in frame $(field frame "$work/replay.trap"), the session in $frame"
diff <(grep -v '^session: \|^movie kind: \|^binary: ' "$report") \
  <(grep -v '^session: \|^movie kind: \|^binary: ' "$work/replay.trap") >"$work/replay.diff" ||
  fail "the replay's report differs from the session's: $(head -n 4 "$work/replay.diff" | tr '\n' ' ')"
ok "replay: same trap in frame $frame, report next to --out equal in every field but the movie and binary"

# 4. Without a session or --out the report goes to traps/ next to the binary.
traps_dir="$(realpath "$(dirname "$headless")")/traps"
"$headless" --rom "$rom" --movie "$session" --frames $((frame + 100)) >/dev/null 2>"$work/bare.err"
named=$(sed -n 's/^ristar: trap report written to //p' "$work/bare.err")
[ -n "$named" ] && [ "$(dirname "$named")" = "$traps_dir" ] && [ -f "$named" ] ||
  fail "without --out the report is '$named', expected a file in $traps_dir"
ok "bare headless: report in traps/ next to the binary ($(basename "$named"))"

# 5. trap-to-db proposes exactly the removed edge and writes nothing.
python3 "$tool" "$report" --db "$work/db" --movies "$work/movies" >"$work/dry.out" 2>&1 ||
  fail "trap-to-db failed: $(tail -n 3 "$work/dry.out")"
proposed=$(grep -E '^[jcv] [0-9A-F]{6} [0-9A-F]{6}$' "$work/dry.out")
[ "$proposed" = "$removed" ] || fail "trap-to-db proposed '$proposed', the removed edge is '$removed'"
grep -vx "$removed" "$db/indirect.txt" | cmp -s - "$work/db/indirect.txt" || fail "the dry run changed the scratch database"
[ -z "$(ls "$work/movies")" ] || fail "the dry run wrote $(ls "$work/movies")"
ok "trap-to-db: proposes '$proposed', writes nothing without APPLY"

# 6. With APPLY the scratch database is the checkout's again and the regression movie replays to the trap.
python3 "$tool" "$report" --db "$work/db" --movies "$work/movies" --apply >"$work/apply.out" 2>&1 ||
  fail "trap-to-db --apply failed: $(tail -n 3 "$work/apply.out")"
cmp -s "$work/db/indirect.txt" "$db/indirect.txt" || fail "after APPLY the scratch indirect.txt differs from $db/indirect.txt"
regression=$(ls "$work/movies"/*.txt 2>/dev/null | head -n 1)
[ -n "$regression" ] || fail "APPLY wrote no regression movie"
last=$(grep -E '^[0-9]+ ' "$regression" | tail -n 1 | cut -d' ' -f1)
[ "$last" -le $((frame + 300)) ] || fail "the regression movie runs to frame $last, past $((frame + 300))"
grep -q '^#.*/' "$regression" && fail "the regression movie's comments hold a path: $(grep '^#.*/' "$regression" | head -n 1)"
"$headless" --rom "$rom" --movie "$regression" --frames $((frame + 300)) --out "$work/regression" \
  >/dev/null 2>"$work/regression.err"
[ "$(field frame "$work/regression.trap" 2>/dev/null)" = "$frame" ] && grep -qx "$trap_line" "$work/regression.err" ||
  fail "the regression movie did not trap in frame $frame"
"$real_headless" --rom "$rom" --movie "$regression" --frames $((frame + 300)) --out "$work/real" >/dev/null 2>"$work/real.err" ||
  fail "the shipped headless binary stopped on the regression movie: $(head -n 1 "$work/real.err")"
ok "APPLY: scratch indirect.txt equals the checkout's, regression movie ($(basename "$regression")) traps in frame $frame with the edge missing and runs $((frame + 300)) frames with it"

# 7. Negative control: a report whose site is changed must not yield the removed edge.
sed "s/^trap: .*/trap: UNKNOWN TARGET $edge_target from 000000 kind $edge_kind/" "$report" >"$work/altered.trap"
python3 "$tool" "$work/altered.trap" --db "$work/db" --movies "$work/movies" >"$work/altered.out" 2>&1
grep -qx "$removed" "$work/altered.out" && fail "negative control: an altered report still yields '$removed'"
ok "negative control: a report with another site does not yield '$removed'"

echo "PASS: check-trap-report checks=$checks trap_frame=$frame edge='$removed'"
