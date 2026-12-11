# Review 0013: stage 2 exact-timing contract ("the quiet call"), design note

Reviewer: Claude Opus 5.5, a fresh agent that did not write the note. Under review:
`docs/notes/stage2_exact_timing.md` (814 lines) in the design worktree `t3-1fe878e2-…`, and its work log
`build/work/stage2-design/PROGRESS.md`.

I read AGENTS.md, `docs/DESIGN.md` and `docs/STATUS.md` (top, timing decision, worker tiers). From the timing-fix
worktree `t3-e52a2b4f-…` ("TF"), the runtime as it will land: `src/platform/m68k.h`, `m68k_rt.c`, `sched.c`,
`m68k_hand.h`, `bus.h`, `sound.c` (bus request, reset, banked window), `vdp_io.c` (the clock moves at 68000 DMA
and FIFO holds), `tools/m68k/program.py`, `emit.py`, the refresh-skip emitters, `tools/verify_leaf.py`
`emit_original`, `tests/verify_leaf/harness.c` `randomise_time`, `DELIVERY-game.md` and review 0011. From the
liveness worktree `t3-e43fc5af-…`: `docs/notes/liveness.md` ("Where knowledge ends", "Soundness argument",
"Deferral and reference pictures") and review 0012 section (h), which the orchestrator forwarded mid-review.
I read no third-party source and nothing under `$GPGX_SRC`.

No build, no `./dev test`, no translate. Light commands only:
- `./dev worklist-summary` in the main checkout;
- one read-only Python pass over TF `build/gen/functions.json` (stdout only; nothing written).

I wrote no file except this one and made no git command.

## For the owner

This contract gives you exact hand-written **leaf** functions. A replaced leaf runs its readable C only on calls
where nothing can happen in the middle of it, and runs the translation on every other call. The whole game then
stays frame-identical to the pure translation by construction. I checked that claim against the timing-fix
runtime and could not break it. The readable files also lose every cycle number.

It does not give you a program made of hand-written code:
- **Every** call of a replaced function first runs a generated copy of the function's translation. That copy
  decides the path, the time and whether the call is quiet. So the translation still runs on every call.
- About 26% of calls (median leaf, phase-2 rule) run the translation instead of the readable code.
- Only leaves are eligible: about 650 of 5,298 functions, about 7% of the code bytes.
- Functions that call other functions or touch hardware have no contract yet.
- The plan to delete the translated bodies depends on the timing model being retired. STATUS allows that only
  once every function is converted, which this contract cannot do on its own.

So it is a sound first step and a good gate for leaf work. It is not yet a path to a fully hand-written game,
and the note should say so on its first page.

## Verdict

**ADOPT WITH CHANGES.** The mechanism is exact under the conservative predicate. I traced every place the
translation can change machine state inside a quiet region (table in Q1). Each one is either reproduced by the
adapter, a sync hint that only needs an inequality, or a test artefact. Review 0012's four objections to the
earlier window check do not apply to this design (Q1, last part).

What must change before phase 2 starts is the acceptance:
- as written, phase 2 can be declared a success even when no hand-written body ever runs (MF1);
- a wrong hand body whose error does not reach a frame hash passes (MF2);
- the timing gate compares against a model, not the runtime (MF3).

Two claims about scope and the future are also wrong: live mode (MF4) and the endpoint (MF6).

## Must fix

**MF1. P1-P9 and G2 pass with a quiet check that always answers "not quiet".**
- In that case every call runs `orig_X_after_entry`, which is the translation. P1-P5 and P9 hold trivially.
- P8 says a function with no quiet call is "reported rather than failed".
- G2 (b) is vacuous with no hand-path state. G2 (d) asks that forced-hand mode "passes", but it does not ask
  that the hand path was taken.

The same holds for hand bodies that never run because every movie call of them falls back, which is the
expected case for the 9 leaves with W ≥ 3,420 and for most loops.

Fix:
- G2 (d) must assert that the hand path ran on every state whose shadow path has no trap, no hardware access
  and no overlay overflow.
- P8 must FAIL when a function that the movies execute has zero quiet calls.
- Phase 2 must fix in advance a lower bound on the measured quiet fraction, compared with the uniform model of
  2.4. For example: at least half the model's quiet fraction for every function with 100 or more calls.
- Phase 2 must report the share of executed 68000 time that ran hand-written code.

**MF2. G3 cannot see a wrong hand body whose error does not reach a frame hash or a traced register.** The six
columns are sampled at frame ends. `trace-compare` hashes registers and SR, not RAM (`m68k_rt.c:369-374`). So
these pass every gate:
- a wrong byte written to RAM that is overwritten before the frame end, or read only by code the movies do not
  reach;
- a wrong value on a path whose movie calls all fall back.

The fix is almost free, because the shadow already is the translation with its stores redirected. In the
counting build:
- keep the shadow's overlay and its final registers and flags (no dead-code removal);
- compare them with the hand body's register and flag result and its RAM delta on every quiet call of every
  movie;
- check every hand-body `rd*`/`wr*` address against RAM/ROM. Today the run-time hardware guard covers only the
  shadow's addresses, not the hand body's;
- record coverage per path (exit pc or a path id from the shadow).

This turns G3 into a per-call equality check on real states. It is also what makes acceptance compositional:
see the non-additivity point under Q5.

**MF3. G2's timing reference must be the production runtime, not a third model.** Today the verifier's
reference side replaces `INSN` with its own macro (TF `tools/verify_leaf.py:2165-2183`). G2 extends that macro
to "charge the refresh at every start, by `m68k_refresh`'s rule" (§3.3).

The new `m68k_quiet.h` time step is a second re-implementation of the same rule, written in the same phase by
the same kind of reader. If the two share a misreading, G2 passes:
- the order of the refresh charge against the event test;
- the skip against the post-charge clock;
- the no-op re-sync of review 0011 S3.

For 015FC8 and 02B758, which no movie executes, G2 is then the only timing evidence (§4.2 step 3).

Fix: compile `orig_X` for G2's reference with the real `m68k.h` `INSN`, `m68k_sync` and `m68k_refresh`. Link it
against a scripted stub `hw_sync` and `hw_next_event_time` that hold one event at `quiet_until`, and record the
boundary at which `hw_sync` first processes it. The harness then compares the production path with the quiet
macro set.

**MF4. Live mode (Q4) and the stage-2 typed signatures are incompatible with P3 as written.** The note says
"That work is independent of this contract" (§2.e1, Readability). It is not:
- an interrupt accepted at the caller's next boundary pushes the exit SR, and so the function's dead flags, into
  RAM (`m68k_rt.c:224-228`);
- a handler's `movem` pushes dead registers into the stack window;
- the RAM column hashes all 64 KiB.

`liveness.md` ("The mechanical test of the mask itself") excludes `FFFC20`-`FFFDFF` from its own check for
exactly this reason. So a hand body that leaves a dead flag or register different fails P3 on the first such
interrupt.

The note must choose one of these and say so in Q4:
- (a) the adapter copies every dead output (registers and flags) from the shadow after the hand body. This is
  exact and keeps P3, and the hand body may then drop dead outputs;
- (b) the standard masks the dead stack window. That changes the coordinator's standard and is the owner's call.

Under (a), the stores below A7 for push/pop pairs (Q2) must still be reproduced, or be copied from the overlay
in the same way.

**MF5. The note allows free reordering before aliasing is tested.** §2.e1 says the hand body "may reorder its
loads and stores freely, as long as it is right when pointers alias". §3.3 G1 adds aliased-operand states only
"once MF1 lands" (review 0006 MF1). Until then, a reordering that is wrong when operands alias passes G1 and G2.
It also passes G3 unless a movie happens to alias.

Fix: either forbid reordering in Q4 until review 0006 MF1 is in the verifier, or make that MF1 a precondition of
phase 2 step 3. MF2's per-call compare then covers the aliasing that real states produce.

**MF6. State the scope and the endpoint truthfully.** The note's §0 and §5 present the scaffolding as "a
transition device … deleted, together with the clock, when the timing model is retired". STATUS ("Timing model:
decided") sets that retirement "once every function is converted". This contract converts only:
- eligible leaves: 683-695 by the note's count, about 650 after E3/E5, and 637 by `./dev worklist-summary`
  ("eligible: 637 of 5298");
- by my count over TF `functions.json`, 695 functions in that class with 34,454 of 470,828 bytes, which is 7.3%
  of per-function bytes. Shared tails are counted once per owner; against the 321,016 distinct bytes of
  `worklist-summary` it is at most 10.7%.

For the rest the note offers no contract:
- non-leaves are "not designed here" (§6.8);
- hardware functions are "stage 3, its own design" (§2.c).

So "deleted at retirement" is circular as stated. In addition, with the phase-2 predicate the readable body of a
long leaf almost never runs: 58% fallback at p90, and about 100% for the 9 leaves with W ≥ 3,420.

§0 must say:
- this is the leaf contract;
- what share of code and of executed time it can reach;
- which design comes next: the precise predicate and a non-leaf form (S6). That design must exist before the
  cheaper tier is scaled beyond leaves.

The precise predicate is not an optimisation for later. Every extension to longer regions depends on it.

## Should fix

**S1. Specify the overlay as the bus behaves.** The note says only "loads read the overlay first". The overlay
must:
- be byte-granular;
- key RAM on `addr & 0xFFFF` for 0xE00000-0xFFFFFF, because of the mirror (`bus.h:30,54`);
- drop ROM stores rather than record them (`bus.h:53,66`). Otherwise a later ROM load reads the dropped store;
- wrap a word at `FFFF` to `0000` (`bus.h:39`);
- treat `rd32`/`wr32` as two 16-bit halves;
- bound loops by the steps, not by the overlay.

The note must also say how a load inside an expression aborts. Examples: a GNU statement-expression `return`,
or a sticky flag tested at the next time step, which terminates loops because every iteration has a step.

Add mutants:
- byte store then word load (partial overlap);
- store through `E0xxxx`, load through `FFxxxx`;
- ROM store then ROM load;
- a word at `FFFF`.

**S2. The boundary wording.** §0 says "no scheduler event *before* the start of its last instruction". An event
exactly at the RTS start is processed by the translation at the RTS boundary, with `ret_pc` = the RTS address
and entry cost before the RTS cost (`m68k.h:148`, `m68k_rt.c:204`). A hand path there would be wrong.

The mechanism in §2.e1 ("at or after `quiet_until` → not quiet", at every step including the RTS) is right, and
so is the exit assertion ("at or before"). Make §0 say "at or before", and add a `>`-for-`>=` mutant to G2.

**S3. State and assert the invariant the argument actually uses.** §2.e1 says acceptable interrupts are "taken
there", meaning at the entry `INSN`. But that `INSN` syncs only when `cycles >= cycle_end` (`m68k.h:148`). The
real invariant is: at every boundary that does not sync, `irq <= imask`. It holds in TF because:
- `hw_update_irq` forces the next boundary to sync (`sched.c:195-199`);
- `m68k_sync` loops until `irq <= imask` (`m68k_rt.c:188-211`);
- SR writes check inside the instruction (`program.py` `after_sr_write`).

If it ever failed, a refresh-only sync inside the region would accept an interrupt that the shadow does not
model. Add `irq <= imask` after the entry `INSN` to the always-on assertion. It costs one compare.

**S4. One definition of "event".**
- Define `next_event_time` (TF `sched.c:72-77`) as `min(hw_next_event_time(), refresh_deadline)`, so the two
  cannot drift.
- Add a check that instruction bodies touch time only through `c->pending +=` (`emit.py:72`) and
  `m68k_refresh_skip` (`program.py:141-143`; emitted from `families/muldiv.py`, `shift.py`, `misc.py`). Today
  my grep finds nothing else.

Any later phase-dependent cost or new event kind (review 0012 h.7) would otherwise break exactness silently.

**S5. Record fallback reasons by event kind in the counting build.** The kinds are:
- line start with no irq change;
- line start that raises an acceptable level;
- V-interrupt point;
- frame end;
- hardware guard;
- trap;
- overlay overflow.

This measures the precise predicate's gain (0.3% claimed) for free in phase 2, instead of leaving it to phase 3.

**S6. Per-block markers and whole-call-tree quiet calls are missing as alternatives.**

§2.e3 rejects per-block markers because "an event can fall between two instructions of one block". That is true
only without a fallback. Add a generated per-block quiet test that resumes the translation at the block's start
when an event falls inside the block. That form is exact. It needs exact state at block starts and a hand file
shaped like the original's control-flow graph, and that is why it does not beat the quiet call for leaves. But
it is the natural non-leaf form: calls are block ends, and the "`orig_X_at_RET`" resume entries of §6.8 are
block starts.

The note also misses the whole-tree quiet call:
- the shadow calls its callees' shadows;
- the hand body calls timeless callee bodies;
- the adapter sets time for the whole tree;
- no resume entries are needed, because nothing can interrupt a quiet region.

My rough count of functions whose static call tree has no SR write, no `hw=yes`, no RAM code and only `rts` or
tail exits is 1,936, of which 1,241 are non-leaves (28.8% of per-function bytes). It is an upper bound: I did
not check that indirect call sites appear in `calls`. The count needs the precise predicate, because tree
windows are long. Evaluate both forms in the non-leaf design.

**S7. Trace silence by address also silences other functions at those addresses.** 2,239 functions share
instructions (`liveness.md`). The effect is the same in both binaries, so it causes no false failure, but it
shrinks P5's coverage without saying so. Silence by emitting a silent `INSN` variant into `orig_X_after_entry`
and the pure build's `fn_X`, or count the records lost.

**S8. Worker rules, failure handling and the brief.**
- `docs/briefs/decompile-one-function.md` is not in §4.4. The cheaper tier works from it, and today it teaches
  `SYNC`/`CHARGE`.
- Lint scope:
  - Q1 and Q2 are token checks;
  - "no write to `c->a[7]`" is lintable only if `&c->`, pointers into `struct cpu` and `c->a[` with a
    non-constant index are banned too;
  - "no cycle number" (Q5/R13) is not mechanically decidable, so say it is a readability-review item.
- The brief must say: a G2 failure other than equality, (a)/(c)/(e) or a time field, is a generator or harness
  fault. The worker reports it and does not retry.
- The brief must say that workers cannot run G3, which is whole-game and heavy; the integrator runs it per batch.

**S9. Run-time cost, stated.** Every replaced call runs:
1. the shadow: the translated body minus the final stores, plus an overlay lookup per load;
2. then either the hand body, or the full translation (26% at the median under the phase-2 predicate).

That is roughly twice the translated cost per replaced call. STATUS reports 59.7% frame headroom for SDL, so this
is not a blocker natively. Measure it in phase 2 for the web build.

**S10. `musttail` with an escaped local.** The adapter passes `&plan` and then makes a `musttail` call. Generate
it so that no address-taken local is live at the tail call (a separate helper returning a status, or the plan
in per-CPU scratch), and confirm that clang accepts it at `-O0` and `-O2`.

## Answers to the brief's questions

### Q1. Exactness

Under the conservative predicate the quiet call is exactly the translation. This is how I checked each point.

**(a) Values.** The shadow takes `const struct cpu *` and a local copy (§2.e1 item 3), so its loads see the
entry state plus its own overlay. The overlay is correct if it follows S1. The stack below A7 is ordinary RAM to
the overlay. Operand aliasing is handled because the overlay keys on the normalised byte address. The hand body
runs on the untouched real state afterwards.

**(b) Data-dependent costs.** These are the same emitted statements in the same order:
- `c->pending += (n) * 7` (`emit.py:72`);
- `m68k_divu_cycles`, `m68k_divs_cycles`, `m68k_muls_extra_cycles` (`m68k.h:83-130`);
- the taken and not-taken branch costs;
- the loop trip counts, which follow from the shadow running the loop.

The refresh skip runs after the step has charged the refresh at that start, which is what `m68k_refresh_skip`
requires (`m68k.h:68-75`). The no-op re-sync after a charge or a skip (review 0011 S3) changes nothing: it calls
`hw_sync` with no event due, `m68k_refresh` with `cycles < deadline`, and sets `c->pc` to an inner address that
the RTS overwrites.

**(c) State the translation changes in a quiet region, and who reproduces it:**

| state | in the translation | under the quiet call |
|---|---|---|
| `d`, `a`, flags, RAM | the body | the hand body (Q4; MF4 for dead outputs) |
| `cycles`, `pending`, `refresh_deadline` | steps, refresh in `m68k_sync` (`m68k_rt.c:200-203`) | from the plan |
| `insn_pc` | the RTS pc | from the plan |
| `pc` | set at each refresh sync (`m68k_rt.c:184`), then overwritten by the RTS | popped by `m68k_quiet_finish` |
| `cycle_end` | `next_event_time` at the last sync | a sync hint only. The adapter keeps it ≤ min(next event, deadline). An extra sync is a no-op (above) |
| E-clock phase | none stored: `m68k_interrupt_entry_mclk` derives it from `cycles` (`m68k.h:77-81`) | follows from `cycles` |
| `irq`, `imask`, `s`, `usp`, `jump_from`, `jump_kind` | untouched. `irq` changes only through `hw_sync` with `changed`, and `irq_recompute` is consumed at the entry sync (`sched.c:164-185`). No SR write (E2), no indirect exit (E1) | untouched |
| scheduler state (`next_line`, `vint_point_passed`, `frame_h`, `hw_frame`) | untouched: no event is processed | untouched |
| VDP, I/O, Z80, YM, PSG | untouched: no hardware access (guard) | untouched |
| trace index, hash, per-pc counts, stack notes | records at inner addresses | silenced in both builds (T9; S7) |

**(d) The boundary.** "At or before the last start" is the right boundary in the mechanism (S2 for the wording).
- Masked-but-pending interrupts and VDP state changes come only from events, and every event breaks
  quietness under the phase-2 predicate.
- Deadlines moved by the function's own writes: there are none, since it writes no hardware.
- The 68000 clock moves at a 68000-to-VDP DMA or a FIFO hold only inside a hardware access
  (`vdp_io.c:155,446`), which the guard excludes.
- The Z80 runs only at a bus request, a reset or the frame end (`sound.c:354-382`, `sound_frame_end`). Its banked
  window traps on any 68000 address at or above 0x400000 (`sound.c:256-257`), so it never reads work RAM.

**(e) The fallback.** It is not "from the second instruction". It is the whole body without the entry's `INSN`,
which the adapter has already run, entry instruction effect included. Its state is exact because the shadow wrote
only its overlay. It contains the real `INSN` at every other boundary, so it syncs, accepts interrupts and unwinds
exactly as `orig_X` does (the `musttail` leaves no adapter frame).

**(f) Other observers of the middle.**
- The trace hook: silenced.
- The trap reporter: a quiet call cannot trap, because the shadow refuses trap paths.
- `check-timing-lead` polls: these are hardware reads, so they never fall in a quiet region.
- The frame-end snapshot and the session: events, so outside the region.

**(g) Dead outputs.** Neither the adapter nor the fallback reads registers or flags after the hand body: the
fallback runs instead of it, not after it. But dead outputs reach RAM through interrupt entry: see MF4.

**Review 0012 (h), weighed for this design:**
1. *Pending.* The adapter runs the real entry `INSN`, which flushes `pending`, and every shadow step flushes it,
   so W is measured from true instruction starts.
2. *Deferral.* `deferred.txt` stays empty and `check-deferral-empty` stays, so the fallback is the real
   translation. Trace silence is separate from sync (§2.e1, Tooling).
3. *Refresh.* In TF the refresh is no longer an event: `sched.c:32` has no `EV_REFRESH`, and the deadline enters
   only through `next_event_time` (`sched.c:72-77`). The shadow charges it instead of treating it as a break, so
   it does not count toward fallback. The two numbers agree:
   - 006474 with W = 770 falls back on 770/896 ≈ 86% of calls if the refresh breaks quietness (0012, and the
     note's own §2.d correction);
   - it falls back on 770/3,420 ≈ 23% when only line starts break it (the note's table).
4. *Phase-dependent costs.* The only one in TF is interrupt entry, which cannot happen inside a quiet region.
   The data-dependent ones are emitted statements that the shadow runs. This remains a dependency for the future
   (S4).

### Q2. Is it still a decompilation?

In the binary, the translation decides the control-flow path and the time of every call of a replaced function,
and runs in full on the fallback calls. The hand-written C supplies the effects on quiet calls.

Numbers:
- At most about 7% of code bytes are eligible (MF6).
- On those, 74% of calls run hand code at the median and 42% at p90, under the phase-2 predicate.
- The executed-time share is unknown. The note gives none, and phase 2 must measure it (MF1).
- Cost is about twice the translated cost per replaced call (S9).

A path to deleting the translated bodies exists only through the retirement, and that is gated on converting
every function (MF6). As written it is a hope, not a plan.

Rule 5 holds: `quiet_X` is per-function C generated ahead of time from the translator's own emitters. It does
not decode bytes at run time. What would cross the line is a generic run-time stepper that reads opcode words
(for example `rd16(pc)` into `cycles_by_opcode.bin`) to find costs or successors.

### Q3. Alternatives

- **2.e2 (woven at every instruction).** The example does read like the translation with names: `AT(k)` per
  instruction, `goto`, the original's two `rts`. The rejection on readability is fair.
- **The middle form the note missed.** Per-block markers with a per-block quiet test and a resume into the
  translation (S6). It is exact, but its readability is close to 2.e2. It does not dominate for leaves; it is
  a candidate for non-leaves.
- **2.b (commutation).** Rightly rejected. It needs read and write sets of the handler trees through
  address-register pointers, and 586 of 695 leaves have `hardware: unknown` accesses (§2).
- **The precise predicate.** Its soundness is argued, not assumed. It is plausible from `sched.c`:
  - `line_start` and `vint_point` read neither the 68000 clock nor work RAM (`sched.c:90-130`);
  - line times are absolute (`sched.c:94,109,113`), so late processing renders the same line;
  - the pad latch reads the movie.

  It still needs H-interrupt counter prediction over the window and the side-by-side build the note plans.
- **An option that dominates in reach.** The whole-tree quiet call (S6), on top of the precise predicate. It
  reaches roughly three times as many functions with the same exactness argument, because no interrupt can enter
  a quiet region.

### Q4. Numbers

The arithmetic is right:
- 882/3,420 = 25.8% and 1,988/3,420 = 58.1%;
- 896,040/2.75 ≈ 325,800, giving 0.27% and 0.61%;
- (242 + 484)/414 + 1 = 2.75;
- 896,040/28 ≈ 32,000;
- the per-candidate rows check (for example 1,008/3,420 = 29.5%).

Plausibility:
- **Conservative predicate.** The breaking events are line starts, which are periodic all frame (every line is an
  event, `sched.c:52-55`). Uniform phase is a good model whatever the burst pattern.
- **Precise predicate.** The V-interrupt lands at a fixed point where the main loop usually waits (`006C6C`,
  review 0008 table), so outside overrun and loading frames leaves rarely straddle it, and the model is
  pessimistic. But decoder-job code is designed to be preempted, and 004A6C is in that range: expect it above the
  model.
- **Call weighting.** "26% of calls for the median leaf" is a per-function number. The call-weighted figure
  depends on which leaves are hot.

The other roughly 4,650 functions have no stated path (MF6).

### Q5. The gates

A wrong hand body can pass:
- an error dead by the frame end;
- an error on fallback-only paths (MF2);
- an aliasing error before review 0006 MF1 lands (MF5);
- any error at all in a function the movies never execute, if G1 and G2 miss it.

A wrong generator can pass:
- a quiet check that always falls back passes everything (MF1);
- a misreading shared by the quiet macro set and G2's model of the refresh rule passes G2 (MF3). G3's
  `TRACE_CYCLES` comparison catches it only for functions the traced movies execute.

Phase 2 is fixed in advance on exactness (P1-P5, P9) but not on substance. Nothing fails it if the hand bodies
do not run (MF1).

Review 0012's non-additivity finding (six neutral addresses change a picture together) was a property of
deferral, which this design removes. If each quiet call equals the translation for its entry state, exactness
composes by induction over calls. But G1 and G2 sample states and do not prove that, so G3 per batch stays
necessary, and MF2 makes it check each call rather than each frame.

### Q6. Practicality

Lint covers Q1-Q3 with the tightening in S8. Q4 is G1's job.

When G2 fails: on equality, the worker fixes the body; otherwise the worker reports a generator fault (S8). When
G3 fails: the integrator bisects per function as `ref_gate` does. Under this contract bisection is sound, because
there is no deferral and effects add up.

Cost on this machine, estimated from STATUS and not measured:
- G1: `verify-leaf` takes about 10 s of harness time at 20,000 states (STATUS line 168), so about 100 s at
  200,000. With the O2 and sanitizer builds that is about 3-5 min per function; three can run at once.
- G2: similar again.
- G3 per batch: two game builds plus trace builds, every movie in two configurations, two `TRACE_CYCLES`
  comparisons, the WAV comparison and timing-lead. This is heavy and serial, in the order of the 1,832 s of
  `./dev test`. A failed batch costs about log2(batch size) more runs.

### Q7. The three decisions

1. **Base on the timing fix.** This is required: the shadow's time is the TF rule set, and G3's baseline (pure
   translation = reference) holds only with TF. Land TF on main first. Carrying three patches in a phase-2
   worktree makes G3 compare against a baseline that main does not have.
2. **The verifier harness belongs to the leaf-verifier worker.** G2 (with MF3), review 0006 MF1 (needed by MF5)
   and the forced-hand assertion (MF1) all sit in that worker's files. So phase 2 steps 2-6 wait on that worker;
   step 1, the generator and runtime, can go ahead. Put that ordering in the plan.
3. **The no-hand build must be a plain translation of the replaced functions.** This is right and necessary.
   Otherwise the reference build contains the same adapter and shadow as the candidate, and a generator bug
   would be common to both. It means a second generated variant per replaced function: a compile-time switch in
   the gen file, or a second gen tree. Phase 2 step 1 must measure the compile time and memory.

§4.4 is incomplete. Add:
- `docs/briefs/decompile-one-function.md`;
- `mk/web.mk` (the web build compiles the gen objects; review 0011 MF2);
- the trace-build wiring of the silent set (`mk/game.mk:64-90` today applies the deferral set to the trace
  build, the rig and the reference run as well as the no-hand build);
- the home of `verify-leaf-eligible CONTRACT=quiet` (`tools/verify_leaf.py` or `tools/worklist.py` and its
  `mk` file);
- `docs/DESIGN.md` section 11 (verification layers), in addition to section 5;
- the STATUS worker-tier section.

## Confirmed claims, and how

- The `INSN` order (flush, sync on `cycles >= cycle_end`, `insn_pc`, trace, `pending`): `m68k.h:145-152`.
- The `m68k_sync` loop, the refresh after the interrupt test, and the `M68K_DEFER` early return:
  `m68k_rt.c:182-212`.
- The trace-side defer: `m68k_rt.c:342-346`.
- The refresh charge, period 896 and cost 14, re-based on the pre-charge time: `m68k.h:58-66`.
- The skip: `m68k.h:71-75`.
- Interrupt entry by E-clock phase, 350-413 master clocks: `m68k.h:77-81` and `m68k_rt.c:232`.
- The refresh and the forced second-instruction sync at entry: `m68k_rt.c:235-238`.
- `next_event_time` includes the deadline, so `cycle_end ≤ refresh_deadline` at sync time: `sched.c:72-77,186`.
  I checked every writer of `cycle_end` (grep over TF `src/`): `sched.c:156,186,198`, `m68k_rt.c:237`.
- `hw_update_irq` sets `cycle_end = cycles + 1`: `sched.c:195-199`.
- No refresh event: `sched.c:32`.
- The frame end rebases the clock and the deadline together: `sched.c:132-140`.
- Instruction bodies touch time only through `pending +=` and `m68k_refresh_skip`: grep of `tools/m68k/`.
- The replacement wrapper and the `orig_` naming: `program.py:283-284,401-409`. The entry is not always the
  first instruction (`program.py:390-391`), which `orig_X_after_entry` must respect.
- The verifier's reference `INSN` never syncs, and the deadline is within 4,096 of the start:
  `verify_leaf.py:2165-2183` and `harness.c:728-740`.
- The Z80 is lazy and never reads work RAM: `sound.c:256-257,354-382`.
- The 68000 DMA moves the clock at the access: `vdp_io.c:446`.
- The note's eligibility class: 695 functions in my pass, matching the note; 7.3% of per-function bytes.
  `worklist-summary`: total 5,298, eligible 637, 321,016 code bytes.
- The fallback-model arithmetic: Q4.

## What could not be checked without a build (phase 2 must measure; what would refute)

| measurement | refutes the design (or the estimate) if |
|---|---|
| per-call shadow-vs-hand compare (MF2) on every movie | any mismatch that G1 and G2 passed: the gates are too weak for bulk |
| counting build: quiet fraction per function, fallback by kind (S5) | 041F34's fallback is far above the model's 29%: phase-correlated calls; the leaf contract reaches less than claimed |
| share of executed 68000 time in hand-run quiet calls | a small share even after all thirteen: the contract does not move the decompilation in executed terms |
| P3, P5 (`TRACE_CYCLES`) hand build against pure build | any difference: the exactness argument is wrong somewhere (S3 or S4 is the first suspect) |
| always-on exit assertion (P9) and `irq <= imask` (S3) | any firing |
| size and compile time of the gen objects with the shadow and the second variant; web-build frame time | bulk marking does not fit `-j4` or the browser |
| maximum overlay bytes per path over the eligible leaves | a cap that forces common functions to fall back |
| precise predicate side by side (phase 3) | any frame difference: the "line events are invisible to RAM-only code" claim is false |
