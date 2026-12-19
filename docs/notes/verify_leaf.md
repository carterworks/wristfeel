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
./dev check-verify-leaf-cases | check-verify-leaf-mutants [ONLY=...] its two halves, one per suite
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
  run and compared but never count (review P2), though a writer's line can
  be the parent of focused states, which do (step 4 below). Each edge must be
  taken by at least `max(2, STATES/1000)` generated states (20 at the
  default, 200 at the integrator's `STATES=200000`), and those states must
  come from at least `min(4, that minimum)` independent roots: a generated
  state is its own root, a focused state's root is its parent. Writer lines
  may supply at most half of the roots counted (2 of 4), because a writer
  chooses them and they may share whatever makes a wrong copy look right:
  every edge needs two generated states of its own at the default (one
  below `STATES=3000`). The report prints every edge's count and its roots
  as `roots=<generated>+<writer lines>`; an edge short of either fails
  `coverage` (`uncovered edge ...: N generated states from R independent
  roots ...`). A rare edge that random states reach only a few times in
  20,000 may need `STATES=200000` (the count acceptance runs) to collect its
  roots: a `coverage` failure at 20,000 on a new candidate is not a defect
  in it. Run it again at 200,000 before changing the code.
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
   time random; all RAM random. A writer's `aN=ram+...` takes its form from
   a hash of the whole state token, so the replicas of one line differ in it
   (before round 8 every replica was `FFFFxxxx`).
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
4. **Focused** neighbours: after the random phase, an edge short of the
   minimum count or of independent roots gets neighbours of the states that
   hit it: up to eight generated states and up to eight compared replicas of
   the writer's `states.txt` lines, taken in turn (only writer lines once the
   count is met and a writer root is still wanted). A focused state is a
   fresh draw from the generator, like a random state, except for what the
   parent's branch conditions read on its way to the edge:
   - **the slice**: the parent is run once more with a trace of its
     instructions and of every RAM read and write up to the step that takes
     the edge. From that step back to the start, every branch condition
     (`Bcc` flags, a `DBcc`'s counter, a computed jump's registers, a
     divisor, `CHK`) needs the locations it reads, and an instruction that
     defines a needed location needs what it was computed from (a table per
     instruction from `tools/verify_leaf.py`, `flow_groups`: register bytes,
     flags, the instruction's reads and writes; a location an instruction
     may leave as it was counts as a source too). A needed RAM byte that no
     earlier write defined was read from the start state, and is pinned by
     its place in the sequence of reads; a byte read from ROM is fixed by
     its address, so that address's registers are pinned instead. What is
     needed at the start is pinned: register bytes and flags at their values,
     RAM bytes at the read that took them;
   - **the draw**: every register, every flag, `sr`, time and all RAM are
     drawn again from the generator, the pinned register bytes and flags are
     set to the parent's values, caller counters are capped as in a random
     state, and the original is probed: each pinned
     read is followed to the address this state reads it from, the parent's
     byte is put there, and the probe repeats (16 rounds at most, pointer
     repair as for a random state) until the pinned reads hold their
     values. It stops at the first read that is not the parent's (another
     instruction, ROM, a byte the run wrote first, or one another pin wants
     different): the reads after it no longer correspond.
   An address register that only reaches a byte is not pinned, so its high
   word, its form, its distance from the other registers and whether it is
   in RAM at all are as random as in a random state; so are data the
   conditions never read. On `0188B8` a parent pins no register byte and
   about 7 read bytes. A parent whose unperturbed run does not take the
   edge, or whose path to it is longer than the trace (2^21 instructions,
   2^20 reads or writes), gives no focused states; the log prints
   `focus parents usable=U without an unperturbed traced path to the
   edge=N; pinned per usable parent: register bytes=R of 64, read bytes=B`.
   Neighbours are tool-generated, so they count, under their parent's root;
   the writer's line itself never does. A neighbour that no longer reaches
   the edge simply does not count for it. Only a directed state that was
   valid and compared is a parent (it is recorded where coverage is
   committed, after the comparison); its preparation depends on its token
   alone, and a parent that no longer prepares stops the harness. Tool lines
   and caller value lines are not parents. An edge short of roots fails
   `coverage` whatever its neighbours do, but its whole focus budget is
   still spent, so a wrong copy on it fails on a counterexample first. The
   log prints `focused states from writer parents=N of F`. Before round 7,
   neighbours kept the parent's addresses: a wrong `0188B8` and a wrong
   `0156E6` that misbehave on their rare edge only when bit 12 of `a0` is
   clear passed at 20,000 states on three seeds of five, their edge covered
   by neighbours of one random state or of the writer's lines (all
   `a0=ram+0x9000`). They are the mutants `neighbour-address-0188B8` and
   `neighbour-address-0156E6`. Round 7 moved the parent's objects instead,
   which never changed an address's high word or form: a wrong `0188B8`
   that misbehaves only when `a0` is the `00E0xxxx` mirror passed at seeds
   11 and 17 (`neighbour-form-0188B8`; `neighbour-sample-control`). Budget:
   64 x the minimum per edge, `STATES/2 + 1000` overall.
5. **Directed** (`states.txt`): run and compared, 64 variants per line, never
   counted for coverage; their compared replicas are focus parents (step 4).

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

A second proof needs no override: `tools/verify_loops.py` executes the
original abstractly from unknown registers and unknown RAM (immediates and
ROM are known; a register is a value with a mask of known bits, a flag is 0,
1 or unknown), follows both edges of every branch its known flags do not
decide, and carries each loop's per-run class (zero, one, many back-edge
traversals once the head ran, as the harness counts them) in its state.
States at one instruction with the same classes are kept apart up to eight
and then joined, so it ends. A class no completed path reaches is impossible
in every run of the original, and the harness does not ask for it
(`many=impossible(proven)` and so on in the loop line); the log prints
`loop HEAD: per-run count X impossible (proven: ...)`. It claims nothing for
a function with an instruction other than a branch that continues inside the
function (`012956`'s `jmp` at `01296C` to `00631A`: `... continues inside the
function at 00631A; a path through it is not followed, so no count is
claimed`), and neither proof claims a count at a head with more than one back
edge (`0049CC` head `0049D8`, `0073B6` head `0073F4`: `the back edges at ...
share the head; ... no count is claimed`), because each counts one edge's
traversals while the harness counts the head's. This covers a counter
from an immediate stepped by a constant to a constant exit (`053614`: d0 from
0 by 1 to 4; `0044B2`: 8 shifted right to 0), a `dbf` whose count comes from
ROM (`00B6C6` walks a fixed ROM table), and a count of 1 that makes "many"
impossible (`057404`, `05B492`, `006BEC`). An instruction it does not model
makes its operands or everything unknown, which only loses proofs. Every
proven-impossible class, from either proof, is also checked against every
state: a generated or directed state that reaches one fails the run with
`proof_contradicted`.

## Outside events, unreachable code, and states that never return

**Division by zero.** The translated `divu`/`divs` calls
`m68k_trap(c, SITE, "division by zero")`, which in the game prints the site
and ends the program. In the harness that trap at a divide site of the
function is an exit of kind `divide_by_zero` whose target is the site; the
candidate must end the same state with `m68k_divide_by_zero(c, SITE)`
(`src/platform/m68k_hand.h`; the lint requires a literal `divu`/`divs`
address of the function). Kind, site and the syncs before it are compared;
registers, flags, time and RAM after it are not, because the game has
stopped. The game's trap report does show them (`src/platform/trap_report.c`
writes every register and the words at `a7`), so a candidate that keeps
values in C locals reports different registers there; that report is for
diagnosis and is excluded from what is compared. Its `site:` line is
`c->insn_pc`, which in hand code is the last `SYNC` address, so
`m68k_divide_by_zero` sets `c->insn_pc` to the divide's address before it
traps, as `INSN` has in the exact build. `check-hand-helpers` requires that
site: its `divu.w-site` and `divs.w-site` cases put a `nop` before the divide,
so the last `SYNC` is not the divide, and the trap's `trap site=` line must
name the divide in both modes (without the assignment the hand side names
the entry and the check fails). For every divide whose divisor is not an immediate the tool tries to
prove it nonzero from the straight-line chain before it (for example `055D98`
in `055CC6`: the divide at `055D84` already trapped on zero); one generated
state in eight that reaches an unproven divide clears the start register or
RAM word whose value the divisor held, and keeps that change when the
original then traps there. Coverage needs a zero-divisor state at every
unproven divide (`divide SITE zero_divisor_states=N`, `uncovered divide` when
0), and the PASS line says `zero_divisors=<sites reached>/<unproven sites>
divide_seeded=<states seeded with a zero divisor that trapped>`. A proven
divisor is checked against the states too: a compared state of any kind that
traps at a divide proven nonzero fails the run with `proof_contradicted`
(`divide SITE: N state(s) divided by zero where the tool proved the divisor
nonzero`; `divide-proof-control` in the self-test).
A divisor from memory is not seeded; such a function needs its states or is
refused by coverage. The lint refuses a C `/` or `%` by anything but a
nonzero constant or a local (or parameter) tested against zero first in the
same function: `if (v != 0) { ... v ... }`, `if (v == 0) ... else { ... }`,
or an earlier `if (v == 0) ...;` in the same block whose last statement is
`return` or `m68k_divide_by_zero(...)`; C division by zero is undefined where
the 68000 traps.

**Edges the flags decide.** For each conditional branch the tool walks the
chain of single-predecessor instructions before it, tracking the values a
data register's low word can hold and the flags N Z V C can take. When every
reachable flag combination takes the branch (or none does), the other edge is
infeasible: `edge FROM -> TO infeasible (proven: ...)` and every instruction
only that edge reaches is unreachable. Those are not required for coverage,
and a state that reaches one fails the run with `proof_contradicted`; this
holds for generated, focused and directed states alike (focused states count
as generated ones in every proof check)
(`02AC70`: `cmpi.b #$80` then `bge` is always taken; `0057BA`: `bmi` after an
untaken `bpl`).

**Originals that do not return.** On the original side, without the
sync-point perturbation, a loop head reached again with the same registers,
flags and RAM repeats forever (the original reads only ROM and RAM): Brent's
cycle finder over back-edge traversals stops such a state at once. Such a
state, and one whose original is still running after 4,000,000 instructions
or 1,048,576 sync points, is discarded, counted in `no_return` / `budget` and
in the PASS field `original_no_return` (always printed), and its first ten are
printed (`original does not return (state N): ...; discarded, not compared`).
The candidate is not run on it, so nothing is required of the candidate there
and nothing is checked: a candidate that returns where the original loops
forever is not caught (`020794`, `024C20`).

**Perturbation work.** A perturbed state rewrites RAM the original read at
every sync point, so its cost grows with sync points times read addresses.
Once a state has spent 2^24 such steps, its later sync points are not
perturbed, on both sides alike (each side counts its own steps, and the
count per sync point is the same on both), and the state is still compared
but counts as cut short. A state that read more than 4,096 distinct
addresses (the read log's size) counts as cut short too: the addresses past
the log are never perturbed. Perturbation is the only check of contract
rule 7 (RAM read again after a sync point), so:

- an ordinary state (generated, focused, or a tool line, all with counters
  capped) cut short is tolerated up to one in eight, counted over ordinary
  states only; past that the run fails `perturb_truncated`. The first ten
  are printed (`perturbed state N: ...; compared, counted as cut short`),
  then `perturbed compared ordinary states=N, cut short by the perturbation
  budget or read set=T (at most 1 in 8)`, and the PASS line
  `perturbed=N perturb_truncated=T` counts the same ordinary states;
- an uncapped line (a writer `states.txt` line or a caller value) is the
  only state that runs its long count, so it has no such share: its
  perturbed variant counts only if it was perturbed at every sync point and
  every address it read. A caller-value line whose perturbed variant is cut
  short stops retrying and, after every directed line has run, fails
  `counter_line_perturb_budget`; a writer line whose perturbed variants
  were all cut short fails `writer_line_perturb_budget`. The function is
  refused, not tested without the check, and stays translated. The log
  prints `writer line N: perturbed replicas compared in full=F, cut
  short=T` for each writer line.

Before the budget, a perturbed state of `062186`'s correct copy on a
directed line was still running after 3 s under the sanitizer on a quiet
machine (182,909 instructions, 60,202 sync points), and the wall alarm, not
the function, decided whether it was compared; today its caller lines are
perturbed in full (1,407 and 2,815 back edges, nothing cut short).

**No wall clock decides a state.** Every discard above is a count of
instructions or sync points or the cycle proof, and the perturbation stops on
a count of steps, so the states compared are
the same on a loaded and an idle machine. The alarm per side per state (60 s)
is only a hang guard, set far above any run the budgets allow: when it fires
on the original the run fails with `original_timeout` (with the instructions
and sync points run so far), and on the candidate with `candidate_timeout`;
neither discards the state. The SIGALRM handler is installed with
`sigaction`: under `_POSIX_C_SOURCE` glibc's `signal()` resets it after one
delivery, and the next alarm killed the harness (`exit -14`).

**Counters from the caller.** A `dbf` counter whose value at the loop is the
caller's (walking back from the loop's entry edges reaches the function entry
through no write of it but `dbf`, `addq` and `subq` steps) runs up to 65,536
iterations on a random word. Generated and focused states and tool pair and
relation lines keep its low word at most 255 (modulo 256). A tool line that
drew it above 255 keeps its other constraints, and the rewrite is counted
apart: the tool draws thousands of such lines, many at the `dbf` boundary
0xFFFF, and running them uncapped took more than eight minutes of the
sanitizer build for `014F22` alone. Writer `states.txt` lines and the
caller values below are never capped. Above the cap, the counter is tested
as follows:

- For each caller (an edge into the entry from `build/analysis/callgraph.json`,
  or a fall into it) the tool walks back from the call to an immediate load of
  the register (`moveq`, `move.w/.l #n`, `clr.w/.l`). The walk follows a
  call's fall-through too: a path that meets a call is unknown (the
  liveness table's `written=` lists a function's own writes, not its
  callees'), and so is a path that ends anywhere but the caller's entry
  (`004FCA`'s d6 at the `jsr $005050` inside its loop). Any reference to
  the function that lies in no analysed instruction makes every caller value
  unknown, so a caller the analysis cannot see is never silently left out.
  The ROM is searched for the entry as a 32-bit word anywhere (`jsr`, `jmp`,
  `pea`, `lea`, `move` of an absolute long, and pointer tables), for `jsr`,
  `jmp`, `pea` and `lea` abs.w when the entry is below 0x8000, and for every
  8- and 16-bit pc-relative `bra`, `bsr`, `bcc`, `dbcc` and `jsr`, `jmp`,
  `pea`, `lea` d16(pc) whose target is the entry (`005416`: the long word of
  `jsr $005416` at `00BDAA`). A hit in data only makes the values unknown,
  which refuses the function, never accepts more. Three forms are not
  searched: a table of offsets relative to a base outside the analysis; for
  an entry below 0x8000, a bare 16-bit word (`dc.w fn`, `movea.w #fn,An`,
  `move.w #fn,...`), since every such word in the ROM would refuse most low
  entries; and a reference inside an analysed instruction that is not a
  call (`lea fn(pc),An`, `lea fn,An`, `pea`, `move.l #fn`) followed by an
  indirect call the call graph may not resolve. For the seven eligible
  counter functions every analysed reference is a `jsr`, `jmp` or `bsr`
  (and `005F64`'s own `dbf`). Each value found is a required directed line
  `dN.w=value` (`062186`: d7 = 0x057F, 0x0AFF; `005F64`: d7 = 0xF, 0x1F;
  `055608`: d7 = 0x1F), counted as `caller_counter_lines=N` on the PASS
  line.
- When any caller's value is unknown (`014F1E`, `014F22`, `014F26`, whose
  table callers compute d5 with `subq`; `005416` for the long word at
  `00BDAA`), the function is refused with `caller_counter_unknown` before
  any state runs, whatever writer `states.txt` lines it has; the reasons
  are printed (`counter dN: ...`). No seed can change this: the reasons
  come from the call graph and the ROM, not from the states. Such
  functions stay translated, and a writer of hand-written functions should
  not pick them. An earlier round tested such counters on range lines
  (values across 0x0100..0xFFFF); each fix let another wrong copy through
  on some seed (the last one: a wrong `005416` whose first dbf loop, chosen
  by a RAM mode byte on about one fill in 256, never ran above 0xFF), so
  they were removed.
- Every caller-value line must give a compared state twice: the same fill
  unperturbed and perturbed in full (above; up to 32 fills are tried). No
  valid fill fails the run with `caller_counter_uncovered`; a valid fill
  never valid perturbed fails it with `counter_line_unperturbed`. When a
  caller loads the counter above 0xFF, each `dbf` loop of the counter must
  also run above 0xFF **in total, in one run** (the loop's back edges over
  the whole call) on some caller-value line above 0xFF, in both the
  unperturbed pass and the complete perturbed pass of the same fill: the
  harness reads the original's back-edge count of each loop after each
  pass. Each such line keeps trying fills until every loop of the counter
  has run above 0xFF on that line itself (not only on an earlier line), or
  until its fills run out;
  a loop still missing after every line fails the run with
  `caller_counter_loop_uncovered` (`counter dN: a caller loads it above
  0xFF, but no caller value line ran the dbf loop(s) ... above 0xFF in
  total in one run`). When every caller value is at most 0xFF the capped states
  already cover what the callers pass, and nothing more is required. The
  log prints `counter line N (dN.w=...): compared unperturbed and perturbed
  at every sync point on the same fill (attempt K); loops of dN above 0xFF
  in both passes so far: <heads>`. `caller-loop-coverage-control` in the
  self-test raises the threshold out of reach and requires that failure.
- Writer lines may set the counter above 0xFF as extra states, but they
  unlock nothing. They are run in 64 replicas, which alternate whether
  they try a perturbed or an unperturbed variant first; a writer line with
  no perturbed variant compared in full fails the run with
  `writer_line_unperturbed`. A complete replica counts only for the
  counted loops it ran through: when the line's replicas reach a caller
  counter's `dbf` loop and no replica perturbed in full did, the run fails
  the same way (`writer line N: no replica perturbed in full ran through
  the counted loop(s) ...`). `perturbed-lines-control` removes the
  replicas' alternation and `caller-loop-coverage-control` drops the loops
  a complete replica ran through; each requires its failure.

The log prints `counter dN (dbf at ...) comes from the caller: ...`, the
caller values or the reason each is unknown, and after the run what the cap
did: `counter dN: the cap rewrote its low word to below 0x100 in K compared
states (T of them tool directed lines that drew it above 0xFF); V caller
value(s) ran uncapped`.

**Tool directed lines the original cannot run.** A pair or relation the tool
draws can fix input values on which the original faults in every variant (an
odd word index, a pointer of 1, an index past a ROM table). Such a tool line
is reported (`directed tool line N infeasible: ...`) and counted
(`directed_infeasible=<n>/<tool lines>` on the PASS line), never compared; a
writer's `states.txt` line that never runs still fails with
`directed_state_invalid`. Directed states now get pointer repair, which never
rewrites a byte the line fixes, and a pair is never drawn for a read whose
index register is not an input.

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
| calls to anything but `rd*`/`wr*`, `m68k_flags_*`, `m68k_cc_*`, `m68k_rts`, `m68k_get_sr`, `m68k_get_ccr`, the cycle helpers `m68k_mulu_extra_cycles`, `m68k_muls_extra_cycles`, `m68k_divu_cycles`, `m68k_divs_cycles` and `m68k_refresh_skip` (the translation's own; `check-hand-helpers` proves the first against the translator's inline popcount), `m68k_divide_by_zero(c, literal divu/divs address of the function)`, `names.h` `static inline` helpers and the candidate's own static functions; `c` passed to anything else; direct `m68k_jump`, `m68k_call`, or a `fn_`/`hand_` name | platform calls, SR writes, raw `m68k_sync_point`, calls outside this rung |
| `m68k_jump_to` except as `(c, target, literal exit site)`: at a direct exit the target is a literal in the analysed exit-target set; at a computed-jump site the target is an expression (or a literal in the recovered target set where one exists); the origin is that exit's site | a jump to any other address is not a leaf exit |
| a `/` or `%` by anything but a nonzero constant or a local tested against zero first (see "Division by zero") | C division by zero is undefined behaviour |
| `SYNC` or `m68k_rts` outside `hand_XXXXXX`; the first statement not `SYNC(0xENTRY)`; a `SYNC` address not in `sync=` or a declared one missing | contract rules 1-2 |

`CHARGE` is allowed in static helpers: it is `c->pending += n` with no
`return`, and time is compared at every sync point and every exit anyway.

## The object checks (symbols and data)

Each of the four objects is read as ELF (review P6):

- sections: `.text`, debug and unwind sections; `.rodata.cst4/8/16/32` only as
  mergeable compiler constant pools, at most 64 bytes in total (no candidate
  in `candidates/` needs more than 16; clang emits them for vector stores);
  `.rodata` only as a switch jump table (every entry a relocation to `.text`,
  no other byte); `.rodata.str1.N` only as mergeable strings holding exactly
  `division by zero\0` (the report `m68k_divide_by_zero` passes); nothing
  writable or thread-local;
- symbols: exactly one global, `hand_XXXXXX` in `.text`; no data object, not
  even a local one (`.Lswitch.table.*` is refused), except clang's `.L.str`
  label of that string;
- undefined symbols, one explicit list per build: game `m68k_sync m68k_jump
  m68k_trap rom rom_size ram io_read8 io_read16 io_write8 io_write16 memset
  memcpy __stack_chk_fail`; trace the same plus `m68k_trace`; harness `-O2`
  `rd8 rd16 rd32 wr8 wr16 wr32 m68k_sync m68k_jump m68k_trap memset memcpy
  __stack_chk_fail`; sanitizer the harness list plus the named
  `__ubsan_handle_*_abort`, `__ubsan_handle_builtin_unreachable` (the check
  that the `_Noreturn` trap does not return), `__asan_*` and
  `__sanitizer_cov_trace_pc_guard*` entry points.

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
jump_targets=k/k [zero_divisors=z/z divide_seeded=n]
[caller_counter_lines=n] original_no_return=n
perturbed=n perturb_truncated=n
[lint=skipped] equal_on=sampled_states (not a proof: a
difference confined to input values the generator does not produce is not
ruled out)` or `FAIL: verify-leaf FN=... seed=s <reason>`. Reasons: a lint or
object message; `register_dN`, `flag_x`, `time`, `ram`, `cpu_<field>`,
`sync_sequence`, `extra_sync`, `missing_sync`, `extra_read`, `lump`,
`candidate_fault`, `candidate_trap`, `candidate_budget`, `candidate_timeout`,
`original_timeout`, `proof_contradicted`, `caller_counter_unknown`,
`caller_counter_uncovered`, `caller_counter_loop_uncovered`,
`counter_line_unperturbed`, `counter_line_perturb_budget`,
`writer_line_unperturbed`, `writer_line_perturb_budget`,
`perturb_truncated`,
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
| R11 | error | any integer literal in the file, including a local `#define` value, except literals inside `SYNC(...)`/`CHARGE(...)` arguments, literal targets and exit sites of `m68k_jump_to(...)`, and small `<<`/`>>` shift counts, whose value mod 2^32 is neither generic (`0`-`4`, `7`, `8`, `15`, `16`, `24`, `31`, `32`, `7F`, `80`, `FF`, `7FFF`, `8000`, `FFFF`, `FF00`, `FFFFFF`, `FFFF0000`, `FFFFFF00`, `7FFFFFFF`, `80000000`, `FFFFFFFF`) nor derived from a literal `t` of the translated body (instruction addresses and labels do not count as its numbers; cycle costs (the second argument of `INSN(addr, cost)` and cycle-count call arguments) count only as themselves, with no one-step derivations: a hand-written body may keep a cycle cost in a variable before charging it, and cost values are small and few; an instruction address is never a number of the program's logic): `t`, `-t`, `t&FF`, `t&FFFF`, `t&FFFFFF` (the machine's address bus is 24 bits, so hand-written code legitimately writes a RAM address as `0xFFxxxx` where the translation has `0xFFFFxxxx`), sign extension to 32 bits of `t&FF`/`t&FFFF` (small signed immediates), and the negation mod 2^32 of any of those (negative values); `t+1`, `t-1` (32-bit wrap, and their low 16/8 bits when `t` fits 16/8 bits: a loop that runs count +- 1 times); `t1-t2` for every ordered pair of literals (32-bit wrap) and its low 16 bits (a structure offset is the difference of two absolute addresses); `t1*t2` for every unordered pair of literals and its negation (32-bit wrap) only when the absolute value of the product is below 65536 (a small product the worker multiplied out). Sums of two translation literals and two-step values are not themselves derivations (some sums also match another listed derivation and pass); applies to every function. Folded integer constant expressions in the preprocessed body are evaluated, their values are linted by R11 as written numbers and added to the seed pool; a call's result is never a constant, so a fold stops at a call's parentheses (`rd8(0xFFEA3Au) & 0x0F` folds nothing), and the body is parsed with C's precedence and associativity, so a fold is what C itself computes once: every largest constant subexpression, through casts (`(uint32_t)0x80 * 0x7F` folds 0x3F80, `(uint8_t)(0x100 + 0xFF)` folds 0xFF; a cast of one literal is that literal at another width, as a names.h address cast to its word form is, linted as written; a fold under outer casts also passes when the value under the casts is allowed, as a cast narrows like `t&FF`: `(uint8_t)~(0x10 | 0x20)` folds 0xCF and passes when 0xFFFFFFCF is allowed) and unary operators, and every run of constant operands of `+`/`-`, `*`, `&`, `|` or `^` that follows another operand, which C computes once whatever the order (`x + 0x7F + 0x80` folds 0xFF, `x - 0x7F - 0x80` folds -0xFF, `x ^ 0x8000 ^ 0x7F` folds 0x807F; `sizeof` and a subscript are such operands). An operator binds only what its precedence gives it: `266 + 2 * ones * 7` folds nothing (not 266 + 2, and not 2 * 7, which `ones` separates) and `x * 2 + 0x80` folds nothing (not 0x82), while `x + 2 * 7` folds 0xE. Round 7 read precedence but refused every fold after a cast or after another operand of the same operator, so two wrong copies of `01100A` that zero a colour when it equals `(uint32_t)0x80 * 0x7F` or when `(colour ^ 0x8000 ^ 0x7F) == 0` passed at 200,000 states (`r11-cast-fold-01100A`, `r11-chain-fold-01100A`). Two narrow definitions exempt computed values only: a `+` sum of cost numbers on the whole right side of `=`/`+=` to a qualifying clock accumulator (a local `int`, or an `int *` parameter of a static helper, whose every occurrence is a declaration, the target of `=` or `+=` as `name` or `*name`, `&name`/`name` passed as a call argument in an `int *` clock-parameter position, or the whole `CHARGE` argument), or a whole arm of a `?:` that is the whole right side (not its condition), is exempt from R11 and is not seeded only when all four hold: (1) its assignment is a whole expression statement; (2) the target of the assignment is a qualifying clock accumulator; (3) every variable passed to a clock parameter of a helper itself qualifies (a helper's `int *` parameter does not qualify by what happens inside the helper alone: the caller's argument must qualify too); and (4) the value of the assignment is not used (it is not inside a comparison or a condition, not the right side of another assignment, not an argument); a sum that fails any of the four is linted by R11 and seeded like any other folded value; a folded value is allowed when it equals the 8-bit or 16-bit two's-complement negation, masked with `0xFF` or `0xFFFF` in the expression, of a number R11 allows as written in that function (always seeded; a 32-bit negation is not allowed, and a written literal of the same value stays refused); these two definitions apply to computed values only; a written number is judged as before. R11 exists to catch a number a worker typed wrongly or invented; these one-step forms keep legitimate readable code without admitting a mistyped or invented number. R11 is a lint against mistyped or invented numbers, not a proof: a number can also be written as an expression of allowed numbers. The state generator is seeded with the hand body's own numbers, and pairs and relations are fully enumerated up to a budget of 16,384 combinations and sampled with a seed derived from the run's seed above it; a wrong body whose trigger is none of these and is not a literal is not found by either mechanism. A `dbf` counter from the caller is capped at 255 in those states, so above 0xFF only the callers' own values and writer lines reach it; a counter whose caller value the tool cannot read is refused (`caller_counter_unknown`, see "Counters from the caller"). |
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
| minimum independent roots per edge | min(4, that minimum); writer lines count for at most half |
| focus trace per parent | 2^21 instructions, 2^20 reads and 2^20 writes |
| rounds placing a focused state's pinned reads | 16 |
| attempts for the random phase | 8 x STATES |
| focused attempts | 64 x the minimum per edge, STATES/2 + 1000 in all |
| directed variants per line | 64 |
| boundary rounds / pointer repairs per state | 3 / 8 |
| RAM perturbed at a sync point | about half the locations the original read, plus 32 bytes below a7 |
| instructions per side per state | 4,000,000 (original: a repeated loop state stops it at once) |
| sync points per side per state | 1,048,576 |
| perturbation steps (sync points x read addresses) per perturbed state | 2^24, then its later sync points are not perturbed |
| read addresses perturbed per state | 4,096; a state that read more counts as cut short |
| ordinary perturbed compared states cut short | at most 1 in 8 |
| uncapped (writer, caller-value) lines cut short | none: the function is refused |
| caller-supplied `dbf` counter in generated states | low word at most 255; caller immediates and writer lines uncapped |
| caller-supplied counter with an unknown caller value | refused (`caller_counter_unknown`) |
| fills tried per caller-value line | 32 (each valid one run again perturbed) |
| generated states seeded with a zero divisor | 1 in 8 of those reaching an unproven divide |
| tool directed line attempts | 8 |
| candidate basic blocks per state | 4,000,000 |
| wall alarm per side per state (hang guard; fails the run, never discards) | 60 s |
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
one last line. The suites run it in two halves, each under 300 s:
`check-verify-leaf-cases` (suite `decomp`: the accepted, seed-fixture and
open cases and the self-checks that are not controls) and
`check-verify-leaf-mutants` (suite `decomp-verifier`: the mutants and every
`*-control`); each ends in the same last line under its own name.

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
- `divide-proof-control`: a scratch harness that takes every divisor as
  proven nonzero must make `divide_by_zero_055CC6` fail with
  `proof_contradicted`, so the run-time check of a divisor proof is live;
- `perturbed-lines-control`: without the perturbed pass of a counter line,
  `caller_counter_values_062186` must fail `counter_line_unperturbed`, and
  without the writer replicas' alternation `counted_loop` must fail
  `writer_line_unperturbed`;
- `perturb-floor-control`: a scratch harness that cuts short only the
  ordinary perturbed states must make `counted_loop` fail
  `perturb_truncated`;
- `perturb-lines-budget-control`: a scratch harness that cuts short only
  the uncapped lines must make `caller_counter_values_062186` fail
  `counter_line_perturb_budget` and `counted_loop` fail
  `writer_line_perturb_budget`, so neither is passed by the ordinary floor;
- `perturb-read-set-control`: a read log of one address must make
  `caller_counter_values_062186` fail `counter_line_perturb_budget`;
- `caller-loop-coverage-control`: a scratch harness that counts a loop as
  above the cap only past 0xFF00 back edges must make
  `caller_counter_values_062186` fail `caller_counter_loop_uncovered`, and
  one that takes no complete writer replica as running through a counted
  loop must make it, with a writer line `d7.w=0x0010`, fail
  `writer_line_unperturbed`;
- `neighbour-sample-control`: a scratch harness whose focused states keep
  every register of their parent must make `neighbour-address-0188B8` and
  `neighbour-address-0156E6` fail `coverage` (their roots are short), one
  that also drops the root count must let `neighbour-address-0156E6` pass,
  one that takes no writer line as a focus parent must make
  `neighbour-address-0188B8` fail `coverage`, and `neighbour-form-0188B8`
  must pass when focused states keep every register and the writer's lines
  all take the form `token >> 48` gave them, and fail `ram` with either
  change alone;
- `hand-accept`: `tools/hand_accept.py self-test`: a `LIVE=1` install is
  refused while either live condition (`trace-compare`, `table-bound`;
  `docs/notes/liveness.md`, "In the leaf verifier") is unmet, also for a
  batch whose `DEST` resolves into `src/`; a staged file changed after its
  verification is not installed; a shipped source changed after acceptance
  fails `check-shipped`; single and batch acceptance hand the verifier
  200,000 states;
- `verifier-fixes-units`: the static facts on real functions: R11 stops a
  fold at a call's parentheses (`01A26C`; the control removes the stop and
  the case must fail) and folds only what precedence groups (`266 + 2 *
  ones * 7` from `054562` and `x * 2 + 0x80` from `0065D8` fold nothing,
  `x + 2 * 7 - (1 + 4) * x` folds 0xE and 5, `2 * x * 7` does not fold 14)
  and folds through casts and runs of one operator (each of review 6's
  shapes: `(uint32_t)0x80 * 0x7F`, `x + 0x7F + 0x80`, `x - 0x7F - 0x80`,
  `x * 0x80 * 0x7F`, `x | 0x80 | 0x7F00`, `x & 0xFF00 & 0x7FFF`,
  `x ^ 0x8000 ^ 0x7F`, `p[1] + ...`, `sizeof(int) * ...`), the slice's table
  gives `move.b (a0),d1` its low byte only, a `dbf` its counter word as a
  condition, an indexed read's registers as its address only, and a shift
  by a register X as a source, the division lint accepts a guarded and refuses an
  unguarded `/`, the flag-decided edge of `02AC70` is infeasible and only a
  decided edge is, the divisor of `055D84` is not proven nonzero and that of
  `055D98` is, the abstract loop classes of `057404` (one), `053614` and
  `0044B2` (many) and `0C8A98` (all three), `012956` (a `jmp` inside the
  function) gets no class claim, the shared heads of `0049CC` and `0073B6` get
  no claim from either proof, `014F1E` counts `d5` from the caller while
  `057404` does not, the caller values of `062186` are d7 = 0x057F,
  0x0AFF while `014F22`'s d5 is unknown, `004FCA`'s d6 at `005010` is
  unknown because a path back meets the call there, `005416`'s unanalysed
  reference at `00BDAA` is a reason, and a `bsr.w`, `bsr.s`, `beq.w`,
  `dbf`, `jsr` d16(pc), `lea` d16(pc) and a pointer-table long word planted
  outside the analysis are each found;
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
  `jump_targets=32/32`; the outside events and proofs: tool directed lines
  that cannot run reported and not compared `directed_tool_lines_0053B4`, a
  zero divisor that traps through `m68k_divide_by_zero`
  `divide_by_zero_055CC6` (`zero_divisors=1/1`), the divu cycle helper
  `divide_cycles_04D98C`, an edge the flags decide `infeasible_edge_02AC70`,
  a dbf from `moveq #1` whose many-iteration class is impossible
  `loop_count_one_057404`, an original that loops forever on some states
  `no_return_024C20`, a counter the callers load as immediates run uncapped
  `caller_counter_values_062186` (`caller_counter_lines=2`, its one dbf loop
  above 0xFF in both passes on both lines); each failed before its fix). A case with `readability=<rules>` in `expect.txt`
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
  must fail on exactly its rules; and one mutant per outside event or proof
  (`directed-writer-line-invalid-0053B4` a writer's `states.txt` line that
  cannot run is still `directed_state_invalid`;
  `divide-cycles-divs-for-divu-04D98C` time; `divide-missing-trap-055CC6`
  extra sync; `divide-unguarded-055CC6` the division lint;
  `infeasible-edge-wrong-countdown-02AC70` register;
  `loop-count-one-wrong-copy-057404` RAM; `no-return-wrong-bound-024C20` a
  state that returns is still compared; `caller-counter-byte-width-062186`,
  the review's copy that counts d7's low byte, passed under the cap alone and
  is now `register_d7` on a caller's value; and seven copies whose counter
  the tool cannot see, each now `caller_counter_unknown` at every seed:
  `caller-counter-unknown-writer-line-014F22`, a correct copy with a writer
  line at d5.w = 0x130 (writer lines unlock nothing);
  `caller-counter-byte-width-014F22`, a byte counter;
  `caller-counter-range-014F1E`, the review's copy that masks d5 with the
  body's own 0x1FF; `caller-counter-range-literal-014F1E`, wrong only for
  d5.w = 0x200; `caller-counter-late-reread-014F1E`, which reads the copy
  source before the sync point after 8,192 entries; and
  `caller-counter-unknown-005416`, the fourth review's copy that skips the x
  write from the 257th slot of the mode-0 loop, which passed at seeds 6455,
  7810 and 15042 while range lines existed);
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
