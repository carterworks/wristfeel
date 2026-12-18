# Liveness at a function's exit (target-shape build step 1)

Status: 2026-12-15. Tool `tools/liveness.py`, table `build/gen/liveness.txt` (`./dev liveness`), report
`build/gen/liveness_report.txt`, check `./dev check-liveness` (sampled) and `./dev check-liveness-full`. Work log
and raw outputs: `build/work/verifier-step1/` (`PROGRESS.md`, `DELIVERY.md`). Every figure below was printed by the
command named in its sentence: the report lines by `./dev -- python3 tools/liveness.py table`, the example table line
by `./dev -- python3 tools/liveness.py show 015FC8`, and the check row by `./dev check-liveness`.

## What it computes

For every function F of `build/gen/functions.json`: the registers and condition codes that some code can read
after F's `rts` returns, before writing them. Bits: d0-d7 in three byte groups (bits 0-7, 8-15, 16-31, because
`move.b`/`move.w` write only the low part), a0-a7, X N Z V C. A7 and all memory are always live. One table line
per function:

`./dev -- python3 tools/liveness.py show 015FC8` prints:

```
015FC8 live=d0,d3,d4,d5,d6,d7,a0,a1,a2,a3,a4,a5,a6,a7 written=d0,a7,XNZVC dead=XNZVC hw=unknown:015FCA,015FD6(a0_not_proven_RAM_or_ROM) reason=callers known
```

`live=` is the live-out mask (`all` when nothing can be excluded), `written=` what the body may write, `hw=` the
data-access verdict of item 3a (below), `reason=` the class: `callers known`, `callers known; all live from
contexts` (the analysis knows every context and one of them reads everything, typically a tail or table target of an
all-live dispatcher), `pointer target (...)` (see below), or `conservative: <why>`.

## How

1. **Use and definition per instruction, from the translated C.** Each instruction's block in `build/gen/gen_*.c`
   is split into statements; a statement's right-hand side reads, its left-hand side writes. `(c->d[n] & K)` reads
   only the byte groups of K; `(uint16_t)c->d[n]` the low word; the merge `c->d[n] = (c->d[n] & K) | ...` writes the
   groups outside K and does not read the kept part. A write kills only when it is at the top level of the block and
   no `if`/`goto`/`return` precedes it (so a `dbf` counter written in a branch never kills). `m68k_get_sr` reads every
   flag, `m68k_set_sr` writes them; `m68k_trap`, `m68k_irq_in_insn` and any call the parser does not know make the
   instruction read everything (`unknown_c_blocks=0` today, printed by
   `./dev -- python3 tools/liveness.py table`). The timing fix's calls `m68k_refresh_skip`, `m68k_muls_extra_cycles`, `m68k_divu_cycles` and `m68k_divs_cycles` are known: they touch only `cycles` and `refresh_deadline`, and the registers in their arguments count as reads. The model is the translator's own output, so a change
   in what the translator emits for an instruction changes the analysis with it. Self-test: `liveness.py self-test`.

Every copy of every translated block and the whole text of every generated function body are scanned for call names, not only one copy per address or the text before a call: a name the known-call table does not know fails the run with `FAIL: liveness unknown_calls=<count> occurrences=<places> names=<name>`, and copies of one address that disagree in what they read, write or call also fail loudly (`block_copies_disagree=<count>`). The generated `hand_XXXXXX`/`ram_XXXXXX` adapters and the RAM segment's `memcmp` are known calls.
2. **Control flow** from `functions.json` (edges, calls with their return address, exits `rts`/`tail`/`jump`/`rte`/
   `trap`). Indirect calls and jumps take their targets from `build/analysis/callgraph.json` table edges
   (`call-table`, `jump-table`).
3. **Summaries** GEN (read before written with nothing live at the exit) and KILL (written on every path to every
   exit), solved to a fixpoint over the call graph (GEN grows from empty, KILL shrinks from everything). At a call:
   `live before = GEN(callee) | (live at the return address & ~KILL(callee)) | A7`.
4. **Live-out** = the union over every context that receives control from F's `rts`: the liveness at the return
   address of every direct call and table call of F; for a tail jump or table jump to F, the jumper's own live-out
   (a caller that returns without overwriting passes its callers' liveness down). Solved to a fixpoint over the whole
   program (`./dev -- python3 tools/liveness.py table` prints `passes=5 functions=5856`; the table run took 52 s
   wall for this tree, including the hardware analysis).

### Where knowledge ends (everything live)

| class | functions | why |
|---|---|---|
| target of an indirect site whose target set is not a recovered table, or whose address appears as data | 922 (`pointer target`) | address taken: the entry's 32-bit value appears in ROM outside decoded code (pointer tables, vectors), in the RAM code block, or as an immediate/absolute/PC-relative operand of a non-branch instruction (`lea`, `move.l #`); or the target was only observed (`db/indirect.txt`, `call-indirect`/`jump-indirect` edges). Such a function shares one context with every open indirect site: the union of the liveness after every open indirect call and the live-out of every function with an open indirect jump. Today that union is `all` (open jumps in all-live functions, e.g. `004982`), so all 922 are all-live. |
| moves its return address or rewrites A7 | 71 | A7 tracked as a displacement from the entry; a `rts` or tail exit at a non-zero displacement, a store at or above the return slot, `movea`/`lea (index)`/`link`/`unlk`/`exg` on A7. A call to such a function makes everything live before the call (it may return elsewhere). |
| decoder job | 52 | functions reachable from `004BBE` or inside `0049CC`-`004CA6`: the level-6 handler saves the interrupted registers and SR into `decompressor_saved_context` while the job runs. |
| interrupt handler (`rte`) | 19 | live-out irrelevant; at `rte` every register is live and the flags are dead (SR is popped). |
| RAM code | 1 | `FF9000` block, not decoded from ROM. |
| open indirect site inside a body | - | liveness at that site is `all`. |

The class counts above are the `conservative reason:` lines and `pointer targets=` line of
`./dev -- python3 tools/liveness.py table` (`922`, `71`, `52`, `19`, `1`).

A **mid-function entry** (a static jump or table edge into the middle of F) does not make F conservative: an
execution that enters at that address is an execution of the jumper, not of F, and F's mask is only ever used for
executions entered at F's entry (the verifier's runs and the game's calls of `fn_F`). The jumper is handled: its
jump site is `all`. Shared tails (`build/gen/functions.json` records `shared>0` for 2,939 functions) are analysed
once per owner for the same reason.

## Soundness argument

The live-out of F is an over-approximation of what any execution can read after F returns, provided:

- **A1, direct edges are exact.** Calls, tail jumps and branches come from the static decode (`functions.json`);
  the translated program executes exactly these.
- **A2, every control transfer to an entry that is not a static edge is an indirect call or jump of the translated
  program, or an exception.** An indirect site dispatches through `m68k_jump`/`m68k_find` to any translated entry. A
  site is *closed* when its targets are a recovered table (callgraph `call-table`/`jump-table`) and no target was
  observed outside it; then only those targets get its context. The recovered bound is not trusted (review 0012: the
  masked index at `0162E8` reaches `0163CC`, past the recovered end): where the index is masked (`andi` then `add`
  or `lsl` within the 8 straight-line instructions before the dispatch), every entry a value under the mask can
  reach is added to the site's targets (`liveness.py table-bounds` prints `control_violations=225
  current_violations=0`). Where it is not (mostly an index loaded from RAM or bounded by `cmp`/`bcc`), the
  recovered bound is assumed and the check build traps any target outside it (below). Every other site is *open*;
  an open
  site can only reach a function whose address the program can form, and the only ways to form a code address are a
  constant in ROM data, a constant in an instruction, or arithmetic on one. The first two are scanned exactly
  (every even ROM offset outside decoded instructions, every operand); arithmetic on a code address (table base plus
  offset) is the table dispatch of A2's first part. Every open site's context goes to every such function.
- **A3, interrupt handlers preserve what they do not restore on purpose.** A handler that clobbered an interrupted
  register would already break the game; the one handler that *reads* interrupted registers into RAM (the decoder
  job's save) is modelled as all-live code.
- **A4, the decoder's resume** (`006C74`/`006C8E`, `jmp (a3)` into the decoder) enters job code only, which is
  all-live.
- **A5, translated code that reads a flag after a call reads the callee's flag.** The analysis does not assume
  callees leave flags alone: the call transfer passes the flags through only when the callee's KILL does not contain
  them, and a callee's live-out contains every flag any caller reads after the return. This is common:
  `./dev -- python3 tools/liveness.py table` prints `call sites whose return reads only a flag the callee left:
  605`, with examples such as `00537A`, `0058C6`, `04AA32` and `006E3A`; for these callees Z is live-out and a
  stage-2 signature must return it.

The analysis does not look at memory (always live) or time (always compared).

### The mechanical test of the mask itself

`check-liveness` builds a **private copy of `build/gen`** (`build/liveness/gen/`) in which every translated `rts`
of every function calls `liveness_poison(c, F)` just before returning: when F is in the enabled set, every byte group,
address register and flag that the table says is dead at F's exit is overwritten with a seeded random value
(`build/liveness/gen/liveness_poison.c`, generated). It is linked with the exact game's other objects (the
pure translation) into `build/liveness/ristar-headless-poison`; nothing of it reaches the game, the trace build or `build/gen`. The same
binary runs every movie twice, without and with the poison set (env `LIVENESS_POISON_SET`), and the runs must agree:
the per-frame picture, VRAM, CRAM, VSRAM and VDP-register hashes on every frame, and all of work RAM except the dead
stack window `FFFC20`-`FFFDFF` at every 50th frame (an interrupt handler's `movem` pushes a dead register into the
stack below the main loop; that residue is not behaviour). A difference is bisected down to the functions that cause
it on their own and reported as `mask violation: <ADDR>`.

`./dev check-liveness` prints the table build digest, the table-bound control, the three movie results and the last
line: `PASS: check-liveness mask_violations=0 poisoned=243 executed=18 unknown_calls=0 table_control=assumed
site=0557AE target=0557FC`; its report lines are printed by `./dev -- python3 tools/liveness.py table`. The
poison set is 240 sampled functions plus the pilot's own. `check-liveness-full` poisons every function with a dead
output and is not part of this note's figures; the negative control for the mask is a separate run with a
prototype-like table.

The same build checks A2's assumed bounds: before every recovered table dispatch the poisoned C calls
`liveness_table_check(c, site)`, which looks the (site, target) pair up in `build/gen/liveness_table_pairs.txt`
(recovered, widened and `db/indirect.txt` pairs) and exits 5 with `LIVENESS TABLE BOUND: site <S> jumps to <T>`
on a miss. `liveness.py table-bounds` (run by `check-liveness`) is the static negative control: a table built
from the recovered bounds alone, checked against the masked reach, has violations (0162E8 to 0163CC among
them) and the sound table has none (`PASS: liveness table-bounds control_violations=225
current_violations=0`).

Limits: only executed functions are tested, and only on the paths the movies take. Unexecuted functions rest on
the argument above. The poisoned build does not poison at `rte` or inside hand-written code (it links the exact
game, which has none).

## Numbers (1,425 eligible leaves, the verifier's own eligibility rule)

The figures in this table and the paragraph below are the lines printed by
`./dev -- python3 tools/liveness.py table` on the current tree (also stored in `build/gen/liveness_report.txt`).

| | this analysis (sound, 2026-12-15) |
|---|---|
| flag bits written | 5,212 |
| flag bits live / dead at exit | 3,164 / 2,048 (**39.3%**) |
| registers written / dead | 1,956 / 303 (15.5%) |
| register byte groups written / live / dead | 3,927 / 3,212 / 715 (18.2%) |
| leaves with no live flag | 625 (43.9%) |
| leaves with no live output | 393 (27.6%) |
| leaves conservative or all-live | 851 (59.7% of 1,425) |

Why the sound dead share is 39.3%: `./dev -- python3 tools/liveness.py table` prints
`eligible leaves=1425 conservative_or_all_live=851` and `flag bits written=5212 live=3164 dead=2048
dead_share=39.3%`. The direct-jump and computed-jump leaves added by rung 1a are mostly conservative or all-live,
and the analysis gives every pointer target the context of every open indirect site, which is `all` today. Ignoring
pointers would find more dead flag bits because the per-instruction model reads the translated C more precisely
(byte groups, masked reads, merges); winning them back is a per-site points-to analysis (which open site can reach
which address-taken function), not a weaker rule.

Registers are counted as in the prototype (a register is written if any byte group is; live if a written group is
live); the C model counts the upper groups a `move.l`/`moveq` writes that the prototype's model merged.

## Item 3a: functions that reach hardware

`liveness.py` also tracks the value of a0-a6: a constant (from `lea`/`movea #`/absolute operands), or a set of kinds
{memory, hardware, unknown}, joined over every caller at the entry (pointer targets and conservative functions enter
with unknown), carried through `adda`/`lea d(An)` (a 16-bit displacement keeps an `FFxxxx` RAM or ROM pointer outside
`A00000`-`DFFFFF`), killed by loads from memory, and returned from callees (the join of the callee's values at its
`rts`). Each data access is then `memory`, `hardware` (some caller's value is a hardware address, or an absolute
operand is) or `unknown`. `./dev -- python3 tools/liveness.py table` prints `eligible leaves by data accesses:
memory=531 hardware=35 unknown=859`. `00460A` is `hw=yes:00461C`: `006CAA` calls `004E44`, which loads `C00004`
into a6, then calls `00460A`.

The leaf tiers now exclude these functions. `verify-leaf-eligible TIER=pilot` and `TIER=weak` list only `hw=no`
(`unknown` counts as hardware), and `verify-leaf` FAILs every `hw=yes` function with `hardware: <site> may access
C00000-DFFFFF` (fixture `tests/verify_leaf/mutants/hardware-vdp-port-00460A`, the pilot's own 00460A). An
`unknown` function still runs, because accepted functions whose base register comes from memory are `unknown`.
The tiers keep it out of worker hands.

Two gaps in the classification (review 0012 S7), both latent today: for a constant base, `access_class` adds the
displacement but not the index register; and a pointer advanced by a small displacement on every loop iteration
is not bounded, so a `memory` value stays `memory` however far the loop walks it.

## Why three pilot functions lowered the floors (review 0009, item 3b)

0053FC, 006474 and 004A6C pass the leaf verifier at 200,000 states and pass `check-hand`. Even so, each one alone
lowers a reference-picture floor (`logs/0021i-batch.log`, subsets A2, A3 and B2: options equal 3398 < 3399;
round1_long equal 1812 and 13709 < 13995). `check-hand` then compared the hand build with the no-hand build
(retired by side-build T2), and both applied the same deferral set. Accepting a function adds its non-entry, non-sync addresses to `deferred.txt`. An
interrupt or hardware sync that falls inside one of them then waits until the function's next sync point. That
shifts the interrupt timing relative to the reference emulator. Neither the verifier nor `check-hand` can see such a
shift, because both have it too.

Probe (`build/work/verifier-step1/probe/`): the no-hand game (since retired), which had no hand code, linked with `NOHAND_DEFER=`
set to the committed set plus one function's non-entry addresses. Then `tools/ref_pictures.py --config held` runs on
that binary:

| deferral set | movie | equal (floor) | within 64 px (floor) |
|---|---|---|---|
| committed (control) | round1_long | 13995 (13995) | 14000 (14000) |
| + 006474 | round1_long | **1812** | **1987** |
| + 004A6C | round1_long | **13709** | **13750** |
| committed (control) | options | 3399 (3399) | 3400 (3400) |
| + 0053FC | options | **3398** | 3400 |

These are exactly the numbers the 0021i bisect measured with the hand code installed. The C is not the cause: the
deferral set alone is. So the drop can be predicted before acceptance from the candidate's address and `sync=` only.
To win these functions back, they need sync points (`sync=`) where the deferral moves an interrupt the reference
takes. The leaf verifier cannot choose those points. This probe can test them.

A gate in `hand-accept-batch` and `hand-accept` that relinked a private no-hand game with the committed set plus
the candidates' deferral addresses and ran `tools/ref_pictures.py` before install was written with this analysis
and removed before it landed, when side-build T2 had retired the no-hand build: the exact build now links no hand-written function, so accepting one cannot lower the exact build's
reference-picture floors, and the decompiled build has its own timing (`docs/DESIGN.md`, "Two builds"), whose
picture agreement with the exact build `check-hand` measures per movie and does not gate. The gate for a
hand-written function is `check-hand`'s comparison with the original code on the rig under the decompiled
deferral set.

## Deferral and reference pictures

**What the deferral set changes.** The translated game calls `m68k_sync` at every instruction boundary whose
cycle count has reached `cycle_end`, the next hardware event (line start, V-int point, refresh, frame end,
`src/platform/sched.c`). There, `hw_sync` processes the event and a pending interrupt is accepted. At a deferred
address, `m68k_sync` returns at once (`src/platform/m68k_rt.c`). A function without a sync point therefore
defers every instruction but its entry. Its cycles are still added to `c->cycles`: per instruction in the
translated body, or as lump sums by `CHARGE` in hand code. But every event that falls inside the function is
processed late, at the first non-deferred boundary, which is the caller's instruction after the call. Three
things move:

- the interrupt is accepted after the function has finished, so the handler sees all of its stores (006474's
  queue count) and is given the caller's return address;
- the line, V-int and frame events run late relative to the CPU;
- `EV_REFRESH` re-bases its deadline on the late cycle count (`refresh_deadline = c->cycles + REFRESH_PERIOD`).
  Every later refresh stall shifts, so one late event moves the CPU's position against the scanlines for the
  rest of the run.

That is why one deferred instruction changes pictures thousands of frames later, and why the effects of
single addresses do not add up (below).

**Why neither the verifier nor check-hand sees it.** The leaf verifier has no hardware and no interrupts. It
compares the sync-point sequence, registers, RAM and the total time, and those are identical. `check-hand`
compares the decompiled build with the original code on the rig under the same deferral set, so both take
every event at the same late boundary. Only the exact build and the reference emulator, which defer nothing,
accept the interrupt at the original instruction boundary.

**Measured (round1_long or options, held configuration; `build/work/verifier-step1/probe/`).** The no-hand game
(since retired) with no hand code, the committed set plus the function's addresses minus the listed sync points:

| function | change to its deferral | result |
|---|---|---|
| 004A6C | sync at `004A7A` (its `rts`) | equal 13995 = floor: **fixed by one sync point** |
| 004A6C | sync at any one of 004A6E, 004A72, 004A74, 004A76, 004A78 | 13709 (still low) |
| 006474 | defer only `006478` (the `movea.w sound_command_count` right after the push of a1) | 1812 |
| 006474 | defer only one of 00647C, 006480, 006482, 006486, 00648A, 00648E | 13995 (fine) |
| 006474 | sync at 006478 alone, at 006478 + 00648E, at 006482 + 00648A + 00648E, or any single point | 1812 |
| 006474 | sync at every instruction but the `rts` | 13995 (fixed, but no lump is left) |
| 0053FC | defer only `005402` or only `005414` | 3398 |
| 0053FC | defer only any other one address | 3399 (fine) |
| 0053FC | sync at 005402 + 005414, at 005408 + 005414, or at 005404 + 005408 + 005410 + 005414 | 3398 |

So "needs `sync=` points" means the following for each function:

- **004A6C:** `sync=004A7A`. It is inside the decoder job's range (`0049CC`-`004CA6`, "decoder job" above), and an
  interrupt taken at the `rts` still sees a return address inside that range. This is consistent with a handler
  that checks where it interrupted the decoder; I have not read the handler.
- **006474:** the interrupt that matters lands between the push of a1 and the read of the queue count. The sound
  handler and the push then race on `sound_command_count`. A sync point there is necessary but not sufficient:
  the movie stays at 1812 until every instruction but the `rts` is a sync point. So 006474 cannot be a
  hand-written lump under this runtime.
- **0053FC:** two landing points matter (after `ext.l d1`, and the `rts`), but syncing both does not restore
  the floor. The other deferred boundaries still delay events and re-base the refresh. There is no small
  `sync=` set that I found.

Sync points are therefore not a reliable fix. The fix that is exact by construction is a window check at the
entry: when `c->cycles + <the function's longest path> >= c->cycle_end`, an event falls inside the function,
so run the translated body (which syncs at every instruction). Otherwise no event can fall inside: a leaf
without hardware accesses or SR writes does not move `cycle_end`, and a pending interrupt was already taken at
the entry sync. In that case the hand body is exact and deferral changes nothing. This is a proposal, not
tested here. It costs one comparison per call and keeps `orig_<ADDR>` linked.

**Review findings on the window check (review 0012 (h); recorded, not worked on).** As stated the proposal is not
sound and gains little:

- the test must count `c->pending`: at a deferred pc `m68k_sync` returns before it adds `c->pending` to
  `c->cycles`, so the condition is `c->cycles + c->pending + longest >= c->cycle_end`, after the entry sync;
- the function's addresses must leave the deferral set, because the set is per address and shared by `orig_` and
  `hand_`; otherwise the fallback is not "the translation, syncing at every instruction", and hand code's internal
  `SYNC` points are then reached with lump-charged cycles, safe only under the window guarantee;
- `EV_REFRESH` is always queued every 896 master clocks (128 x 7), and 006474's longest path charges 770, so the
  window holds a refresh on about 86% of calls; a function longer than 896 clocks never takes the hand path;
- data-dependent loops need a per-call bound or always fall back; the check must live in generated adapter code
  (a candidate reading `cycle_end` is a rejected attack); "no hardware" must be `hw=no`, and "no SR write" must
  also exclude `trap`, `stop`, `chk`/`trapv` and exceptions;
- it depends on the timing model: once an instruction's cost depends on absolute phase (a refresh or wait state
  charged to the running instruction rather than as an event), lump sums are wrong even with no event in the
  window, and so is any event kind not represented in `cycle_end`.

Hand-written functions ship only in the decompiled build, where deferral is part of that build's own timing;
the deferral machinery is not extended here.

**The generated form.** Charges generated from the cycle table plus adapters that sync only at the entry and at
calls keep the problem unchanged. Deferral is a property of where the sync points are, not of who writes the
charges. A generated form removes the problem only with the window check above (or a sync at every
instruction, which is the translation itself).

**The timing fix in progress.** It changes instruction costs and interrupt-entry timing, so it moves where in
the instruction stream every event lands during the movies. Deferral sensitivity is a property of the function,
the movie and the timing model together. I expect the fix to change which functions are sensitive: some of
today's three may pass, and some accepted functions may start to fail. After it lands, re-measure the 0021i
rejections. With the window check, this question disappears.

## Cycle sums (constraint for the timing fix)

Costs come from the translator's `tools/m68k/cycles.py` (`base_cost`). They reach `INSN(pc, cost)` in
`build/gen/gen_*.c`, which `verify-leaf-lumps` prints. `liveness.py` reads no cost. Hand-written sums are stored
literally as `CHARGE(...)` in:

- `src/game/hand/fn_*/fn_*.c`: 15 functions, 26 sites (004E5E 6, 015FC8 4, 0C8A98 3, 01045A 2, the others 1 each);
- `tests/verify_leaf/**`: 94 files;
- `candidates/**`: 41 files.

There is no regeneration command. After a cost change, `./dev translate`, then `./dev check-verify-leaf` and
`./dev hand-verify FN=<ADDR>` for each shipped function. Each failure names `time` and the path's new clocks, and the
sums must be edited by hand from `./dev verify-leaf-lumps FN=<ADDR>`. A re-charge tool, or stage 2 (where `CHARGE`
disappears), removes this step.

## What steps 2 and 3 need from this output

- **Step 2 (signature lines, names.h declarations, entry adapters for one-cost leaves):** the live-out mask per
  function (which registers are results, in which width: `d0:000000FF` is a byte result) and GEN (which registers
  and flags are inputs; GEN is in the tool, not yet in the table: add a `gen=` column). Flags live at exit (Z for
  `00537A`) become a `bool` result. The adapter writes live outputs only; the check build poisons dead ones exactly as
  `liveness_poison` does here.
- **Step 3 (adapter and call-stub generator):** per call site, the liveness at the return address (in the tool:
  `live_in` of the return address) to know what a stub must materialise; the `hw=` verdict to route accesses to the
  platform interface; the stack-irregular and decoder-job classes as "stays translated". Review 0008 F7's
  return-site trap in every generated adapter is the run-time guard for assumption A2.
- Both need the table's inputs fixed in the PASS digest (the verifier records the mask it used; see below).
- **Hand-written callers (review 0012 S11).** The table is computed from translated callers only. That is sound
  while every shipped hand function is a leaf (a leaf calls nothing). A hand-written non-leaf may read, after a
  call, a register its translation did not read; its verification against an exact callee would not see the
  garbage a LIVE callee leaves. Before the first hand-written non-leaf ships, the table must take its contexts from
  the hand-written callers (or their recorded reads) and the poison check must link the decompiled build.

## In the leaf verifier

`./dev verify-leaf FN=... LIVE=1` compares, at the return, only the live-out registers and flags (dead ones are
cleared on both sides); memory, the stack pointer, time, every sync point and everything else are compared as
before. The candidate's `meta.txt` must say `mode=live`, and a `mode=live` candidate must run with `LIVE=1`.
`result.txt` records `mode=live live=<mask> live_reason=<class>` (or `mode=exact`), and the PASS line ends with
`mode=live live=<mask>`. `hand-accept` and `hand-accept-batch` take `LIVE=1` (environment) or `--live`, refuse a
result whose mode differs from the flag, and write `mode live ...` into `accepted.txt`; `hand-verify` re-runs a
shipped function in the mode its record says. The default mode is unchanged; the 15 accepted functions keep it.

A function accepted under `LIVE=1` leaves dead flags that differ from the translation, so `check-hand`'s
game-versus-rig trace comparison (registers and flags in every trace record) will show differences after its
return until `trace-compare` applies per-address live masks (target-shape step T5). Until then, accept LIVE=1
results into a scratch `DEST` only.
