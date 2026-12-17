# Exact timing for hand-written leaf functions (the quiet-call contract)

**Parked (2026-12-10):** the quiet-call proof of concept gets no worker time until the owner has chosen between
end states A, B and C. The work now follows `docs/notes/decomp_side_build.md`.

Status: design note, revision 1b, 2026-12-10. Reading and reasoning only; no build was run for it. Revised after
review 0013 (`docs/reviews/0013-stage2-design.md`, ADOPT WITH CHANGES): all six must-fix and all ten should-fix
findings are folded in; section 8 maps each finding to where it is handled. Work log:
`build/work/stage2-design/PROGRESS.md`.

## For the owner

This is your decision, not the workers' or the coordinator's. This page says what the recommended contract does,
what it does not do, and which end states the project can aim at.

### What the quiet call is

A hand-written function is plain C with no timing in it. The build generates, beside it, a copy of the function's
translation that runs first on every call. That copy works out which path the call takes and exactly how long it
takes. It also answers one question: will anything happen in the middle of this call that the game could notice?
Examples are a scanline, an interrupt, or a hardware access.

- If nothing can happen, the call is *quiet*. The hand-written C runs, and the build sets the clock to what the
  copy computed.
- If something can happen, the translation runs instead.

Either way the game stays frame-identical to the pure translation: pictures and sound, on every movie. A fresh
reviewer checked this claim against the new timing runtime and could not break it.

### What it costs, plainly

- **The translation stays.** The translated body of every replaced function stays in the binary. It runs as a
  shadow on every call and decides the path and the time.
- **The hand-written C supplies the results only on quiet calls.** With the rule phase 2 uses, the translation
  runs instead on about 26% of calls for the median eligible function, and 58% at the 90th percentile. For the 9
  longest functions it is nearly 100%. These figures are a model, not a measurement; phase 2 measures them.
- **Speed.** Each replaced call costs about twice the translated body. Natively that is not a problem: the
  game has about 60% spare time per frame. The browser build is not measured.
- **Scope: leaf functions only.** These are functions that call nothing and touch no hardware: about 650 of
  5,298, or 7.3% of the code bytes. Functions that call others or touch hardware have no contract yet. Two
  further designs must exist before workers go past leaves: a precise "is anything going to happen" rule, and a
  form for non-leaf functions.
- **No path to deleting the translation.** Removing the translated bodies needs the timing model to be retired.
  The project decided to do that once every function is converted, and this contract cannot convert every
  function. So under this contract the translation stays in the binary indefinitely.

### The end states the project can aim at

**(A) Exact forever.**
- What you get: the game as it runs today, frame-identical to the reference in the sound configuration. Every
  function can gain a readable, verified hand-written version.
- What it costs: the program that runs is still the translation. The hand-written C is documentation that is
  verified equivalent to it, and that also executes on quiet calls. The translation, the 68000 clock and the
  shadows stay forever, and every replaced call costs about twice the translated body.
- How it is verified: frame identity with the pure translation and the reference on every movie, plus
  per-function equivalence. This is the standard in force today.

**(B) A decompiled program with its own timing.**
- What you get: the hand-written C *is* the program. Once every function is converted the translation, the
  shadows and in the end the 68000 clock are gone.
- What it costs: frame identity with the reference is lost in the sound configuration within seconds. The
  measurements so far:
  - charging 4 extra master clocks per call on the 50 most-called leaves changed work RAM by frame 168-174 and
    the picture at frame 231, on all eight base movies. The pictures came back together by frame 470 and stayed
    equal to the end on two movies. Lasting differences start where input-driven sequences start, at frame
    1,557 or 1,750 (`decompile_target_shape.md` 2.5; review 0008 F3);
  - one hand-written function whose interrupts arrived a few hundred clocks late (006474) took one movie
    (round1_long) from 13,995 frames equal to the reference to 1,812;
  - before the timing fix, the 68000 reached the sound driver's poll 28-133 clocks early. In the sound
    configuration the game then left the reference at frame 414 (7 seconds): level1 had 2,086 of 3,600 frames
    equal, round1_long 1,812 of 14,000.
- How it would be verified:
  - per-function equivalence, which is unchanged and strong for each function on its own;
  - plus a weaker whole-game standard. The candidate standard is: game state (work RAM without the stack
    residue, the background decompressor's saved context and the interrupt counters) equal at every pass of the
    main loop's frame wait, on every movie, under a fixed interrupt schedule, with movie inputs aligned to those
    logic frames, and every movie still reaching its end.

  This standard catches logic errors that reach game state. It does not catch:
  - anything about when things happen inside a frame: H-interrupt effects, sound timing, loading progress per
    frame;
  - a behaviour difference that only timing exposes, for example a lag frame.

  The game's timing-dependent mechanisms (the background decompressor works "until the interrupt comes"; frame
  overrun) would first be rewritten to explicit rules (review 0008 F2). Whether timing changes *when* things
  happen or *what* happens is not measured yet: that is the deferred retirement experiment.

**(C) Both builds from one source tree.**
- What you get:
  - an exact build: the pure translation with quiet-call replacements, the reference standard, and what
    `./play` runs today;
  - a decompiled build made of the same hand-written files behind plain adapters, with approximate timing.
  - the exact build stays the shipped game until you decide otherwise. The decompiled build shows how far the
    hand-written program has come.
- What it costs: two builds to keep working and two acceptance standards. The decompiled build needs the
  logic-frame standard of (B) and movies aligned to logic frames. Checks take about twice as long.
- How it is verified: the exact build as in (A); the decompiled build as in (B).

### Hand-written work done now is not wasted, whichever you pick

The contract makes this a rule (Q0, section 4.1). A hand-written file contains logic only: no cycle numbers, no
sync points, no 68000 return. So the same file can be used unchanged:
- behind the quiet-call adapter (A, and the exact build of C);
- behind a plain adapter with no shadow (B, and the decompiled build of C).

Two caveats:
- A hand-written body is checked on all generated states by the function verifier. In the movies it is checked
  only on its quiet calls. In (B) it runs on every call, so its fallback-only paths would rest on the function
  verifier alone.
- Dead flags and registers. These are values no later code reads. A file may leave them as it likes only
  after liveness mode lands. Until then every file computes them exactly, which is also fine in (B).

### Which decisions can wait

**Can wait until after phase 2:**
- A, B or C. Phase 2 measures what it needs: the real fraction of calls and of executed time that runs
  hand-written code, and the run-time cost.
- The precise predicate (phase 3).
- The non-leaf design.
- The timing of the retirement experiment that informs (B).

**Cannot wait:**
1. **Before phase 2 lands in the game that `./play` runs:** may quiet-call functions, with their shadows and
   fallbacks, enter that binary? They are exact, so a player sees no difference. The cost is the binary's
   contents and the per-call price. If not, phase 2 stays in a side build until you decide.
2. **Before the cheaper worker tier is scaled beyond leaves:** whether to fund the precise predicate and the
   non-leaf design first. Without them there is nothing beyond leaves for it to do under an exact standard.
3. **Before any build or check uses a masked dead-stack window** (section 4.1, Q4): that is a change to the
   standard, and only you can make it. The default does not need it.

---

## 0. Scope and summary

**Scope: leaf functions only.**
- Eligible: about 650 of 5,298 functions. `./dev worklist-summary` reports "eligible: 637 of 5298" under today's
  leaf rule; 695 by the class count over `functions.json` below; about 650 after the hardware and stack rules
  (E3, E5).
- Bytes: 34,454 of 470,828 per-function code bytes, which is **7.3%**. Shared tails are counted once per owner;
  against the 321,016 distinct bytes it is at most 10.7% (review 0013 MF6).
- The share of *executed* 68000 time those functions account for is not known. Phase 2 measures it (M3).

**Designs that must follow before the cheaper tier goes past leaves:**
1. The **precise quiet predicate** (section 3.4). Every extension to longer regions depends on it, because long
   regions almost always contain a scanline.
2. A **non-leaf form** (section 3.5): either the whole-call-tree quiet call, or a per-block quiet test with
   resume entries into the translation.
3. **Hardware functions** (stage 3). These need their own design (section 3.3).

**The contract.** A hand-written function contains no time at all: no `SYNC`, no `CHARGE`, no 68000 return. The
translator generates, beside it, an adapter and a *quiet check*. The quiet check is the function's own translated
body, compiled a second time:
- its stores go to a scratch overlay;
- its `INSN` becomes a time step built from the production refresh code.

It runs on the entry state and decides whether this call, on the path it is about to take, is *quiet*. A call is
quiet when:
- no scheduler event is due **at or before** the start of its last instruction;
- no access goes outside RAM and ROM;
- no trap path is taken.

If the call is quiet, the hand-written body runs, and the adapter sets the clock, `pending`, the refresh deadline
and `insn_pc` from the quiet check. Otherwise the translated body runs.

Inside a quiet call the translation does exactly three things at its inner boundaries:
1. add costs;
2. charge the DRAM refresh at the start that reaches the deadline;
3. write trace records.

The quiet check reproduces the first two with the translator's own emitted statements and the production
`m68k_refresh`. The third is a test artefact, silenced in both builds. A call that is not quiet is the translation
itself. Nothing is deferred, so `check-deferral-empty` stays.

**The standard** (the coordinator, verbatim): "a build with hand-written functions is frame-identical to the
pure-translation build (which is now frame-identical to the reference)". Frame-identical means pictures and sound
in the default sound configuration, on every movie in `movies/`.

**Line references.**
- (TF) refers to the timing-fix worktree
  `/home/carter/Projects/code/worktrees/scratch/t3-e52a2b4f-24ca506cca6b180c/2026-12-09-ristar-usa-europe-august-1994-ffa31d58`
  in its final delivered state. That runtime is being landed on main in integration pass 0021n, and this
  contract builds on it.
- Unmarked references are to main eb8e684.

**Options weighed (section 3):**

| # | option | verdict |
|---|---|---|
| a | generated charges | adopted, inside the quiet check |
| b | interrupt delivered at the function end, with commutation | rejected |
| c | hardware accesses settle the clock | rejected for this contract |
| d | the window check | adopted in its exact form |
| e1 | the quiet call | **recommended** |
| e2 | timing woven at every original instruction | exact, but readability is poor |
| e3 | counters, rollback, early events | rejected |
| f | inexact time | end state B of the owner's page |

## 1. The mechanism today

### 1.1 Translated code

`tools/m68k/program.py:316-322` (TF) emits a label, `INSN(pc, cost)` and the instruction's effect for every
instruction:
- the cost is `base_cost(insn) * 7` from `tools/m68k/cycles.py`;
- data-dependent extras go to `c->pending` (`tools/m68k/emit.py:70-72`);
- the refresh skip is `ProgramFlow.refresh_skip` (`program.py:141-143` (TF)), emitted from
  `families/muldiv.py`, `shift.py` and `misc.py`.

The entry is not always the first emitted instruction (`program.py:390-391` (TF)).

`INSN` (`src/platform/m68k.h:145-152` (TF)) does three things:
1. flushes `pending`;
2. calls `m68k_sync(c, pc)` when `cycles >= cycle_end`;
3. records `insn_pc`, runs the trace hook and sets `pending`.

`m68k_sync` (`src/platform/m68k_rt.c:182-212` (TF)) loops:
- `hw_sync` runs the due events (`:191-199`);
- if no interrupt is acceptable, `m68k_refresh` runs and the function returns (`:200-203`);
- otherwise it accepts the interrupt (`:204-210`).

Under `-DM68K_DEFER` it returns at once at a deferred address (`:185-187`). The trace hook does the same
(`:342-346`).

`m68k_refresh` (`m68k.h:58-66` (TF)) charges 14 master clocks when `cycles >= refresh_deadline`, and re-bases
the deadline to the pre-charge time + 896. `m68k_refresh_skip` (`:71-75`) moves the deadline without a charge
after MOVEM.L, register-count shifts, DIVU and DIVS.

Interrupt entry (`m68k_interrupt`, `m68k_rt.c:214-262` (TF)):
- pushes PC and SR (`:224-228`);
- charges `m68k_interrupt_entry_mclk(cycles)`, which is 350-413 master clocks by E-clock phase. The phase is
  derived from `cycles`, not stored (`m68k.h:77-81`, `:232`);
- after a boundary acceptance, charges a due refresh and forces the handler's second instruction to sync
  (`:235-238`).

The scheduler (`src/platform/sched.c` (TF)):
- events are the line start (`:90-118`), the V-interrupt point (`:120-130`) and the frame end (`:132-140`);
- `hw_sync` (`:162-187`) runs every event at or before `cycles` and sets `cycle_end = next_event_time(c)`;
- `next_event_time` (`:72-77`) is the earlier of the next event and `refresh_deadline`, so
  `cycle_end <= refresh_deadline` whenever it is set. Every writer of `cycle_end` was checked by review 0013:
  `sched.c:156,186,198` and `m68k_rt.c:237`;
- `hw_update_irq` (`:195-199`) forces the next boundary to sync.

The Z80 runs only at the 68000's bus request, reset and frame end (`src/platform/sound.c:354-382`,
`sound_frame_end`). Its banked window traps on any 68000 address at or above 0x400000 (`sound.c:256-257`), so it
never reads work RAM.

A 68000-to-VDP DMA or a FIFO hold moves the 68000 clock, and only inside a hardware access
(`src/platform/vdp_io.c:155,446`).

### 1.2 Hand-written functions under the current contract

`fn_X` becomes a guaranteed tail call to `hand_X` (`program.py:401-409` (TF)), and the translated body stays as
`orig_X` (`:283-284`). The hand file uses `src/platform/m68k_hand.h`:
- `CHARGE` (`:9-12,26`);
- `SYNC` (`:14-25`);
- `m68k_call` (`:266-280`);
- `m68k_rts` (`:259-264`).

The function's other addresses go into the deferral set (`tools/m68k/deferral.py`; written by
`tools/translate.py:574`). At that time the no-hand build, the trace build, the rig and the verifier's reference run applied it
(`mk/game.mk:64-90` (TF)). The reference emulator does not.

The leaf verifier's reference side replaces `INSN` with a macro that never syncs (`tools/verify_leaf.py:2165-2183`
(TF)). It runs with `cycle_end = INT64_MAX` and the deadline within 4,096 of the start
(`tests/verify_leaf/harness.c:728-740` (TF)).

TF has un-shipped every function with a deferred address. Only `fn_0044AE` and `fn_0C8DC0` ship, one
instruction each. On that baseline:
- the pure translation equals the reference on every frame of 11 movies in the sound configuration;
- `check-timing-lead` is zero on all 710 polls (TF `build/work/timing-fix/DELIVERY-game.md`).

### 1.3 Every way a hand-written function can differ in observable timing

"Region" means the function's instructions after its entry. "Late" means processed at the first synced boundary
after the region.

| # | difference | what moves | evidence |
|---|---|---|---|
| T1 | event delivery point: line start (H-counter, DMA progress), V-interrupt point, frame end processed late | interrupt acceptance; the handler's VDP writes, H-interrupt uploads, the sound mailbox's Z80 bus request (so the sound); the frame-end snapshot and the Z80 catch-up | 006474, 004A6C, 0053FC probes (`liveness.md`, section "Deferral and reference pictures") |
| T2 | refresh charged at the next sync and re-based there | every later bus-access time, by up to 14 mclk, for the rest of the run | TF `timing_lead.md` 11.1 and 12: 35 non-zero polls |
| T3 | refresh skip after a long instruction | needs that instruction's start time | `timing_spec_2.md` 3.8 |
| T4 | interrupt entry cost by E-clock phase | a late acceptance changes the cost as well as the delay | `timing_spec_2.md` 1.2 |
| T5 | data-dependent costs: DIVU, DIVS, MULU, MULS, register-count shifts, dynamic bit numbers, branches, loops | hand sums must reproduce them, and are edited by hand after a table change | TF 11: 004D10 `CHARGE(448)` became `CHARGE(462)` |
| T6 | hardware access instant, and stalls inside a lump | VDP and Z80 state | 00460A `DEFER VIOLATION` |
| T7 | what a handler sees mid-function: partial stores, the stacked PC and SR, the decoder job's saved registers, abandoned frames | handlers that read shared RAM or the job context | `liveness.md`, "Where knowledge ends" |
| T8 | exit time including refresh charges | everything after | |
| T9 | trace records at the region's addresses | test artefact only | |

The probes show that sync points chosen by hand are unreliable:
- 004A6C is fixed by one sync point;
- 006474 needs a sync at every instruction but its `rts`;
- for 0053FC no sync set was found.

Either every original boundary syncs (e2), or no event may fall inside the hand-written region (d, e1).

## 2. Measured inputs (from the generated tables, no build)

One read-only pass over TF `build/gen/functions.json` (5,202 functions in that analysis). Review 0013 repeated it.
The class counted is: leaves with only `rts` exits, no call, no SR write, no static hardware address, no RAM code,
no shared tail.

| quantity | value |
|---|---|
| functions in the class | 695 (leaf verifier rule: 683; `worklist-summary`: 637) |
| of those with `hardware: unknown` accesses | 586 |
| of those with a loop | 97 |
| bytes | 34,454 of 470,828 per-function bytes (7.3%) |

The window W is the time from the entry to the start of the last instruction. For the 598 acyclic functions in
the class:

| | p10 | median | p90 | max |
|---|---|---|---|---|
| W (master clocks) | 210 | 882 | 1,988 | 7,896 |

Nine of them have W ≥ 3,420, one scanline.

## 3. The options

The worked example is **015FC8 `object_step_against_motion`**:
- 10 instructions, 4 paths;
- no movie executes it.

Today's form, abridged from `candidates/fn_015FC8/fn_015FC8.c`:

```c
void hand_015FC8(struct cpu *c)
{
  SYNC(0x015FC8);
  c->d[0] = STEP;
  uint32_t velocity = rd16(c->a[0] + object_slot_velocity_x);
  m68k_flags_logic16(c, velocity);
  if (velocity & 0x8000u) {
    CHARGE(28 + 84 + 56 + 70 + 112);
    m68k_rts(c);
    return;
  }
  if (velocity != 0) {
    negate_step(c);
    CHARGE(28 + 84 + 56 + 56 + 28 + 112);
    m68k_rts(c);
    return;
  }
  /* ... facing test, two more CHARGE + m68k_rts pairs ... */
}
```

### 3.a Generated charges

Under the refresh rule a total cost is not enough:
- the refresh is charged at the first instruction start at or after the deadline;
- the new deadline is that start + 896;
- the skip compares one instruction's start plus its busy time with the deadline.

So the exit time and the exit deadline depend on the path's *list of instruction start offsets* and on the
distance to the deadline at entry. A generated form must know, per call, the path, its data-dependent costs and
its boundaries. A table keyed by the entry phase covers only single-path functions without data-dependent costs.

**Rule 5.** A table of integers walked by a helper is data, not an interpreter. Section 3.e1 does not even need
one: the steps are emitted as straight-line code.

**Verdict: adopted, inside the quiet check.** On its own it fixes neither T1, T4, T6 nor T7. Deferral is about
where the boundaries are, not about who writes the charge (`liveness.md`, "The generated form").

### 3.b Interrupt delivered at the function end, with commutation

**How it would work.** Rewind the clock to the boundary where the translation would accept the interrupt, run
the handler there, then finish the function's time.

**Why it is rejected.** It needs:
- read and write sets for the level-6 handler tree and the 17 H-interrupt handlers. RAM is reached through
  address registers, so a points-to analysis that does not exist is needed. 586 of 695 leaves have unknown
  accesses;
- the exact path anyway, to find the acceptance boundary.

It also excludes for certain:
- decoder-job code (T7);
- 006474, which writes the queue that the V-interrupt handler drains.

An unsound read or write set fails silently. Commutation buys back only the fallback calls, which is well under
1% under the precise predicate.

### 3.c Hardware accesses settle the clock before the access

A stub would set the clock to the original access time, sync, then access. Inside the hand body that reopens T7:
- an interrupt accepted there sees partial state;
- a stall shifts every later offset;
- the quiet check cannot look past a port read.

**Rejected for this contract.** Hardware functions stay translated until stage 3. The quiet check refuses any
access outside RAM and ROM, so a `hardware: unknown` function that does touch a port on some call runs the
translation for that call.

### 3.d The window check at entry

The leaf-verifier author proposed: if `cycles + longest path >= cycle_end`, run the translation. Two corrections:
- `cycle_end` includes the refresh deadline, at most 896 away, so the window must use scheduler events only, and
  the refresh must be modelled, not avoided;
- a static longest path is pessimistic and does not exist for loops.

**Adopted in its exact form:** the quiet check tests the path the call actually takes.

### 3.e1 The quiet call (recommended)

#### Generated files

For a function X marked `contract=quiet`, the translator generates four things into `build/gen/`. None is
committed: they are translations of ROM code.

1. **`orig_X`**: unchanged. It is the reference for the verifier and for the pure build.

2. **`orig_X_after_entry`**: the body without the entry's `INSN`, which the adapter has already run. If a loop
   branches back to the entry, that label keeps its `INSN` on that path. The entry is located as
   `program.py:390-391` says, not assumed to be the first instruction. Its inner boundaries use `INSN_SILENT`:
   `INSN` without the trace hook (section 3.e1, "Trace silence").

3. **`quiet_X(const struct cpu *c, int64_t quiet_until)`**: the body text again, compiled under the quiet macro
   set. It is the technique `emit_original` already uses (`verify_leaf.py:2165` (TF)).
   - It works on a local copy of `struct cpu`.
   - Each inner `INSN(pc, cost)` becomes the quiet step:
     1. flush `pending`;
     2. if the abort flag is set, or `cycles >= quiet_until`, return "not quiet";
     3. call the production `m68k_refresh(&copy)`;
     4. set `insn_pc` and `pending`.

     The step adds no timing rule of its own. Its only new logic is "no `hw_sync`; stop at `quiet_until`". It is
     valid because `irq <= imask` holds at every inner boundary (assertion A1 below).
   - Extras, skips and branch costs are the translator's own emitted statements, unchanged. They touch time only
     through `c->pending +=` and `m68k_refresh_skip`, and check S4 enforces that.
   - `m68k_trap` becomes "return not quiet". This covers divide by zero, CHK and illegal paths.
   - At the RTS the full result goes into the per-CPU plan `g_quiet_plan`:
     - the last start, `pending`, the deadline and `insn_pc`;
     - the final registers and flags;
     - the overlay (the list of stores, with addresses and values, in order);
     - a path id: the exit pc and a hash of the taken branches.
   - The overlay follows the bus exactly (`bus.h`). Review 0013 S1 gives the rules:
     - it is byte-granular;
     - RAM 0xE00000-0xFFFFFF is keyed on `addr & 0xFFFF`, because RAM is mirrored;
     - ROM stores are dropped, not recorded, because the bus ignores them;
     - a word at 0xFFFF wraps to 0x0000;
     - 32-bit accesses are two 16-bit halves, high word first;
     - loads read the overlay's newest byte first, then memory.
   - An access outside RAM and ROM performs nothing. It sets the sticky abort flag and yields 0. The next step
     returns "not quiet", and every loop iteration has a step. A trap the yielded 0 might cause is also "not
     quiet". The same happens when the overlay is full (fixed capacity; phase 2 measures the need, M7).
   - The shadow always terminates: time grows at every step, and every step tests `quiet_until`.

4. **`fn_X`, the adapter.** The plan lives in per-CPU scratch, so no address-taken local is live at the
   `musttail` (S10). Nothing can nest inside a quiet region, because no interrupt or call happens there.

```c
void fn_015FC8(struct cpu *c)                         /* generated */
{
  INSN(0x015FC8, 28)
  m68k_quiet_assert_entry(c);                          /* A1: irq <= imask */
  if (!quiet_015FC8(c, hw_next_event_time()))
    __attribute__((musttail)) return orig_015FC8_after_entry(c);
  hand_015FC8(c);
  m68k_quiet_finish(c);
}
```

`m68k_quiet_finish` does the following:
1. sets `cycles`, `pending`, `refresh_deadline` and `insn_pc` from the plan;
2. lowers `cycle_end` to the deadline if that is earlier;
3. copies the *dead* outputs from the plan's registers and flags (Q4, MF4 option a). In exact mode the set is
   empty;
4. stores the plan's last start for assertion A2;
5. pops the return address as `m68k_rts` does.

The phase-2 step 1 build must confirm that clang accepts the tail call at `-O0` and `-O2` (S10).

#### Platform additions

- `hw_next_event_time()`: the earliest scheduler event, without the deadline. `next_event_time` is redefined as
  `min(hw_next_event_time(), refresh_deadline)`, so the two cannot drift (S4).
- **A1, always on.** After the entry `INSN`, `irq <= imask`, otherwise trap.
  - This is the invariant the argument uses: every boundary that does not sync has `irq <= imask`.
  - It holds because `hw_update_irq` forces a sync, `m68k_sync` loops until it holds, and SR writes check inside
    the instruction (review 0013 S3).
- **A2, always on.** `hw_sync` traps (AGENTS rule 13) if it processes an event whose time is at or before the
  last start of the most recent quiet call. It costs one compare per event.

#### Why a quiet call is exact (review 0013 Q1 checked each line)

| state | in the translation | under the quiet call |
|---|---|---|
| `d`, `a`, flags, RAM | the body | the hand body; dead outputs from the plan (Q4) |
| `cycles`, `pending`, `refresh_deadline` | steps, refresh in `m68k_sync` | the plan, computed with the production `m68k_refresh` |
| `insn_pc`, `pc` | RTS pc; `pc` set at each sync, then overwritten by the RTS | plan; popped |
| `cycle_end` | a sync hint | kept ≤ min(next event, deadline). An extra sync is a no-op |
| E-clock phase | derived from `cycles` | follows |
| `irq`, `imask`, `s`, `usp`, `jump_*` | untouched (A1, E1, E2) | untouched |
| scheduler, VDP, I/O, Z80, YM, PSG | untouched: no event is processed (quiet test, A2); no hardware access (guard) | untouched |
| trace records | at inner addresses | silenced in both builds |

The translation's `m68k_sync` calls inside the region come only from a refresh deadline, or from the no-op re-sync
after one (review 0011 S3). In each, `hw_sync` finds no event and no interrupt is acceptable, and `m68k_refresh`
charges 14 at the start that reaches the deadline. The quiet step makes that same call.

An event *at* the last start (the RTS) is processed by the translation at that boundary, so "at or before" is the
quiet boundary (S2). Events after it are processed at the caller's next instruction in both builds.

#### Trace silence (S7)

Silence is done by emitting `INSN_SILENT` into `orig_X_after_entry` and into the pure build's corresponding
variant. It is not done by an address table, because 2,239 functions share instructions and an address table
would also silence those other owners. `M68K_DEFER` stays only for the old deferral tests.

#### What can go wrong, and the mechanical detection

| failure | detection |
|---|---|
| the shadow's time is wrong | G2, whose reference is the production `INSN`/`m68k_sync`/`m68k_refresh` (MF3); `trace-compare` with time in G3 |
| the quiet decision is wrong | G2 (a); A2 in every run |
| the hand body is wrong | G1; the forced-hand mode of G2; **MF2's per-call compare against the shadow on every quiet call of every movie** |
| the hand body or shadow reaches hardware | shadow guard; check-build guard on the hand body's own `rd*`/`wr*` (MF2); harness I/O stubs |
| the shadow has side effects | the harness asserts that no store or I/O stub is reached from inside `quiet_X` |
| a generator that always answers "not quiet" | G2 (d) requires that the hand path ran; P8 fails on zero or too few quiet calls (MF1) |
| a stale generated file | regenerated by every translate; `accepted.txt` holds digests of `orig_X` and `quiet_X`; `check-shipped` recomputes them |
| an instruction body touching time some other way | check S4 in `check-translate`: inside instruction blocks, `cycles`, `cycle_end` and `refresh_deadline` appear only in `c->pending +=` and `m68k_refresh_skip` |

#### Run-time cost (S9)

Every replaced call runs:
1. the shadow: the translated body without its final stores, plus an overlay lookup per load. Under MF4 option a,
   the dead outputs must be computed too, so the compiler deletes less of it;
2. then the hand body, or the full translation on fallback.

That is about twice the translated cost. It is not a blocker natively (SDL headroom 59.7%). Phase 2 measures it,
including the browser build (M6).

#### Readability

015FC8 under the contract, exact mode:

```c
void hand_015FC8(struct cpu *c)
{
  c->d[0] = STEP;
  uint32_t velocity = rd16(c->a[0] + object_slot_velocity_x);
  m68k_flags_logic16(c, velocity);
  if (velocity & 0x8000u)
    return;
  if (velocity != 0) {
    negate_step(c);
    return;
  }
  uint32_t facing = rd8(c->a[0] + object_slot_facing);
  if (facing & FACING_BIT)
    c->z = 0;
  else
    negate_step(c);
}
```

Four `CHARGE`s, four `m68k_rts`s and the `SYNC` are gone. The flags stay until liveness and typed signatures
land. Liveness is *not* independent of this contract: dead outputs reach RAM through interrupt entry, which
pushes SR (`m68k_rt.c:224-228`), and through a handler's `movem`. Q4 says how that is handled.

#### What it means for the project's goal

The translation decides the path and the time of every call, and runs in full on fallback calls. The
hand-written C supplies the effects on quiet calls. Deleting the translation needs the retirement, which needs
every function converted, which this leaf contract cannot do. See the owner's page.

### 3.e2 Timing woven at every original instruction (the null option)

One marker per original instruction, in the original order. The generator turns each into the real `INSN`. Every
boundary syncs and the deferral set is empty, so the form is exact and needs no run-time scaffolding.
Illustrative:

```c
void hand_015FC8(struct cpu *c)
{
  AT(0); c->d[0] = STEP;
  AT(1); uint32_t velocity = rd16(c->a[0] + object_slot_velocity_x);
         m68k_flags_logic16(c, velocity);
  if (AT_IF(2, velocity == 0)) goto facing;
  if (AT_IF(3, velocity & 0x8000u)) goto done_late;
  AT(4); negate_step(c);
  AT(5); RETURN();
facing:
  AT(6); uint32_t facing = rd8(c->a[0] + object_slot_facing);
         c->z = (facing & FACING_BIT) == 0;
  if (AT_IF(7, !c->z)) goto done_late;
  AT(8); negate_step(c);
done_late:
  AT(9); RETURN();
}
```

That is the translation with names:
- the original's order, its two `rts` and its `goto`s;
- RAM and registers exact at every marker;
- no restructuring.

Its hand files are not timeless, so they are not usable in end state (B). **Rejected on readability.** It is
listed so the owner can see the scaffold-free exact form.

### 3.e3 Other ideas, rejected

- **Counters fitted to the hand code** (review 0008 F5). The path is known only after the body has run, while
  the quiet decision must come before it. The refresh needs instruction offsets, not totals. A counter vector
  the generated states never produced has no safe recovery in the shipped game. Possibly a later optimisation.
- **Rollback.** Run the hand body with an undo log and roll back on an event. It still needs the path, and it
  runs the body twice on fallback.
- **Process harmless events early.** It needs the precise predicate anyway, and it moves the frame-end snapshot.

### 3.f Inexact time

This is end state (B) on the owner's page.

## 3.3 Hardware functions

Hardware functions are not covered (3.c). Stage 3 needs a sync point per access with state exact there, and a
segment-wise quiet check between accesses. 33 eligible leaves have a static hardware access, plus every non-leaf
that writes the VDP.

## 3.4 The quiet predicate: conservative now, precise next

| predicate | breaking events | spacing (mclk) | median leaf W 882 | p90 W 1,988 |
|---|---|---|---|---|
| conservative (phase 2): any scheduler event | 262 line starts per frame, V-interrupt point, frame end | 3,420 | 26% fallback | 58% |
| precise: an event that raises the level above the mask, the frame end, or a line start with a 68000 DMA pending | about 2.75 per frame in level1 frames 0-413 | about 325,000 | 0.3% | 0.6% |
| precise, during an H-interrupt effect every 8 lines | about 28 per frame | about 32,000 | 2.8% | 6.2% |

The model assumes a uniform phase. The conservative row is robust, because line starts are periodic. The precise
rows are pessimistic for ordinary code, because the V-interrupt lands in the main loop's wait. They are optimistic
for decoder-job code such as 004A6C, which is built to be preempted.

Per candidate, the conservative fallback percentage first and the precise one second:

| function | W (mclk) | fallback % |
|---|---|---|
| 05844A | 210 | 6 / 0.06 |
| 0C9D4E | 238 | 7 / 0.07 |
| 006A7E | 378 | 11 / 0.12 |
| 02B758 | 392 | 11 / 0.12 |
| 00661E | 406 | 12 / 0.12 |
| 004D10 | 420 | 12 / 0.13 |
| 0C9D78 | 462 | 14 / 0.14 |
| 015FC8 | 476 (longest path) | 14 / 0.15 |
| 004A6C | 476 | 14 / 0.15 |
| 01045A | 560 | 16 / 0.17 |
| 006474 | 770 | 23 / 0.24 |
| 008F32 | 882 | 26 / 0.27 |
| 041F34 | 980 | 29 / 0.30 |
| 0053FC | 1,008 | 29 / 0.31 |
| 0C8A98 | loop | - |
| 004E5E | above 3,000 | about 100 / 1 |

**The precise predicate is a prerequisite, not an optimisation.** Every longer region (non-leaves, whole trees)
depends on it. Its claim is that a line event that raises no acceptable interrupt, with no 68000 DMA pending, is
invisible to RAM-only code. That is plausible from `sched.c:90-130`:
- line times are absolute;
- `line_start` and `vint_point` read neither the 68000 clock nor work RAM;
- the pad latch reads the movie.

It needs:
- H-counter prediction over the window;
- assertion A2 extended to "no processed event at or before the last start raised `irq` above `imask`, ended the
  frame or ran a 68000 DMA";
- a side-by-side build.

Phase 2's fallback-by-kind counts (S5) measure its gain for free.

## 3.5 Non-leaf forms (design to follow; S6)

- **Whole-call-tree quiet call.**
  - The shadow calls its callees' shadows, and the hand body calls timeless callee bodies.
  - The adapter sets the time for the whole tree.
  - No resume entries are needed, since nothing can interrupt a quiet region.
  - Review 0013 counts up to 1,936 functions whose static call tree qualifies, 1,241 of them non-leaves
    (28.8% of per-function bytes). That is an upper bound: indirect sites were not checked.
  - Windows are long, so it needs the precise predicate.
- **Per-block quiet test with resume.**
  - A generated test at each original basic block.
  - When an event falls inside the block, it resumes the translation at the block's start
    (`orig_X_at_<block>`).
  - It is exact, but the hand file must follow the original's control-flow graph, with exact state at block
    starts. Its readability is close to 3.e2.
  - Calls are block ends, so it fits non-leaves whose trees are too long to be quiet.

Both are to be evaluated in the non-leaf design note. That note must exist before the cheaper tier goes past
leaves.

## 4. The recommended contract

### 4.1 Rules for the worker (the hand-written file)

One file `src/game/hand/fn_X/fn_X.c` with one non-static `void hand_X(struct cpu *c)` (stage 1), or later the
stage-2 signature.

- **Q0. Timeless (a contract rule).** The file is usable unchanged behind the quiet adapter, behind a plain
  adapter with no shadow, and in the end state. Nothing in it may depend on the build: no build macros, no
  `#if`. The check builds compile it against both adapters.
- **Q1.** None of these: `SYNC`, `CHARGE`, `INSN`, `m68k_charge`, `m68k_sync_point`, `m68k_rts`, `m68k_call*`,
  `m68k_jump_to`, `musttail`. The function simply returns.
- **Q2.** No access to these fields: `cycles`, `pending`, `cycle_end`, `refresh_deadline`, `insn_pc`, `pc`, `irq`,
  `imask`, `s`, `jump_*`. No write to `c->a[7]`.

  For "no write to `c->a[7]`" to be lintable, all of these are banned too: `&c->`, any pointer into
  `struct cpu`, and `c->a[` with a non-constant index (S8). A push and pop pair of the original becomes stores
  below `c->a[7]` and loads back.
- **Q3.** Memory only through `rd*`/`wr*` with `names.h` addresses. No `io_*`.
- **Q4. Outputs and order.**
  - **Exact mode (phase 2):** registers, flags and RAM at the return equal the original's. This includes the
    stores below the entry A7.
  - **Live mode (after liveness lands): MF4 option (a), the default.** The hand body writes the live outputs.
    The adapter copies every dead register byte group and every dead flag from the shadow's result. Stores below
    the entry A7 that the hand body does not make (push and pop residue) are copied from the overlay.
    - Cost: the shadow must compute the dead outputs, so less is compiled away and the binary is bigger.
    - Gain: P3's six-column identity keeps holding, and the hand file may drop flag code.
    - The alternative, option (b), masks a dead-stack window (`FFFC20`-`FFFDFF`, as `liveness.md` does) in the
      standard. That is a change to the standard and is the owner's decision; the default does not use it.
  - **Order (MF5):** loads and stores stay in the original order until the aliased-operand state generator is in
    main's leaf verifier. That generator is review 0006 MF1. It is built in the leaf-verifier worktree, and
    review 0012 confirmed it kills the known mutant on 8 of 8 seeds plus two new ones, but it is not integrated.
    The day it lands, the rule changes to "any order, right under aliasing". The counting build compares the
    store sequence in order until then, and the final value per address after.
- **Q5.** R1-R10 as today. "No cycle numbers" (R13) is not mechanically decidable, so it is a readability-review
  item, not a lint (S8).
- **The worker's check** is `./dev verify-leaf FN=X`, which runs G1 and G2 and must end in `PASS:`.
  - A G2 failure on equality means the worker fixes the body.
  - Any other G2 failure (the decision, the hand path not running, a time field, side effects) is a generator or
    harness fault. The worker reports it and does not retry.
  - Workers cannot run G3. The integrator runs it per batch (S8).

### 4.2 Eligibility test (`verify-leaf-eligible CONTRACT=quiet`)

A function is eligible when all of these hold:

- **E1.** No call; every exit is `rts`.
- **E2.** No SR write, STOP, RESET, TRAP, TRAPV or ILLEGAL. CHK and divide-by-zero paths fall back at run time.
- **E3.** Not `hw=yes` in `liveness.txt`. `hw=unknown` is allowed, because the guard handles it.
- **E4.** Not RAM code, not an interrupt handler, not a shared tail.
- **E5.** A7 regular: not in the liveness tool's stack-irregular class.
- **E6.** The translator can emit `quiet_X`.
- **E7 (phase 2's ship rule).** The model quiet fraction `1 - W/3,420` is at least 0.25. A function below it
  (004E5E) waits for the precise predicate, because its hand body would almost never run.

### 4.3 Acceptance gate per function

**G1, equality.** Today's leaf verifier: the hand body against `orig_X`, 200,000 states, hidden seed, O2 and
sanitizer builds, exact mode. It also uses aliased-operand states once they land.

**G2, timing composition** (in the leaf-verifier owner's files).
- **Reference (MF3).** `orig_X` compiled with the production `m68k.h` `INSN` and linked with the production
  `m68k_sync` and `m68k_refresh`. A scripted stub scheduler supplies `hw_sync` and `hw_next_event_time`:
  - it holds one event at the state's `quiet_until`;
  - it sets `cycle_end` with the shared `next_event_time` rule;
  - it records the boundary at which `hw_sync` first processes the event.

  There is no hand-written model of the timing rules anywhere in the harness.
- **States.** Half the states place `quiet_until` inside the call's window and half beyond it. The deadline is
  within 4,096 of the start, as TF already does.
- **Candidate.** The generated adapter with the hand body, against the same stub.
- **PASS requires:**
  - (a) every state whose reference processed an inner event took the fallback;
  - (b) every hand-path state is equal in registers, flags, RAM, `cycles`, `pending`, `refresh_deadline`,
    `insn_pc` and `pc`, and `cycle_end <= min(next event, deadline)`;
  - (c) at least 25% of states on each path;
  - (d) **forced-hand mode** (`quiet_until` infinite) took the hand path on every state whose shadow path has no
    trap, no hardware access and no overlay overflow, and passed (b) there (MF1);
  - (e) nothing inside `quiet_X` reached a store or an I/O stub.
- **Mutants that must be rejected:** a dropped step; a dropped skip; `>` for `>=` in the quiet test (S2); the
  window off by one instruction; the hardware guard removed; the overlay removed; and S1's four overlay cases:
  - a byte store then a word load;
  - a store through `E0xxxx` and a load through `FFxxxx`;
  - a ROM store then a ROM load;
  - a word at `FFFF`.

**G3, whole game, per batch** (the integrator; bisect per function on failure).
- **The check build** `ristar-quietcheck` (MF2) keeps the shadow's full result, with no dead-code removal, and
  compares it with the hand body on **every quiet call of every movie**, both configurations:
  - registers and flags (in exact mode all of them; in live mode the live ones, the dead ones being copied);
  - every store address and value: in order until Q4's ordering rule changes, final value per address after;
  - the hand body's own `rd*`/`wr*` addresses against RAM and ROM. The hand objects are compiled with
    `-DM68K_BUS_EXTERN` and linked with logging bus functions.

  It records calls, quiet calls, fallbacks by kind (S5: line start with no irq change, line start that raises
  an acceptable level, V-interrupt point, frame end, hardware guard, trap, overlay overflow), path ids seen, and
  master clocks per call split quiet and fallback.
- **Equality with the pure build:**
  - the hand build equals the pure build in all six columns on every frame of every default movie, both
    configurations;
  - the WAV output is byte-identical on `check-game-sound`'s movies;
  - `trace-compare TRACE_CYCLES=1` with silent inner boundaries on both sides is identical on idle 3000 and
    level1 3600.
- **The other checks:**
  - `check-ref-pictures` floors unchanged;
  - `check-timing-lead` zero on all polls, `first_difference` unchanged;
  - `check-deferral-empty` PASS;
  - A1 and A2 never fire.

### 4.4 Generated files and who generates them

| file | generator | committed |
|---|---|---|
| `build/gen/gen_quiet.c`: `orig_X_after_entry`, `quiet_X`, adapter `fn_X` | `tools/translate.py` via `tools/m68k/program.py` and a new `tools/m68k/quiet.py`, from `contract=quiet` lines | no |
| `build/gen/gen_pure.c`: plain `fn_X` for the pure build (section 5.3) | same | no |
| `build/gen/gen_*.c`: `orig_X` (parked proposal only; this tree's exact `build/gen` has plain `fn_X`; `orig_X` is in `build/gen-decomp`) | as today | no |
| `deferred.txt` | as today | must stay empty |
| `accepted.txt` (digests of the hand file, `orig_X`, `quiet_X`, `names_used`, verifier lines) | `tools/hand_accept.py` | yes |
| `src/platform/m68k_quiet.h`, `hw_next_event_time`, A1, A2 | written once by hand | yes |

## 5. Phase 2: proof of concept

### 5.1 Base

Phase 2 starts from main after integration pass 0021n, which lands the timing fix, in a new worktree that the
coordinator names. Nothing in phase 2 carries TF patches.

### 5.2 Ownership of the verifier changes

**Preferred: made after the leaf-verifier worker's step 1 lands.**
- G2 sits in the same places that delivery changes: `emit_original`, the harness's time placement and the
  eligibility listing.
- Q4's ordering rule needs the alias generator from that same delivery.

A patch against an in-flight delivery would be rebased at least once and could collide there. Waiting costs
little: phase 2 step 1 (generator, runtime, builds) touches no verifier file and is the longest step.

If that worker is still active in those files when step 1 is done, the G2 change goes to it as a patch against
landed main, for it to integrate.

### 5.3 The no-hand build becomes a plain translation of the replaced functions

**What changes:**
1. The translator writes the adapters into `gen_quiet.c` and plain wrappers into `gen_pure.c`.
   - In the pure build, `fn_X` is the entry `INSN` followed by `orig_X_after_entry`, both with full trace
     records. With `-DM68K_QUIET_SILENT`, the inner boundaries are silent, for the hand-against-pure trace
     comparison.
   - `game_wrapper_code` (`program.py:401-409` (TF)) moves there.
2. `mk/game.mk` no-hand rules (`NOHAND_*`, TF `:64-90`):
   - link `gen_pure.o` instead of `gen_quiet.o`, with no hand objects;
   - drop `NOHAND_SHIM`, `NOHAND_TABLE`, `NOHAND_DEFER` and the defer runtime object (no deferral);
   - add the silent trace variant.
3. `tools/hand_accept.py shim` is retired. The two stage-1 stubs (0044AE, 0C8DC0) are converted to the quiet
   contract in step 1 (W = 0, always quiet), so nothing needs a shim.
4. `tests/verify/check_hand.py`:
   - compares against the new binaries;
   - trace comparison with silence instead of `DEFER` (`:81` reads `nohand/deferred.txt` today);
   - adds the `ristar-quietcheck` runs.
5. `mk/web.mk` compiles `gen_quiet.c`, and is checked for the dependency includes of review 0011 MF2.

**Which checks read that build:**
- `check-hand` (`tests/verify/check_hand.py:42-44,104-119,243-257`: six columns per movie, trace against trace);
- `check-game-objects` (`mk/game.mk:282-283`, which lists the no-hand binaries);
- `./dev nohand` (heavy list in `dev`);
- in the leaf-verifier worktree, not yet main: `hand-accept-batch`'s `ref_gate`, which relinks no-hand with
  `NOHAND_DEFER`, and `check-liveness`'s poison build, which links the no-hand objects. Both are reported to that
  worker; neither needs deferral any more.

The comparisons of the pure build against the rig (`check-movies`, `trace-compare` against the rig) use the pure
build *without* silence, and so stay as they are today.

### 5.4 Steps

Each step ends in its check.

1. **Generator, runtime, builds** (no verifier files).
   - `quiet.py`, `gen_quiet.c` and `gen_pure.c`, `m68k_quiet.h`, `hw_next_event_time`, A1, A2, check S4, the
     silence variant, the no-hand changes, `ristar-quietcheck`.
   - Convert 0044AE and 0C8DC0 to the contract.
   - Check: every movie's hashes unchanged before and after, in both configurations. Measure the compile time,
     memory and object size (M6).
2. **G2 in the verifier**, after leaf-verifier step 1 lands (5.2).
3. **006A7E `hud_flags_set`** (one path): G1, G2, G3.
4. **Multi-path functions:** 041F34, 015FC8, 02B758. No movie executes 015FC8 or 02B758, so G1 and G2 are their
   only evidence, and the report says so.
5. **Loops:** 0C8A98.
6. **The rest:** 0C9D78, 0C9D4E, 05844A, 008F32, 01045A, 00661E, 004D10. 004E5E is excluded by E7.
7. **The pilot rejections:**
   - 004A6C, 0053FC and 006474 (from the main checkout's `candidates/`). 006474's comment is reworded first
     (review 0009);
   - 00460A is rejected by E3 (`hw=yes:00461C`).

The ship set is 15: the 12 candidates of steps 3-6 (the 13 listed in 3.4 without 004E5E) plus the 3 pilot
functions of step 7.

### 5.5 Pass criteria (fixed now)

- **P1.** `PASS: check-deferral-empty deferred=0 file=build/gen-decomp/deferred.txt`.
- **P2.** `check-timing-lead`: `lead_min=0 lead_max=0 nonzero=0` over 710 polls, `first_difference` frame 159 as
  now.
- **P3.** Every default movie, both configurations: the hand build equals the pure build on every frame in all
  six columns, and every `check-ref-pictures` floor is unchanged.
- **P4.** WAV byte-identical to the pure build on `check-game-sound`'s movies.
- **P5.** `trace-compare TRACE_CYCLES=1`, hand against pure with silent inner boundaries, idle 3000 and level1
  3600: identical.
- **P6.** G1 and G2 PASS per function at 200,000 states with a hidden seed. Every listed mutant is rejected.
  G2 (d) holds.
- **P7.** Lint Q0-Q3 clean on every hand file.
- **P8 (MF1), the minimum quiet fraction.** This is the substance criterion.
  - **P8a.** Every function the movies execute has at least 1 quiet call, or phase 2 FAILS.
  - **P8b.** Every function with 100 or more movie calls has a measured quiet fraction of at least **0.5 × its
    model quiet fraction** `1 - W/3,420`. E7 makes that model at least 0.25, and for the candidates it is
    0.71-0.94, so their floor is 0.35-0.47. For a loop function (0C8A98) W is per call, so its model fraction is
    the mean of `1 - W/3,420` over its movie calls, with W taken from the shadow's last start.

    A function below its floor is withdrawn and reported. Phase 2 FAILS if more than 3 of the 15 are withdrawn.
  - **P8c.** Over all calls of all replaced functions on all movies, the quiet fraction is at least **0.5**,
    weighted by calls, and also by executed master clocks inside those functions.
  - **Why 0.5:**
    - half the model leaves room for calls that cluster at a frame phase, for example just after the
      V-interrupt;
    - below one half, the translation runs more of a converted function than the readable code does. A
      contract that converts a function without making its readable code the code that usually runs has not
      done its job.
- **P9.** A1, A2 and the MF2 per-call compare never fire on any movie.

### 5.6 Measurements only phase 2 can make, and what would refute the design

| # | measurement | refutes the design (or its claims) if |
|---|---|---|
| M1 | MF2 per-call compare on every movie | any mismatch that G1 and G2 passed: the per-function gates are too weak for bulk work |
| M2 | quiet fraction per function, fallback by kind (S5) | P8b or P8c fails; or 041F34's fallback is far above the model's 29% (calls correlated with the scanline phase), meaning the leaf contract reaches less than claimed |
| M3 | **share of executed 68000 time that runs hand-written code**: (i) within the replaced functions, and (ii) of the whole run. Also the *ceiling*: the executed time of every eligible leaf in the pure trace build × its model quiet fraction | (i) below 0.5: P8c fails. (ii) A ceiling below 5% of executed 68000 time: the leaf contract can never carry the decompilation in executed terms. It is then a gate, not a route, and the non-leaf design becomes the precondition for any further bulk work |
| M4 | P3 and P5 | any difference: the exactness argument is wrong somewhere; A1 and S4 are the first suspects |
| M5 | A1, A2 | any firing |
| M6 | compile time, peak memory, object size, the per-call cost ratio, and the web build's frame time | extrapolated to 650 functions, the build does not fit `-j4` within the 5 GB cap, or the web build drops below 60 frames per second |
| M7 | maximum overlay bytes per path, over the eligible leaves (static count), and overflows seen | a capacity that forces more than 10% of eligible leaves to fall back always |
| M8 | fallback kinds: the share of fallbacks caused by "line start with no irq change" | under one half: the precise predicate will not pay off as modelled, and the non-leaf design must not assume it |

### 5.7 Files phase 2 would touch

Ownership is to be granted by the coordinator.

- **Translator:**
  - `tools/m68k/program.py`;
  - new `tools/m68k/quiet.py`;
  - `tools/translate.py` (the `contract=` field, `gen_quiet.c`, `gen_pure.c`);
  - `tools/m68k/deferral.py` (no longer applied to quiet functions);
  - check S4 in `check-translate`'s tool.
- **Platform:** new `src/platform/m68k_quiet.h`; `src/platform/sched.c` and `hw.h` (`hw_next_event_time`,
  `next_event_time` from it, A2); `src/platform/m68k_rt.c` (`INSN_SILENT`; `M68K_DEFER` kept only for old tests).
- **Builds:** `mk/game.mk` (the no-hand rules, `ristar-quietcheck`, the silent trace variant, wiring for the trace
  build and the rig, currently `:64-90`); `mk/web.mk`; `mk/hand.mk`; the home of `verify-leaf-eligible
  CONTRACT=quiet` (`tools/verify_leaf.py` or `tools/worklist.py` and `mk/worklist.mk`).
- **Verifier and acceptance:**
  - `tools/verify_leaf.py`, `tests/verify_leaf/harness.c` and new mutants. These are the leaf-verifier worker's
    files (5.2);
  - `tools/hand_accept.py` (lint Q0-Q3, `contract=quiet`, digests, the shim retired);
  - `tests/verify/check_hand.py`.
- **Game:** `src/game/replacements.txt`, `src/game/hand/fn_*/`, `src/game/hand/readability_debt.txt`.
- **Docs and briefs:**
  - `docs/briefs/decompile-one-function.md`. It teaches `SYNC` and `CHARGE` today; it is rewritten for Q0-Q5,
    the G2 failure classes, and "G3 is the integrator's";
  - `docs/DESIGN.md` sections 5 and 11 (the integrator's);
  - the STATUS worker-tier section (the integrator's).

## 6. Readability against exactness (the choices)

| choice | the hand file | the binary | consequence |
|---|---|---|---|
| quiet call (recommended) | logic only, timeless | hand body + translated fallback + shadow per function | exact; fallback per 3.4 |
| woven (3.e2) | one marker per original instruction | hand body only | exact; reads like the translation; not timeless |
| inexact (end state B) | logic only, timeless | hand body only | leaves the reference within seconds (owner's page) |

## 7. Open questions and what needs a build

1. The real quiet fractions and the executed-time shares (M2, M3).
2. The overlay capacity (M7).
3. Compile size and time of `gen_quiet.c`, and the web build (M6).
4. The precise predicate's claim (3.4), for phase 3.
5. The non-leaf form (3.5): a design note before the cheaper tier goes past leaves.
6. Rule 5. Review 0013 confirmed that `quiet_X` is acceptable: generated ahead of time, it decodes no bytes. A
   generic run-time stepper that reads opcode words would not be acceptable. Restated here as a constraint on
   `quiet.py`: it must never emit code that reads `cycles_by_opcode.bin` or ROM opcode words at run time.
7. The decoder-job resume (`006C74`/`006C8E`) into an address inside a replaced function. It can only happen
   after a fallback interrupt. That address is a separate function's entry. Tested by 004A6C in step 7.

## 8. Review 0013 findings and where they are handled

| finding | done | where |
|---|---|---|
| MF1 | yes | G2 (d); P8a-c with min quiet fraction 0.5; M3 |
| MF2 | yes | G3 `ristar-quietcheck` per-call compare; P9; M1 |
| MF3 | yes | G2 reference = production `INSN`/`m68k_sync`/`m68k_refresh` with a stub scheduler; quiet step uses the production `m68k_refresh` |
| MF4 | yes | Q4: option (a) default with its cost; (b) the owner's choice |
| MF5 | yes | Q4 order rule tied to the alias generator landing |
| MF6 | yes | owner's page; section 0 scope; 3.4 and 3.5 as the designs to follow |
| S1 | yes | overlay specification and abort mechanism (3.e1); G2 mutants |
| S2 | yes | "at or before" (0, 3.e1); `>` mutant |
| S3 | yes | A1 |
| S4 | yes | `next_event_time` from `hw_next_event_time`; check S4 |
| S5 | yes | fallback kinds in `ristar-quietcheck`; M8 |
| S6 | yes | 3.5 |
| S7 | yes | silent `INSN` variant, not an address table |
| S8 | yes | 4.1 lint scope, failure classes, G3 is the integrator's; the brief in 5.7 |
| S9 | yes | run-time cost (3.e1); M6 |
| S10 | yes | plan in per-CPU scratch; `-O0`/`-O2` check in step 1 |
