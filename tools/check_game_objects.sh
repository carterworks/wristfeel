#!/usr/bin/env bash
# check_game_objects.sh - proof that the game binaries contain game code only.
#
# Everything is a parameter so the same check can be pointed at another build
# (for wasm: --nm llvm-nm and the .wasm objects and module). The object lists
# must come from the make variables the link rules use, so that the check and
# the linker cannot disagree about what is linked.
#
# The path rules alone cannot prove anything (an object list built from the
# makefile is inside the game object directory by construction), so the binary
# itself is compared with the objects: every function symbol the binary defines
# must be defined by one of its linked objects, except the C runtime stubs in
# --allow-symbol. A symbol tool that fails, a missing binary or an unreadable
# object fails the check; none of them may degrade into an empty symbol list.
#
# usage: check_game_objects.sh --binary BIN OBJ... [options]
#
#   --binary BIN OBJ...       a binary and the objects linked into it (repeatable)
#   --object-root DIR[=SRC]   allowed object directory; the path below it maps to
#                             a source below SRC (default: the repository root)
#   --source-tree DIR         an allowed source tree (repeatable)
#   --allow-symbol NAME       a name the binary may define although no game object
#                             does (C runtime stub; repeatable)
#   --shared-symbol NAME      a name both the game and the oracle cores define
#                             (repeatable)
#   --oracle-object FILE      oracle core object; every function name it defines
#                             is forbidden in the game binaries (repeatable)
#   --forbidden-symbol NAME   extra forbidden name, a trailing * is a prefix
#   --forbidden-from FILE     extra forbidden names, whitespace separated
#   --nm CMD                  symbol tool (default: nm; llvm-nm for wasm)
#   --dep-suffix SUFFIX       dependency file suffix (default: .d)
#   --lib FLAG                linker flag; a -L or absolute path must not be an
#                             oracle directory (repeatable)
set -u

problems=0
first_reason=

problem() {
  printf 'error: %s\n' "$1"
  problems=$((problems + 1))
  if [ -z "$first_reason" ]; then first_reason=$1; fi
}

usage() {
  sed -n 's/^# \{0,1\}//p' "$0" | sed -n '/^usage:/,$p'
}

declare -a binary_paths=() binary_objects=()
declare -a object_roots=() source_trees=()
declare -a allow_symbols=() shared_symbols=()
declare -a oracle_objects=() lib_flags=()
# The oracle cores' entry points, kept as a fallback for an oracle that is not
# built yet; the symbols the oracle objects really define are added below.
declare -a forbidden_symbols=(m68k_execute m68k_pulse_reset 'm68ki_*' z80_run
  YM2612 'genesis_*' vdp_ctrl_w render_line_m5)
nm_command=nm
dep_suffix=.d
current=-1

while [ "$#" -gt 0 ]; do
  case "$1" in
    --binary)
      [ "$#" -ge 2 ] || { printf 'error: --binary needs a path\n' >&2; exit 2; }
      binary_paths+=("$2")
      binary_objects+=("")
      current=$(( ${#binary_paths[@]} - 1 ))
      shift 2 ;;
    --object-root)
      [ "$#" -ge 2 ] || { printf 'error: --object-root needs a value\n' >&2; exit 2; }
      object_roots+=("$2"); shift 2 ;;
    --source-tree)
      [ "$#" -ge 2 ] || { printf 'error: --source-tree needs a value\n' >&2; exit 2; }
      source_trees+=("$2"); shift 2 ;;
    --allow-symbol)
      [ "$#" -ge 2 ] || { printf 'error: --allow-symbol needs a name\n' >&2; exit 2; }
      allow_symbols+=("$2"); shift 2 ;;
    --shared-symbol)
      [ "$#" -ge 2 ] || { printf 'error: --shared-symbol needs a name\n' >&2; exit 2; }
      shared_symbols+=("$2"); shift 2 ;;
    --oracle-object)
      [ "$#" -ge 2 ] || { printf 'error: --oracle-object needs a path\n' >&2; exit 2; }
      oracle_objects+=("$2"); shift 2 ;;
    --forbidden-symbol)
      [ "$#" -ge 2 ] || { printf 'error: --forbidden-symbol needs a name\n' >&2; exit 2; }
      forbidden_symbols+=("$2"); shift 2 ;;
    --forbidden-from)
      [ "$#" -ge 2 ] || { printf 'error: --forbidden-from needs a path\n' >&2; exit 2; }
      for word in $(cat "$2"); do forbidden_symbols+=("$word"); done
      shift 2 ;;
    --nm)
      [ "$#" -ge 2 ] || { printf 'error: --nm needs a command\n' >&2; exit 2; }
      nm_command=$2; shift 2 ;;
    --dep-suffix)
      [ "$#" -ge 2 ] || { printf 'error: --dep-suffix needs a value\n' >&2; exit 2; }
      dep_suffix=$2; shift 2 ;;
    --lib)
      [ "$#" -ge 2 ] || { printf 'error: --lib needs a flag\n' >&2; exit 2; }
      lib_flags+=("$2"); shift 2 ;;
    --help|-h)
      usage; exit 0 ;;
    -*)
      printf 'error: unknown option %s\n' "$1" >&2; exit 2 ;;
    *)
      if [ "$current" -lt 0 ]; then
        printf 'error: %s is not inside a --binary group\n' "$1" >&2; exit 2
      fi
      binary_objects[$current]="${binary_objects[$current]} $1"
      shift ;;
  esac
done

if [ "${#binary_paths[@]}" -eq 0 ]; then
  printf 'error: at least one --binary is needed\n' >&2; exit 2
fi
if [ "${#object_roots[@]}" -eq 0 ]; then
  printf 'error: at least one --object-root is needed\n' >&2; exit 2
fi
if [ "${#source_trees[@]}" -eq 0 ]; then
  printf 'error: at least one --source-tree is needed\n' >&2; exit 2
fi

read -r -a nm_words <<< "$nm_command"

tmp=$(mktemp -d "${TMPDIR:-/tmp}/check-game-objects.XXXXXX") || exit 2
trap 'rm -rf "$tmp"' EXIT

in_source_tree() {
  local path=$1 tree
  for tree in "${source_trees[@]}"; do
    case "$path" in "$tree"/*) return 0 ;; esac
  done
  return 1
}

# An oracle path is forbidden wherever it appears: as an object, as the source an
# object was built from, or as a dependency of a game object.
is_oracle_path() {
  local path=$1 tree
  case "$path" in
    */oracle/*|oracle/*) return 0 ;;
  esac
  for tree in "${GPGX_SRC:-}" "${MUSASHI_SRC:-}"; do
    [ -n "$tree" ] || continue
    case "$path" in "$tree"/*) return 0 ;; esac
  done
  return 1
}

map_object_source() {
  local object=$1 entry dir srcdir rel candidate
  for entry in "${object_roots[@]}"; do
    case "$entry" in
      *=*) dir=${entry%%=*}; srcdir=${entry#*=} ;;
      *) dir=$entry; srcdir= ;;
    esac
    case "$object" in
      "$dir"*) ;;
      *) continue ;;
    esac
    rel=${object#"$dir"}
    candidate="${srcdir}${rel%.o}.c"
    if [ -f "$candidate" ] && in_source_tree "$candidate"; then
      printf '%s\n' "$candidate"
      return 0
    fi
  done
  return 1
}

scan_dependency_file() {
  local object=$1 dep=${1%.o}${dep_suffix} line token leaky=
  if [ ! -f "$dep" ]; then
    problem "missing dependency file $dep for $object"
    return
  fi
  while IFS= read -r line || [ -n "$line" ]; do
    for token in $line; do
      token=${token%:}
      [ "$token" = '\' ] && continue
      if is_oracle_path "$token"; then leaky="$leaky $token"; fi
    done
  done < "$dep"
  if [ -n "$leaky" ]; then
    problem "dependency file $dep mentions oracle code:$leaky"
  fi
}

# The listing goes through a file, never a shell variable: listings pass 128 KiB, and a
# variable of that size breaks every later exec once it is exported (nix develop
# exports $out) or passed as an argument (E2BIG).
function_symbols() {
  local file=$1 what=$2 symbol_listing=$tmp/nm.out
  if ! "${nm_words[@]}" --defined-only --format=posix -- "$file" >"$symbol_listing" 2>"$tmp/nm.err"; then
    problem "${nm_words[0]} failed for $what $file: $(head -n 1 "$tmp/nm.err")"
    return 1
  fi
  awk '$2 ~ /^[TtWwi]$/ { print $1 }' "$symbol_listing"
  return 0
}

bad_objects=
all_objects=$tmp/all-objects
: > "$all_objects"

while IFS= read -r object; do
  [ -n "$object" ] || continue
  printf '%s\n' "$object" >> "$all_objects"
  if is_oracle_path "$object"; then
    problem "object $object is under a forbidden directory"
    bad_objects="$bad_objects $object"
    continue
  fi
  if [ ! -f "$object" ]; then
    problem "missing object $object"
    bad_objects="$bad_objects $object"
    continue
  fi
  if ! source=$(map_object_source "$object"); then
    problem "object $object maps to no source under the allowed source trees"
    bad_objects="$bad_objects $object"
    continue
  fi
  if is_oracle_path "$source"; then
    problem "object $object comes from forbidden source $source"
  fi
  scan_dependency_file "$object"
done < <(printf '%s\n' "${binary_objects[@]}" | tr ' ' '\n')

object_count=$(sort -u "$all_objects" | wc -l | tr -d ' ')

for flag in "${lib_flags[@]}"; do
  case "$flag" in
    -L*) directory=${flag#-L} ;;
    /*) directory=$flag ;;
    *) continue ;;
  esac
  if is_oracle_path "$directory"; then
    problem "library path $flag is an oracle directory"
  fi
done

oracle_count=0
: > "$tmp/oracle.symbols"
for object in "${oracle_objects[@]}"; do
  [ -e "$object" ] || continue
  oracle_count=$((oracle_count + 1))
  function_symbols "$object" "oracle object" >> "$tmp/oracle.symbols"
done
sort -u "$tmp/oracle.symbols" > "$tmp/oracle.symbols.sorted"
printf '%s\n' "${forbidden_symbols[@]}" | awk 'NF' > "$tmp/forbidden.fixed"
cat "$tmp/forbidden.fixed" "$tmp/oracle.symbols.sorted" > "$tmp/forbidden.all"
awk -v exact="$tmp/all-forbidden.exact" -v glob="$tmp/all-forbidden.glob" \
  '/\*$/ { sub(/\*$/, ""); print > glob; next } { print > exact }' "$tmp/forbidden.all"
sort -u "$tmp/all-forbidden.exact" > "$tmp/all-forbidden.exact.sorted"
sort -u "$tmp/all-forbidden.glob" > "$tmp/all-forbidden.glob.sorted"
printf '%s\n' "${shared_symbols[@]}" | sort -u > "$tmp/shared.sorted"
printf '%s\n' "${allow_symbols[@]}" | sort -u > "$tmp/allow.sorted"

if [ "$oracle_count" -eq 0 ]; then
  printf 'note: no oracle objects found, the fixed forbidden list is used alone\n'
fi

symbol_count=0
for index in "${!binary_paths[@]}"; do
  binary=${binary_paths[$index]}
  read -r -a linked <<< "${binary_objects[$index]}"

  if [ ! -f "$binary" ]; then
    problem "missing binary $binary"
    continue
  fi

  : > "$tmp/defined"
  for object in "${linked[@]}"; do
    case "$bad_objects" in
      *" $object "*) continue ;;
    esac
    if ! function_symbols "$object" "object" >> "$tmp/defined"; then
      continue
    fi
  done
  sort -u "$tmp/defined" > "$tmp/defined.sorted"

  function_symbols "$binary" "binary" > "$tmp/binary.symbols" || continue
  sort -u "$tmp/binary.symbols" > "$tmp/binary.symbols.sorted"
  if [ ! -s "$tmp/binary.symbols.sorted" ]; then
    problem "${nm_words[0]} listed no defined function symbols in $binary"
    continue
  fi
  symbol_count=$((symbol_count + $(wc -l < "$tmp/binary.symbols.sorted")))

  awk 'FILENAME == ARGV[1] { defined[$0] = 1; next } !($0 in defined) { print }' \
    "$tmp/defined.sorted" "$tmp/binary.symbols.sorted" > "$tmp/undefined"
  awk 'FILENAME == ARGV[1] { allow[$0] = 1; next } !($0 in allow) { print }' \
    "$tmp/allow.sorted" "$tmp/undefined" > "$tmp/undefined.unallowed"
  while IFS= read -r symbol; do
    [ -n "$symbol" ] || continue
    problem "$binary defines $symbol, which no game object linked into it defines"
  done < "$tmp/undefined.unallowed"

  awk -v exact="$tmp/all-forbidden.exact.sorted" \
      -v glob="$tmp/all-forbidden.glob.sorted" \
      -v shared="$tmp/shared.sorted" '
    FILENAME == exact { forbidden_name[$0] = 1; next }
    FILENAME == glob { forbidden_prefix[++prefix_count] = $0; next }
    FILENAME == shared { shared_name[$0] = 1; next }
    {
      if ($0 in shared_name) next
      if ($0 in forbidden_name) { print "forbidden oracle symbol " $0; next }
      for (i = 1; i <= prefix_count; i++) {
        if (index($0, forbidden_prefix[i]) == 1) {
          print "forbidden oracle symbol " $0
          next
        }
      }
    }' "$tmp/all-forbidden.exact.sorted" "$tmp/all-forbidden.glob.sorted" \
       "$tmp/shared.sorted" "$tmp/binary.symbols.sorted" > "$tmp/forbidden.hits"
  while IFS= read -r line; do
    [ -n "$line" ] || continue
    problem "$binary defines $line"
  done < "$tmp/forbidden.hits"
done

if [ "$problems" -ne 0 ]; then
  printf 'FAIL: check-game-objects %s\n' "$first_reason"
  exit 1
fi

printf 'PASS: check-game-objects binaries=%d objects=%d symbols=%d\n' \
  "${#binary_paths[@]}" "$object_count" "$symbol_count"
