# verify-leaf: the small verifier for leaf replacements

Status: hardened after review 0005 (`docs/reviews/0005-decompile-pilot.md`);
review 0006 MF2-MF5 done (names identity, readability rules, hidden seed,
verification slots). MF1 (aliased operands), MF6 (pointer lint), MF7 and MF8
are open.
This is the first slice of the per-function verifier of
`docs/notes/verifier_design.md`. It accepts the easiest class of hand-written
replacement (leaf functions) before the full verifier (design tasks D3-D5)
exists. The full verifier re-checks every function this tool accepts, in the
live platform, with deferral and fork replay.

```
./dev verify-leaf FN=00XXXX [STATES=20000] [VERIFY_SEED=n] [LABEL=l]  candidates/fn_00XXXX/
./dev verify-leaf FN=00XXXX CANDIDATE=<dir>                      any directory laid out like a candidate
./dev verify-leaf FN=00XXXX SOURCE=<file> [META=<file> | SYNC=A,B] [STATES_FILE=<file>]
./dev verify-leaf-lumps FN=00XXXX [SYNC=A,B] [LABEL=l]           costs, lumps, suggested sync set
./dev verify-leaf-eligible [SUBSYSTEM=name] [FROM=rank] [TO=rank] [LIMIT=n]
                           [TIER=pilot|weak|strong] [MAX_INSNS= MAX_SYNC= MAX_LOOPS= MAX_BASES=] [EXECUTED=1] [NO_STUBS=1]
./dev check-verify-leaf [ONLY=name,name]                         self-test: steps, accepted, mutants, open attacks
VERIFY_SEED_FILE=<file> ./dev hand-accept-batch FNS="..." | LIST=<file> [STATES=200000] [DEST=<dir>]
```

## What it proves

For one leaf function `fn_XXXXXX` and one candidate `hand_XXXXXX`:

- **The verified source is the shipped source.** The candidate is compiled
  from a private copy, in a directory that holds nothing else, against an
  include directory that holds only `m68k.h`, `m68k_hand.h`, `bus.h` and
  `names.h`; no `-I build/gen`, no `-I` of the work directory (review P1).
  The preprocessor can therefore not reach the translated original, the
  harness or any other file. The lint (below) leaves no conditional
  compilation, so the four objects built from the one source (game, trace,
  harness `-O2`, harness sanitizer) differ only in the bus binding
  (`M68K_BUS_EXTERN`) and the trace hook, never in the candidate's own code.
  `check-verify-leaf` compares the game flags with `make -n` of the real game
  rule (`game-flags`).
- **Equality** at every declared sync point and at every exit, on every valid
  state: every field of `struct cpu` (d0-d7, a0-a7, pc, usp, X N Z V C,
  imask, s, irq, time, cycle_end, jump_from, jump_kind; `insn_pc` is the one
  field set at a different boundary by `SYNC` and the translated `INSN`), all
  64 KiB of work RAM, the exit kind and target, and the order of sync points.
  The field list is parsed from `struct cpu` in `m68k.h`, and the harness
  refuses to run when the parsed list does not tile the structure exactly, so
  a field added later is compared without anyone remembering it (review P5).
- **RAM reads stay where the original has them** (contract rule 7, review P3).
  At every sync point after the entry, both sides receive the same seeded
  "interrupt": about half of the RAM locations the original read are
  rewritten and the 32 bytes below the stack pointer are scrambled. A value
  read before a `SYNC` and reused after it diverges from the original, which
  reads it again. Half of the states are perturbed this way.
- **The candidate reads no RAM byte the original does not read in that
  state.** A byte the original never reads is random in the harness and fixed
  in the game, so reading it is the one way left to tell the two apart (the
  `extra_read` failure). ROM reads are not restricted: ROM is the same in
  both.
- **The candidate uses no register the original never mentions.** Every
  `c->d[]`/`c->a[]` index must be a literal 0-7, and the register must be an
  operand of some instruction of the original (a7 always: `rts`). An unused
  register is random here and real in the game.
- **Coverage from tool-generated states only.** Every instruction, every CFG
  edge and, for every loop, zero, one and several back-edge traversals must be
  reached by states the tool generated; directed lines from `states.txt` are
  run and compared but never count (review P2). Each edge must be taken by at
  least `max(2, STATES/1000)` generated states (20 at the default, 200 at the
  integrator's `STATES=200000`); the report prints every edge's count.
- **Lumps**: every measured lump between consecutive sync points, and from the
  last sync point to the exit, is at most 1120 master clocks.
- **Both builds agree**: `-O2` (the game flags) and `-O1` with
  `-fsanitize=undefined,address -fno-sanitize-recover=all`, both
  `-Wall -Wextra -Werror`.
- **Loop overrides only where the tool proves them** (review P4): see below.

## Exit events (rung 1a)

A leaf's exit may be `rts` (kind return), a direct jump or branch to another
function's entry (kind jump), falling into the next function (kind fall), or a
direct computed jump at a jump-indirect site to another function's entry (kind
computed). `R-C-PAGE-3.md:9` states the event:

> 3. The exit is an event: kind (return, jump to another function's entry, fall into the next function, computed jump), target, and the full state, where full state means the normalised CPU, all 64 KiB of RAM and the hardware log so far. The target is not run: it is deterministic given that state, and the return address a tail call's target will pop is in the compared RAM.

For this rung, `R-C-PAGE-3.md:22` says: "Needs points 3 and 4 only: no recorder, no hardware model, no callee, no shared form." The harness therefore compares kind, target, the normalised CPU, all 64 KiB of RAM and the clock; there is no hardware log yet. The clock is the sum of the flushed clock and the pending charge, as at a sync point (`R-C-PAGE-3.md:7`): "At a call, at a jump out and at the return the compared clock is the SUM of the flushed clock and the pending charge, as at sync points today, because the target folds the pending charge in before anything reads it."

On the translated side `emit_original` emits one stub per `fn_TARGET` the body names; the stub records the exit kind and target and ends the run with `JMP_EXIT`, never running the target. A translated computed jump calls `m68k_jump` after setting `pc`, `jump_from` and `jump_kind = 'j'` (`tools/m68k/program.py:228-232`); the harness recognises the analysed computed-jump site from `jump_from` and records the same computed exit event for both sides (`R-C-READING-2.md:139`: "- the candidate's `m68k_jump` (:557-561) becomes an exit event when `c->pc` is an analysed target, "left" otherwise;"). At direct jump outs the CPU comparison zeroes `pc`, `jump_from` and `jump_kind` as well as `insn_pc`; at returns it does not. There is no live-out or target-overwrite masking at a jump out: registers, flags, time and RAM are compared in full (`R-C-READING-2.md:141-142`: "exit comparison of kind, target, normalised CPU (`pc`, `jump_from`, `jump_kind` zeroed only at jump outs; `normalise_cpu` :488-496), all RAM bytes, and the clock as a sum;"). States that end at a jump out count toward instruction and edge coverage like a return, and the read-set check applies at exits as at returns. The PASS line prints `exits=<kinds seen>/<kinds> exit_states=<n> jump_targets=<seen>/<total>` (`R-C-READING-2.md:133`: "- PASS-line fields for exits, for example `exits=<kinds seen>/<kinds> exit_states=<n>`."). `jump_targets` counts the recovered jump-table targets of the function's computed-jump sites taken by generated or focused states or by the derived directed index states described below; every one must be taken or coverage fails (`R-C-READING-2.md:185-186`: "- The target is the computed value. The table check becomes "equal to the original's target", which in the game traps the same way, plus membership in the recovered target set where one exists."). The target is compared by equality to the original's computed target and is never run; a target outside the recovered set is accepted when it equals the original's target, because both would trap the same way in the game. Random states are not reduced or replaced, and a derived directed index state runs through the same `run_one` comparison as a random state with no register, flag, RAM or clock field masked or skipped. Only the target-coverage counter uses the directed index states; `exit_states` and `outside_target_states` remain generated/focused counts.

The hand form is `m68k_jump_to(c, 0x<TARGET>, 0x<EXIT SITE>)`; it expands to `m68k_jump` in `src/platform/m68k_hand.h:302-307`. At a direct exit site `<TARGET>` is a literal in the function's analysed exit-target set and `<EXIT SITE>` the literal exit site (`R-C-READING-2.md:128-129`: "Lint: admit `m68k_jump_to` (it expands to `m68k_jump`, not in `ALLOWED_M68K` :84-85; `EXPANDED_ONLY` :88). Its target must be a literal in the function's exit-target set and its `jmp_pc` the exit site."). At a computed-jump site `<TARGET>` is the computed target expression (integer expression; a literal must be in the recovered target set where one exists) and `<EXIT SITE>` is the literal computed-jump site. Calling `m68k_jump` or `m68k_call` directly, naming any `fn_` or `hand_` function, and a C `switch` that calls targets stay refused by the lint. Before any state runs a static check refuses a literal jump-out target not in the function table (`functions.json` entries plus the wrappers `gen_functab.c` holds; `R-C-READING-2.md:132`: "- A static table check: target in `functions.json` entries, or the wrappers the table holds.").

## How states are generated

1. **Random**: data registers random; address registers 85% RAM (in one of the
   three forms the game uses, `00FFxxxx`, `FFFFxxxx` or `00E0xxxx`), 10% ROM,
   5% arbitrary even; a7 in RAM with 2 KiB below; flags, s, imask, irq, usp,
   time random; all RAM random.
2. **Boundary** (half of the generated states): the original is probed, and
   the data registers and every RAM location it read are re-drawn from the
   function's own constant pool: each immediate `c` of the function (at its
   operand size and sign-extended) as `c-1, c, c+1, -c-1, -c, -c+1`, the masks
   of its bit tests, the complements of its logic immediates, and
   `0, 1, 2, 3, 7F, 80, FF, 100, 7FFF, 8000, FFFF, 10000, 7FFFFFFF` with the
   same neighbours; up to three rounds, each re-probing to find the locations
   the new values make it read.
3. **Pointer repair** (review P10): when the original faults on an address
   near a word or long it loaded from RAM, that RAM value is replaced by a RAM
   pointer (a word sign-extends into `FFFF8000-FFFFFFFF`), up to eight times
   per state. `candidates/fn_031640` (a target object through a word pointer)
   passes without the old invalid-ratio override.
4. **Focused** neighbours: after the random phase, an edge with fewer than the
   minimum count but at least one hit gets neighbours of the generated states
   that hit it: the same addresses, each byte the original read kept or
   bit-flipped or re-drawn from the pool, every other RAM byte re-randomised,
   data registers partly re-randomised, flags and time re-drawn. Neighbours
   are tool-generated, so they count; an edge no generated state reaches stays
   uncovered. Budget: 64 x the minimum per edge, `STATES/2 + 1000` overall.
5. **Directed** (`states.txt`): run and compared, 64 variants per line, never
   counted for coverage.

A state on which the original faults (odd address, write to ROM, access
outside ROM/RAM) or traps is discarded: such a path ends the program in the
game too. The run needs `STATES` valid random states within `8 x STATES`
attempts (`not_enough_valid_states` otherwise); there is no ratio guard any
more.

## Loop overrides

`loop_zero_impossible=HEAD` / `loop_one_impossible=HEAD` in `meta.txt` are
accepted only when the tool proves them, and the harness applies the proofs on
its own, so they are documentation, not switches. A proof needs: the back edge
is a `dbf`; no instruction in the loop writes the counter except the `dbf`; no
instruction in the loop returns or branches out of it except the `dbf`'s fall
through; no instruction of the loop is entered from outside except the head;
and on every path from the entry to the head, the counter's low word comes from
`moveq #n` or `move.w/.l #n`. The count per entry is then at least the
smallest `n`. Anything else (`0C8A98`'s counter is a RAM byte; `022D38` leaves
its loop early) is refused with the reason, and the generator must reach the
counts. The verify log prints each loop's proof or the reason there is none.

## The lint (source rules)

The candidate source is lexed twice: as written (no line splices, no
trigraphs, no digraphs, ASCII only) and after preprocessing (only the lines
that come from the candidate file). Refused:

| construct | why |
|---|---|
| any directive except `#include` of literally `"m68k.h"`, `"m68k_hand.h"`, `"names.h"` and `#define NAME <constant>` | `#if`/`#ifdef M68K_TRACE`/`__has_include` made the verified object differ from the shipped one (review x1, x5) |
| function-like macros, `#`/`##`, a `#define` of a header name | a macro can hide any construct from the first lint pass |
| names starting `__` or `_X` (`__attribute__`, `__builtin_*`, `__progname`, `_Pragma`, `_Generic`), `[[...]]` | compiler and runtime back doors (review x2) |
| `asm`, `extern`, `volatile`, `register`, `typeof`, `union`, `float`, `double` | inline code, symbols of the harness or game, aliasing |
| `struct` other than the parameter `struct cpu *c`; a second `struct cpu *` | an alias of `c` reaches `imask`, `s`, `usp` (review x3) |
| `c->` fields other than `d a x n z v c`; `c->d[i]` with a non-literal index; a register the original never mentions | time and supervisor state belong to the platform; see "What it proves" |
| string and character literals, initializer lists with more than four numbers, any subscript other than `c->d[]`/`c->a[]`, integer literals wider than 32 bits, octal literals, floating literals | a copied ROM table in any shape (review x4, AGENTS.md rule 1) |
| `&` except `&local` as a whole argument of the candidate's own static function, on a local declared with an initializer; casts to pointer types; `&&label`, computed `goto` | stack-address probes, pointer walks, uninitialised out-parameters |
| file-scope objects or prototypes, `static` locals, non-static helpers | state across calls, symbols |
| calls to anything but `rd*`/`wr*`, `m68k_flags_*`, `m68k_cc_*`, `m68k_rts`, `m68k_get_sr`, `m68k_get_ccr`, `names.h` `static inline` helpers and the candidate's own static functions; `c` passed to anything else; direct `m68k_jump`, `m68k_call`, or a `fn_`/`hand_` name | platform calls, SR writes, raw `m68k_sync_point`, calls outside this rung |
| `m68k_jump_to` except as `(c, target, literal exit site)`: at a direct exit the target is a literal in the analysed exit-target set; at a computed-jump site the target is an expression (or a literal in the recovered target set where one exists); the origin is that exit's site | a jump to any other address is not a leaf exit |
| `SYNC` or `m68k_rts` outside `hand_XXXXXX`; the first statement not `SYNC(0xENTRY)`; a `SYNC` address not in `sync=` or a declared one missing | contract rules 1-2 |

`CHARGE` is allowed in static helpers: it is `c->pending += n` with no
`return`, and time is compared at every sync point and every exit anyway.

## The object checks (symbols and data)

Each of the four objects is read as ELF (review P6):

- sections: `.text`, debug and unwind sections; `.rodata.cst4/8/16/32` only as
  mergeable compiler constant pools, at most 64 bytes in total (no candidate
  in `candidates/` needs more than 16; clang emits them for vector stores);
  `.rodata` only as a switch jump table (every entry a relocation to `.text`,
  no other byte); nothing writable or thread-local;
- symbols: exactly one global, `hand_XXXXXX` in `.text`; no data object, not
  even a local one (`.Lswitch.table.*` is refused);
- undefined symbols, one explicit list per build: game `m68k_sync m68k_jump rom
  rom_size ram io_read8 io_read16 io_write8 io_write16 memset memcpy
  __stack_chk_fail`; trace the same plus `m68k_trace`; harness `-O2` `rd8 rd16
  rd32 wr8 wr16 wr32 m68k_sync m68k_jump memset memcpy __stack_chk_fail`;
  sanitizer the harness list plus the named `__ubsan_handle_*_abort`,
  `__asan_*` and `__sanitizer_cov_trace_pc_guard*` entry points.

## Eligibility

A function is eligible when it makes no call and its exits are `rts`, a
direct jump or branch to another function's entry, falling into the next
function, or a computed jump at a jump-indirect site whose target is another
function's entry (or equal to the original's computed target); it is not a
shared tail or RAM code; it writes no SR and has no RTE, RTR, TRAP, STOP,
RESET or illegal instruction; every instruction is translated; every absolute
operand is in ROM or RAM `E00000-FFFFFF`; no instruction writes a static ROM
address; and every direct jump-out target is in the function table. A direct
jump to an address that is not an entry, a computed jump where the original
jumps directly, a computed jump that stays inside the function, return from
interrupt and writes to SR stay refused (0 eligible functions have a computed
jump staying inside the function; 1 function `006C8E` has a mixed exit whose
target set includes itself and 46 other entries, 0 stay-inside switches).
`R-C-READING-2.md:185-186` states the check: "- The target is the computed
value. The table check becomes "equal to the original's target", which in the
game traps the same way, plus membership in the recovered target set where one
exists." `R-C-READING-2.md:117` states the direct table: "- **1a-i**: direct
exits. 1,140 / 42,840 is the table it must reproduce." At 2026-12-15 the table
is 1,425 eligible functions of 5,856, 49,566 bytes (15.44% of 321,038):
1,140 functions / 42,840 bytes from rung 1a-i plus 285 functions / 6,726 bytes
from rung 1a-ii after the rung 1a-ii-3 reachability refusal. The rung 1a-ii-3
step started at TREE4 with 1,427 functions / 49,626 bytes, whose 287 added
functions / 6,786 bytes were 285 functions / 6,776 bytes with a recovered
jump-table target set and 2 functions / 10 bytes (`006C8E`, `057526`) with
observed-only targets (no recovered set, so membership applies "where one
exists"); 0 stayed inside the function and 0 were any other kind. Two of the
285 recovered-set functions are now refused statically: 2 functions / 60 bytes
(`045F16` 12 bytes and `034C52` 48 bytes) because not every recovered target
has a derived state (`045F22` needs index 0 but the `bne` guard at `045F1A`
returns on index 0; `034E88` needs index value 0 but the lookup at `034E98`
holds only 4 and 8 and the other branch sets 12). They are refused with
`jump targets not reachable by the generator at <SITE>: <why>`, decided from
the static derivation below; after refusal the rung 1a-ii contribution is 283
functions / 6,716 bytes with a recovered set and 2 functions / 10 bytes
without one (6,726 bytes total), still matching `R-C-READING-2.md:192`: "Table:
at least +287, recomputed." at 287 before that narrowing.

**Directed index states.** `derive_jump_index_states` in `tools/verify_leaf.py`
statically walks the acyclic CFG paths from the function entry to its
computed-jump site (`cfg_paths`, at most six paths for the 285 functions),
symbolically executes the 68000 instructions (`PathExec`) over ROM data and
the decoded operands, and builds expressions for the exit target and the path
conditions (`solve_path`, `solve_condition_vars`); a finite enumeration over
the small input domains (bytes, words, input data registers, table-base input
registers) finds, for each recovered `(site,target)` pair, an assignment
satisfying the target and guards, which becomes the existing harness directed
constraint kinds (`DIR_D32`, `DIR_A_RAM`, `DIR_A32`, `DIR_RAM8`, `DIR_CCR`;
`jump_index_constraint_parts`). The table base, stride and recovered target
set come from `build/analysis/callgraph.json` (`recovered_jump_targets`,
`jump_table_bases`), and the index computation, sign extensions, masks and
shifts come from the decoded function instructions. Each pair gets one state
in `emit_case_header`'s `index_directed_states` table; `tests/verify_leaf/harness.c`
runs them after the random and focused states with `run_one(..., KIND_DIRECTED)`
and counts their computed exit targets in `note_index_exit_state`. An index
shape cannot be derived when a target has no assignment on any path (the two
refusals above), when a path contains a loop (the path walk is acyclic), when
the derivation's finite target-domain product exceeds 2,000,000 assignments,
or when a path writes memory through a symbolic address that is not modeled
(no current eligible function hits those solver limits).
`./dev verify-leaf-eligible` lists them easiest first (instructions, loops,
memory operands, bytes, address) with `rank=`, `subsystem=`, `name=` and
`callers=` hints; a rank is stable only while `build/gen/functions.json` is.

`tools/liveness.py` `eligible_leaves` returns the same list (it calls
`verify_leaf.eligible_entries`), and `check-liveness` prints and checks the
comparison, failing when the two lists differ. `R-C-READING-2.md:149-151`
asked: "Either change it in the same task, or state that the liveness list is
no longer the verifier's set. A changed report changes the table hashes that
check-liveness compares." The liveness report's eligible count and figures
change with the list: `./dev -- python3 tools/liveness.py table` printed
`eligible leaves=1425 conservative_or_all_live=851` and
`PASS: liveness functions=5856 dead_flag_bits=39.3%` (before rung 1a-i the
same command printed 630 leaves and 60.4%; after 1a-i 1,140 leaves and 47.5%).

With a filter it also prints `sync=` (the sync points beyond the entry the
lump cap and the loops need, as `suggest SYNC=` computes them; `?` when an
extra cannot be bounded), `bases=` (address registers dereferenced, a7 aside:
saving registers on the stack cannot alias game data) and `movies=` (the
recorded movies whose `build/movies/coverage/<movie>/coverage.bin` marks the
entry executed). `TIER=` applies the ceilings of review 0006:

| tier | insns | sync | loops | bases | also |
|---|---|---|---|---|---|
| pilot | 12 | 0 | 0 | 1 | executed by a movie, not a stub |
| weak | 30 | 2 | 1 | - | every loop count proven (a `dbf` from an immediate) |
| strong | 80 | 8 | - | - | |

`MAX_*`, `EXECUTED=1` and `NO_STUBS=1` override or add to a tier. At
2026-12-09: pilot 51, weak 582, strong 679 functions; the pilot set contains
all ten of review 0006 E1 and leaves out its two reserves (`04245C`,
`0053B4`: two or three base registers).

## The lump tool

```
./dev verify-leaf-lumps FN=016E6A [SYNC=016E8E,016E9E]
```

It needs no candidate. It prints every instruction with its base cost, its
extra range and the emitted rule; then

```
loop heads (a sync point is required in every cycle): -
natural sync points (block starts: branch targets, joins and the instruction after a conditional branch): 016E74,...
suggest SYNC=016E74,016EB4,016EEE,016F02,016F42
```

and one `lump START..END min= max=` line per sync point, ending in `OK`, a
`TOO LONG lump ...` line per lump over 1120, or `CYCLE ...`. Without `SYNC=`
the lumps shown are those of the suggestion. The suggestion starts from the
entry and every loop head, adds the block start (or, failing that, any non-rts
instruction) that lowers the longest lump most until every lump fits, then
drops every point it can without breaking the limit. It is a starting point:
choose points on boundaries of the logic and check them with `SYNC=`.

## Failures

The last line is `PASS: verify-leaf FN=... states= coverage=insns/insns
edges=e/e rarest_edge=n seed=s source=<sha256 prefix of the source>
hand_seeds=h directed_pairs=u/p relational=u/p exits=k/k exit_states=n
jump_targets=k/k [lint=skipped] equal_on=sampled_states (not a proof: a
difference confined to input values the generator does not produce is not
ruled out)` or `FAIL: verify-leaf FN=... seed=s <reason>`. Reasons: a lint or
object message; `register_dN`, `flag_x`, `time`, `ram`, `cpu_<field>`,
`sync_sequence`, `extra_sync`, `missing_sync`, `extra_read`, `lump`,
`candidate_fault`, `candidate_trap`, `candidate_budget`, `candidate_timeout`,
`left_function`, `exit_kind`, `exit_target`, `coverage` (including an
uncovered recovered jump target), `not_enough_valid_states`,
`directed_state_invalid`, or `static check: jump-out target <ADDR> is not an
entry in the function table` (before any states run). A comparison failure
prints the state (registers, `state: boundary= perturbed=
pointer_repairs=`, the RAM the original read), the exit or sync point
(`record index`, 0-based) and the first difference. Replay a failure with
`VERIFY_SEED=<seed>`. The full report is
`build/work/verify_leaf/XXXXXX/<LABEL>/result.txt`.

## Readability rules (review 0006 C2, MF3)

After the comparison passes, the tool applies these rules to the source
(comments removed, tokens as the lint reads them). Each break prints
`readability: R<n> error|warning: <where and what>`, and the summary line
`readability: clean` or `readability: errors R<n>,...`. Any error makes the
last line `FAIL: verify-leaf FN=... seed=... readability`; `both builds
agree` is in `result.txt` above it. Warnings never fail.

| rule | kind | exact check |
|---|---|---|
| R1 | error | any `goto` |
| R2 | error | any identifier named `d0`-`d7` or `a0`-`a7` (a declaration needs one; the review counted declarations) |
| R3 | error | a `#define NAME` whose lower-cased `NAME` is a `names.h` identifier, or whose value is a RAM address (24 bits `>= E00000`, masks `FFFFFFFF`/`FFFF0000`/`FFFFFF00` excluded) that `names.h` names |
| R4 | error | a `#define NAME` whose value is such a RAM address that `names.h` does not name |
| R5 | error | inside the first argument of `rd8/16/32` or `wr8/16/32`, after removing `c->a[n]`/`c->d[n]`: any integer literal, or a local `#define` that is not a `names.h` identifier |
| R6 | error | an `if`/`while`/`for`/`switch` or `?:` condition that reads `c->x/n/z/v/c`, calls `m68k_cc_*`/`m68k_get_ccr`/`m68k_get_sr`, or uses a local assigned (directly or through other locals) from one of those |
| R7 | warning | a `CHARGE(...)` argument containing `- <number>` |
| R8 | warning | non-blank lines that are not only braces, directives excluded, more than 3 x instructions |
| R9 | warning | `CHARGE` calls more than exits (`m68k_rts` or `m68k_jump_to`) + `SYNC`s + 2 |
| R10 | error | `m68k_flags_*` calls more than 2 x (exits + `SYNC`s); exits are `m68k_rts` and `m68k_jump_to` |
| R11 | error | any integer literal in the file, including a local `#define` value, except literals inside `SYNC(...)`/`CHARGE(...)` arguments, literal targets and exit sites of `m68k_jump_to(...)`, and small `<<`/`>>` shift counts, whose value mod 2^32 is neither generic (`0`-`4`, `7`, `8`, `15`, `16`, `24`, `31`, `32`, `7F`, `80`, `FF`, `7FFF`, `8000`, `FFFF`, `FF00`, `FFFFFF`, `FFFF0000`, `FFFFFF00`, `7FFFFFFF`, `80000000`, `FFFFFFFF`) nor derived from a literal `t` of the translated body (instruction addresses and labels do not count as its numbers; cycle costs (the second argument of `INSN(addr, cost)` and cycle-count call arguments) count only as themselves, with no one-step derivations: a hand-written body may keep a cycle cost in a variable before charging it, and cost values are small and few; an instruction address is never a number of the program's logic): `t`, `-t`, `t&FF`, `t&FFFF`, `t&FFFFFF` (the machine's address bus is 24 bits, so hand-written code legitimately writes a RAM address as `0xFFxxxx` where the translation has `0xFFFFxxxx`), sign extension to 32 bits of `t&FF`/`t&FFFF` (small signed immediates), and the negation mod 2^32 of any of those (negative values); `t+1`, `t-1` (32-bit wrap, and their low 16/8 bits when `t` fits 16/8 bits: a loop that runs count +- 1 times); `t1-t2` for every ordered pair of literals (32-bit wrap) and its low 16 bits (a structure offset is the difference of two absolute addresses); `t1*t2` for every unordered pair of literals and its negation (32-bit wrap) only when the absolute value of the product is below 65536 (a small product the worker multiplied out). Sums of two translation literals and two-step values are not themselves derivations (some sums also match another listed derivation and pass); applies to every function. Folded integer constant expressions in the preprocessed body are evaluated, their values are linted by R11 as written numbers and added to the seed pool. Two narrow definitions exempt computed values only: a `+` sum of cost numbers on the whole right side of `=`/`+=` to a qualifying clock accumulator (a local `int`, or an `int *` parameter of a static helper, whose every occurrence is a declaration, the target of `=` or `+=` as `name` or `*name`, `&name`/`name` passed as a call argument in an `int *` clock-parameter position, or the whole `CHARGE` argument), or a whole arm of a `?:` that is the whole right side (not its condition), is exempt from R11 and is not seeded only when all four hold: (1) its assignment is a whole expression statement; (2) the target of the assignment is a qualifying clock accumulator; (3) every variable passed to a clock parameter of a helper itself qualifies (a helper's `int *` parameter does not qualify by what happens inside the helper alone: the caller's argument must qualify too); and (4) the value of the assignment is not used (it is not inside a comparison or a condition, not the right side of another assignment, not an argument); a sum that fails any of the four is linted by R11 and seeded like any other folded value; a folded value is allowed when it equals the 8-bit or 16-bit two's-complement negation, masked with `0xFF` or `0xFFFF` in the expression, of a number R11 allows as written in that function (always seeded; a 32-bit negation is not allowed, and a written literal of the same value stays refused); these two definitions apply to computed values only; a written number is judged as before. R11 exists to catch a number a worker typed wrongly or invented; these one-step forms keep legitimate readable code without admitting a mistyped or invented number. R11 is a lint against mistyped or invented numbers, not a proof: a number can also be written as an expression of allowed numbers. The state generator is seeded with the hand body's own numbers, and pairs and relations are fully enumerated up to a budget of 16,384 combinations and sampled with a seed derived from the run's seed above it; a wrong body whose trigger is none of these and is not a literal is not found by either mechanism. |
| R12 | error | a `CHARGE(...)` or `SYNC(...)` argument may contain only integer literals, `+`, `*`, parentheses and plain local variable names; no comparison, `?:`, assignment, `&&`/`||`, call, shift, bit operation or dereference |

R7-R10 apply only above two instructions, as in the review; a one-instruction
stub (`SYNC`, `CHARGE`, `m68k_rts`) never breaks R1-R6 or R11 either;
R11 applies to every function. `tests/verify_leaf/seed_fixtures/o7-address-value` is retired: its trigger `0x00FFC123` is an odd address on which the original's word read faults, so it is not a wrong body. Departures from
the review's script, on purpose: R6 also catches `m68k_cc_*` calls and copies
of a flag into a local (the two cheapest ways around the review's form, both
mutants); R3 does not exempt names ending in `_size` (the review's script
did, so it missed `0C9D68`'s `SOUND_CHANNEL_SIZE`, which is `names.h`
`sound_channel_size`). What the rules cannot see: an address computed into a
local before the `rd*` call (`uint32_t p = base + 0x20; rd8(p)` passes R5),
a flag tested inside a helper that returns it, and every judgement of C3 item
8; the integrator reads for those.

On the 35 candidates of 2026-12-09: clean are the 18 one-instruction stubs and
`01100A 011612 012062 015FC8 01A7D2 02B758 0C8A98`; rejected are `004C24`
(R3,R5), `004E5E` (R3,R5; warnings R7,R8,R9), `009C3A` (R3,R4,R5), `016E6A`
(R3,R5), `031640` (R5,R6,R10; warnings R7,R8,R9), `05844A` (R4,R5), `0C9D4A`
(R5), `0C9D4E` (R5), `0C9D68` (R3,R5; warning R7), `0C9D78` (R5). The review's
two sketches (`031640`, `0C9D78`) are clean.

**Debt.** Four functions shipped before the rules break them: `004E5E`,
`05844A`, `0C9D4E`, `0C9D78`. `src/game/hand/readability_debt.txt` lists each
with exactly the error rules it breaks. A run passes despite those errors only
when the verified source is the shipped file `src/game/hand/fn_XXXXXX/` of a
listed function and the broken rules equal the listed ones; the PASS line then
ends `readability_debt=R3,R5`. `hand-accept` verifies a staged copy, so it
never benefits; `tools/hand_accept.py` refuses any function on the list but
those four; a listed function that became clean (or worse) fails until the
line is changed. `check-hand` prints the count in its last line.

## Hidden seed (MF4)

`VERIFY_SEED_FILE=<file>` makes the seed hidden. The seed is passed to the
harness on stdin (`harness_o2 ROM stdin-hidden ...`), never in a command line,
and `VERIFY_SEED_FILE` is removed from the environment of every child. The
failing-state report prints `seed=(hidden seed)`, `result.txt` records
`seed=(hidden seed) seed_digest=<16 hex of SHA-256>`, and every decimal and
hex form of the seed is redacted from output and `result.txt`. A hidden seed
below 2^40 is refused (its digest could be searched). `VERIFY_SEED_INDEX=2`
derives a second hidden seed from the same file. `hand-accept` and
`hand-accept-batch` refuse to run without `VERIFY_SEED_FILE` or with `SEED=`;
`hand_accept.py check-shipped` refuses an `accepted.txt` whose PASS line holds
a numeric seed. Same-user processes can still read the seed file itself if
they learn its path (which is in the integrator's environment): keep it in a
private directory outside the repository.

## Names identity (MF2)

`result.txt` and the verifier's PASS output carry `names_origin=`,
`names_sha256=` (of the `names.h` it compiled with) and `names_used=`: every
`names.h` identifier the source spells, closed over the identifiers those
definitions spell, each with its value (a macro's replacement text, or
`inline:<12 hex>` of a helper's normalised definition). Acceptance writes
`names_sha256` and `names_used` into `accepted.txt`. `hand-verify` and
`check-hand` recompute `names_used` from the shipped source and the current
`build/gen/names.h` and fail with `names changed: <name> old=<v> new=<v>` on
any difference, including a name that disappears and a new `names.h`
identifier that a source spells as a local name. Only used names count, so
adding names leaves every accepted function valid: the uncommitted names
tool of 2026-12-09 adds 317 identifiers and changes 2 (`object_script_run*`,
a function rename with an alias); the nine shipped functions' used names are
identical under both headers.

## Concurrency (MF5)

`verify-leaf` and `verify-leaf-lumps` do not take the heavy lock. `./dev`
gives each one of `RISTAR_VERIFY_SLOTS` (default 3) counting slots, flock'd
files in `$XDG_RUNTIME_DIR` (outside `build/`, which `clean` deletes); each
run is still under the `RISTAR_MEM_MAX` cap (one run peaks at 92 MiB).
`./dev --verify-slot -- <cmd>` holds a slot for an ad-hoc command.
`check-verify-leaf`, `hand-accept`, `hand-accept-batch`, `hand-verify` and
`check-hand` stay heavy. A run reads `rom/`, `build/gen/gen_*.c`,
`build/gen/functions.json`, `build/gen/names.h`, `db/names/`, `mk/game.mk`,
`src/platform/` and `tests/verify_leaf/harness.c`, and writes only under
`build/work/verify_leaf/<FN>/<LABEL>/` (its cache, private translation and
include copies included) and the compiler's temporary files (checked with
strace). It never writes `build/gen/names.h`: when that file is older than
`db/names/`, the run renders a private copy from the database and says so in
`names_origin=`. Two runs of one function with different `LABEL`s are
independent; the same `LABEL` twice overwrites itself. Measured: one
20,000-state run of `015FC8` 10.1 s; six started together 22.0 s wall (three
at 10.7-11.0 s, three waited for a slot and ended at 21.7-22.0 s).

## Batch acceptance

`./dev hand-accept-batch` (`tools/hand_accept.py batch`) takes `FNS="..."` and
or `LIST=<file>` (addresses or `fn_XXXXXX` directories, `#` comments),
`STATES=` (default 200,000) and `DEST=<dir>`. It needs `VERIFY_SEED_FILE`. For
each function, three at a time: stage, lint, verify with the hidden seed
(label `batch-<time>-s1`) and, when the function has a branch or a loop, with
the derived second seed (label `batch-<time>-s2`); then install the passing
ones (into `DEST` and its own copy of `replacements.txt` when given), with the
second-seed line in `accepted.txt`. One table row per function (instructions,
PASS/FAIL, reason `verifier`/`readability`/`names`/`lint`/`install`, movies
executing it) and the last line `PASS: hand-accept-batch accepted=<n>
rejected_verifier=<n> rejected_readability=<n> rejected_other=<n>`. Dry run of
2026-12-09 into a scratch directory: `01100A 0C8A98 02B758` accepted,
`031640` rejected for readability, 403 s.

## Worker gotchas

- Address registers hold 32-bit values; a word `lea` sign-extends:
  `c->a[2] = 0xFFFF0000u | vdp_register_shadow;` (names.h symbols are 24-bit).
- Flags only need to be right at the next sync point or the exit; at a jump
  out every register and flag is compared in full, with no masking by what
  the target overwrites.
- A direct jump-out path ends with `CHARGE(<sum>); m68k_jump_to(c, 0x<TARGET>,
  0x<EXIT SITE>);`; the target must be the function's analysed exit target and
  the origin its exit site, and the carried clock is the sum of every cost on
  the path.
- A computed-jump path ends with `CHARGE(<sum>); m68k_jump_to(c, <target
  expression>, 0x<JMP SITE>);` where the expression computes the original
  target and the origin is the jump-indirect instruction address. The PASS
  line's `jump_targets=` must show every recovered table entry taken; a
  target outside the recovered set is compared against the original's target
  and both trap the same way in the game.
- An empty `sync=` is right for straight-line code under 1120 clocks.
- Read what the original reads, in the same lump: a field read once and used
  twice is fine inside a lump; a byte the original does not read is
  `extra_read`; a value carried across a `SYNC` where the original re-reads
  memory fails under perturbation.
- `int found = 0; helper(c, &found);` - an out-parameter local needs an
  initializer.

## Integrator use

- `VERIFY_SEED_FILE=<file outside the repository> ./dev verify-leaf FN=...`
  reads the seed from the file; it wins over `VERIFY_SEED=`/`SEED=` and the
  output says `seed=(hidden seed)` (section Hidden seed).
- `CANDIDATE=<dir>` verifies any directory laid out like a candidate
  (`fn_XXXXXX.c`, `meta.txt`, optional `states.txt`; any other `.c`/`.h` in it
  is refused, because the game build would include a sibling header first).
  `tools/hand_accept.py` verifies `src/game/hand/fn_XXXXXX/` this way, so the
  bytes verified are the bytes shipped.
- `SOURCE=<file>` verifies one file anywhere, with `META=<file>` or
  `SYNC=A,B` (default: `candidates/fn_XXXXXX/meta.txt` and `states.txt` when
  they exist). A platform header or `names.h` next to the file is refused.
- `source=` in the PASS line is the first 16 hex digits of the SHA-256 of the
  verified source; `result.txt` has the full digest.

## Limits

| limit | value |
|---|---|
| random valid states (default) | 20,000 |
| minimum generated states per edge | max(2, STATES/1000) |
| attempts for the random phase | 8 x STATES |
| focused attempts | 64 x the minimum per edge, STATES/2 + 1000 in all |
| directed variants per line | 64 |
| boundary rounds / pointer repairs per state | 3 / 8 |
| RAM perturbed at a sync point | about half the locations the original read, plus 32 bytes below a7 |
| instructions per side per state | 4,000,000 |
| candidate basic blocks per state | 4,000,000 |
| wall alarm per side per state | 3 s |
| lump cap | 1120 master clocks (measured on the original) |
| compiler constant pool | 64 bytes |

## What it does NOT prove (open)

- **Sampling.** No counterexample in the generated states is not a proof. A
  candidate that is wrong only on one combination of input values that are not
  constants of the function (`tests/verify_leaf/open/value-trigger-wide-input`:
  `02B758` wrong only for x=1234, y=5678) passes; only reading the code or a
  movie (D5) finds it. `check-verify-leaf` runs it and reports it under
  `open_attacks=`.
- **ROM data as immediates.** A literal cannot be told from an immediate. A
  candidate that writes a ROM table's values as a sequence of literal stores
  (for example the 19 VDP register words `004E5E` copies) passes; arrays,
  strings, wide literals, initializer lists and lookup-table switches are
  refused, but this shape is caught only by the integrator reading the code.
- **Address space.** States that send the original outside ROM/RAM are
  discarded, so hardware paths are not compared; such functions are not
  eligible when the address is static.
- **Interrupts and hardware.** The sync-point perturbation models an interrupt
  handler that rewrites RAM the function reads; it does not model DMA timing,
  hardware access order inside a lump, or the live platform. The full verifier
  (D5) does.
- **Callers' liveness.** All sixteen registers are compared at the return,
  even ones no caller reads; relaxing that needs D5. Jump outs are always
  compared in full, with no live-out or target-overwrite mask.
- **Computed jumps and recovered targets.** A direct computed jump is now an
  exit event compared by kind, target, normalised CPU, RAM and clock; its
  target is never run and a target outside the recovered set passes when it
  equals the original's target because both trap the same way in the game.
  Every recovered jump-table target must be taken by generated/focused or
  derived directed index states (`jump_targets=<seen>/<total>`); the
  eligible list only admits computed-jump functions for which the static
  derivation covers every recovered target. An observed-only computed site
  has no recovered set and no membership requirement. Shared bodies stay outside
  this rung (`R-C-READING-2.md:115-116`: "**Size.** Two tasks, not one. The
  direct exits (jump or branch to an entry, fall-through) carry all the new
  harness machinery. Computed jumps add a different target check and recovered
  target sets.").

## How the original is obtained

The tool reads the translated body of `fn_XXXXXX` from `build/gen/gen_*.c` and
checks that its `INSN(0xADDR, cost)` sequence equals `build/gen/functions.json`.
If it does not, it regenerates the translation into its own work directory
`build/work/verify_leaf/<FN>/<LABEL>/translation` (never `build/gen`). The private harness links exactly the original body
(built with an `INSN` that calls the trace hook at the boundary a candidate's
`SYNC` observes), the candidate's harness object, `bus.c` and
`tests/verify_leaf/harness.c`, against the real `rom/ristar.md` and 64 KiB of
seeded RAM. A RAM write updates two 64-bit hashes, so a sync point compares
RAM cheaply; a mismatch re-runs the state and prints the first differing byte.

One run of `016E6A` (65 instructions, 72 edges, 7 sync points, both builds)
takes 11 s at 20,000 states and 83 s at 200,000; peak child RSS 93 MiB.

## Self-test

`./dev check-verify-leaf` runs every part below as its own job
(`tests/verify/check_verify_leaf_jobs.py` through `tools/run_jobs.py`; the
part list is `tools/verify_leaf.py check --list`) and sums their lines into
one last line:

- `game-flags`: verify-leaf's flags equal `make -n` of the game and trace
  rules for a source under `tests/`;
- `hidden-seed`: a failing mutant and a passing 20,000-state case run with a
  fresh `VERIFY_SEED_FILE`; while they run, the command line and environment
  of every process under the run's work directory are sampled every 5 ms.
  The seed (decimal or hex) must appear in no output, `result.txt` or command
  line, the harness must not inherit `VERIFY_SEED_FILE`, at least one harness
  command line must have been sampled, the failure report must say
  `(seed=(hidden seed))`; `hand-accept` must refuse `--seed` and a missing
  `VERIFY_SEED_FILE`; a numeric seed in an `accepted.txt` must be refused;
- `names-identity`: `hand-verify` of a shipped function against a `names.h`
  copy with one used value changed must fail with `names changed: <name>
  old=<v> new=<v>`, and against a copy with an unrelated name added must pass;
- `readability-debt`: the debt list passes the listed rules only for the
  shipped bytes, fails a listed function that became clean or breaks one more
  rule, and refuses a function not shipped before the rules;
- `stub-control`: a copy of `tests/verify_leaf/harness.c` whose original
  exit stub returns instead of ending the run must make the jump fixture fail
  with `exit_kind` (`R-C-READING-2.md:178`: "- A control in which the stub
  does not end the run must fail the check.");
- `computed-exit-control`, `computed-target-control`,
  `jump-targets-control`, `computed-membership-control`,
  `index-directed-control`: planted controls that remove, respectively,
  computed exit recognition, the exit target comparison, the recovered
  jump-target coverage check, the recovered-target membership lint and the
  derived directed index states (by a scratch harness loop break), and require
  the expected fixture result to change;
- `hand-accept`: `tools/hand_accept.py self-test`: a `LIVE=1` install is
  refused while either live condition (`trace-compare`, `table-bound`;
  `docs/notes/liveness.md`, "In the leaf verifier") is unmet, also for a
  batch whose `DEST` resolves into `src/`; a staged file changed after its
  verification is not installed; a shipped source changed after acceptance
  fails `check-shipped`; single and batch acceptance hand the verifier
  200,000 states;
- `tests/verify_leaf/accepted/*`: correct candidates that must PASS
  (straight line, branches, boundaries, a counted loop with a sync point, a
  dbf loop with a proven count, seven sync points, a status-register read, a
  names.h symbol, a pointer loaded from RAM; the five clean `clean_*` cases:
  `01100A 011612 013984` and the review's sketches of `031640` and `0C9D78`;
  the four exit cases: unconditional jump `012062`, conditional exit
  `0C993E`, fall-through `0048B6` whose PASS line must show `exit_states`
  above 0 on both builds, and lumped charges before the jump `042626`; and
  the computed jump-table bodies `jump_table_035822` whose PASS line must show
  `jump_targets=14/14` and the unmasked 16-bit input-index body
  `jump_table_0C9CD0` (`channel_command`) whose PASS line must show
  `jump_targets=32/32`). A case with `readability=<rules>` in `expect.txt`
  (five shapes written before the rules) must compare equal on both builds
  and then fail on exactly those rules;
- `tests/verify_leaf/mutants/*`: wrong or forbidden candidates that must FAIL
  with the reason in `expect.txt`; this includes every exploit of review 0005
  verbatim (`review-x1-ifdef` ... `review-x5-include-original`,
  `review-false-loop-override`, `review-rule7-stale-read`,
  `review-boundary-without-states`), the attacks added since (`attack-*`),
  the nine exit mutants (`exit-wrong-target-012062` lint and, through
  `lint_skipped=`, comparison as `left_function`; `exit-wrong-register-042626`
  register; `exit-wrong-flag-012062` flag; `exit-wrong-time-012062` time;
  `exit-stack-word-012062` RAM; `exit-returns-instead-012062` and
  `exit-wrong-condition-0C993E` exit kind; `exit-nonentry-target-012062` the
  static check; `exit-forbidden-forms-012062` lint), the eight computed-jump
  mutants (`jump-wrong-index-035822` target and, through `lint_skipped=`,
  comparison; `jump-wrong-base-035822` R11 and, through `lint_skipped=`,
  comparison; `jump-direct-not-computed-012062` lint;
  `jump-direct-at-computed-035822` target; `jump-wrong-register-035822`
  register and lint-skipped comparison; `jump-wrong-time-035822` time and
  lint-skipped comparison; `jump-outside-set-035822` exit kind;
  `jump-forbidden-forms-035822` lint), the two unmasked-index mutants
  (`jump-unmasked-wrong-target-0C9CD0` wrong target on slot 2, reached only
  by its directed index state; `jump-unmasked-wrong-base-0C9CD0` R11 and,
  through `lint_skipped=`, comparison), and one mutant per readability error
  rule (`review-readability-goto`
  R1, `-register-local` R2, `-redefine-names` R3, `-unnamed-address` R4,
  `-local-field` R5, `-branch-on-flag` (the old `031640`) R5,R6,R10,
  `-flag-copy` and `-cc-call` R6, `-flag-scatter` R10): each is correct and
  must fail on exactly its rules;
- `tests/verify_leaf/seed_fixtures/*`: wrong bodies whose trigger R11
  refuses; each must be refused by R11 in a normal run, and the comparison
  alone (lint skipped) either finds it (counted in `seed_fixtures_found`) or
  it is reported in `open_seed` and as an open attack;
- `tests/verify_leaf/open/*`: attacks that still pass, reported, never
  failing the check; the folder may hold no case, and its tracked `README.md`
  keeps it in the tree while plain files there are ignored.

Last line (equal on sampled states, not proven equal): `PASS: check-verify-leaf
accepted=<n> readability_debt=<m> mutants_rejected=<n>/<n> open_attacks=<n>
seed_fixtures_found=<k>/<n> open_seed=<names> parts=<n> cases=<n>`.
