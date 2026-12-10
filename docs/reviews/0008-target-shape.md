# Review 0008: target shape of a decompiled function (stages, generated time, liveness)

Reviewer: Claude Opus 5.5, fresh agent with no part in the design. Under review: `docs/notes/decompile_target_shape.md`
(read completely), `docs/notes/target_shape/*` (all nine files), `build/work/design-shape/**` (PROGRESS, tools, e2,
e4). Background read: `docs/DESIGN.md`, `docs/notes/program_map.md` sections 4-5, review 0006, the shipped
`src/game/hand/` files. I did not read the reference emulator's source or any third-party code under `oracle/`. I
changed no git state and edited no file except this one. Experiments, scripts and raw outputs:
`build/work/review-0008/` (`PROGRESS.md` lists them). Leaf verifier under test: `tools/verify_leaf.py` md5
`d2e4f958289c581665e9c17d06389b9c` (mtime 18:11, modified today by another worker), `tests/verify_leaf/harness.c`
md5 `77bbf23e892411b70db970a016230934`.

## Verdict

**ADOPT WITH CHANGES.**

The stage-2 source form is right, and so are generated boundaries, flags removed through a whole-program liveness
analysis, and no cycle numbers in human-written files. The examples that the note claims were verified pass when I
re-run them. Three parts must change before the project adopts the design and hands out work in bulk:

1. **The end state is presented wrongly.** If 100% of functions follow the design, the shipped game keeps the
   translated control flow of 1,279 of 2,962 functions (43%; up to 62% of their code bytes) running beside the
   native code as a clock. The note also keeps the whole master-clock model and says the shadows "can be dropped in
   one step later". Its own experiment E2 says that dropping them is option (B). So the owner is really choosing
   between a permanent cycle-exact game and one whose timing model is retired in a deliberate, checked step (F1,
   F2). The note must present that choice, not the narrower "accept the shadow?".
2. **The shadow is not sound as specified, and an alternative the note omits works.** "Translated body minus
   stores" can read a location after the original has stored to it on that path in up to 165 of the 343 eligible
   leaves that need a shadow. Non-leaf functions need the 68000 register state at each segment, which stage-2 code
   does not keep (F4). Counters inserted by the compiler into the human-written function, with a cost table that
   the verifier fits, determine the cost of 015FC8 and 01A7D2 exactly at 200,000 states. The source carries nothing
   and nothing runs a second time (F5). Use that first; keep the shadow as a fallback and count it.
3. **The drift experiment proves less than the note says** (F3). After a +4 bias the picture re-converges at
   frame 470 on all eight movies and stays equal to the end on two of them. Per-call zero-mean jitter on all
   functions leaves 2-24 isolated differing frames per movie. The lasting divergence starts where input-driven
   sequences start (frame 1,557 or 1,750). E2 shows that time changes *when* things happen (loading
   progress, the phase of the recorded inputs). It does not show that time changes *what* the game does. That is
   the fact the end-state choice turns on, and it can be measured (build step 5).

Required changes, in addition to the three above: make the liveness analysis sound or explicitly trap for the 63
indirect sites whose target sets are only observed (F7). Fix the unwind check, which tests the wrong direction (F9).
Make the adapter capture its inputs before any shadow runs (F6). State that loops keep the original iteration
structure (F10). Do not use `fn_01ECCC_stage2.c` as a model until it meets the note's own R15-R17 (F8). Change the
build order (below; F11).

## What the owner is actually choosing

1. **Permanent cycle-exact native game** (the note's A). Source reads as native C. The binary also carries generated
   timing (constants for about 57% of functions, a store-free copy of the original control flow or a counter table
   (F5) for the other 43%), a master clock and the 68000 interrupt and deferral model. Checks: trace identity with
   the rig and frame identity with the reference, permanently. Native code plus the original program's timing.
2. **Exact during migration, then a deliberate retirement of timing** (added here). Same code and checks until every
   function is stage 2. Then about five documented changes make the timing-dependent mechanisms explicit (for
   example, the decompressor does a fixed amount of work per frame instead of "whatever time is left"), and the
   clock, shadows and tables are deleted. Binary: native code only. Cost: the final step cannot be checked frame by
   frame against the reference; it needs a logic-frame oracle (build step 5), and movie inputs may need re-aligning.
3. **The note's B** (no shadows when shipped, approximate time): rejected, because the shipped binary would differ
   from the checked one. **The note's C** (cycle sums in the sources): rejected, because that is today's stage 1.

**Recommendation: 2**, committed to only after step 5 shows that timing changes *when* things happen, not *what*
happens. Until then options 1 and 2 share all the work, with counter tables used before shadows.

## What to build first

1. **(1 day) Liveness at the exit in the leaf verifier.** Unit tests for `liveness.py` on the 9 shipped functions
   and 015FC8/01A7D2/0C8A98/016E6A/031640. `verify-leaf` takes the analysis's live-out, compares only live
   registers and flags at the return, and fills dead ones with random values in the candidate run. Before/after:
   `fn_015FC8.c` without `m68k_flags_sub8` in `negate_step` and without `c->z = 0`, still `PASS` at 200,000 states.
   This removes flag code from every stage-1 file right away and needs no new runtime.
2. **Make liveness sound** (F7): observed-only indirect sites made open, a return-site check in every generated
   adapter, per-address masks for `trace-compare` applied to both the game and the rig trace.
3. **Signature lines, `names.h` declarations and generated entry adapters for leaves whose cost is one constant**
   (340 of the 683 eligible leaves, F1 table). No shadow, no counters. The weak tier starts producing native-reading
   code here.
4. **Counter-table costs** (F5) for leaves whose cost depends on the path: an instrumented copy of the human file
   (the human file is unchanged), with the cost table fitted by the verifier and checked for one cost per counter
   vector. If the fit fails, the worker makes that decision an explicit branch. Only then does the function get a
   (sound, F4) shadow, and `worklist-summary` counts it.
5. **In parallel, the retirement experiment** (strong tier, about 1 week, private build): a logic-frame oracle (game
   state at each pass of the main-loop wait, without the decompressor's context, the stack residue and the
   interrupt counter) and a decompressor with a fixed budget per frame. Run the eight movies with the inputs aligned
   to logic frames. The owner decides between 1 and 2 on this result.
6. Call stubs, the call-site map and the sync-point map for non-leaf functions, and stage-2 composition in the
   fork verifier (D5).
7. Stage 3 (the platform interface). Then, if 2 was chosen, the retirement step.

## Findings

### F1. At 100% conversion the note's design keeps the translated program running as a clock (A)

Evidence. `build/work/review-0008/tools/shadow_census.py` repeats the author's segment rule (`tools/segments.py`) on
`build/gen/functions.json` for every function that is neither RAM code nor a shared tail, and adds what the note
does not count (`build/work/review-0008/shadow_census.txt`):

| set | functions | need a shadow (an ambiguous segment or a cost that depends on a value) | code bytes of those functions |
|---|---|---|---|
| all functions | 2,962 | 1,279 (43.2%) | 124,690 of 201,936 (61.7%) |
| leaves | 1,444 | 526 (36.4%) | 34,386 of 59,802 (57.5%) |
| 683 eligible leaves | 683 | 343 (50.2%) | 22,442 of 33,848 (66.3%) |

The bytes are an upper bound: only the ambiguous segments need a shadow (20.7% of segments by the note's count).
Calls to shadowed functions are 25.1% of the 27.4 M calls to these 2,962 functions in the eight base movie runs.

At 100% conversion, the shipped game therefore contains the following:

- native C for every function;
- a generated store-free copy of the original control flow for about 43% of functions, which runs on every call
  before the native body;
- the master clock (`cycles`, `cycle_end`, `CHARGE`), `hw_sync` and the 68000 interrupt model
  (`m68k_sync`/`m68k_irq`, the deferral set, the unwind rule) under all of it, because the shadows' costs only mean
  something to a scheduler that consumes 68000 time.

That is "a native game with the translated program still running beside it as a clock" for 43% of functions, not
"a decompiled native game". The note says (recommendation 7) that "the shadows can be dropped in one step later".
Its own section 2.6 says that dropping them is option (B) and that the game "departs from the rig and the reference
within seconds". So under the note's design the shadows are permanent unless something else changes. The note
never says what that something is.

Fix. Present the end state as the choice in "What the owner is actually choosing". Mark everything 68000-shaped in
the binary (clock, adapters, shadows or tables, deferral) as scaffolding with an exit criterion, or as permanent,
explicitly.

### F2. The game's behaviour depends on exact time through a small number of mechanisms, and each has a deterministic explicit form (A)

What the evidence shows (my reading of `docs/notes/program_map.md` section 4-5 and `db/names/ram.txt`, my
measurements):

| mechanism | how time enters | explicit deterministic form for the end state | evidence |
|---|---|---|---|
| background decompressor (`004BBE`, save/defer path at `0042EA`, resume `006C74`/`006C8E`) | decodes until the vertical interrupt preempts it; progress per frame = spare CPU time; the handler copies its registers to `decompressor_saved_context` | a per-frame budget in decoded units, or run to completion; the context save disappears | E2: the first non-stack RAM difference is the decode buffer FF01E7 (475 bytes at frame 202, `ramdiff2.py`); zero-mean jitter changes only `decompressor_saved_context` outside the stack (`ramdiff6.py`, my run) |
| frame overrun / waiting at the frame end (`006C6C` waits while `decompressor_budget` is non-zero; the vertical interrupt clears it) | whether the frame's logic finishes before the vertical interrupt decides whether the main loop waits | a rule: one logic pass per frame (or the original's overrun rule driven by a work count, not by cycles) | round1_long base run: 13,790 vertical interrupts and 12,939 passes through `006C6C` (`e2/runs/base/counts_round1_long.txt`). Up to 851 interrupts had no main-loop pass (overruns or loading); not classified yet |
| horizontal-interrupt raster handlers (18 handlers via the FFEA70 trampoline) | run at a scan line chosen by the VDP counter; latency only shifts the write within the line | callbacks run by the renderer at line N (they write VDP ports and a few RAM counters) | program_map section 5 |
| status and handshake polling (Z80 bus grant, DMA busy, VDP status) | the loop count depends on when the hardware becomes ready | the platform answers "ready"; the loop disappears | AGENTS rule 13 and the contract already isolate these as sync points |
| random seeds | advanced once per vertical interrupt (`006580`, `0065B2`), so per frame, not per cycle | none needed | program_map step 2 of the interrupt |
| Z80 command handshake | when the Z80 sees a command (latency of at most a frame) | queue per frame | not measured; the 68000 side waits through the grant loop above |

What the retirement step costs and risks. Frame equality with the last scaffolded build cannot hold by
construction: the decompressor finishing on a different frame is exactly what changes. The step needs the following
instead:

- a logic-frame oracle (game RAM at each main-loop pass, without the decompressor's context, the stack residue and
  the interrupt counter), with the movies' inputs re-expressed per logic frame;
- one documented decision per mechanism in the table (about 5 decisions);
- a check that, with the inputs aligned, every movie's logic-frame sequence equals that of the scaffolded build.

The risk: a mechanism not in the table that changes *what* the game does (for example, logic that reads the H/V
counter or depends on an overrun). Step 5 of the build list finds that before anyone commits to it. Cost: the
experiment is about a week on a private build. The final step after full conversion is about the same, plus
re-recording or re-aligning the movies.

### F3. The drift experiment (E2) supports a narrower claim than the note makes (C)

I re-read `e2/ds_perturb.c`, `series.sh`, `late.sh` and the per-frame hash files, and compared them with
`build/work/review-0008/ranges.py` and `shift.py` (outputs in `PROGRESS.md`):

- **The note says pictures "never settle back". They do.** With the 50 hottest leaves at +4 on every call, the
  picture differs at frames 231, 237, 243 and 249-469 on all eight movies, and then equals the base again from
  frame 470. It stays equal to the end of `options` (3,399 frames) and `sound_test` (1,739). It stays equal until
  1,556 on `idle` and `attract`, and until 1,749 on `level1`, `pause`, `random` and `round1_long`; lasting
  divergence starts there. In `attract` and `idle` it is a growing frame shift: 2,918 of attract's 6,492 differing
  frames (929 of idle's 1,611) equal a base frame 1 to 8 frames earlier.
- **Zero-mean jitter mostly does not matter.** With per-call uniform -28..+28 clocks on every executed function
  (`all_uni_28`), the differing frames are isolated single frames: 2 on five movies (413 and 419), 3 on `options`,
  4 on `idle`, 24 on `attract`; no lasting divergence. The
  same jitter on only the 50 hottest leaves (`t50_uni_28`) diverges in `level1`/`round1_long` from 1,750, like the
  +4 bias. So whether a run diverges is a threshold event (one more or one fewer frame of loading), not an
  accumulation of error.
- **Late starts** (+4 from 3,000, 6,000 or 10,000 vertical interrupts into `round1_long`) change RAM within about
  210 frames, but the picture differs only from frame 5,606, 12,763 and 12,763 respectively, on 276, 275 and 275
  frames. A start after 1,000 interrupts diverges from 1,750 (the play start), like the full runs.
- Each row of the note's E2 table (9 rows) and its late-start RAM frames match `e2/e2_summary.txt` and
  `e2/late.log`.

Is "+4 on 50 hot leaves" a fair test of what it rejects? For the claim "approximate time breaks equality with the
movies and the rig", yes: a per-function constant is a biased error, and E2 shows that any bias (and even unbiased
jitter, sometimes) moves a loading boundary. It is not a test of "approximate time breaks the game". No run checked
whether game logic differs other than by phase. The note did not test per-frame error budgets or logic-frame
comparison. It did find the variable where the first difference arises (the decode buffer, then the saved
context), and lag frames, the frame counter and random state were not among the first differences.

Implication for A: the evidence is consistent with "the decompressor (and maybe overruns) is the only channel".
If step 5 confirms that, option 2 is cheap and the permanent cycle model of option 1 buys nothing for the
finished game. Fix in the note: say "frame identity with the movies is lost", not "the game departs".

### F4. "Translated body minus stores" is unsound for about half of the leaves that need it, and does not extend to non-leaves (B)

Measured on the translated bodies (`shadow_census.txt`, `proto_accepts.py`). Of the 343 eligible leaves that need
a shadow:

- **165 (48%)** have a path on which a load may alias an earlier store. Alias-aware: same base register, offsets
  overlapping, base register not rewritten; different bases or indexed operands count as "may alias". The plain
  syntactic count is 205.
- The prototype generator accepts **34** without `--drop-stores` and 334 with it. **176** are both accepted and
  free of such a load. For the other 158 that `--drop-stores` accepts, the generated shadow may take the wrong
  path and charge the wrong cost.
- Over all 1,279 functions that need a shadow, 882 (69%) have such a load and 753 (59%) contain calls.

The note's "small write buffer" is needed in half the cases, not as an edge case. The upper bound is loose: a load
matters only if it feeds a branch or a value-dependent cost. The tool to tighten it is the slice in F5.

- **Hardware reads.** Only 11 shadowed functions (0 eligible leaves) read a known hardware address. 1,160 have
  `hardware: unknown` reads through address registers, which the contract already makes sync points. A shadow must
  never re-read an address that may be hardware. A segment shadow after such a read needs the value the native
  code read, which requires a replay log of hardware reads. Not designed.
- **Non-leaves and internal sync points.** The shadow of the segment after a call or sync point needs the
  original's registers at that point. Stage-2 code does not keep them (that is its purpose), so the shadow must run
  its own register file from entry, segment by segment, in step with the native code, with its own store overlay.
  That is the translated function with stores redirected, which goes beyond "translated body minus stores", and
  the note's T3 estimate (3 days, from a 22-line prototype) does not cover it.
- **Interrupts between shadow and body.** In a leaf without internal sync points the shadow and the body run in
  one lump, so no interrupt can intervene. With internal sync points the shadow must stop at each one, as the note
  says. This is sound only with the register file and overlay above.
- **AGENTS rule 5 / "no emulation".** The shadow is compiled ahead of time, has no fetch-decode loop and does not
  violate rule 5's letter. As a permanent part of the shipped game it contradicts the owner's end state in spirit:
  the timing of the finished game would be computed by re-running the original program's control flow. It is
  acceptable as scaffolding.
- **Run-time cost.** For shadowed functions the shadow is close to the translated function's own cost, run before
  the native body. That is roughly double for 25% of calls. The translated game already runs far faster than real
  time, so this is not a practical concern.

Fix. If a shadow is kept: a private register file (a copy of `struct cpu` or locals), a store overlay (stores go
to a small buffer that later loads read), hardware reads answered from the values the native code logged, and the
"only stores and RTS removed" generator replaced by a "stores redirected" one. Count shadowed functions in the
worklist.

### F5. A cheaper alternative: compiler-inserted counters on the human source plus a cost table fitted by the verifier (B)

The note compares the shadow with an event-keyed table (K0-K2, insufficient) and with `PATH(n)` markers (rejected).
It omits instrumenting the native code's own branches. I tried it (`build/work/review-0008/cov/`):

- `native_015FC8.c` and `native_01A7D2.c` are the stage-2 bodies byte for byte, behind a 7-line stand-in for
  `names.h`. Each is compiled with `clang -fprofile-instr-generate` (source-region counters inserted by the front
  end, including `?:` arms) at `-O0` and `-O2`. A harness reads the counter section around each call, runs the
  author's shadow on the same state for the original's cost, and prints both. That is 200,000 states with
  boundary velocities.
- `fit.py` result: **015FC8**: 4 distinct counter vectors, each with exactly one cost, and a linear model
  `cost = 490 - 140*c1 - 126*c2 - 14*c3` that is exact on all states. **01A7D2**: 7 vectors, each with exactly one
  cost, so a 7-entry table is exact. It is not linear in these counters (interacting `?:` arms). Identical at
  `-O0` and `-O2`, because the counters are placed before optimisation.

What this gives: nothing in the source; nothing in the shipped binary but a counter increment per source region
and a table lookup at each comparison point; no second execution; no translated code. The verifier's states
already exist to fit and check the table, so the extra work is "group by counter vector, require one cost per
vector".

Limits, stated plainly:

- A cost-relevant decision hidden in arithmetic (`decay = 8 + 32 * (speed > 0x200)`) gives two costs for one
  vector. The verifier reports it and the author writes a branch. That is a mild rule, not a cycle number.
- A vector never seen in verification has no table entry. It must trap (rule 13), so the verifier must cover
  vectors, not only the original's edges.
- Loops need per-iteration tables at the loop's sync point (Ball-Larus path numbering is the general form).
- `-fprofile-instr-generate`'s counter layout is LLVM-internal. The robust implementation is the tool's own
  source-to-source instrumentation of the lint-restricted C subset (a generated copy; the human file stays clean).

Estimated size: 300-600 lines plus verifier changes. That is comparable to a sound shadow (F4) and smaller than a
non-leaf shadow. It applies to options 1 and 2 alike; under 2 it is deleted with the clock.

### F6. The adapter reads its inputs after the shadow has rewritten the registers, and the composition's "equality" says little about flags (B, E)

`machine_shadow_015FC8` writes `c->d[0]` and all five flags (`e4/exact_verified_source.c` lines 21-79). The adapter
then calls `object_step_against_motion(c->a[0])`, so the native function reads its argument from the register
file after the shadow has run. 158 of the 343 shadowed eligible leaves write an address register a0-a6
(post-increment, `lea`). For them the native body would receive the modified pointer. The verifier would catch
this as a failure; it is not silent, but it is a generator bug to fix.

In the verified composition, every dead register and flag compared at the exit comes from the shadow, which is the
original. Only `d0` (015FC8) and memory (01A7D2) test the native code. That is correct for what stage 2 promises,
but "equality PASS at 200,000 states" says nothing about the native code beyond its live outputs.

Fix. The adapter captures inputs first. The shadow runs on a private copy. The adapter writes live outputs from
the native result (and, in the check build, poisons dead outputs as the note's section 3.3 option 1 proposes).

### F7. Liveness is unsound where indirect targets are only observed; the consequence is silent in the shipped game (D)

`liveness.py` treats a site with at least one known target as complete (`call_targets` returns `unknown` only when
the set is empty). `build/analysis/callgraph.json` has 63 indirect call and jump sites (outside tables) whose 345
targets all come from observed edges (`db/indirect.txt`). Examples: 46 targets at `006C8E` (decompressor resume),
32 at `0559DC`, 26 at `0042CE` (the vertical-interrupt callback). **72 of the 683 eligible leaves are targets of
such sites.**

Suppose a function is also called from an unobserved edge of one of these sites. Its live-out misses that caller's
needs: a flag or register declared dead is consumed. In the shipped game that is silent wrong behaviour. The note's
mitigations are partial:

- The return-site trap works only in the check build and only on executed paths.
- Poisoning catches a wrong "dead" only when a movie or a generated state reaches the reading caller. The leaf
  verifier cannot catch it at all (liveness concerns callers), and the movies execute 194 of the 683 eligible
  leaves.

Other cases asked about:

- Interrupt handlers save and restore what they use, except the job context (handled by excluding job code).
- Callers that pass flags through to their own callers are covered by the tail and jump propagation in
  `solve_live_out`.
- Self-modifying RAM code is treated as live everywhere (`ram_code` gives ALL).
- Flag inputs are rare: 41 functions of 5,202 have a flag in GEN, 2 of them eligible leaves (my count on
  `liveness.pickle`).
- The 6 functions that rewrite A7 give "everything live" around them.

The "unknown context" 27% is conservative (sound), only costly.

Can the rig use the same masks? Yes. `trace-compare` compares two traces recorded at the same addresses, so ANDing
both records with a per-address live mask is a mechanical change in the comparison tool, not in the rig. With the
masks applied to both sides, identity on live state stays exact. What is lost is a direct comparison of dead
values. Poisoning replaces it only where the reading code runs.

Fix:

1. Treat observed-only sites as open. Each target's live-out includes the union of the at-return liveness of all
   63 sites, and the 72 affected leaves' signatures show it.
2. Keep the return-site check in every generated adapter in the shipped build too, as a trap (it is one compare).
3. Write the analysis's assumptions in the note as a list (complete jump tables, no unobserved indirect edges after
   fix 1, interrupt handlers restore what they use, job ancestors excluded) and test each one.
4. Unit tests for `liveness.py` before anything depends on it.

### F8. The examples: 015FC8 is native; 01ECCC is not yet, and its glue does not exist (E)

- `fn_015FC8_stage2.c` reads as a person would write it. No 68000 shape is visible except `(int16_t)` on the
  accessor's result (fixed by the signedness change T2 proposes).
- `fn_01ECCC_stage2.c` breaks the note's own stage-2 rules:
  - ten raw field offsets (`player + 0x35`, `0x58`, `0x36`, `0x4E`, `0x2F`, `0x18`, `0x3C`, `0x42`, and the
    slots at `level_object_slots + 0x000/0x100`; R15/R16);
  - `uint32_t address` helpers `clear_bits8`/`set_bits8` over `rd8`/`wr8` (R17);
  - `uint8_t state = rd8(...); wr8(..., state | STATE_GRABBING); if (state & STATE_GRABBING)`, which keeps the
    order of `bset`.

  It is the shape a weak worker would copy. It needs named fields before it can serve as a model.
- Call sites identified by `__LINE__` make the source line part of the verified identity: a reformat changes the
  table. A site map (the k-th static call to callee X in the source ↔ the k-th call instruction to X in the
  original, confirmed by the verifier) needs no macro. Either way it is a generator input that does not exist yet.
- The adapters are plausible as generated output, but they compile only. `stage2_enter`, `stage2_leave`,
  `stage2_segment_cost` and `stage2_site_01ECCC` are declared in `e4/inc/stage2_glue.h` and defined nowhere. The
  "machine shadow for the 8 others" segments of 01ECCC is exactly the non-leaf case of F4.
- Inputs the generator needs that do not exist: signature lines, register images of results, the call-site map,
  the sync-point map ("how such a call names its lump ... is not prototyped", the note's section 6), segment costs
  for non-leaves, and the "not an ancestor of the job" proof (F9).

Re-runs (raw outputs in `build/work/review-0008/`):

- `./dev verify-leaf FN=015FC8 CANDIDATE=build/work/design-shape/e4/exact STATES=200000 LABEL=review-0008`:
  `build O2: RESULT PASS status=PASS valid=200000 ... insns=10 insns_total=10 edges=11 edges_total=11`, the same
  for `O1+ubsan+asan`, `both builds agree`, then `readability: errors R1,R5,R6` (all on shadow lines) and
  `FAIL: verify-leaf FN=015FC8 seed=2660422663354805905 readability`. This matches the note. The modified verifier
  now also prints `names_sha256`/`names_used` (review 0006 MF2), and its behaviour is otherwise as described.
- `./dev verify-leaf FN=01A7D2 CANDIDATE=build/work/design-shape/e4/a7d2_exact STATES=200000 LABEL=review-0008`:
  `RESULT PASS ... insns=17 insns_total=17 edges=22 edges_total=22` in both builds, `both builds agree`, then
  `FAIL: verify-leaf FN=01A7D2 seed=3345850602207317102 readability`. This matches the note.
- The compile script, copied to write into my directory (`build/work/review-0008/compile/`): all 7 files `ok`.

### F9. The unwind check tests the wrong direction (G)

The note (section 1, "The unwind rule") and the 01ECCC adapter comment require a stage-2 function to be "not
reachable from the job". The frames an interrupt abandons are those below the job on the stack, which are the job's
callers and their callers up to the main loop. The job itself is a leaf: `004BBE` reaches only itself. The check
must be "not an ancestor of the job":

- 32 functions are ancestors of `004C24` (`decompressor_save_context`), with direct callers `05D3C8`, `0520A2` and
  `055E3E`;
- 75 functions are ancestors of `004BBE`.

01ECCC is in neither set, so the example is not affected. As written, the generator's check would pass every
function.

### F10. Stage-2 loops keep the original's iteration structure (G)

The "79.3% of segments have one cost" figure counts loop bodies as segments that start at the loop head. A constant
per segment means the native code charges at the original's loop head once per original iteration. The contract
also requires a sync point in every loop (`docs/DESIGN.md` section 5). So a stage-2 loop must:

- iterate exactly as the original does;
- call `sync_point()` at the place corresponding to the original's sync instruction;
- avoid `memcpy`, unrolling and restructuring.

This affects 87 of 682 eligible leaves (loops) and most non-leaf clusters. Under option 1 it is permanent, and it
is a 68000 shape in the source that the note does not mention. Under option 2 it ends with the retirement step.
Fix: state it in the note and in R11-R18, and add a rule that the stage-2 loop's sync call is the only time marker.

### F11. Migration: "stop and build T1-T7 for 4-5 weeks" front-loads the hard part; a cheaper order delivers native-reading code sooner (F)

Size check against the prototypes:

- T1: `liveness.py` is 534 lines with no tests. About 1 week to production with tests and F7 is plausible.
- T3: the shadow prototype is 22 lines, leaves only. A sound version (F4) for non-leaves is not 3 days.
- T4: adapters and stubs need the site and sync maps, which are not designed (F8).
- T5: the leaf verifier (`tools/verify_leaf.py`, 4,146 lines, plus the 1,934-line `harness.c`) is being changed
  today by another worker, and composition plus live-only comparison plus poisoning has to be coordinated with
  that work.
- The fork verifier needed for non-leaves (D5) does not exist and is not in T1-T7.

4-5 weeks is realistic for leaves only.

A cheaper order (the list above): liveness first, which helps stage 1 at once; then constant-cost leaves (50% of
eligible leaves by my count, 41% under the note's lump rule), which need no shadow and no counters; then counter
tables; then non-leaves. Native-reading code appears after steps 1-3 (about 2 weeks) instead of after 4-5 weeks.

Stage-1 output already produced is reusable: the note shows that the logic carries over (015FC8, 01A7D2) and the
boundary is mechanical.

During steps 1-3 the weak tier should:

- not produce new stage-1 leaves (the note's advice is right);
- work on names: field signedness and sizes, the unnamed offsets that 01ECCC shows (`+0x35`, `+0x58`, ...), RAM
  variables;
- then write constant-cost leaves after step 3 and path-dependent leaves after step 4.

Stage-1 work by the strong tier should continue only where the exact form stays (hardware, internal sync points,
job ancestors).

### F12. Smaller points (G)

- **Option B as described is worse than the note says.** It splits the shipped binary from the checked one. Under
  any option, the shipped build and the check build must keep the same timing model; only poisoning and traps may
  differ.
- **Jump-table targets.** All targets of one table are called with the dispatcher's register contract. Their
  signature lines must agree on inputs (a per-table signature), or the generated dispatch must pass the union. The
  note's 144 jump-table leaves with unknown context are the same group.
- **Lump cap.** Raising the cap to 3,420 for stage-2 leaves without hardware access is harmless to rig identity
  (the rig honours the same deferral), but it moves interrupt latency away from real hardware. Gating it by the
  `check-ref-pictures` floors, as the note proposes, is the right test.
- **Z80.** The note correctly says nothing was measured. Under option 2 the Z80 side retires its timing in the same
  step; the handshake entry in F2 is the coupling.
- **The note's section 2.6 row (b).** "No whole-game oracle remains for the shipped binary" is true only without a
  logic-frame oracle. That oracle is the missing design for option 2 (F2).
