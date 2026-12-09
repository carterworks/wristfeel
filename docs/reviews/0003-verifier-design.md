# Review 0003: per-function verifier design

Reviewer: Claude Opus 5.5.  Document under review: `docs/notes/verifier_design.md` (uncommitted, 1268 lines).
Scope: AGENTS.md, docs/STATUS.md, docs/DESIGN.md sections 3, 5, 6, reviews 0001 (F10) and 0002 (section F), the
generated C in `build/gen` (`fn_004E44` in gen_000.c, call sites, indirect JSR/JMP forms), `src/platform/m68k.h`,
`src/platform/m68k_rt.c`, `src/platform/sched.c`, `src/platform/vdp_io.c` (DMA), `oracle/rig/main.c` (main loop),
`src/game/ram_trampoline.c`, `tools/m68k/program.py` (replacement wrappers), `tools/worklist.py`,
`docs/briefs/decompile-function.md`.  I did not read the reference emulator's source.  Nothing was built or run;
every statement about behaviour comes from reading code.

## Verdict

The design is careful about plumbing (wrapper capture point, `pending` at entry, compare `cycles + pending`, end of
call at the C return, link-time exclusion of platform calls) and most of that should survive.  Its central rule
does not.  "Keep the original `INSN(pc, cost)` sequence" is not enough to keep the whole game trace-identical,
because the trace hashes d0-a7 and SR at every `INSN` (`m68k_trace`, m68k_rt.c), and the verifier compares only
`(pc, cost, cycles, pending)` per `INSN`.  Made sound, the rule forces the replacement to reproduce every
intermediate register and flag value, which is the translation retyped.  The design also gives up on the obvious
relaxation (lumped charges) for the wrong reason: it says the trace would diverge; the real reason is that the
DRAM-refresh event every 128 CPU cycles re-bases its deadline on the time it is processed (sched.c `hw_sync`,
`refresh_deadline = c->cycles + REFRESH_PERIOD`), so moving any sync point shifts all later timing of the game.

The fix is to make sync granularity a declared, verified property of each replacement and to teach the rig and the
reference replay to honour it: a replacement declares the 68000 addresses at which it synchronises; between them
it charges cycles in lumps; the rig and the verifier's reference run skip `hw_sync` and interrupt acceptance at the
other addresses of that function.  The game then stays bit-identical to the rig, frames and a trace filtered to
sync points, while the hand-written C is free of per-instruction bookkeeping between sync points.  Details in the
answer to question 1 and in `Contract for replacement functions`.

Second structural change: replay against the live platform by `fork()` at the function entry instead of a
transcript of hardware events.  It removes the capture format, the stale-capture class of failures, the
`hw_sync`-effects transcript that the design itself calls its most delicate part, and the DMA blind spot, and it
works with moved sync points.

## Findings

| id | severity | passage | finding | change |
|---|---|---|---|---|
| V1 | unsound | §1, §5.2, §7.1, §7.3 | The verifier logs `(pc, cost, cycles, pending)` per `INSN`; the whole-game trace hashes `pc`, d0-d7, a0-a7, SR and `cycles` per `INSN` (`m68k_trace`).  A replacement that keeps the `INSN` sequence but stores a register one instruction late, or sets flags once at the end, passes `verify-fn` and fails `trace-compare`.  §7.3's "same INSN sequence ⇒ same registers and flags at every traced instruction" is false. | Compare the full CPU state (all registers, CCR, imask) and a RAM hash at every logged sync point, both sides.  With the contract below that is every non-deferred instruction. |
| V2 | readability | §7.2 rule 3, §7.3, §14.1 | Once V1 is fixed, INSN-exact means every intermediate register and flag value must be materialised at every instruction, in the original order.  The only freedom left is C spelling.  This is the translation with nicer expressions, not decompilation, and it fails the owner's goal. | Adopt the sync-point contract (question 1). |
| V3 | unsound | §7.3, §10.2, §14.1 | The design treats `CHARGE(total)` as costing only trace exactness.  It costs global timing: `hw_sync` processes `EV_REFRESH` every 896 clocks and sets `refresh_deadline = c->cycles + REFRESH_PERIOD` from the processing time, not the due time, and adds `REFRESH_COST` to `c->cycles`.  A sync that moves by one instruction shifts every later refresh, so all later times differ from the rig, interrupts or not, masked or not.  Options (b), (c) and the §10.2 E/X fallback cannot keep rig identity without a matching change in the rig. | Declare sync points per replacement; the rig and the verifier's reference skip `hw_sync` and interrupt acceptance at the other addresses of replaced functions ("deferral"). |
| V4 | unsound | §4.3 third weak point, §7.2 rule 10, §14.8 | RAM is compared only at the end of the call and only hardware accesses are ordered.  The platform reads RAM inside `hw_sync`: a 68000-to-VDP DMA continues at each line start (`line_start` → `vdp_dma_update` → `dma_run_68k_bus` → `dma_68k_words` → `rd16`), and interrupt handlers read RAM at whatever boundary they are taken.  A replacement that writes a buffer at a different instruction than the original passes the per-function check and changes VRAM or handler behaviour.  It is not limited to "reordering around a DMA": any line start inside the call is enough, and line starts come every 3420 clocks. | Contract: RAM content must equal the original's at every sync point and call; the verifier hashes RAM at each.  Replay with the live platform (V7) so DMA actually runs. |
| V5 | unsound | §8.1, §8.3 | Instruction coverage does not require both directions of a branch (`beq skip; addq; skip:` is fully covered by the not-taken path alone) and gives no protection against code that is right only for the recorded values (wrong operand width, missing sign extension or carry, constants folded from observed data).  This is the most likely weak-worker failure. | Edge coverage (every conditional branch both ways, every DBcc both continue and expire, every jump-table target seen), plus perturbed entry states and time shifts (question 2). |
| V6 | will not scale | §8.2, §8.3, §14.3 | With two movies and no perturbation, any function with an error path or a rarely taken branch can never pass, and the stated remedy ("add a movie") is expensive per branch.  Perturbed entry states reach most of those branches cheaply, and the translated body is the specification for any input, reachable or not. | Count edge coverage over real and perturbed calls.  A function whose edges stay unreached waits; no human exception. |
| V7 | will not scale | §3.3, §4, §5.3, §6.8, App. B, §14.6-7 | The transcript needs a file format, a sampler, size limits, a recorder hook in `m68k_sync`, an exact list of `hw_sync`'s CPU-visible effects (refresh, frame rebase, DMA stall, `cycle_end`, `irq`), and a positional match that breaks as soon as sync points move (V3).  The design lists the `hw_sync` fields as its most delicate part.  Non-returning functions are excluded. | Replay by `fork()` at the selected entry: two children, orig and candidate, each with the live platform, each runs the call and then continues to the end of the next frame; compare logs and snapshots.  No capture files, nothing to keep in sync with the platform. |
| V8 | hygiene | §2.1 | "If the verifier used `build/gen`, `fn_X` would be a wrapper to the replacement and the reference would be the candidate."  Wrong: `Program.name_of` and `function_code` (tools/m68k/program.py) already emit the translated body as `orig_XXXXXX` next to the `fn_X` wrapper for every replaced function.  The record-all tree is still useful as a hook on any function without retranslating, but a second, separately built translation can drift from the one the game ships. | Emit the record-all tree in the same `translate.py` invocation as `build/gen`, and add a check that each `orig_X` body in it is textually identical to the body in `build/gen`. |
| V9 | unsound | §6.1 | "End of call = C return" includes everything a tail-called function does, and, through the resume rule, can include continuations of other functions that the 68000 reached by `pea`/`rts` or a dropped return address and that run inside this C frame.  The equality check then compares unrelated code, and coverage and the 5 M instruction budget count it. | Keep the C return as the first comparison point, but also continue both children to the next frame end and compare there (V7).  Coverage counts only the function's own instruction addresses (the design already filters). |
| V10 | unsound | §7.2 rules 5, 8; §6.2 | `m68k_call(c, TARGET, RET)` with an address costs a table lookup and silently accepts a target that is not an entry.  It does not cover the case where the original continues after the call with a tail call into the function that owns RET (DESIGN.md §5).  No helper for `SYNC`, `CHARGE`, flags or DBcc; the brief already tells workers to "use the flag helpers in m68k.h", which do not exist. | Helpers in question 3. |
| V11 | unsound | §7.2 (missing rule) | Nothing forbids moving a RAM read across an `INSN` or a call.  An interrupt handler taken at that boundary, or the callee, can change the value; the replacement then uses a stale value.  Recorded calls rarely show it. | Contract rule 7; time-shift perturbation (question 2). |
| V12 | will not scale | §13 T1 | T1 owns 12 files in `tools/`, `src/platform/`, `tests/`, `mk/` and `src/game/`, and its candidate (`rts` at 044AE) exercises none of loops, flags, hardware, calls or interrupts.  The rig, which must change for any relaxed contract, is in no task. | Revised task list below: world model first (rig and runtime deferral, proven on the untouched game), then the verifier on 004E44. |
| V13 | unsound | §10.1 "no random seed so a worker cannot tune to a seed" | Backwards.  A deterministic, worker-visible sample set is exactly what a worker tunes to; the failure report prints the expected values. | The worker runs with a printed seed; the integrator re-verifies with a fresh seed it does not publish, a second movie, and a different time-shift set. |
| V14 | hygiene | §13, App. C, §9 | Addresses are written with 7 hex digits (`00044AE`) while every tool and the generated names use 6.  DESIGN.md §5 and review 0002 §F rule 1 say RTS masks the PC to 24 bits; the generated RTS does not (`c->pc = (ret0);`, logical PC after G5).  §2.2's reason for `noinline` (inlining "would return past `m68k_record_leave`") is wrong: inlining preserves semantics; `noinline` is harmless. | Use 6 digits everywhere; fix DESIGN.md §5's RTS line in the doc task; drop the `noinline` rationale. |
| V15 | unsound | §7.2 (missing) | SR writes take a pending interrupt inside the instruction (`m68k_irq_in_insn`, rule R3 of review 0002), and RTE/RTR/TRAP have their own protocol.  The contract only says "copy the generated sequence". | Exclude functions containing SR writes, RTE, RTR, TRAP, STOP, a RAM-segment guard or shared instructions from the first hundred. |

## Question 1: readability versus verifiability

### What the INSN rule produces

Under (a), the replacement must emit `INSN(pc, cost)` for every instruction in order, with every data-dependent
extra at the same point.  Because the whole-game trace hashes all sixteen registers and SR at each `INSN`, and the
frame snapshot records the CPU registers at whatever instruction the frame ends on, every register and flag must
also hold the original's value at every instruction.  A C local may live only between two adjacent `INSN`s.
What is left is the translation with `goto` replaced by `for`, `uint32_t src0` renamed, and a comment on top.
That is not "decompiled readable C", and the effort a weak worker puts into it buys nothing that the
translator did not already produce.  The design's own §14.1 suspects this; reading `m68k_trace` settles it.

### Why the obvious relaxations break identity on this platform

(b) Lumped charges, exact at hardware accesses, calls and return.  Between two such points the replacement adds
the whole path cost at once, so `INSN`'s sync check (`cycles >= cycle_end` → `m68k_sync`) runs only at those
points.  Three things move:

1. Refresh.  `EV_REFRESH` falls due every 896 clocks.  Processed late, it sets the next deadline from the late
   time and adds 14 clocks to `c->cycles` late.  From that sync on, every later event and access of the game is
   at a different time from the rig.  The probability that a refresh falls inside a lump of L clocks is about
   L/896, per call.  A function called a few thousand times per movie will hit it in the first frames.
2. Interrupts.  If a line start or the V-interrupt point raises `irq` above `imask` inside the lump, the rig takes
   the interrupt at the first instruction boundary after the event; the game takes it at the next sync point.
   The pushed return address and SR differ, the handler's saved registers in RAM below SP differ (the RAM column
   hashes all 64 KiB), the handler sees the interrupted function's RAM at a different stage, and the handler's own
   hardware accesses happen later.  For H-interrupt raster work that changes the picture as soon as the delay
   crosses a line start.
3. Frame end and snapshots.  If the frame-end event falls in the lump, the snapshot records CPU registers at a
   different instruction.

So frames stay identical only for calls in which no event of any kind falls inside a lump.  The interrupt mask
does not help: even at `imask` 6 or 7 the refresh and line events still move.  A handler that reads nothing the
interrupted code writes would make (2) harmless for the game, but (1) is unconditional.

Can the verifier detect per recorded call that a sync fell inside a lump and demand exactness only there?  It can
detect it for the recorded calls, and that is the problem: the property needed is "no event falls inside a lump
in any call of any run", and with an event every 896 clocks almost every call longer than a few instructions has
one.  Demanding exactness "where a sync fell" is demanding it everywhere.

(c) Two tiers.  There is no timing-transparent tier on this platform: a leaf with no hardware access, no callee
and interrupts masked still moves the refresh phase.  "Never interrupted in any recording" is not a proof about
other runs.  Tier (c) collapses unless the rig cooperates; with the rig cooperating (below) it is not needed as a
separate rule, because a loop-free leaf automatically needs only its entry sync point.

(d) Drop cycle-exactness and re-baseline the rig after each replacement.  The re-baselined "rig" would be the game
compared with itself; the only independent ground truth disappears just when unreliable code starts arriving.
That is a possible end state for the project (a "native timing" mode once nearly everything is hand-written and
play-tested), but it is the owner's decision for later and must not be the contract for the first hundred.

### What I recommend: sync-point contract with a cooperating rig

The game diverges under (b) only because the game and the rig synchronise at different instruction boundaries.
Make them synchronise at the same ones.

- Each replacement declares its sync points: the 68000 addresses, inside its body, at which it calls
  `SYNC(pc)`.  The entry is always one.  `SYNC(pc)` is `INSN(pc, 0)`: flush `pending`, sync and accept interrupts
  if due, set `insn_pc`, run the trace hook.  Between sync points the replacement adds cost with `CHARGE(n)`,
  which only adds to `c->pending`.
- Every other instruction address of a replaced function is deferred.  The rig, at an instruction boundary whose
  PC is deferred, does not call `hw_sync`, does not pass a changed interrupt level to Musashi, and does not emit a
  trace record; it still adds the instruction's cycles.  The verifier's reference run of `orig_X` does the same:
  a verify build of `m68k_rt.c` makes `m68k_sync` return at once for a deferred PC, so the translated body keeps
  its `INSN`s but syncs only where the replacement does.  (The next `INSN` retries; nothing is lost.)
- Rules that make this exact: every instruction that can touch hardware is a sync point (the access must see the
  instruction's start time, and `c->cycles` is stale inside a lump); every instruction that writes SR is a sync
  point (Musashi's interrupt line must be current when it re-checks); every loop contains one (otherwise a wait
  loop on a RAM flag set by the V-interrupt never ends); and at every sync point, call, tail call and return the
  68000 registers, flags and all of work RAM equal the original's at that instruction boundary.
- The rig enforces the hardware rule on whole movies: a bus access to 0xA00000-0xDFFFFF from an instruction at a
  deferred PC aborts the rig run with the address.  The verifier enforces all rules per call.

Then: game with replacements ≡ translated game with the deferral set ≡ rig with the deferral set, bit for bit in
all six frame columns and in a trace that contains exactly the non-deferred instructions.  `trace-compare` keeps
working unchanged on the game side (`INSN` and `SYNC` both trace); the rig skips deferred PCs.

Deferral changes the rig's behaviour relative to a real 68000 in one way: an interrupt or event that falls due
inside a lump is accepted at the next sync point instead of the next instruction boundary.  That is a legal
68000 behaviour for an interrupt signal arriving slightly later, as long as the delay stays within the latency the
real CPU already has (its longest instructions, DIVS and long MOVEM, run about 140-160 cycles).  So the contract
caps the cost between consecutive sync points on any path at 1120 master clocks (160 CPU cycles), checked
statically from the analysis with the maximum data-dependent extra of each instruction.  The integrator also
keeps the rig-against-reference numbers (docs/STATUS.md §7) from getting worse after each wave, which catches a
deferral that a raster effect is sensitive to.

What the worker gains: no per-instruction bookkeeping; structured loops and conditions; C locals for temporaries;
flags computed only where they are observable (next sync point, call, return); named constants; one `CHARGE` per
path segment.  What remains: 68000 registers are the function's interface and must be exact at the sync points
inside loops and around hardware accesses.  For a hardware loop like 004E44 the gain is modest (question 6);
for RAM-only leaf functions, the bulk of game logic, only the entry sync point and the return are constrained and
the body can be ordinary C.

For the first hundred functions: adopt this contract, with the hand-out restricted as in V15 and the revised task
list.  It is the only option of the five that keeps the one whole-game ground truth the project has, and it
removes the per-instruction straitjacket that makes (a) pointless.  Revisit (d) only when the owner decides to
leave rig identity behind.

## Question 2: soundness of record/replay

Transcript (option b of the design) versus save/restore (option a).  The transcript is sound only for the code
path and the sync positions it was recorded on.  Under any contract that moves sync points it cannot be
replayed, and even under INSN-exact it misses the platform's own RAM reads at line starts (V4).  Save/restore
by listing statics is fragile, as the design says.  `fork()` gives save/restore without a list: the process image
is the state.  The verifier process is the headless game built from the record-all tree, the verify runtime
(deferral, logging hooks) and the candidate.  At a selected entry the parent forks a reference child and a
candidate child; each runs the call with the same deferral set, logs every non-deferred instruction (pc, all
registers, CCR, imask, `cycles`, RAM hash) and every hardware access (address, size, value, `cycles`), records the
state at the C return, continues to the end of the next frame, writes the snapshot hashes and `_exit`s (not
`exit`: atexit handlers close trace files).  The parent compares and continues as the reference.  Cost: one
movie run plus about 2 frames per child, a few milliseconds each; memory is copy-on-write.

The listed cases, under that scheme:
- DMA from RAM: runs for real in both children; covered by the RAM-at-sync-point rule and the frame-end compare.
- Callees: run translated from the record-all tree.  Accepted replacements are represented by their translated
  body plus their deferral entries, which is the same behaviour by construction, so the verification world is
  the current game.
- End of call: the C return (first comparison) and the next frame end (second).  Functions that do not return
  are compared at the frame end; still do not hand them out in the first hundred.
- Shared tails: refuse (`shared > 0`), as the design does; deferral is per address and needs exclusive ownership.
- RAM-segment code: refuse until a guard helper exists, as the design does.
- Interrupt inside a call: runs live in both children, at the declared sync points.

What can pass and still be wrong, most likely first for weak workers:
1. Code right only for the recorded values: 16-bit arithmetic done in 32 bits, missing sign extension, carry or
   X ignored, a constant folded from an observed RAM value, a table copied from failure output.  Coverage
   cannot see it.
2. A branch direction never observed.  Instruction coverage allows it (V5).
3. Flags wrong only at edge values (V and C on overflow, X after shifts), unseen when recorded data is benign.
4. A RAM read hoisted across a sync point or call (V11), wrong only when a handler or callee changes the value.
5. C undefined behaviour on an unobserved path: uninitialised local, shift by 32, signed overflow.  Passes at
   the verifier's optimisation level, breaks at another or in the wasm build.
6. A data-dependent hardware access (pointer in a register) from an instruction not declared a sync point.
7. A tail call turned into a normal call: same CPU state, deeper C stack.
8. Verification world differs from the shipped game (stale record-all tree, wrong deferral set).

100 % instruction coverage is not enough against 1-4.  Cheap defences, in order of value:
- Perturbation of the entry state (all children of one variant get the same perturbation, so the live platform
  stays consistent): data registers fully random; RAM bytes that the reference child read through the function's
  own instructions replaced with random values and boundary values (0, 1, 0x7F/0x80, 0x7FFF/0x8000, 0xFFFF,
  0xFFFFFFFF); address registers kept.  Variants where the reference traps or exceeds the budget are discarded,
  and the candidate must match on all others, at least 32 valid variants per function and at least one per
  covered edge.  Kills 1, 3 and most of 2, and is the "differential fuzzing of pure functions" for free.
- Edge coverage over real and perturbed calls, 100 % required.  Kills 2.
- Time shift: variants that add a random 0-6840 clocks to `c->cycles` before the call in both children, so line
  starts, refreshes and interrupts land at different sync points inside the call.  Kills 4 and exercises the
  interrupt path the recordings rarely hit.
- Build the candidate twice, `-O0` and `-O2`, with `-fsanitize=undefined -fsanitize-trap=undefined -Wall -Wextra
  -Werror`; both must match.  Kills most of 5 without a sanitizer runtime.
- Rig abort on hardware access at a deferred PC (whole movie), plus per-call check in the verifier.  Kills 6.
- Lint: every `musttail` site of the original has one in the candidate.  Kills 7.  The whole-game run with
  `RISTAR_STACK_LOG` is the backstop.
- Record-all tree generated with `build/gen` in one run and checked body-identical.  Kills 8.
- Mutation testing (flip comparisons, ±1 constants, drop a statement in the candidate and require the verifier to
  fail) is useful as a periodic audit of the verifier on accepted functions, every tenth one, not as a per-worker
  gate.

## Question 3: the helpers

Against the runtime as it is:
- `m68k_ret`: must be `c->pc = rd32(c->a[7]); c->a[7] += 4;` with no mask (logical PC, G5), then `return`.
  Correct in the design.  Name it `m68k_rts` to match the instruction.
- `EXTRA(n)`: matches the emitted `c->pending += (expr) * 7`, including the negative DBcc extra.  Subsumed by
  `CHARGE` (master clocks), so workers copy `INSN` literals and extras into one sum.
- `m68k_call(c, TARGET, RET)`: take a function pointer, not an address: `m68k_call(c, fn_004E5E, 0x0004A2)`.  The
  generated call is a direct C call, and an address argument costs a lookup and turns a typo into a run-time trap
  instead of a link error.  Body: `a7 -= 4; wr32(a7, ret); fn(c);` then, under `M68K_TRACE`, the same
  `m68k_stack_abandon` check the generated code has, then `while ((c->pc & 0xFFFFFF) != (ret & 0xFFFFFF)) if
  (!m68k_resume(c)) return 0; return 1;`.  `ret` carries the segment's high byte; the compare masks.  When the
  original's RET belongs to another function, the replacement continues with
  `__attribute__((musttail)) return fn_OWNER(c);` after a successful call; say so in the brief.
- `m68k_call_indirect(c, target, ret)`: the generated JSR evaluates the target before the push, then
  `c->pc = target & 0xFFFFFF; jump_from = <jsr pc>; jump_kind = 'c'; m68k_jump(c);` and the same loop.  The
  helper needs the JSR's own address for `jump_from`: `m68k_call_indirect(c, target, jsr_pc, ret)`.  The caller
  evaluates `target` before the call, so the order is kept.
- Indirect jump: `m68k_jump_to(c, target, jmp_pc)` setting `pc` (masked), `jump_from`, `jump_kind = 'j'`, used as
  `__attribute__((musttail)) return m68k_jump_to(...)`; it must itself end in a musttail `m68k_jump`.
- Missing: `SYNC(pc)` (= `INSN(pc, 0)`), `CHARGE(n)` (`c->pending += n`), flag helpers with tests against the
  emitters (`m68k_flags_logic(c, value, bits)` for MOVE/TST/AND/OR/EOR/MOVEQ, `m68k_flags_add`, `m68k_flags_sub`,
  `m68k_flags_cmp`, each setting exactly the flags the instruction sets and leaving X where it does), and the
  verify-build deferral hook in `m68k_sync`.
- `m68k_rtr`, `m68k_rte`, segment-guard helper: not needed for the first hundred (V15).
- Every helper is `static inline` in a new `src/platform/m68k_hand.h`, so production code is unchanged and the
  helpers compile into the replacement's object; each is tested by running it and the translator's emitted block
  for the same instruction on random states in a game-world unit test.

## Question 4: the implementation plan

Weak workers can own a task that has one file set, one world and a self-contained PASS check with known expected
output.  T1 is none of these (V12), and the plan omits the rig, which any contract other than (a) needs.  Its
first candidate proves the wiring and nothing else.

Cut from the first slice: the capture file format (Appendix B), the coverage-driven sampler (first-8, stale stop,
attempt cap), `--skip`, size limits, the E/X boundary mode, batch recording, `m68k_rtr`/`m68k_rte`, the
segment-guard helper, the shared-tail function-id hook.  The fork design needs none of the first five.

Must not cut: deferral in both the rig and the reference run, proven on the untouched game before any hand code;
full-state comparison at every sync point including a RAM hash; hardware access log with times; continuation to
the next frame end; edge coverage and perturbation; the double build with UB traps; the whole-game trace and
frame comparison with deferral after every acceptance.

## Question 5: contradictions with the code

- §7.3 and §1 against `m68k_trace`: the trace hashes registers and SR at every `INSN` (V1).
- §2.1 against `tools/m68k/program.py`: `build/gen` already keeps `orig_X` for replaced functions (V8).
- §4.3 and §14.8 against `sched.c`/`vdp_io.c`: 68000-to-VDP DMA reads RAM at line starts inside `hw_sync`, not only
  around CPU accesses (V4).
- §7.3 and §14.1 against `sched.c`: refresh re-bases on processing time; lumped charging moves all later timing,
  not only the trace (V3).
- §6.1 against the resume rule: the C return can include other functions' continuations (V9).
- `docs/briefs/decompile-function.md` asks for "the flag helpers in `m68k.h`"; `m68k.h` has only CCR/SR
  get/set (V10).
- DESIGN.md §5 and review 0002 §F rule 1 describe a masked RTS PC; the generated RTS stores the logical PC
  unmasked, as the design under review correctly says (V14).
- §5.3 says the replay links no `sched.c`; with the fork scheme the verifier links the full headless platform.
  Rule "a candidate that calls a platform function fails at link time" then needs a source lint or a symbol check
  on the candidate object (`nm -u` must list only `rd*`, `wr*`, `m68k_*`, `fn_*`, libc `mem*`); do that instead.

## Question 6: what hand-written code should look like (004E44)

The translated function (`build/gen/gen_000.c`, `fn_004E44`): `lea $FFEA44.w,a1` (56), `movea.l #$C00004,a6`
(84), `moveq #18,d7` (28), then `move.w (a1)+,(a6)` (84) and `dbf d7` (84, -14 when it loops, +14 when it
expires) nineteen times, then `rts` (112).  It writes the 19 VDP register words kept in RAM at FFEA44 to the VDP
control port.

Sync points: the entry 004E44 and 004E50 (hardware write; loop head).  Deferred: 004E48, 004E4E, 004E52, 004E56.
Lumps: entry to first 004E50 168 clocks; 004E50 to 004E50 154; last 004E50 to return target 294.  All below 1120.

`src/game/replacements.txt` line:

```
004E44 vdp_write_register_shadow sync=004E50
```

`src/game/vdp_write_register_shadow.c`:

```c
#include "m68k.h"
#include "m68k_hand.h"
#include "bus.h"

#define VDP_CONTROL_PORT 0x00C00004u
#define RAM_VDP_REGISTER_SHADOW 0xFFFFEA44u
#define VDP_REGISTER_COUNT 19

void vdp_write_register_shadow(struct cpu *c)
{
  SYNC(0x004E44);
  c->a[6] = VDP_CONTROL_PORT;
  m68k_flags_logic(c, VDP_REGISTER_COUNT - 1, 32);
  CHARGE(56 + 84 + 28);

  for (int sent = 0; sent < VDP_REGISTER_COUNT; sent++) {
    c->a[1] = RAM_VDP_REGISTER_SHADOW + 2 * sent;
    c->d[7] = VDP_REGISTER_COUNT - 1 - sent;
    SYNC(0x004E50);
    uint16_t register_word = rd16(RAM_VDP_REGISTER_SHADOW + 2 * sent);
    wr16(VDP_CONTROL_PORT, register_word);
    m68k_flags_logic(c, register_word, 16);
    int more = sent + 1 < VDP_REGISTER_COUNT;
    CHARGE(84 + (more ? 84 - 14 : 84 + 14));
  }

  c->a[1] = RAM_VDP_REGISTER_SHADOW + 2 * VDP_REGISTER_COUNT;
  c->d[7] = 0x0000FFFF;
  CHARGE(112);
  m68k_rts(c);
}
```

Why each line is there, for the brief (not as code comments):
- The two assignments before `SYNC(0x004E50)` are the 68000's view at the loop head: an interrupt or a frame
  snapshot can be taken there, and the verifier and the trace compare all registers at that point.
- Flags at the loop head come from the `moveq` on the first pass and from the previous `move.w` afterwards;
  `dbf` does not change flags.  That is why `m68k_flags_logic` is called before the loop and after each write.
- The write happens after the `SYNC` of its own instruction, so the VDP sees the instruction's start time.
- `CHARGE` sums the `INSN` literals of the instructions between two sync points, with the DBcc extra.
- After the loop, `a1`, `d7` (upper word zero from `moveq`, low word 0xFFFF from the expired `dbf`) and the flags
  of the last write are the outputs the verifier compares at return.

## Contract for replacement functions

1. Write one function `void <name>(struct cpu *c)` in `src/game/<name>.c`, named for what it does (never `fn_` or
   `orig_`), and add one line `<ADDR> <name> sync=<A>,<B>,...` to `src/game/replacements.txt` listing every
   `SYNC` address except the entry (`sync=` empty when there is none).
2. The first statement is `SYNC(0x<ADDR>);`, and the only ways to touch time are `SYNC(pc)` and `CHARGE(n)`:
   never write `c->cycles`, `c->pending` or `c->cycle_end`.
3. `SYNC(0x<pc>)` goes immediately before the code of every instruction that can access an address from
   0xA00000 to 0xDFFFFF, every instruction that writes SR, and at least one instruction inside every loop.
4. On every path, the cost charged from one sync point to the next sync point, call, tail call or return equals
   the sum of the original `INSN` costs and generated extras on that path, written as `CHARGE(<sum of the INSN
   literals and extras in master clocks>)`, and it is at most 1120.
5. At every `SYNC`, call, tail call, jump and return, d0-d7, a0-a7, the flags X N Z V C and all of work RAM hold
   exactly the values the translated code has at that instruction boundary.
6. Between those points, use C locals and structured control flow freely, and compute flags only when the next
   such point needs them.
7. Every RAM read and write stays between the same two sync points or calls as in the original, and every
   hardware access keeps its address, size, value and order and happens after the `SYNC` of its own instruction.
8. A call is `CHARGE(<call cost>); if (!m68k_call(c, fn_<TARGET>, <RET>)) return;` with RET exactly the address
   the original pushes; an indirect call uses `m68k_call_indirect(c, target, <JSR pc>, <RET>)` with the target
   evaluated first; if the original continues in another function after the call, follow with
   `__attribute__((musttail)) return fn_<OWNER>(c);`.
9. A tail call or jump to another entry is `CHARGE(...); __attribute__((musttail)) return fn_<TARGET>(c);`, an
   indirect jump is `__attribute__((musttail)) return m68k_jump_to(c, target, <JMP pc>);`, and an RTS is
   `CHARGE(<rts cost>); m68k_rts(c); return;`.
10. Read tables and data from ROM or RAM with `rd8`/`rd16`/`rd32` at run time; the only literals allowed are
    immediates, addresses and costs that appear in the original instructions.
11. Use only `rd*`, `wr*`, `SYNC`, `CHARGE`, the `m68k_hand.h` helpers and plain C: no other platform function,
    no mutable static state, no I/O, no undefined behaviour (the verifier builds with UB traps at -O0 and -O2).
12. Name constants and RAM addresses by meaning, and write comments only to explain a why.
13. `./dev verify-fn FN=<ADDR>` must end in `PASS:`; if it cannot, remove your line, release the claim and report
    the failing output.

Hand-out policy (for the integrator, not the worker): functions executed in a movie, `shared=0`, not in a RAM
segment, without SR writes, RTE, RTR, TRAP or STOP.

## Revised task list

Each task: one world, its files, its PASS line.  "Strong" means integrator or a strong worker.

- D1 (strong, docs).  Adopt the contract: revise `docs/notes/verifier_design.md` (sync-point contract, deferral,
  fork replay, coverage and perturbation), DESIGN.md §5 (RTS line, `SYNC`/`CHARGE`) and §11 layer 5, the worker
  brief.  PASS: a doc check that the brief contains the contract section and no placeholder.
- D2 (weak, GAME, `src/platform/m68k_hand.h`, `tests/platform/test_hand.c`, `mk/test.mk` line).  `SYNC`, `CHARGE`,
  `m68k_call`, `m68k_call_indirect`, `m68k_jump_to`, `m68k_rts`, flag helpers; each tested against the emitted
  block of the matching instruction on 10,000 random states.  PASS: `check-hand-helpers` and
  `check-platform-core`.
- D3 (weak, tools).  `translate.py` writes the record-all tree in the same run as `build/gen`;
  `build/gen/functions.json` with each function's instructions, CFG edges, base cost and maximum extra;
  `build/gen/deferred.txt` from the `sync=` fields; `replacements.txt` parser (translate and worklist) accepts
  `sync=`; check that every record-all `orig_X` body is identical to `build/gen`.  PASS: `check-translate` and
  `check-verify-tree`.
- D4 (strong, ORACLE `oracle/rig/main.c` plus a GAME verify variant of `m68k_rt.c` under `M68K_DEFER`).  Rig option
  `--defer FILE`: at a deferred PC no `hw_sync`, no `m68k_set_irq`, no trace record; abort on a hardware access
  from a deferred PC.  Game side: `m68k_sync` returns early at a deferred PC; binary `ristar-trace-defer` from the
  translated tree.  Gate: with deferral set {004E48, 004E4E, 004E52, 004E56}, `trace-compare` identical over idle
  3000 frames and level1 799 frames, frames identical, rig-against-reference numbers recorded; negative self-test:
  different sets on the two sides must FAIL.  This proves the world model before any hand code.
- D5 (strong, GAME `tests/verify/*`, `tools/verify.py`, `mk/verify.mk`).  Fork verifier: entry hook, reference and
  candidate children with deferral, sync-point log (registers, CCR, imask, cycles, RAM hash), hardware access
  log, state at return, continuation to the next frame end with snapshot hashes, report of the first difference.
  Candidates: 044AE (smoke), 004E44 with the replacement of question 6.  Self-test: five wrong variants of the
  004E44 replacement (wrong flags at the loop head, missing `SYNC`, write before `SYNC`, wrong `CHARGE`, `a1` not
  materialised) each FAIL with the right reason.  PASS: `check-verify` and `verify-fn FN=004E44`.
- D6 (weak, tools/verify.py).  Edge coverage, entry-state perturbation, time shift, printed seed, integrator seed
  option; static check from `functions.json` (every CFG cycle has a sync point, lumps ≤ 1120, SR writers
  declared); candidate object symbol check; double build with UB traps.  Self-test: mutants of the 004E44
  replacement (comparison flipped, `- 14` → `- 12`, `16` → `32` in the flag width) are killed.  PASS:
  `check-verify-defences`.
- D7 (strong, integrator).  Integrator loop: re-verify with a hidden seed and the other movie, `./dev build`,
  `trace-compare` (rig with `build/gen/deferred.txt`) over idle 3000 and level1 to the current stop, frame
  comparison, rig-against-reference not worse than docs/STATUS.md §7, worklist.  Finalise the brief.  Wave 1: five
  functions (004E44, 006402 for calls and a tail call, two RAM-only leaves with branches, one RAM loop); then
  waves of twenty to one hundred.

Order: D1, then D2 and D3 in parallel, then D4, then D5, then D6, then D7.  No worker brief goes out before D4's
gate and D5's self-test pass.
