# Review 0014: the decompiled side build (`build/ristar-decomp`), design note

Reviewer: Claude Opus 5.5, a fresh agent that did not write the note. Under review:
`docs/notes/decomp_side_build.md` (528 lines) in the design worktree `t3-1fe878e2-…`.

What I read:
- AGENTS.md, `docs/DESIGN.md` and `docs/STATUS.md` in the main checkout, and `docs/notes/decompile_target_shape.md`
  (rules R11-R18, the accessors).
- From the timing-fix worktree `t3-e52a2b4f-…` ("TF"): `tools/m68k/program.py` (`name_of`, `game_wrapper_code`,
  `record_wrapper_code`), `tools/translate.py` (`write_function_files`), `mk/game.mk`, `mk/web.mk`,
  `mk/timing_lead.mk`.
- From the leaf-verifier worktree `t3-e43fc5af-…` ("LV"): `tools/liveness.py` (`summaries`, `solve`,
  `poison_build`), `docs/notes/liveness.md`, `mk/liveness.mk`, `tools/verify_leaf.py` (`hardware_problem`,
  `collect_eligible`), `tests/verify_leaf/harness.c` (bus, budgets, loop coverage, PASS rule), and the generated
  `build/gen/gen_*.c`, `functions.json`, `liveness.txt` and `build/analysis/callgraph.json`.

I read no third-party source and nothing under `$GPGX_SRC`.

No build, no `./dev test`, no translate. The only commands were reads, greps and three read-only Python scripts
run through `./dev -- python3 -I` over the LV worktree's generated files. They print to stdout only, and they are
in this session's scratchpad, not in the repository:
- `unlock2.py`: the unlocking table;
- `inout.py`: imports LV `tools/liveness.py`, runs its `Program.solve()` and compares GEN with the live-in;
- `waitloops.py`: polling loops.

I wrote no file except this one and ran no git command.

## For the owner

This build gives you a second program, `build/ristar-decomp`. In it, accepted functions really are readable
hand-written C. There is no translated copy behind them deciding what happens, so you can watch the
decompilation grow in a game that runs. `./play` keeps running the exact build, which stays the pure translation.

What its standard promises:
- every function in it matched its translation on many generated states;
- once the in-game comparison exists, every function also matched its translation on the real states the
  movies reach;
- every movie runs to its last frame without a trap.

What it does not promise:
- **Its pictures may differ from the real game.** Each function is charged an estimated time, not the true one.
  The game can then lag on different frames, so a recorded movie's button presses land at different moments and
  the play-through drifts. How soon that happens is measured and reported, not required.
- **A drifted movie alone proves nothing about the code.** As written, the design cannot yet tell "a function is
  wrong" from "the timing moved". I ask for one extra mode of the in-game comparison that can (M3).
- **Its percentages are upper bounds.** "95% of the code reachable" counts about 3,700 functions whose
  hardware use the analysis cannot rule out. The honest first-step figure is a range: 294 to 2,492 functions
  (S8).

The plan is sound in outline. Four things must change before cheaper workers produce functions for it at
scale.

## Verdict

**ADOPT WITH CHANGES.** The architecture is right:
- one shared translation;
- a generated adapter per function, never hand-written;
- a frozen exact list with object and symbol guards;
- a per-function verifier that sees the function through the same adapter as the game;
- a separate, weaker standard, honestly named.

Four must-fixes:
1. The signature rule makes 149 of 850 leaves impossible to write, among them the second most-called function
   in the game.
2. One liveness table is trusted by the proposer, the verifier and the shadow comparison at once, and no check
   of the side build tests it.
3. Nothing in the acceptance can tell a logic error from a timing drift until the shadow comparison exists, and
   the shadow as specified still compares on the drifted path.
4. Typed code has no instruction boundary, so a typed wait loop hangs the gate. The gate has no watchdog.

## Must fix

### M1. Signature inputs are GEN only, which misses live outputs written on some paths (note 2.1, lines 99-104)

The proposer takes its inputs from "the registers and flags the function reads before writing them; that is the
GEN summary". The checker then "refuses a `.sig` whose set of locations differs from the draft's".

GEN is computed with **nothing live at the exit**: `Program.summaries`, LV `tools/liveness.py:786-807`, where
`live_in(function, 0, ...)`. KILL is "written on every path to every exit". So a register or flag that is live
out but written on only some paths passes through unchanged on the others, and is in neither summary.

The typed function must still return its entry value on those paths. The adapter writes the declared width on
every call (2.1: "the rest of the register keeps its entry value" covers the bits outside the width only). The
typed function never receives that entry value.

Measured: run LV's own `Program.solve()` on the 850 leaves and compare `live_in(F, live_out[F])` with `GEN[F]`.
In 149 leaves (93 of them with known context) the live-in holds written, live-out locations that GEN does not.
Examples:

| function | callers | missing from GEN |
|---|---|---|
| `005176` | 815, the second most-called function | `d0:FFFF0000`, `X` |
| `00537A` | | `a5`, `a6` |
| `005416` | | `d1.w`, `d2.w`, `X` |
| `005050` | | `d0`, `d1`, `d2.w`, `d3.w`, `d4`, `a1`, `X` |

How it fails:
- The verifier rejects every such candidate, so it fails safe.
- A worker cannot fix it, because the checker forbids the extra input.
- With 6 to 8 workers, the worklist feeds them functions they cannot pass.

**Fix.**
- The proposer takes inputs from `live_in(F, live_out[F])`, not GEN.
- Add an `inout LOC CTYPE NAME` item for each location that is live out, may be written and is not in KILL. It
  becomes a pointer parameter preloaded with the entry value and written back at the declared width.
- `check-decomp-sig` adds a fixture from this class (`005176`) and a refusal case: an `out` where `inout` is
  required.
- The table needs a `gen=` column and a `kill=` (or `inout=`) column, which `liveness.md` "What steps 2 and 3 need"
  already asks for.

### M2. The liveness table is a common-mode dependency that no side-build check tests (2.1 "Dead outputs", 5.1, 6 "Compare")

The same `live=` mask decides three things:
- what the signature omits (2.1);
- what the verifier compares (`LIVE=1` clears dead registers on both sides: LV `harness.c:1396-1409`);
- what the shadow compares (6: "Live registers and live flags, using the liveness mask").

A location wrongly called dead is therefore missing from the signature, the adapter leaves it at its entry value,
and all three checks agree that nothing is wrong. Only the game can show it. The gate does not compare the game's
pictures or state with anything (5.2), so it can show it only as a trap.

The only test of the mask is `check-liveness`:
- it samples 242 functions, or 1,636 in the full run;
- it poisons the **exact** build (`liveness.md` "The mechanical test of the mask itself");
- it is not in the 5.1 command list.

**Fix.**
- Every decomp pass runs `check-liveness` with the poison set ⊇ the decomp list. Every decomp-listed function is
  poisoned on every movie, alongside the random sample.
- It reruns whenever `liveness.txt`'s digest changes (`accepted.txt` already records the liveness line, 2.3).
- The shadow comparison also reports, per function, how many dead locations differ. That costs nothing and shows
  where a wrong mask would bite.
- `liveness.md` S11 (hand-written callers) must be a listed prerequisite of 7.3 step 1 (non-leaves). Today it
  appears only in the liveness note.

### M3. The acceptance cannot separate logic from timing, and the shadow compares on the drifted path (3, 5.2-5.4, 6)

What goes wrong:
- **The gate is weak.** It is "runs to the last frame with no trap". `same_place` is reported, not gated, "a
  movie can desync its inputs through timing alone". So a wrong function that does not trap, in a movie that
  drifts anyway, passes. With 6 to 8 workers, "the timing did it" becomes the default explanation for every
  drift.
- **There is no second source of evidence at first.** Until step 9 lands, the verifier is the only one (6:
  "Blocking the first batch: no").
- **5.4 classifies by elimination.** "No mismatch means timing" holds only when the function ran in that movie
  on states that matter.
- **The shadow compares on the decomp build's own trajectory.** After the first drift, those states are the
  drifted game's, not the game's.
- **Desync can produce traps that are not decomp bugs.** It can take the side build to code paths the analysis
  has never seen, which ends in `UNKNOWN TARGET` (rule 13). 5.4 step 4 would then withdraw a correct function.

The cheapest measurement that discriminates comes almost free with the shadow binary. Make the check form of
every adapter run **both** sides on overlays: shadow `orig_X` and the typed function. Then **choose which side
drives** with a run-time switch:

| mode | what drives the game | time charged | what it proves |
|---|---|---|---|
| `DRIVE=typed` | the typed function | the constant | the note's side build |
| `DRIVE=typed CHARGE=measured` | the typed function | the shadow's measured path cost (`INSN` already adds it to a local, section 6) | the remaining drift comes from interrupt placement and logic only |
| `DRIVE=translation` | `orig_X`, run for real, overlays discarded | its own | see below |

`DRIVE=translation` is the key mode:
- The binary is the exact build, so it must be frame-identical to `ristar-headless` on every movie. That is a
  self-test of the check binary.
- Every typed function is compared on **every call of the exact game's trajectory**.

Any mismatch there is logic; timing cannot cause it.

**Fix.**
- Section 6 gets the three modes.
- `check-decomp-shadow` gates on `DRIVE=translation` with `mismatches=0` and frame equality with the exact build.
- 5.4 bisects logic failures in that mode, where the problem is monotone. It labels a drift "timing" only when
  `DRIVE=translation` is clean and `CHARGE=measured` closes most of the gap.
- 5.4 routes an `UNKNOWN TARGET` in translated code to the analysis database as a finding. It is not a reason to
  withdraw a function.
- The comparison must exist before the first cheaper-tier batch (point 4 below).

What would refute this: `DRIVE=translation` not frame-identical to the exact build. That would mean the check
wrapper leaks state, and the binary is not yet a valid instrument.

### M4. Typed code cannot wait, and the gate has no watchdog (2.2 "The body runs without boundaries", 5.2)

`fn_006C6C` (006C6C-006C74) is the vertical-blank wait. It polls the RAM word at FFEA08 and loops while that
word is non-zero: a read at 006C6C and a branch at 006C70 back to 006C6C. It returns at 006C72 once the word is
zero, and only an interrupt handler clears it. In the translation, each pass round the loop starts with an
instruction boundary at which the interrupt can be taken. A typed version is one C loop with no boundary inside
it, so nothing can clear the word while it runs.

Its translation is in LV `build/gen/gen_001.c:1759-1775`. Its liveness line says `hw=no`, it calls nothing, it is
not hard, and callers reach it by tail jumps.

The call graph records its internal loop as a `tail` edge to itself (`{from: 6C6C, to: 6C6C, kind: tail}`). So it
is outside the 845 only by that accident, and step 1 ("callee tree harness-runnable") takes it in.

A typed `while (ram_FFEA08 != 0) {}` has no instruction boundary inside it, so the interrupt that clears the flag
never comes and `ristar-decomp-headless` hangs forever. `check-decomp` and `check-decomp-shadow` (5.2) have no
time limit, so the integrator's pass hangs with it. That breaks rule 14 (no process left running) and blocks
every other worker's batch.

Today the verifier rejects this function only through its loop-coverage rule:
- a state where the poll never ends exhausts `INSN_BUDGET` and is invalid;
- the one-iteration and many-iteration buckets stay empty, which FAILs (LV `harness.c:1803-1820`).

Step 3 rewrites the verifier's contract (`CONTRACT=decomp`). That rule must survive it explicitly.

**Fix.**
- Every decomp-binary run gets a watchdog: a frame-progress or wall-clock limit per movie, ending in `FAIL: … hang
  in <adapter or pc>`.
- `decomp-eligible` excludes polling loops: a loop that writes nothing and whose exit depends only on memory it
  reads. They stay translated, like the 187.
- The brief states that typed code never waits on anything an interrupt changes.
- `check-verify-leaf` gets a mutant: a typed poll that must FAIL under `CONTRACT=decomp`.

## Should fix

**S1. Not every consumer of `build/gen` is in step 1's file list (4.1, 4.2, 9 step 1).** Once decomp-listed
bodies become `orig_X`, every link of the translated objects needs `wrap_exact.o`:
- `mk/web.mk:30` builds `WEB_GEN_OBJS` from `GAME_GEN_SRCS`. Without `wrap_exact.c`, web-check fails to link on
  the first non-empty list. Section 4.2 says both "`mk/web.mk` does nothing" and "It compiles `wrap_exact.c`".
- The liveness poison build (LV `mk/liveness.mk:2-5`, `liveness.py` `poison_build`) compiles every `*.c` in its
  private copy of `build/gen`. It would pick up `wrap_decomp*.c` and define `fn_X` twice.
- The `record_all` translate path (TF `translate.py:271-275`) defines `fn_X` for every unit and must never meet
  `wrap_exact.o`.

Step 1 should inventory these and add them to its files.

**S2. The exact build is rebuilt by every decomp pass (4.1 "the exact binaries do change in object code").**
Section 4.1 makes `check-movies`, `check-timing-lead` and `trace-compare` the proof on every pass. Two problems:
- 5.1 lists the first two and omits `trace-compare`.
- The wrapper itself is safe. `musttail orig_X` with no `INSN` is exactly today's replacement path (TF
  `program.py:283-284`, `401-409`), so behaviour, time and trace records are unchanged. The cost is the
  exact-side checks the integrator must rerun on every decomp pass, about half of `./dev test`'s 30 minutes.

Either add `trace-compare` to 5.1 and accept the cost, or have translate write the decomp build's renamed
translation units into a separate directory (`build/gen-decomp/`, only the units holding listed functions
differ). Then the exact objects do not depend on `functions.txt`, and the cheap guard is "a decomp-only pass leaves
every exact object byte-identical".

**S3. The cost constant is systematically low where it matters (3).** "Each loop body counted once; `max_extra`
ignored." Of the 850 leaves, 157 have a loop (73 of them executed in idle or level1) and 245 have data-dependent
extras.

The note already computes the actual cost of every call from the exact build's `TRACE_CYCLES` trace, for
`cost_error`. Use its per-function mean as the constant for every executed function from the start. Keep the
midpoint only for functions the movies never execute. Overrides then become the exception, not the remedy after a
movie fails.

**S4. Handle types masked to 24 bits break pointer outputs and comparisons (2.2, `(c->a[0] & 0xFFFFFFu)`).**
The game holds RAM pointers as `0xFFFFxxxx`, and the harness seeds that form on purpose (`harness.c` comment
before `raw_rd8`). A typed function that returns a modified `a0`, or compares two pointers, then differs in the
high byte. It fails safe in the verifier, but it pushes workers into masking tricks. Carry all 32 bits in the
handle and mask only inside the accessors.

**S5. The shadow specification has gaps (6).**
- The shadow must abort **before** forwarding any access outside ROM and RAM. A VDP or Z80 read has side effects,
  so it must not reach the live bus.
- `m68k_trap` and `m68k_trap_unknown` exit the process (DESIGN 5). The shadow compile must redirect them to the
  abort, or "skipped_trap" kills the run.
- Normalise RAM mirrors (`E0xxxx` and `FFxxxx`) in the typed log before comparing bytes.
- `skipped_hw > 0` for a function means its `hw=unknown` accesses are real and untested. Make it a per-function
  failure (withdraw the function) rather than a count. As written, "skipped" contradicts "anything else is a
  mismatch".

**S6. Call events must model the callee's memory effects (7.1 row "call events").** If answers are seeded
register values only, a typed caller that reads memory before a call and reuses it afterwards passes, while the
translation rereads memory the callee changed. The answers must include seeded writes over the callee's may-write
memory, identical on both sides. With that, "verified modulo every callee behaviour" is sound and needs no callee
contract. The real cost is the valid-state rate (garbage pointers become invalid states), not soundness.

**S7. Bisect (5.4).** Make these explicit:
- `DECOMP_ONLY` bisection assumes one monotone culprit. Timing failures are not monotone, so bisect logic in
  `DRIVE=translation` (M3).
- State what happens when no single function reproduces the failure (an interaction): withdraw the batch, log a
  finding.
- The cost is workable: log2(100) ≈ 7 steps × (compile `wrap_decomp.c`, link, run ≤ 20,520 frames at about 600
  fps ≈ 35 s) ≈ 8-10 minutes.

**S8. Honest reach (7.3).** I reproduced the table (below). Its columns count `hw=unknown` as eligible:
- step 0's 845 is 250 functions with `hw=no` and 600 with `hw=unknown`;
- step 1 with every function of the callee tree `hw=no` is **294 functions, 9,880 bytes**, not 2,492 and 170,622.

The harness discards states that hit hardware and FAILs below the valid-state minimum (`harness.c:2095-2100`).
The real number lies between the two.

Measure it before quoting it: run the verifier original-against-original over the step-1 set and count what
reaches the valid-state and coverage thresholds. STATUS and the owner page should quote that range.

**S9. Run the pilot batch in its own pass, before any cheaper-tier batch (9, "does not block").** A generator,
adapter or acceptance bug found while 6 to 8 workers' output is in flight is multiplied by every one of their
claims.

**S10. Shared-tail eligibility (8, E4) and self-tail loops.** The 234 extra leaves rest on the verifier owner
confirming `emit_original`. Today `collect_eligible` excludes `shared` (LV `verify_leaf.py:3284`). The leaf rule
must also treat a self "tail" edge as a loop. My leaf count is 850 against the note's 845 for that kind of
reason, so state the rule exactly in `decomp-eligible`.

## Answers to the brief's points

1. **The exact build.** It keeps the same behaviour and the same timing.
   - `wrap_exact.c` is today's `game_wrapper_code` with `orig_X`. It has no `INSN`, no `SYNC` and no trace
     record, so the trace hook and `pending` see nothing new.
   - Guards, per path a worker's output could take into the exact binary:
     - `src/game/decomp/*.c` and `wrap_decomp*.o`: `check-game-objects`, extended (object list).
     - Typed symbols: the `nm` check against `decomp.h`.
     - A `sync=` field: translate refuses it, and `check-deferral-empty` (TF `mk/timing_lead.mk:33-36`) backs that.
     - An exact-list change: `check-exact-list`.
     - `names.h` loses `#define`s per batch, so exact hand files that used such a name fail to compile. That fails
       safe.
     - `.sig` files and `types.h` reach only `decomp.h` and `wrap_decomp.c`. Nothing exact includes them today;
       make that a grep in `check-game-objects`.
     - `functions.txt` reaches the exact objects through the `orig_X` rename. The only guard there is
       behavioural (S2).
   - Gaps: web, the poison build and `record_all` (S1).
2. **Signatures.**
   - A missing input fails safe but blocks 149 leaves (M1). A missing output is caught only through liveness
     (M2).
   - For unknown context, "every written location is an output" is sound once M1 adds the in-out locations.
     It is wide, not wrong.
   - The verifier tests through the same generated adapter (9 step 3: "typed file + generated adapter as the
     candidate"). Keep it that way, and add the M1 mutant classes.
   - Adapters are per-function generated C with literal costs and addresses, so rule 5 holds.
3. **Approximate cost.**
   - Failure modes: a hang (M4), a desync of the movie's inputs, or a trap at unknown code reached through the
     desync.
   - None of these tells logic from timing (M3).
   - The cheapest discriminator is `DRIVE=translation`, then `CHARGE=measured` (M3). Use measured mean costs from
     the start (S3).
4. **In-game shadow comparison.** The copy is complete for leaves: the CPU, plus loads through an overlay over
   unchanged live memory. Comparing stores by final byte is right, because nothing observes order inside typed
   code. The gaps are listed in S5, and the recommendation is below.
5. **Acceptance as a whole.**
   - A wrong function can reach the side build today when liveness is wrong (M2) or when it is wrong only on
     drifted states (M3).
   - A generator bug common to adapter and verifier is caught, because the reference is the translation
     (`emit_original`). The exception is the liveness mask, which is shared.
   - Throughput estimate, from STATUS timings:
     - verify at about 60 s wall per function (O2 plus sanitizer), three at once: about 35 minutes per 100
       functions;
     - translate and three builds: about 10 minutes;
     - exact-side checks: about 15 minutes;
     - `check-decomp`: about 87,000 frames at about 600 fps, about 2.5 minutes; the shadow perhaps 5-8.

     That is about 1.2-1.5 hours per pass. One pass a day keeps up with 50-150 functions a day. Passes per
     worker delivery would not.
   - Bisect is workable with S7.
6. **The road past leaves.** The counts are sound as upper bounds:
   - my script gives 850 / 2,495 / 3,804 / 4,502 / 5,015, with 187 stay-translated against the note's
     845 / 2,492 / 3,798 / 4,505 / 5,015 / 187;
   - seeded callee answers are sound only with memory effects (S6);
   - the 3,680 `hw=unknown` functions are a hole in the *numbers*, not in soundness. The honest step-1 figure is
     294 to 2,492 until measured (S8).
7. **The nine blockers.** The list misses M1, M2 (the poison set) and M4 (watchdog and poll exclusion), and the
   shadow with `DRIVE=translation` (M3) belongs on it. Two items do not block: step 5's executed share and
   `cost_error` columns, and step 6's worklist ordering (a static list does at first). The recommendation is
   below.
8. **The quiet call.** I agree that no technical reason remains, provided the exact build stays the pure
   translation. The quiet call's one technical by-product is evidence on the exact game's trajectory.
   `DRIVE=translation` (M3) gives exactly that in a check binary. What is left is presentational and the owner's
   choice.

## Confirmed claims, and how

- **The unlocking table.** I recomputed it with `unlock2.py` from LV `functions.json`, `callgraph.json` and
  `liveness.txt`. Hard = conservative liveness reason, SR write, RAM code, or `rte`/`trap` exit, which gives 187.

  | step | rule | my count | bytes | executed in idle or level1 |
  |---|---|---|---|---|
  | 0 | leaves | 850 | 41,100 | 174 |
  | 0 | leaves, shared tails excluded | 611 | | |
  | 1 | + harness-runnable callee trees | 2,495 | 170,714 | |
  | 2 | + call events | 3,804 | 328,624 | |
  | 3 | + indirect calls | 4,502 | 381,464 | |
  | 4 | + own hardware | 5,015 | 447,846 (95.1%) | 663 |

  These agree with the note within the leaf-rule detail of S10. 363 leaves have unknown context, against the
  note's 346 of 845.
- **The exact build's wrapper.** It is today's replacement wrapper: TF `program.py:283-284` (`name_of` gives
  `orig_`), `401-409` (`musttail`), and DESIGN section 5 (only `INSN`/`SYNC` touch time and trace).
- **The verifier refuses `hw=yes`** (LV `verify_leaf.py:3250-3263`). The harness faults any access outside ROM
  and RAM (`harness.c:391-398`), and an invalid state does not count. A run FAILs below the valid-state minimum
  and on loop coverage (`harness.c:1803-1820`, `2095-2110`). So a function that always reaches hardware, or that
  waits, cannot pass today.
- **GEN and KILL definitions, and the 149 leaves of M1.** LV `liveness.py:786-807`, `847`, and `inout.py`.
- **Polling loops.** `waitloops.py` over LV `gen_*.c`. `006C6C` is the only RAM poll outside hardware functions.
  The YM2612 polls (`0C998C`, `0C99B2`) are `hw=yes` and therefore excluded.
- **Rule 5.** The adapters are generated C with literals only (2.2). No run-time decoding is proposed anywhere,
  including the shadow, which is a second compilation of the translation.

## What could not be checked without a build (what to measure, what would refute)

- **The exact binaries behave identically with `wrap_exact.o`.** Measure: `check-movies`, `check-timing-lead`
  and `trace-compare` on the first non-empty list. Refuted by any difference.
- **The wiring of the side build.** Measure: `check-decomp EMPTY=1` against the exact build on every movie.
  Refuted by any frame difference.
- **The size of `cost_error`, and how often movies drift.** Measure them with midpoint constants and with
  measured means (S3). If measured means do not shrink drift substantially, the cost model is not the cause.
- **`DRIVE=translation` is frame-identical to `ristar-headless`** (M3). If it is not, the check binary is not
  yet a valid instrument.
- **The shadow overhead of about 3 times per replaced call, and the run time of `check-decomp-shadow`.**
- **The honest step-1 reach** (S8): an original-against-original verifier sweep.
- **Whether `005176`-class functions pass once `inout` exists** (M1): one pilot conversion.

## Recommendations on points 4 and 7

Point 4: the cheaper tier may write and self-verify from the day steps 1-4 land, but no cheaper-tier function enters `functions.txt` until `check-decomp-shadow` with `DRIVE=translation` is in the gate.
Cost of waiting: about 3-4 worker-days. It overlaps steps 3-7 if started right after step 2, so the calendar cost is about 0-2 days.
Not waiting means a pass whose only real-state evidence for its functions is "the movie did not trap", at the moment the tier multiplies the output.

Point 7: shortest safe path: 0021n → LV step 1 → step 1 (+S1 inventory) → step 2 with `inout` (M1) → step 3 (keep loop coverage, M4 mutant) → step 4.
Then a minimal step 5 (`ran_to_end`, first difference, watchdog, poison set ⊇ decomp list), the brief, and the pilot as its own pass.
Step 9 runs in parallel from step 2 and lands before the first cheaper-tier pass; the executed share, `cost_error`, worklist classes and docs follow.
