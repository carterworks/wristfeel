#!/usr/bin/env bash
# check-build-id: the trap report's build identity follows commits and the
# database, ignores branch creates under refs/heads, and stays quiet on no-op
# makes in both the main checkout and a linked worktree.
set -uo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
base="$root/build/work/build-id-control"
repo="$base/repo"
wt="$base/wt"
cases=0
failures=0

ok_case() { cases=$((cases + 1)); echo "ok $1"; }
fail_case() { failures=$((failures + 1)); echo "FAIL: check-build-id $*"; }
mtime() { stat -c '%y' "$1"; }
header_of() { printf '%s\n' "$1/build/trap_report/build_id.h"; }
make_in() { local dir="$1"; shift; make --no-print-directory -C "$dir" "$@"; }

rm -rf "$base"
mkdir -p "$repo"
git -C "$repo" init -q
git -C "$repo" symbolic-ref HEAD refs/heads/main
git -C "$repo" config user.name "check-build-id"
git -C "$repo" config user.email "check-build-id@example.invalid"
git -C "$repo" config commit.gpgsign false
mkdir -p "$repo/db"
printf 'edge one\nedge two\nedge three\n' >"$repo/db/indirect.txt"
cat >"$repo/stand-in.c" <<'EOF'
const char *build_id = TRAP_REPORT_BUILD;
int db_edges = TRAP_REPORT_DB_EDGES;
EOF
cat >"$repo/Makefile" <<EOF
BUILD := build
GAME_OBJDIR := \$(BUILD)/game-obj
GAME_TRACE_OBJDIR := \$(BUILD)/game-obj-trace
CC := clang
include $root/mk/trap_report.mk

stand-in.o: stand-in.c \$(TRAP_REPORT_ID)
	@mkdir -p \$(dir \$@)
	@\$(CC) -include \$(TRAP_REPORT_ID) -c \$< -o \$@
EOF
git -C "$repo" add Makefile stand-in.c db/indirect.txt
git -C "$repo" commit -q -m initial

repo_header="$(header_of "$repo")"
wt_header="$(header_of "$wt")"

# (a) a second make with no change regenerates nothing.
a_ok=1
if ! make_in "$repo" stand-in.o >/dev/null; then
  fail_case "a: first make failed"
  a_ok=0
else
  h0="$(mtime "$repo_header")"
  o0="$(mtime "$repo/stand-in.o")"
  sleep 1
  make_in "$repo" stand-in.o >/dev/null
  h1="$(mtime "$repo_header")"
  o1="$(mtime "$repo/stand-in.o")"
  if [ "$h1" != "$h0" ] || [ "$o1" != "$o0" ]; then
    fail_case "a: second make regenerated build_id.h or rebuilt stand-in.o"
    a_ok=0
  elif ! make_in "$repo" -q stand-in.o; then
    fail_case "a: make -q stand-in.o is out of date after a no-op make"
    a_ok=0
  fi
fi
[ "$a_ok" = 1 ] && ok_case "a: second make regenerates nothing"

# (b) creating a branch below refs/heads changes nothing.
b_ok=1
h_before="$(mtime "$repo_header")"
sleep 1
git -C "$repo" branch t3/x
h_after="$(mtime "$repo_header")"
if [ "$h_after" != "$h_before" ]; then
  fail_case "b: git branch t3/x changed build_id.h"
  b_ok=0
fi
if ! make_in "$repo" -q stand-in.o; then
  fail_case "b: make -q stand-in.o is out of date after git branch t3/x"
  b_ok=0
fi
[ "$b_ok" = 1 ] && ok_case "b: a branch under refs/heads/t3 changes nothing"

# (c) a new commit changes the header and rebuilds the stand-in.
c_ok=1
old_content="$(cat "$repo_header")"
old_obj_time="$(mtime "$repo/stand-in.o")"
sleep 1
printf 'change\n' >"$repo/change.txt"
git -C "$repo" add change.txt
git -C "$repo" commit -q -m "second commit"
new_short="$(git -C "$repo" rev-parse --short HEAD)"
if ! make_in "$repo" stand-in.o >/dev/null; then
  fail_case "c: make after commit failed"
  c_ok=0
else
  new_content="$(cat "$repo_header")"
  new_obj_time="$(mtime "$repo/stand-in.o")"
  if [ "$new_content" = "$old_content" ] || ! grep -q "commit $new_short at build time" "$repo_header"; then
    fail_case "c: commit did not change build_id.h content"
    c_ok=0
  elif [ "$new_obj_time" = "$old_obj_time" ]; then
    fail_case "c: stand-in.o was not rebuilt after the commit changed build_id.h"
    c_ok=0
  elif ! make_in "$repo" -q stand-in.o; then
    fail_case "c: make -q stand-in.o is out of date after the commit build"
    c_ok=0
  fi
fi
[ "$c_ok" = 1 ] && ok_case "c: a new commit changes build_id.h and rebuilds the stand-in"

# (d) the same three in a linked worktree of the throwaway repository.
d_ok=1
if ! git -C "$repo" worktree add -q -b wt-base "$wt" >/dev/null 2>&1; then
  fail_case "d: git worktree add failed"
  d_ok=0
elif ! make_in "$wt" stand-in.o >/dev/null; then
  fail_case "d(a): first make in linked worktree failed"
  d_ok=0
else
  h0="$(mtime "$wt_header")"
  o0="$(mtime "$wt/stand-in.o")"
  sleep 1
  make_in "$wt" stand-in.o >/dev/null
  h1="$(mtime "$wt_header")"
  o1="$(mtime "$wt/stand-in.o")"
  if [ "$h1" != "$h0" ] || [ "$o1" != "$o0" ]; then
    fail_case "d(a): second make in linked worktree regenerated build_id.h or rebuilt stand-in.o"
    d_ok=0
  elif ! make_in "$wt" -q stand-in.o; then
    fail_case "d(a): make -q stand-in.o is out of date after a no-op make in linked worktree"
    d_ok=0
  fi

  h_before="$(mtime "$wt_header")"
  sleep 1
  git -C "$wt" branch t3/wt
  h_after="$(mtime "$wt_header")"
  if [ "$h_after" != "$h_before" ]; then
    fail_case "d(b): git branch t3/wt in linked worktree changed build_id.h"
    d_ok=0
  elif ! make_in "$wt" -q stand-in.o; then
    fail_case "d(b): make -q stand-in.o is out of date after a branch in linked worktree"
    d_ok=0
  fi

  old_content="$(cat "$wt_header")"
  old_obj_time="$(mtime "$wt/stand-in.o")"
  sleep 1
  printf 'worktree change\n' >"$wt/wt-change.txt"
  git -C "$wt" add wt-change.txt
  git -C "$wt" commit -q -m "worktree commit"
  new_short="$(git -C "$wt" rev-parse --short HEAD)"
  if ! make_in "$wt" stand-in.o >/dev/null; then
    fail_case "d(c): make after commit in linked worktree failed"
    d_ok=0
  else
    new_content="$(cat "$wt_header")"
    new_obj_time="$(mtime "$wt/stand-in.o")"
    if [ "$new_content" = "$old_content" ] || ! grep -q "commit $new_short at build time" "$wt_header"; then
      fail_case "d(c): commit in linked worktree did not change build_id.h content"
      d_ok=0
    elif [ "$new_obj_time" = "$old_obj_time" ]; then
      fail_case "d(c): stand-in.o was not rebuilt after the commit in the linked worktree"
      d_ok=0
    elif ! make_in "$wt" -q stand-in.o; then
      fail_case "d(c): make -q stand-in.o is out of date after the commit build in linked worktree"
      d_ok=0
    fi
  fi
fi
[ "$d_ok" = 1 ] && ok_case "d: linked worktree no-op, branch and commit cases hold"

# (e) changing the database changes the header.
e_ok=1
old_content="$(cat "$repo_header")"
old_obj_time="$(mtime "$repo/stand-in.o")"
edges_before="$(grep -c . "$repo/db/indirect.txt")"
edges_after=$((edges_before + 1))
sleep 1
printf 'edge four\n' >>"$repo/db/indirect.txt"
if ! make_in "$repo" stand-in.o >/dev/null; then
  fail_case "e: make after database change failed"
  e_ok=0
else
  new_content="$(cat "$repo_header")"
  new_obj_time="$(mtime "$repo/stand-in.o")"
  if [ "$new_content" = "$old_content" ] || ! grep -q "^#define TRAP_REPORT_DB_EDGES $edges_after$" "$repo_header"; then
    fail_case "e: database change did not change build_id.h content"
    e_ok=0
  elif [ "$new_obj_time" = "$old_obj_time" ]; then
    fail_case "e: stand-in.o was not rebuilt after the database change"
    e_ok=0
  elif ! make_in "$repo" -q stand-in.o; then
    fail_case "e: make -q stand-in.o is out of date after the database build"
    e_ok=0
  fi
fi
[ "$e_ok" = 1 ] && ok_case "e: a database change updates build_id.h"

if [ "$failures" -eq 0 ] && [ "$cases" -eq 5 ]; then
  echo "PASS: check-build-id cases=5"
  exit 0
fi
echo "FAIL: check-build-id failures=$failures cases=$cases"
exit 1
