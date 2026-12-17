#!/usr/bin/env bash
# check-build-id: the trap report's build identity is build/build-id.txt beside
# the binary, refreshed at make parse time; a commit changes that file without
# compiling an object or linking a binary, and a report written after it has it.
set -uo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
base="$root/build/work/build-id-control"
repo="$base/repo"
wt="$base/wt"
control_base="$base/control"
control_repo="$control_base/repo"
control_wt="$control_base/wt"
cases=0
failures=0
fault_state="not-run"
target="build/trap-report-probe"
log="$base/make.log"
main_side=""
main_line=""
main_mtime=""
main_sha=""

ok_case() { cases=$((cases + 1)); echo "ok $1"; }
fail_case() { failures=$((failures + 1)); echo "FAIL: check-build-id $*"; }
mtime() { stat -c '%y' "$1"; }
sha() { sha256sum "$1" | cut -d' ' -f1; }
make_in() { local dir="$1"; shift; make --no-print-directory -C "$dir" "$@"; }
side_of() { printf '%s\n' "$1/build/build-id.txt"; }
side_line() { head -n 1 "$1"; }

create_repo() {
  local dir="$1" tool_kind="$2"
  mkdir -p "$dir/src/platform" "$dir/tools" "$dir/db" "$dir/build/gen"
  git -C "$dir" init -q
  git -C "$dir" symbolic-ref HEAD refs/heads/main
  git -C "$dir" config user.name "check-build-id"
  git -C "$dir" config user.email "check-build-id@example.invalid"
  git -C "$dir" config commit.gpgsign false
  printf 'edge one\nedge two\nedge three\n' >"$dir/db/indirect.txt"
  cp "$root/src/platform/trap_report.c" "$dir/src/platform/trap_report.c"
  cp "$root/build/gen/names.h" "$dir/build/gen/names.h"
  if [ "$tool_kind" = fault ]; then
    python3 - "$root/tools/build-id.py" "$dir/tools/build-id.py" "$control_repo" <<'PY'
import sys
source, destination, main_repo = sys.argv[1:]
text = open(source, encoding="utf-8").read()
old = '["git", "rev-parse", "--short", "HEAD"]'
new = '["git", "-C", %r, "rev-parse", "--short", "HEAD"]' % main_repo
if old not in text:
    sys.exit(1)
open(destination, "w", encoding="utf-8").write(text.replace(old, new, 1))
PY
    [ $? -eq 0 ] || return 1
  else
    cp "$root/tools/build-id.py" "$dir/tools/build-id.py"
  fi
  cat >"$dir/probe.c" <<'EOF'
#include "trap_report.h"
#include "bus.h"
#include "hw.h"
#include "m68k.h"
#include "session.h"
#include "trap_log.h"
#include <stdint.h>
#include <stdio.h>

uint8_t rom[ROM_MAX];
uint32_t rom_size;
uint8_t ram[0x10000];
unsigned hw_frame;
const struct m68k_func m68k_functab[] = {{0, 0}};
const unsigned m68k_functab_len = 0;
struct m68k_transfer m68k_transfers[M68K_TRANSFERS];
unsigned m68k_transfer_count;
void (*m68k_trap_hook)(struct cpu *c, const char *line);
const char *session_movie_path(void) { return 0; }
int session_binary_directory(char *dir, size_t size, const char *leaf)
{
  return snprintf(dir, size, "build/%s", leaf) < (int)size;
}
int session_note_report(const char *path) { (void)path; return 1; }
void session_keep_newest(const char *dir, const char *suffix) { (void)dir; (void)suffix; }

int main(int argc, char **argv)
{
  struct cpu c = {0};
  trap_report_begin(0, argc > 1 ? argv[1] : "build/work/probe");
  m68k_trap_hook(&c, "UNKNOWN TARGET 004C4C from 006C8E kind j");
  return 0;
}
EOF
  cat >"$dir/Makefile" <<EOF
BUILD := build
GAME_OBJDIR := \$(BUILD)/game-obj
GAME_TRACE_OBJDIR := \$(BUILD)/game-obj-trace
CC := clang
include $root/mk/trap_report.mk

\$(BUILD)/gen/names.h:
	@mkdir -p \$(dir \$@)
	@cp $root/build/gen/names.h \$@
PROBE_CFLAGS := -O1 -g -I$root/src/platform -I\$(BUILD)/gen
\$(BUILD)/trap-report.o: src/platform/trap_report.c \$(BUILD)/gen/names.h db/indirect.txt
	@mkdir -p \$(dir \$@)
	\$(CC) \$(PROBE_CFLAGS) -DTRAP_REPORT_DB_EDGES=\$(TRAP_REPORT_DB_EDGES) -c \$< -o \$@
\$(BUILD)/probe.o: probe.c
	@\$(CC) \$(PROBE_CFLAGS) -c \$< -o \$@
\$(BUILD)/trap-report-probe: \$(BUILD)/probe.o \$(BUILD)/trap-report.o
	\$(CC) -g \$^ -o \$@
EOF
  git -C "$dir" add Makefile probe.c src/platform/trap_report.c tools/build-id.py db/indirect.txt
  git -C "$dir" commit -q -m initial
}

main_same() {
  [ -f "$main_side" ] && [ "$(side_line "$main_side")" = "$main_line" ] &&
    [ "$(mtime "$main_side")" = "$main_mtime" ] && [ "$(sha "$main_side")" = "$main_sha" ]
}

case_a() {
  local side short sm om pm bm os ps bs
  side="$(side_of "$repo")"
  if ! make_in "$repo" "$target" >"$log" 2>&1; then
    fail_case "a: first make failed: $(tail -n 3 "$log" | tr '\n' ' ')"
    return
  fi
  short="$(git -C "$repo" rev-parse --short HEAD)"
  if [ ! -f "$side" ] || [ "$(side_line "$side")" != "commit $short at build time" ]; then
    fail_case "a: build-id.txt does not carry commit $short"
    return
  fi
  if [ ! -f "$repo/build/trap-report.o" ] || [ ! -f "$repo/build/probe.o" ] || [ ! -x "$repo/$target" ]; then
    fail_case "a: first make did not build the probe objects and binary"
    return
  fi
  sm="$(mtime "$side")" om="$(mtime "$repo/build/trap-report.o")"
  pm="$(mtime "$repo/build/probe.o")" bm="$(mtime "$repo/$target")"
  os="$(sha "$repo/build/trap-report.o")" ps="$(sha "$repo/build/probe.o")" bs="$(sha "$repo/$target")"
  sleep 1
  if ! make_in "$repo" "$target" >"$log" 2>&1; then
    fail_case "a: second make failed"
  elif [ "$(mtime "$side")" != "$sm" ] || [ "$(mtime "$repo/build/trap-report.o")" != "$om" ] ||
       [ "$(mtime "$repo/build/probe.o")" != "$pm" ] || [ "$(mtime "$repo/$target")" != "$bm" ]; then
    fail_case "a: second make rewrote build-id.txt, an object or the binary"
  elif [ "$(sha "$repo/build/trap-report.o")" != "$os" ] || [ "$(sha "$repo/build/probe.o")" != "$ps" ] ||
       [ "$(sha "$repo/$target")" != "$bs" ]; then
    fail_case "a: second make changed an object or the binary"
  elif ! make_in "$repo" -q "$target"; then
    fail_case "a: make -q $target is out of date after a no-op make"
  else
    ok_case "a: first make writes build-id.txt; a second make rewrites nothing and -q is quiet"
  fi
}

case_b() {
  local side sm om bm os bs
  side="$(side_of "$repo")"
  sm="$(mtime "$side")" om="$(mtime "$repo/build/trap-report.o")" bm="$(mtime "$repo/$target")"
  os="$(sha "$repo/build/trap-report.o")" bs="$(sha "$repo/$target")"
  sleep 1
  git -C "$repo" branch t3/x
  if ! make_in "$repo" "$target" >"$log" 2>&1; then
    fail_case "b: make after git branch t3/x failed"
  elif [ "$(mtime "$side")" != "$sm" ] || [ "$(mtime "$repo/build/trap-report.o")" != "$om" ] ||
       [ "$(mtime "$repo/$target")" != "$bm" ]; then
    fail_case "b: git branch t3/x changed build-id.txt, an object or the binary"
  elif [ "$(sha "$repo/build/trap-report.o")" != "$os" ] || [ "$(sha "$repo/$target")" != "$bs" ]; then
    fail_case "b: git branch t3/x changed an object or the binary"
  elif grep -q clang "$log"; then
    fail_case "b: make after git branch t3/x compiled or linked"
  elif ! make_in "$repo" -q "$target"; then
    fail_case "b: make -q $target is out of date after git branch t3/x"
  else
    ok_case "b: a branch under refs/heads/t3 changes nothing"
  fi
}

case_c() {
  local side old_line old_sm old_om old_pm old_bm old_os old_ps old_bs new_short report_build
  side="$(side_of "$repo")"
  old_line="$(side_line "$side")"
  old_sm="$(mtime "$side")" old_om="$(mtime "$repo/build/trap-report.o")"
  old_pm="$(mtime "$repo/build/probe.o")" old_bm="$(mtime "$repo/$target")"
  old_os="$(sha "$repo/build/trap-report.o")" old_ps="$(sha "$repo/build/probe.o")" old_bs="$(sha "$repo/$target")"
  sleep 1
  git -C "$repo" commit -q --allow-empty -m "empty commit"
  new_short="$(git -C "$repo" rev-parse --short HEAD)"
  if ! make_in "$repo" "$target" >"$log" 2>&1; then
    fail_case "c: make after the empty commit failed: $(tail -n 3 "$log" | tr '\n' ' ')"
  elif [ "$(side_line "$side")" = "$old_line" ] || [ "$(side_line "$side")" != "commit $new_short at build time" ]; then
    fail_case "c: build-id.txt did not change to commit $new_short"
  elif grep -q clang "$log"; then
    fail_case "c: make after the empty commit compiled or linked: $(grep clang "$log" | head -n 2 | tr '\n' ' ')"
  elif [ "$(mtime "$side")" = "$old_sm" ] || [ "$(mtime "$repo/build/trap-report.o")" != "$old_om" ] ||
       [ "$(mtime "$repo/build/probe.o")" != "$old_pm" ] || [ "$(mtime "$repo/$target")" != "$old_bm" ]; then
    fail_case "c: make after the commit did not leave objects and binary untouched"
  elif [ "$(sha "$repo/build/trap-report.o")" != "$old_os" ] || [ "$(sha "$repo/build/probe.o")" != "$old_ps" ] ||
       [ "$(sha "$repo/$target")" != "$old_bs" ]; then
    fail_case "c: make after the commit changed an object or the binary"
  elif ! make_in "$repo" -q "$target"; then
    fail_case "c: make -q $target is out of date after the commit"
  else
    mkdir -p "$repo/work"
    if ! "$repo/$target" "$repo/work/report" >/dev/null 2>"$base/probe.err"; then
      fail_case "c: trap-report probe failed: $(tail -n 2 "$base/probe.err" | tr '\n' ' ')"
    elif [ ! -f "$repo/work/report.trap" ]; then
      fail_case "c: probe wrote no trap report"
    else
      report_build="$(sed -n 's/^build: //p' "$repo/work/report.trap" | head -n 1)"
      if [ "$report_build" != "$(side_line "$side")" ] || [ "$report_build" != "commit $new_short at build time" ]; then
        fail_case "c: trap report build '$report_build', side file '$(side_line "$side")'"
      else
        ok_case "c: an empty commit changes build-id.txt, compiles and links nothing, and the trap report carries commit $new_short"
      fi
    fi
  fi
}

case_d() {
  local side old_line old_sm old_obj old_bin edges
  side="$(side_of "$repo")"
  old_line="$(side_line "$side")"
  old_sm="$(mtime "$side")"
  old_obj="$(sha "$repo/build/trap-report.o")"
  old_bin="$(sha "$repo/$target")"
  sleep 1
  printf 'edge four\n' >>"$repo/db/indirect.txt"
  if ! make_in "$repo" "$target" >"$log" 2>&1; then
    fail_case "d: make after the database change failed"
  elif [ "$(side_line "$side")" != "$old_line" ] || [ "$(mtime "$side")" != "$old_sm" ]; then
    fail_case "d: database change changed build-id.txt"
  elif [ "$(sha "$repo/build/trap-report.o")" = "$old_obj" ] || [ "$(sha "$repo/$target")" = "$old_bin" ]; then
    fail_case "d: database change did not recompile trap_report.o and relink the probe"
  elif ! "$repo/$target" "$repo/work/report2" >/dev/null 2>"$base/probe2.err"; then
    fail_case "d: trap-report probe failed after database change"
  else
    edges="$(sed -n 's/^db edges: //p' "$repo/work/report2.trap" | head -n 1)"
    if [ "$edges" != "4" ]; then
      fail_case "d: report db edges '$edges', want 4"
    elif ! make_in "$repo" -q "$target"; then
      fail_case "d: make -q $target is out of date after the database build"
    else
      ok_case "d: a database change updates the report db edges without touching build-id.txt"
    fi
  fi
}

case_e_worktree() {
  local side wt_side wt_short sm om pm bm os ps bs old_line new_short
  main_side="$(side_of "$repo")"
  main_line="$(side_line "$main_side")"
  main_mtime="$(mtime "$main_side")"
  main_sha="$(sha "$main_side")"
  if ! git -C "$repo" worktree add -q -b wt-base "$wt" >"$base/wt-add.log" 2>&1; then
    fail_case "e(a): git worktree add failed: $(tail -n 3 "$base/wt-add.log" | tr '\n' ' ')"
    return
  fi
  main_same || { fail_case "e(a): main checkout side file changed by git worktree add"; return; }
  if ! make_in "$wt" "$target" >"$log" 2>&1; then
    fail_case "e(b): first make in linked worktree failed: $(tail -n 3 "$log" | tr '\n' ' ')"
    return
  fi
  wt_side="$(side_of "$wt")"
  wt_short="$(git -C "$wt" rev-parse --short HEAD)"
  if [ ! -f "$wt_side" ] || [ "$(side_line "$wt_side")" != "commit $wt_short at build time" ]; then
    fail_case "e(b): linked worktree build-id.txt is not commit $wt_short at build time"
    return
  fi
  if [ ! -f "$wt/build/trap-report.o" ] || [ ! -f "$wt/build/probe.o" ] || [ ! -x "$wt/$target" ]; then
    fail_case "e(b): first make in linked worktree did not build the probe objects and binary"
    return
  fi
  main_same || { fail_case "e(b): main checkout side file changed during first make in linked worktree"; return; }
  sm="$(mtime "$wt_side")" om="$(mtime "$wt/build/trap-report.o")"
  pm="$(mtime "$wt/build/probe.o")" bm="$(mtime "$wt/$target")"
  os="$(sha "$wt/build/trap-report.o")" ps="$(sha "$wt/build/probe.o")" bs="$(sha "$wt/$target")"
  sleep 1
  if ! make_in "$wt" "$target" >"$log" 2>&1; then
    fail_case "e(c): second make in linked worktree failed"
    return
  elif [ "$(mtime "$wt_side")" != "$sm" ] || [ "$(mtime "$wt/build/trap-report.o")" != "$om" ] ||
       [ "$(mtime "$wt/build/probe.o")" != "$pm" ] || [ "$(mtime "$wt/$target")" != "$bm" ]; then
    fail_case "e(c): second make in linked worktree rewrote build-id.txt, an object or the binary"
    return
  elif [ "$(sha "$wt/build/trap-report.o")" != "$os" ] || [ "$(sha "$wt/build/probe.o")" != "$ps" ] ||
       [ "$(sha "$wt/$target")" != "$bs" ]; then
    fail_case "e(c): second make in linked worktree changed an object or the binary"
    return
  elif grep -q clang "$log"; then
    fail_case "e(c): second make in linked worktree compiled or linked"
    return
  elif ! make_in "$wt" -q "$target"; then
    fail_case "e(c): make -q $target is out of date after a no-op make in linked worktree"
    return
  fi
  main_same || { fail_case "e(c): main checkout side file changed during no-op make in linked worktree"; return; }
  sm="$(mtime "$wt_side")" om="$(mtime "$wt/build/trap-report.o")"
  bm="$(mtime "$wt/$target")" os="$(sha "$wt/build/trap-report.o")" bs="$(sha "$wt/$target")"
  sleep 1
  git -C "$wt" branch t3/wt
  if ! make_in "$wt" "$target" >"$log" 2>&1; then
    fail_case "e(d): make after branch in linked worktree failed"
    return
  elif [ "$(mtime "$wt_side")" != "$sm" ] || [ "$(mtime "$wt/build/trap-report.o")" != "$om" ] ||
       [ "$(mtime "$wt/$target")" != "$bm" ] || [ "$(sha "$wt/build/trap-report.o")" != "$os" ] ||
       [ "$(sha "$wt/$target")" != "$bs" ]; then
    fail_case "e(d): git branch t3/wt in linked worktree changed build-id.txt, an object or the binary"
    return
  elif grep -q clang "$log"; then
    fail_case "e(d): make after branch in linked worktree compiled or linked"
    return
  elif ! make_in "$wt" -q "$target"; then
    fail_case "e(d): make -q $target is out of date after a branch in linked worktree"
    return
  fi
  main_same || { fail_case "e(d): main checkout side file changed during branch in linked worktree"; return; }
  old_line="$(side_line "$wt_side")"
  om="$(mtime "$wt/build/trap-report.o")" pm="$(mtime "$wt/build/probe.o")"
  bm="$(mtime "$wt/$target")" os="$(sha "$wt/build/trap-report.o")"
  ps="$(sha "$wt/build/probe.o")" bs="$(sha "$wt/$target")"
  sleep 1
  git -C "$wt" commit -q --allow-empty -m "worktree commit"
  new_short="$(git -C "$wt" rev-parse --short HEAD)"
  if ! make_in "$wt" "$target" >"$log" 2>&1; then
    fail_case "e(e): make after commit in linked worktree failed: $(tail -n 3 "$log" | tr '\n' ' ')"
    return
  elif [ "$(side_line "$wt_side")" = "$old_line" ] || [ "$(side_line "$wt_side")" != "commit $new_short at build time" ]; then
    fail_case "e(e): commit in linked worktree did not change build-id.txt to commit $new_short"
    return
  elif grep -q clang "$log"; then
    fail_case "e(e): make after commit in linked worktree compiled or linked: $(grep clang "$log" | head -n 2 | tr '\n' ' ')"
    return
  elif [ "$(mtime "$wt/build/trap-report.o")" != "$om" ] || [ "$(mtime "$wt/build/probe.o")" != "$pm" ] ||
       [ "$(mtime "$wt/$target")" != "$bm" ] || [ "$(sha "$wt/build/trap-report.o")" != "$os" ] ||
       [ "$(sha "$wt/build/probe.o")" != "$ps" ] || [ "$(sha "$wt/$target")" != "$bs" ]; then
    fail_case "e(e): make after commit in linked worktree changed an object or the binary"
    return
  elif ! make_in "$wt" -q "$target"; then
    fail_case "e(e): make -q $target is out of date after the commit in the linked worktree"
    return
  fi
  main_same || { fail_case "e(e): main checkout side file changed by the commit in the linked worktree"; return; }
  ok_case "e: linked worktree: add, first make, no-op, branch and commit update its side file, compile/link nothing after the commit, -q quiet, main side file unchanged"
}

control_worktree_fault() {
  local c_base c_new c_main actual expected
  if ! create_repo "$control_repo" fault; then
    fail_case "control: could not create fault repository"
    return
  fi
  if ! grep -q -- "$control_repo" "$control_repo/tools/build-id.py"; then
    fail_case "control: planted fault flag not in the id tool"
    return
  fi
  if ! git -C "$control_repo" worktree add -q -b fault-base "$control_wt" >"$control_base/wt-add.log" 2>&1; then
    fail_case "control: git worktree add failed"
    return
  fi
  if ! make_in "$control_wt" "$target" >"$control_base/first.log" 2>&1; then
    fail_case "control: first make in fault worktree failed"
    return
  fi
  c_base="$(git -C "$control_wt" rev-parse --short HEAD)"
  if [ "$(side_line "$(side_of "$control_wt")")" != "commit $c_base at build time" ]; then
    fail_case "control: planted fault broke the first worktree side file"
    return
  fi
  git -C "$control_wt" commit -q --allow-empty -m "worktree commit"
  c_new="$(git -C "$control_wt" rev-parse --short HEAD)"
  c_main="$(git -C "$control_repo" rev-parse --short HEAD)"
  if [ "$c_new" = "$c_main" ]; then
    fail_case "control: worktree commit did not change the worktree id"
    return
  fi
  if ! make_in "$control_wt" "$target" >"$control_base/commit.log" 2>&1; then
    fail_case "control: make after fault worktree commit failed"
    return
  fi
  actual="$(side_line "$(side_of "$control_wt")")"
  expected="commit $c_new at build time"
  if [ "$actual" = "$expected" ]; then
    fail_case "control: planted fault was not caught (side file '$actual')"
    return
  fi
  if [ "$actual" != "commit $c_main at build time" ]; then
    fail_case "control: planted fault wrote '$actual', expected main commit '$c_main'"
    return
  fi
  fault_state="caught"
  echo "ok planted linked-worktree fault caught: tool reads main checkout commit $c_main while worktree is commit $c_new; side file '$actual' differs from '$expected'"
}

run_case() {
  local label="$1" function="$2"
  if [ "$failures" -ne 0 ]; then
    echo "not run case $label: earlier failure"
    return 1
  fi
  "$function"
}

rm -rf "$base"
if ! create_repo "$repo" main; then
  echo "FAIL: check-build-id could not create scratch repository"
  exit 1
fi

run_case a case_a
run_case b case_b
run_case c case_c
run_case d case_d
run_case e case_e_worktree
if [ "$failures" -eq 0 ] && [ "$cases" -eq 5 ]; then
  control_worktree_fault
else
  echo "not run control planted linked-worktree fault: earlier failure"
fi

if [ "$failures" -eq 0 ] && [ "$cases" -eq 5 ] && [ "$fault_state" = caught ]; then
  echo "PASS: check-build-id cases=$cases side_file=build/build-id.txt relinked_after_commit=0 report_equals_side_file=yes worktree_fault=caught"
  exit 0
fi
echo "FAIL: check-build-id failures=$failures cases=$cases worktree_fault=$fault_state"
exit 1
