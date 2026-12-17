# Target shape of a decompiled function

Status: design proposal with measured evidence, 2026-12-09. Examples: `docs/notes/target_shape/`. Prototypes,
private builds and raw outputs: `build/work/design-shape/` (`PROGRESS.md` there lists every file).

## Recommendation

1. **Stages.** Stage 1 = today (`hand_X(struct cpu *)`, exact registers, flags and cycle sums in the source).
   Stage 2 = a native C function: typed parameters and return value taken from a signature line, game memory
   through generated typed accessors over the RAM image, no `struct cpu`, no flags, no time, no addresses; plain C
   calls between stage-2 functions. Everything 68000-shaped around it is GENERATED: the entry adapter (translated
   caller -> stage 2), call stubs (stage 2 -> translated callee), the time charge, the liveness masks. Stage 3 =
   hardware through a platform interface (`vdp_control_write(word)`) whose generated stub carries the sync point.
2. **Timing.** No cycle number in any stage-2 source. Time is generated per function from the translation:
   a constant per segment where the original's cost does not depend on the path (79% of all segments, 41% of
   eligible leaves whole), otherwise a *machine shadow* = the translated body with every store and the RTS removed,
   run by the adapter on the entry state; it returns the path's cost. Prototyped and verified (below). (b)
   frame-level equivalence is NOT a cheaper standard: +4 master clocks per call on the 50 hottest leaves changes
   work RAM at frame 168-174 and the picture at frame 231 on all eight movies, because the background decompressor's
   progress and saved context depend on spare CPU time. So time stays exact; only where it lives changes.
3. **Liveness.** A whole-program liveness analysis (prototype: 25 s) gives each function's live outputs. Of the
   flag bits the 683 eligible leaves write, 71% are dead at exit; 56% of the leaves have no live flag, 35% no live
   output at all. Stage-2 adapters write live outputs only; the verifier and `trace-compare` compare live state
   only (generated per-address mask) and the check build *poisons* dead outputs, which tests the liveness claim.
4. **Migration.** Stop bulk stage 1. Build the stage-2 tool chain first (below), convert the 9 shipped functions
   and the 35 candidates with it (the conversion is mostly mechanical: two done here), then hand out stage 2 in
   bulk. Weak tier: one stage-2 leaf per task against a generated signature (no flags, no cycles, no registers:
   easier than today). Strong tier: the tools, functions with internal sync points, hardware (stage 3), non-leaf
   clusters, functions whose context the analysis cannot see (27% of eligible leaves today).
5. **Build, in order** (strong tier): T1 liveness + per-address masks (~1 week; prototype exists); T2 signature
   lines + proposer + names.h change (~4 days); T3 translator emits shadows and segment-cost tables (~3 days;
   30-line prototype); T4 adapter and call-stub generator (~1 week); T5 verifier and `trace-compare`: live-only
   compare, poisoning, readability only on the human file, stage-2 composition (~1 week); T6 stage per function in
   the worklist (~1 day); T7 rules R11-R18 (~1 day).
6. **Oracle strength.** Kept: trace identity with the rig for time, memory, hardware accesses and every live
   register and flag; per-function exactness. Lost: equality of dead registers and flags (replaced by poisoning,
   which is stronger at catching a wrong liveness claim) and of registers at sync points inside native code
   (memory, time and hardware are still compared there).
7. **Owner decision needed: yes, one.** The shipped game would run a generated machine shadow beside each
   converted function whose time depends on its path. It never runs in place of the hand-written code and writes
   nothing, but it is a store-free translation of the original's control flow. (A, recommended) accept it: the
   source is native and both whole-game oracles stay; the shadows can be dropped in one step later. (B) shadows
   only in check builds, the shipped game charges a per-function constant: it then departs from the rig and the
   reference within seconds on every movie (E2), so only per-function verification remains for the shipped binary.
   (C) keep stage-1 cycle sums in the sources. A smaller decision for the coordinator: the 1120-clock lump cap for
   native leaves (section 2.5).

## 1. Stages (question 1)

### Stage 1 (today)

`docs/notes/target_shape/fn_015FC8_stage1.c` is the shipped file, byte for byte. The logic is five lines; the rest
(`c->d[0]` as result carrier, `m68k_flags_*`, `c->z = 0`, four `CHARGE(28 + 84 + ...)` sums, `m68k_rts`) exists
because the acceptance standard compares the whole CPU state and time at the return.

### Stage 2

`docs/notes/target_shape/fn_015FC8_stage2.c`:

```c
int8_t object_step_against_motion(object_slot object)
{
  int16_t velocity = (int16_t)object_slot_velocity_x_read(object);
  if (velocity < 0)
    return STEP;
  if (velocity > 0)
    return -STEP;
  return (object_slot_facing_read(object) & FACING_LEFT) ? STEP : -STEP;
}
```

The rest is generated: `fn_015FC8_adapter.c` (entry adapter: `SYNC`, shadow, argument from `a0`, result to `d0`,
time, `rts`) and `stage2.h` (prototypes and the `object_slot` handle). What the generator reads, per line of the
adapter, is written in the adapter's header comment: the address and exit kind from `functions.json`, the signature
line `015FC8 object_step_against_motion a0=object -> d0.l=u8(result)`, liveness (`d0` live in all 32 bits; X N Z V C
dead), and the shadow emitted by the translator into `build/gen` (never committed: it is a translation of ROM code).

Memory. Objects stay in the big-endian RAM image; a host struct would need a copy in and out at every boundary and
would hide the access order the contract still checks (rule 7). The handle is a 24-bit address with a type
(`typedef uint32_t object_slot`; a one-member struct once the lint allows it), fields are the accessors
`names.h` already generates from `db/names/structs.txt` (`object_slot_velocity_x_read(base)`), so naming a field is
the only way to reach it. Needed in `tools/names.py`: signedness per field (velocity is `int16_t`), byte-sized
access to the halves of word fields (`bset #7,($16,a0)` touches the high byte of `state`), and for stage-2
functions a C declaration instead of today's `#define object_step_against_motion fn_015FC8` (that macro made the
first verification attempt fail: `uses object_step_against_motion, which ... names.h define`).

The caller. 015FC8 has one caller, 01ECCC (entered through a jump table; `bra` to 017A16; 125 instructions, 11
calls). `fn_01ECCC_stage2.c` is its first block as stage 2: it calls `object_step_against_motion(player)` as a plain
C call with no adapter, stores the step, and calls the still-translated `sound_command_push(SOUND_GRAB)` (006474).
`fn_01ECCC_adapter.c` shows the two kinds of glue: the entry adapter (01ECCC stays a 68000 entry) and the call stub
into 006474. Where the contract still shows through:

- **Sync points.** A stage-2 function reached from translated code keeps its entry sync point (in the adapter). A
  stage-2 to stage-2 call has none: the callee's entry becomes a deferred address and the caller's and callee's
  costs form one lump (section 2.5). Sync points inside a stage-2 function (loops that wait, hardware) stay in the
  source as calls (`vdp_control_write`, a `sync_point()` primitive), never with an address or a cost.
- **Interrupts and memory order.** An interrupt can be taken inside any translated callee. Rule 7 stays: the
  stage-2 function's RAM writes happen in the original order relative to its calls and sync points, and the
  verifier compares RAM at each of them. In C this is the natural order of statements; the verifier enforces it.
- **The unwind rule.** Only frames on the stack while the decompressor job runs can be abandoned by an interrupt
  (review 0004). For a stage-2 function not reachable from the job (checked by the generator from the call graph),
  an abandoned frame is missing knowledge: the stub traps (AGENTS rule 13). A stage-2 function reachable from the
  job would need a status return at every call; none is proposed for stage 2 (section 6).
- **Return addresses.** The stub must push the address the original pushes. A call expression is identified by
  its source line (`#define sound_command_push(c) sound_command_push_site(__LINE__, (c))`); a generated table
  maps line to return address, and the verifier checks that the dynamic sequence (callee, line) equals the
  original's sequence (callee, return address).
- **Callee inputs.** The stub materialises the callee's live inputs (liveness: `d0.b`; `a1` too, which 006474 only
  saves and restores; modelling saved-and-restored registers removes it, section 3).

### Stage 3

`fn_004E44_stage1.c` is the worked example of `docs/notes/verifier_design.md` section 2.2 (our own C);
`fn_004E44_stage3.c` is the same function against an illustrative `platform_vdp.h`:

```c
void vdp_write_register_shadow(void)
{
  for (int index = 0; index < VDP_REGISTER_COUNT; index++)
    vdp_control_write(rd16(vdp_register_shadow + 2u * (uint32_t)index));
}
```

In the exact build `vdp_control_write` is a generated stub: it charges the time since the previous comparison point
from the lump table (keyed by function and the index of the hardware access in this call), runs the sync point of
the original instruction and writes the port. The verifier already compares hardware accesses by address, size,
value, order and time, so the k-th access of the call identifies the original instruction. Illustration only.

### What is verified and what is illustrated

| file | state |
|---|---|
| `fn_015FC8_stage1.c` | shipped, accepted by `hand-accept` |
| `fn_015FC8_stage2.c` + `fn_015FC8_adapter.c` + generated shadow | **verified for equality** by the unchanged `./dev verify-leaf` at 200,000 states, both builds (section 2.3) |
| `fn_01ECCC_stage2.c`, `fn_01ECCC_adapter.c`, `stage2.h` | compile (`-Wall -Wextra -Werror`); not verified: the leaf verifier takes no calls and the fork verifier (D5) does not exist |
| `fn_004E44_stage3.c`, `platform_vdp.h` | compile; illustration |

All seven `.c` files compile: `./dev -- sh build/work/design-shape/e4/compile/compile.sh` (stage-2 files against a
copy of `names.h` without the four `#define <name> fn_XXXXXX` lines of converted functions, which is the
generator change of T2).

## 2. Timing without hand-written cycle sums (question 2)

### 2.1 (a)(i) Can a table keyed by observable events give the cost?

`build/work/design-shape/tools/paths.py` enumerates, for each of the 682 eligible leaves the lump tool can split
(its suggested sync set), every acyclic path between comparison points with exact edge costs (Bcc.s not taken -14,
Bcc.w not taken +14, DBcc loop -14 / expire +14), and asks whether the cost is a function of the key:

| key the hand-written side exposes | leaves whose every cost is fixed by it |
|---|---|
| K0: sequence of sync points and "returned" (no marker in the source) | 279 / 682 (40.9%) |
| K1: K0 + which exit (one marker per `return`) | 320 (46.9%) |
| K2: K1 + order of the static memory operands it accessed | 462 (67.7%) |

30 leaves have a value-dependent cost (MULU/MULS/DIVU/DIVS, shift by register) that no event key can give. Paths
are syntactic (some are infeasible), so these are upper bounds on ambiguity: median 2 paths per function, p90 9,
max 33. The four named functions: 015FC8 4 paths with 4 different costs on one key (350, 364, 476, 490 clocks) -
the two paths that read the facing byte read the same bytes in the same order and differ only in the value; 01A7D2
17 paths, 11 costs, ambiguous under K2; 031640 10 paths, ambiguous under K2; 016E6A 6 sync points, 5 of 11 lumps
ambiguous under K0, all fixed under K2.

For all functions (`tools/segments.py`; 2,962 functions that are neither shared tails nor RAM code; segments from
entry, call return or loop head to the next call, exit or loop head): 9,671 segments, 79.3% with one cost; 56.8% of
the functions have one cost on every segment; 100 have value-dependent costs. 01ECCC: 18 segments, 8 ambiguous.

Inferring the path from the observed memory accesses would need the read values as well (015FC8's two facing
paths), which is re-evaluating the original's branch conditions: the shadow of (ii).

### 2.2 (a)(ii) Running something at run time

Running the whole translated original alongside is not acceptable: it repeats every store (or needs them
suppressed), so it is either the program or dead weight, and the shipped game would keep all of the translation.
The minimal form is the **machine shadow**: the translated body with every memory write and the RTS removed and
`INSN` costs summed into a local. It reads what the original reads (same lump, no extra read), writes no memory,
and its only results are the cost and - for the exact verifier - the dead flags and registers. It runs before the
native body, on the entry state; a function that loads back a value it stored needs a small write buffer (the
prototype refuses stores; with `--drop-stores` it is right for functions whose loads precede their stores on every
path, as in 01A7D2). Size: at most the original; the decision tree it encodes has median 2 and at most 33 leaves for
the eligible leaves. A precomputed table over the inputs is not feasible (32-bit registers and RAM), and the shadow
*is* that decision tree. Combined with the table: a function whose segments all have one cost (41% of eligible
leaves, 57% of all functions) needs no shadow at all, only constants.

Interaction with internal sync points: a shadow can run ahead only to the next sync point at which the
environment can change (an interrupt rewrites RAM, a hardware read returns a new value). 284 of 682 eligible leaves
need internal sync points with the 1120 cap (87 because of loops); see 2.5.

### 2.3 Prototype, end to end, on the unchanged verifier

- Proposal only (neither `tools/shadow_gen.py` nor `orig_015FC8` in exact `build/gen` exists on this tree): `tools/shadow_gen.py 015FC8` would emit `machine_shadow_015FC8` from `orig_015FC8` in the record-all tree (labels that no
  `goto` uses dropped, `INSN(pc, n)` -> `clocks += n;`, the RTS block -> `return clocks;`).
- `e4/combine.sh` assembles the one file today's `verify-leaf` takes: stage 2 + shadow + adapter; one copy of each
  allowed include, `stage2.h` replaced by the typedef, the stage-2 function made `static` and renamed `_native`
  (both are lint constraints of today's tool, not of the design). The verified bytes are
  `build/work/design-shape/e4/exact_verified_source.c`.
- `./dev verify-leaf FN=015FC8 CANDIDATE=build/work/design-shape/e4/exact STATES=200000`:
  `build O2: RESULT PASS status=PASS valid=200000 ... insns=10 insns_total=10 edges=11 edges_total=11` and the same
  for `O1+ubsan+asan`, `both builds agree`; the run then ends `FAIL: verify-leaf FN=015FC8 ... readability`
  because rules R1, R5 and R6 fire on lines 33-65, all inside the generated shadow (lines 21-79)
  (`e4/exact_result_200k.txt`).
- Same for 01A7D2 (void, stores, no live output; `e4/a7d2/`): equality PASS at 200,000 states, 17/17
  instructions, 22/22 edges, both builds; readability fails only on the shadow (`e4/a7d2_exact_result_200k.txt`).
- Without the shadow (adapter writes `d0`, charges a constant; `e4/adapter_ship.c`): `readability: clean`, then
  `FAIL ... flag_z: first difference at the return: flag z original=0 candidate=1` - a dead flag.

What must change in the verifier (T5): (1) accept a composition of human file + generated adapter + generated
shadow and apply the lint and the readability rules to the human file only, the generated files being produced by
the tool itself from `build/gen`, never by the worker; (2) compare live state at exits (section 3); (3) the
signature-line and liveness inputs become part of the PASS digest.

### 2.4 (a)(iii) Path markers

`PATH(n)` per decision carries the same information as the `CHARGE` sums (one marker per branch arm, numbered by
the original's layout) and must change whenever the code is restructured: the same noise under another name. One
marker per exit (K1) is not enough for 53% of eligible leaves. Rejected.

### 2.5 (b) Frame-level equivalence: how much drift do the movies tolerate? (E2)

Private build `build/work/design-shape/e2/`: a copy of `build/gen` with one line added at the top of each of 5,193
translated functions, `c->pending += ds_perturb(idx, c->pending);`, linked with a snapshot of the shipped game's
platform objects. Unperturbed, it is frame-identical to `build/ristar-headless` on all eight movies (45,940 frames,
six columns). It counts calls: 28.9 M calls over the eight movies; 844 functions executed; 249 leaves executed;
the 50 most executed leaves get 5.70 M calls (19.7%); 194 of the 683 eligible leaves are executed at all. Deltas
are master clocks per call, added to the call's first instruction (negative ones clamped so `pending` stays >= 0).

| perturbation | first RAM diff | first picture diff | frames with a picture diff (8 movies) |
|---|---|---|---|
| top 50 leaves +4 | 173 | 231 | 224 (options) ... 12,411 (round1_long) |
| top 50 leaves +28 | 168 | 231 | 468 ... 12,937 |
| top 50 leaves +200 | 168 | 231 | 694 ... 13,290 |
| top 50 leaves -28 | 171 | 413 | 370 ... 12,869 |
| top 50 leaves uniform -28..+28 | 170 | 413 | 1 ... 12,188 |
| top 50 leaves uniform -200..+200 | 168 | 231 | 225 ... 12,412 |
| one leaf (004A58, 883,298 calls) +4 | 174 | 231 | 224 ... 12,411 |
| all executed functions +4 | 168 | 231 | 224 ... 12,411 |
| all executed functions uniform -28..+28 | 168 | 413 | 2 ... 24 |

The first frames are the same on every movie because the movies share the boot; raw lines in
`e2/runs/*.cmp`, summary `e2/e2_summary.txt`. Starting the drift late in round1_long, after 1,000, 3,000, 6,000
or 10,000 vertical interrupts (`DS_AFTER_VBLANKS`, `late.log`; the count lags the frame number): RAM first differs
at frames 1,168, 3,209, 6,209 and 10,209 (at 3,209 only 6 bytes, all dead stack); VRAM about 200-500 frames later;
the picture within 300-1,500 frames and then on most frames with +28, on about 275 scattered frames with +4.

What changes (`e2/ramdiff*.py` on per-frame states): first the dead stack below the main loop (FFFDxx at frame 173:
where the vertical interrupt landed); then the decompression buffer (FF01E7..., 475 bytes at frame 202); then object
slots (frame 230); then the picture. With zero-mean jitter on every function, 547 of 560 sampled round1_long frames
differ in RAM, but outside the stack only 25 do, and those bytes are `decompressor_saved_context` (FFE6B6-FFE6D1),
the registers the level-6 handler saves from the interrupted background decompressor. So the game's state at a
frame end records *where* the interrupt landed (dead stack, saved job registers) and *how much spare time* the frame
had (decompression progress). Lag frames, the frame counter and random-number state were not among the first differences.

Consequences:

- "All six columns equal and equal RAM at every frame end" holds only with exact time: it is not a relaxation that
  would let hand-written code charge approximate cycles. It is strictly weaker than trace identity and needs the
  same timing.
- With dead stack and the saved job context masked, zero-mean jitter would mostly pass, but any drift with a
  non-zero mean changes decompression progress and then the picture; a per-function constant has a non-zero mean
  for most functions.
- What frame-level comparison cannot see that trace identity sees: a wrong dead value; a wrong intermediate value
  overwritten before the frame end; a wrong register at a sync point; a difference in a function no movie executes
  (489 of the 683 eligible leaves) or executes only on paths that do not reach the wrong arm (coverage per edge is
  not measured at frame level). Trace identity sees all of these for executed code; it does not see unexecuted code either. As an
  oracle for a single hand-written function, "equal RAM at frame ends on eight movies" is weak in coverage (194 of
  683 eligible leaves run at all) and blind inside the frame; the per-function verifier with generated states is
  the real check and the movies are the integration check.

(c) Hybrid. Exact timing "only inside functions that contain sync points or touch hardware" is not possible either:
E2 shows that the total time of pure-RAM leaves matters. What the hybrid can mean is where the *source* carries
timing: nowhere for leaves and non-leaves (generated), and as sync-point calls (not numbers) in functions that poll
or touch hardware.

Lump cap. A stage-2 leaf has one sync point (its entry, in the adapter) unless the source has sync-point calls. Of
the 596 loop-free eligible leaves, the whole call costs at most 812 clocks for half of them, 1,806 at p90, 6,790 at
most; 182 exceed the 1120 cap, 29 exceed 2240, 6 exceed 3420 (one scanline). The cap protects fidelity to a real
68000 (interrupt latency), not the comparison with the rig, which honours the same deferral. Proposal: for stage-2
functions without hardware access, allow one lump up to 3420 clocks, gated by `check-ref-pictures` floors; above
that, or for functions that poll, a `sync_point()` call in the source. Coordinator decision.

### 2.6 What each option costs in oracle strength

| option | per-function oracle | whole-game oracle |
|---|---|---|
| (a) generated constants + shadows, exact time | unchanged | trace identity with the rig kept; frames equal to the exact build |
| (b) frame-level only, approximate time | unchanged in the check build | trace identity lost for the shipped game; frames differ from the rig and the reference within seconds (E2), so no whole-game oracle remains for the shipped binary |
| (c) hybrid as asked | as (b) for pure-RAM functions | as (b): pure-RAM timing matters |

## 3. Flags and registers: liveness at exits (question 3)

### 3.1 Analysis

`build/work/design-shape/tools/liveness.py` (about 500 lines, 25 s for 5,202 functions). Bits: d0-d7 by byte
group (bits 0-7, 8-15, 16-31, because `move.b` writes only the low byte), a0-a7, X N Z V C. Per instruction a
use/kill model for every operation the game uses (60 kinds). Calls use callee summaries GEN (read before written,
nothing live at exit) and KILL (written on every path to every return), solved to a fixpoint over recursion. The
live-out of a function is the union of liveness at every return address of every caller, plus the live-out of
callers that reach it by tail call or jump table (so a caller that returns without touching a flag passes its own
callers' liveness down). Indirect calls and jumps take their targets from `build/analysis/callgraph.json` (tables
and the observed edges of `db/indirect.txt`); a site with no known target makes everything live. `rte` makes every
register live and the flags dead (the SR is popped). Eight functions drop one return address (`addq.l #4,a7`;
016F76 with 26 callers is one): a call to them also makes the caller's own live-out live at the return site. Six
functions rewrite A7 in other ways (the main loop's `movea.l #$FFFE00,a7`, 005BAC/005C38 `lea (0,a7,d1.w),a7`, the
sound driver's two-level drop): everything is live around them.

Treatment of the questions asked:

- Interrupts: handlers save and restore what they use (`rte` restores SR), so they do not read the interrupted
  registers - except the level-6 handler while the decompressor job runs, which copies d0-d3/d6/a0-a2, SR and PC
  into `decompressor_saved_context`. E2 sees exactly those bytes change. So: no liveness through interrupts for any
  function not reachable from the job; for job code, every saved register and the flags are live at every
  instruction, and such code is not a stage-2 candidate.
- Tail positions: the target's live-out includes the tail caller's live-out.
- Indirect callers: sound only as far as the edge set is complete. In the check build the adapter compares the
  pushed return address with the generated set of known return sites and traps on an unknown one, so a missing
  edge is a TRAP (missing knowledge), not a silent error.
- Saved-and-restored registers: `movem.l a1,-(a7) ... movem.l (a7)+,a1` (006474) counts as a read of a1 today.
  Recognising entry pushes and exit pops removes these false inputs (T1).

### 3.2 Numbers

The four named functions (live outputs = live at exit and possibly written by the function):

| function | live outputs | written but dead at exit |
|---|---|---|
| 015FC8 | d0 (32 bits) | X N Z V C |
| 01A7D2 | none (a `void` function) | d0.w, d1, X N Z V C |
| 0C8A98 | d1.b, X | d0.b, N Z V C |
| 016E6A | none | d0.b, X N Z V C |
| (031640, the 0006 sketch) | a1, Z | d0.w, X N V C - the sketch's `c->d[0] = inside` and its X comment are dead; the caller reads Z |

All 683 eligible leaves (`tools/live_stats.py`):

- flag bits written: 2,910; live at exit 831 (28.6%); dead 2,079;
- registers written: 1,144; live at exit 801 (70.0%); dead 343;
- every flag dead at exit: 380 leaves (55.6%); no live output at all: 237 (34.7%);
- unknown context (everything live): 184 (27%): 144 are jump-table targets of a function whose own live-out is
  unknown, 15 return into such a context, 10 are tail-called from one, 9 return into an A7-rewriting caller, 6
  other. Without them (499 leaves): N or Z live at exit in 16, V or C in 10, X in 106.

### 3.3 What the verifier compares

Two choices:

1. **Live-out only, dead outputs poisoned** (recommended). The adapter writes the live outputs; in the check build
   it writes a seeded random value into every dead register byte group and flag the function may write. The leaf
   verifier compares live registers, live flags, all RAM except the stack below the boundary's A7, time, and the
   sync sequence. `trace-compare` ANDs each record's registers and flags with a generated live mask for that
   address (from the same analysis), and also checks the poisoned build. A wrong "dead" claim then shows up as a
   difference in a live value or in memory, which the plain exact comparison of today cannot provoke (today the
   dead value is exact, so a reader of it is never exercised with a wrong value).
2. **Everything, dead values reproduced by the generated shadow** (what the prototype does). No change to the
   verifier's comparison and to `trace-compare`, but the shadow must then also run for functions whose cost is a
   constant, and the shipped game keeps 68000 flags alive.

Cost of 1: dead state is no longer compared (by definition it is unobservable), and the per-address masks depend on
the analysis being sound, which poisoning and the return-site trap check. Cost of 2: none in strength, more
generated code at run time. Recommendation: 1 for the shipped and check builds; 2 is what the unchanged verifier
accepts today and is useful for the first conversions.

Inside native code (stage 2 calling stage 2), registers are not maintained in `struct cpu` at all; at sync points
there the comparison is time, RAM (minus the stack below the boundary) and hardware accesses. Interrupt handlers
do not read the interrupted registers (3.1), so nothing observable is lost.

## 4. Migration and tiers (question 4)

### 4.1 Is stage 1 -> stage 2 mechanical? (E5)

015FC8 (`fn_015FC8_stage1.c` -> `fn_015FC8_stage2.c`, verified):

| step | by tool | needed understanding |
|---|---|---|
| signature: `a0` in, `d0` out | yes: GEN and live-out from the analysis | no |
| result register image `d0 = u8(result)` (upper 24 bits zero on every path) | yes: constant propagation on the original | no |
| drop `m68k_flags_*`, `c->z = 0`, `negate_step`'s flag line | yes: liveness says dead | no |
| drop `CHARGE`, `m68k_rts`, `SYNC` | yes: the adapter has them | no |
| result as `int8_t` returning `STEP`/`-STEP` | partly: the type from the register image | signedness |
| the logic | carried over unchanged from a good stage-1 file | no |

01A7D2 (`candidates/fn_01A7D2/fn_01A7D2.c` -> `build/work/design-shape/e4/a7d2/fn_01A7D2_stage2.c`, verified at
200,000 states): signature (`a0` in, nothing out) and the deletion of the `d0`/`d1` writes and flags are mechanical
from liveness; the stage-1 file's logic (`speed`, `decay`, `moving_left`) carries over. Understanding was needed for
one thing the stage-1 file hid in flag helpers: the clamp is "keep the decayed value unless it crossed zero", which
the original expresses as `bpl`/`bmi` on the flags of `sub.w`/`add.w`; with flags gone the C must say
`crossed_zero = velocity < 0 ? decayed >= 0 : decayed < 0`.

So: the boundary (signature, flags, time, registers) is mechanical; the body is mechanical when the stage-1 file
already follows the 0006 bar (logic on values, registers read once at the top and written once at the end) and
needs a person where stage 1 branched on flags or carried values in `c->d[n]`.

### 4.2 Recommendation

Do not produce stage 1 in bulk. The parts of stage 1 that cost the most (cycle sums, exact dead flags, register
images) are the parts stage 2 deletes, and they are where a weak worker grinds and errs. Build T1-T7 first, then:

1. strong tier converts the 9 shipped functions and the 35 candidates with the tools (tool does the boundary, the
   worker checks the body), which tests the tool chain on known-good code;
2. weak tier, one stage-2 function per task;
3. strong tier, clusters: non-leaf functions (call stubs), functions with sync points and hardware (stage 3),
   functions with unknown context (the 6 A7-rewriting idioms modelled first), job code.

While T1-T7 are built, the weak tier is best used on the names database (struct fields with signedness and sizes,
RAM variables), which stage 2 depends on far more than stage 1 does.

### 4.3 The weak tier's task under stage 2

Inputs: the function's generated signature (`int8_t object_step_against_motion(object_slot object)`), the accessor
names for every field and variable it touches, the instruction listing (from `build/`, never committed), a
generated description of each exit's live outputs in C terms ("returns the step; the caller stores it in
`player_grab_step`"). It writes one `.c` file with one non-static function (plus static helpers). Check: the
stage-2 verifier (`verify-leaf` after T5) on generated states and the readability rules R1-R18, ending in
`PASS: verify-leaf FN=...`. It is easier than today: no `struct cpu`, no flags, no cycle sums, no register images,
no `SYNC`; the calling convention is given, not derived. What stays hard is reading the 68000 listing.

## 5. Mechanical rules for finished code (question 5)

R1-R10 of review 0006 stay for stage 1 and apply to the human-written file of every stage. Stage 2 adds, all
errors, all checked on the preprocessed human file only:

| rule | forbidden in a stage-2 source |
|---|---|
| R11 | `struct cpu`, `g_cpu`, `c->` of any kind |
| R12 | `m68k_*` and every name from `m68k.h`/`m68k_hand.h` (`SYNC`, `CHARGE`, `INSN`, flag and condition helpers, `m68k_call`, `m68k_rts`) |
| R13 | any integer literal used as a cycle count: a literal argument of a timing primitive, or any literal that equals a sum of `INSN` costs of the function and appears outside a named constant |
| R14 | `fn_XXXXXX`, `orig_`, `hand_` symbols, and any literal that is an instruction address of the image (return addresses, sync addresses) |
| R15 | a raw RAM, ROM or hardware address anywhere (not only in `rd*`/`wr*` arguments as R4/R5): use `names.h` |
| R16 | `rd*`/`wr*` with an address that is not a `names.h` accessor or `object + field` of a named field (stage 3: no port address at all; hardware only through the platform interface) |
| R17 | a parameter or local of type `uint32_t` that holds a pointer into game memory and is not a named handle type |
| R18 | a function name that is not the database name of its address (the signature line is the single source) |

How a function's stage is recorded and counted. The stage is computed, not declared: the hand-accept tool records
`stage=` in `accepted.txt` from what the accepted file contains (stage 1 = contains `struct cpu`; stage 2 = passes
R11-R18 with no hardware access; stage 3 = passes R11-R18 and reaches hardware through the platform interface).
`worklist-summary` reports, per stage, the number of functions and their code bytes, next to "translated", for
example:

```
stage translated  functions=<n> bytes=<n>
stage 1           functions=<n> bytes=<n>
stage 2           functions=<n> bytes=<n>
stage 3           functions=<n> bytes=<n>
```

and `check-worklist` fails if a file's recorded stage differs from its computed stage.

## 6. Open risks

- **Sync points inside a function.** 284 of 682 eligible leaves need internal sync points under the 1120 cap
  (87 for loops). A shadow can only run ahead to the next point where an interrupt may change RAM; per-lump costs
  are constants for 79% of segments, otherwise the shadow must be split per lump. The source carries
  `sync_point()` or platform calls there; how such a call names its lump without an address (the k-th sync of the
  call, checked by the verifier) is not prototyped.
- **Jump-table targets.** 144 of the 184 eligible leaves with unknown context are jump-table targets of a function
  whose own live-out is unknown; they stay exact (everything live) until the context is modelled. A jump-table
  target also keeps a 68000 entry and an adapter even when all its callers are stage 2.
- **Flag inputs.** Functions that read a flag set by their caller (X through `addx`/`roxl`, or Z/C conditions at
  entry) show up as flags in GEN; the signature line needs a `bool`/`carry` parameter for them and the call stub
  must materialise it. Not measured separately here.
- **Register conventions per function.** Each function preserves a different set of registers; the analysis gives
  the live set per call site, but a stage-2 caller calling a translated callee must leave the callee's GEN inputs
  exact, including values that only flow through (015FC8's zero upper bits of `d0` would reach 006474 if 006474
  read `d0.w`; it reads `d0.b`). The stub materialises them; a missed one is caught by the verifier as a live
  register difference.
- **Recursion and the unwind rule.** The analysis handles recursion (fixpoint). Frames abandoned by an interrupt
  exist only under the decompressor job; stage-2 code must not be reachable from it, and the generator checks this
  from the call graph. The decompressor job itself (whose registers are written to RAM by the handler) stays
  translated or stage 1.
- **Return addresses on the stack.** Native-to-native calls push nothing, so the stack contents below the boundary
  differ from the original; the comparison must exclude the stack below the boundary's A7 (E2 shows the dead stack
  is also the first thing timing changes). A function that inspects or drops its return address (the eight
  drop-one-return functions) cannot be called natively and stays behind an adapter.
- **Liveness soundness.** Depends on the indirect edge set; mitigated by the return-site trap and poisoning in the
  check build, but a path no movie and no generated state takes is not tested.
- **The Z80 side.** The Z80 sound driver has its own translator and timing (`docs/z80_translator.md`). The same
  stages apply, but its time is driven by the 68000's bus requests and the YM timers; nothing here was measured for
  it. Liveness and shadows would need a Z80 version of T1 and T3.
- **The shadow and the "no translated original at run time" rule.** The shadow writes nothing and never decides
  what the game does, but it is translated control flow running in the shipped game; this is the owner decision of
  the recommendation.
- **Prototype limits.** The liveness analysis is a prototype (no unit tests; the op model was written for the 60
  operations the game uses); the shadow generator handles store-free leaves (or loads-before-stores); the E2
  perturbation is per call at the entry, not per instruction.

## Evidence index (all under `build/work/design-shape/`)

| item | path |
|---|---|
| progress log | `PROGRESS.md` |
| liveness | `tools/liveness.py`, `tools/live_stats.py`, `tools/sig.py`, `tools/allive.py`, `liveness.pickle` |
| path and segment costs | `tools/paths.py` -> `paths.json`, `tools/segments.py`, `tools/whole.py` |
| shadow generator and verified compositions | `tools/shadow_gen.py`, `e4/combine.sh`, `e4/exact_verified_source.c`, `e4/exact_result_200k.txt`, `e4/a7d2/`, `e4/a7d2_exact_result_200k.txt`, `e4/adapter_ship.c` |
| example compile | `e4/compile/compile.sh` |
| drift experiments | `e2/build.sh`, `e2/ds_perturb.c`, `e2/series.sh`, `e2/late.sh`, `e2/runs/*.cmp`, `e2/e2_summary.txt`, `e2/late.log`, `e2/ramdiff*.py` |
