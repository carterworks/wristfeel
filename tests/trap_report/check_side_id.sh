#!/usr/bin/env bash
# check-build-id: the trap report's build identity is build/build-id.txt beside
# the binary, refreshed at make parse time; a commit changes that file without
# compiling an object or linking a binary, and a report written after it has it.
set -uo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
base="$root/build/work/build-id-control"
repo="$base/repo"
cases=0
failures=0

ok_case() { cases=$((cases + 1)); echo "ok $1"; }
fail_case() { failures=$((failures + 1)); echo "FAIL: check-build-id $*"; }
mtime() { stat -c '%y' "$1"; }
sha() { sha256sum "$1" | cut -d' ' -f1; }
make_in() { local dir="$1"; shift; make --no-print-directory -C "$dir" "$@"; }
side_of() { printf '%s\n' "$1/build/build-id.txt"; }
side_line() { head -n 1 "$1"; }

rm -rf "$base"
mkdir -p "$repo/src/platform" "$repo/tools" "$repo/db" "$repo/build/gen"
git -C "$repo" init -q
git -C "$repo" symbolic-ref HEAD refs/heads/main
git -C "$repo" config user.name "check-build-id"
git -C "$repo" config user.email "check-build-id@example.invalid"
git -C "$repo" config commit.gpgsign false
printf 'edge one\nedge two\nedge three\n' >"$repo/db/indirect.txt"
cp "$root/src/platform/trap_report.c" "$repo/src/platform/trap_report.c"
cp "$root/tools/build-id.py" "$repo/tools/build-id.py"
cp "$root/build/gen/names.h" "$repo/build/gen/names.h"
cat >"$repo/probe.c" <<'EOF'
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
cat >"$repo/Makefile" <<EOF
BUILD := build
GAME_OBJDIR := \$(BUILD)/game-obj
GAME_TRACE_OBJDIR := \$(BUILD)/game-obj-trace
CC := clang
include $root/mk/trap_report.mk

PROBE_CFLAGS := -O1 -g -I$root/src/platform -I\$(BUILD)/gen
\$(BUILD)/trap-report.o: src/platform/trap_report.c \$(BUILD)/gen/names.h db/indirect.txt
	@mkdir -p \$(dir \$@)
	\$(CC) \$(PROBE_CFLAGS) -DTRAP_REPORT_DB_EDGES=\$(TRAP_REPORT_DB_EDGES) -c \$< -o \$@
\$(BUILD)/probe.o: probe.c
	@\$(CC) \$(PROBE_CFLAGS) -c \$< -o \$@
\$(BUILD)/trap-report-probe: \$(BUILD)/probe.o \$(BUILD)/trap-report.o
	\$(CC) -g \$^ -o \$@
EOF
git -C "$repo" add Makefile probe.c src/platform/trap_report.c tools/build-id.py db/indirect.txt
git -C "$repo" commit -q -m initial

target="build/trap-report-probe"
side="$(side_of "$repo")"
object="$repo/build/trap-report.o"
probe_object="$repo/build/probe.o"
binary="$repo/$target"
log="$base/make.log"

# (a) first make writes build-id.txt; a second make changes nothing and -q is quiet.
if ! make_in "$repo" "$target" >"$log" 2>&1; then
  fail_case "a: first make failed: $(tail -n 3 "$log" | tr '\n' ' ')"
else
  short="$(git -C "$repo" rev-parse --short HEAD)"
  if [ ! -f "$side" ] || [ "$(side_line "$side")" != "commit $short at build time" ]; then
    fail_case "a: build-id.txt does not carry commit $short"
  elif [ ! -f "$object" ] || [ ! -f "$probe_object" ] || [ ! -x "$binary" ]; then
    fail_case "a: first make did not build the probe objects and binary"
  else
    sm="$(mtime "$side")" om="$(mtime "$object")" pm="$(mtime "$probe_object")" bm="$(mtime "$binary")"
    os="$(sha "$object")" ps="$(sha "$probe_object")" bs="$(sha "$binary")"
    sleep 1
    if ! make_in "$repo" "$target" >"$log" 2>&1; then
      fail_case "a: second make failed"
    elif [ "$(mtime "$side")" != "$sm" ] || [ "$(mtime "$object")" != "$om" ] ||
         [ "$(mtime "$probe_object")" != "$pm" ] || [ "$(mtime "$binary")" != "$bm" ]; then
      fail_case "a: second make rewrote build-id.txt, an object or the binary"
    elif [ "$(sha "$object")" != "$os" ] || [ "$(sha "$probe_object")" != "$ps" ] ||
         [ "$(sha "$binary")" != "$bs" ]; then
      fail_case "a: second make changed an object or the binary"
    elif ! make_in "$repo" -q "$target"; then
      fail_case "a: make -q $target is out of date after a no-op make"
    else
      ok_case "a: first make writes build-id.txt; a second make rewrites nothing and -q is quiet"
    fi
  fi
fi

# (b) creating a branch below refs/heads changes nothing.
if [ "$failures" -eq 0 ]; then
  h_before="$(mtime "$side")"
  o_before="$(sha "$object")"
  b_before="$(sha "$binary")"
  sleep 1
  git -C "$repo" branch t3/x
  make_in "$repo" "$target" >"$log" 2>&1
  if [ "$(mtime "$side")" != "$h_before" ] || [ "$(sha "$object")" != "$o_before" ] || [ "$(sha "$binary")" != "$b_before" ]; then
    fail_case "b: git branch t3/x changed build-id.txt, an object or the binary"
  elif grep -q clang "$log"; then
    fail_case "b: make after git branch t3/x compiled or linked"
  elif ! make_in "$repo" -q "$target"; then
    fail_case "b: make -q $target is out of date after git branch t3/x"
  else
    ok_case "b: a branch under refs/heads/t3 changes nothing"
  fi
fi

# (c) an empty commit updates build-id.txt, compiles and links nothing, and a
# trap report written after it carries the new id.
if [ "$failures" -eq 0 ]; then
  old_line="$(side_line "$side")"
  old_sm="$(mtime "$side")"
  old_om="$(mtime "$object")"
  old_pm="$(mtime "$probe_object")"
  old_bm="$(mtime "$binary")"
  old_os="$(sha "$object")"
  old_ps="$(sha "$probe_object")"
  old_bs="$(sha "$binary")"
  sleep 1
  git -C "$repo" commit -q --allow-empty -m "empty commit"
  new_short="$(git -C "$repo" rev-parse --short HEAD)"
  if ! make_in "$repo" "$target" >"$log" 2>&1; then
    fail_case "c: make after the empty commit failed: $(tail -n 3 "$log" | tr '\n' ' ')"
  elif [ "$(side_line "$side")" = "$old_line" ] || [ "$(side_line "$side")" != "commit $new_short at build time" ]; then
    fail_case "c: build-id.txt did not change to commit $new_short"
  elif grep -q clang "$log"; then
    fail_case "c: make after the empty commit compiled or linked: $(grep clang "$log" | head -n 2 | tr '\n' ' ')"
  elif [ "$(mtime "$side")" = "$old_sm" ] || [ "$(mtime "$object")" != "$old_om" ] ||
       [ "$(mtime "$probe_object")" != "$old_pm" ] || [ "$(mtime "$binary")" != "$old_bm" ]; then
    fail_case "c: make after the commit did not leave objects and binary untouched"
  elif [ "$(sha "$object")" != "$old_os" ] || [ "$(sha "$probe_object")" != "$old_ps" ] ||
       [ "$(sha "$binary")" != "$old_bs" ]; then
    fail_case "c: make after the commit changed an object or the binary"
  elif ! make_in "$repo" -q "$target"; then
    fail_case "c: make -q $target is out of date after the commit"
  else
    mkdir -p "$repo/work"
    if ! "$binary" "$repo/work/report" >/dev/null 2>"$base/probe.err"; then
      fail_case "c: trap-report probe failed: $(tail -n 2 "$base/probe.err" | tr '\n' ' ')"
    elif [ ! -f "$repo/work/report.trap" ]; then
      fail_case "c: probe wrote no trap report"
    else
      report_build="$(sed -n 's/^build: //p' "$repo/work/report.trap" | head -n 1)"
      if [ "$report_build" != "$(side_line "$side")" ] ||
         [ "$report_build" != "commit $new_short at build time" ]; then
        fail_case "c: trap report build '$report_build', side file '$(side_line "$side")'"
      else
        ok_case "c: an empty commit changes build-id.txt, compiles and links nothing, and the trap report carries commit $new_short"
      fi
    fi
  fi
fi

# (d) the report still carries the database edge count through a database change,
# while the side file stays the commit-only line.
if [ "$failures" -eq 0 ]; then
  old_line="$(side_line "$side")"
  old_sm="$(mtime "$side")"
  old_obj="$(sha "$object")"
  old_bin="$(sha "$binary")"
  sleep 1
  printf 'edge four\n' >>"$repo/db/indirect.txt"
  if ! make_in "$repo" "$target" >"$log" 2>&1; then
    fail_case "d: make after the database change failed"
  elif [ "$(side_line "$side")" != "$old_line" ] || [ "$(mtime "$side")" != "$old_sm" ]; then
    fail_case "d: database change changed build-id.txt"
  elif [ "$(sha "$object")" = "$old_obj" ] || [ "$(sha "$binary")" = "$old_bin" ]; then
    fail_case "d: database change did not recompile trap_report.o and relink the probe"
  elif ! "$binary" "$repo/work/report2" >/dev/null 2>"$base/probe2.err"; then
    fail_case "d: trap-report probe failed after database change"
  else
    edges="$(sed -n 's/^db edges: //p' "$repo/work/report2.trap" | head -n 1)"
    if [ "$edges" != "4" ]; then
      fail_case "d: report db edges '$edges', want 4"
    else
      ok_case "d: a database change updates the report db edges without touching build-id.txt"
    fi
  fi
fi

if [ "$failures" -eq 0 ] && [ "$cases" -eq 4 ]; then
  echo "PASS: check-build-id cases=$cases side_file=build/build-id.txt relinked_after_commit=0 report_equals_side_file=yes"
  exit 0
fi
echo "FAIL: check-build-id failures=$failures cases=$cases"
exit 1
