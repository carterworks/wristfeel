# Review 0009: the weak-tier pilot (Haiku 5.5, ten leaf functions)

Reviewer: Claude Opus 5.5, fresh agent, no part in the work. Under review: `candidates/fn_{004D10,00661E,0053FC,
006474,01045A,006A7E,041F34,008F32,00460A,004A6C}/` (source, `meta.txt`, `CLAIM.txt`), the workers' notes in
`build/work/pilot/<ADDR>/NOTES.md`, and `docs/briefs/decompile-one-function.md` as the workers read it. I read every
candidate against its translated original in `build/gen/gen_*.c`. I did not read the reference emulator's source or
third-party code under `oracle/`. I changed no git state and no project file but this one. Scratch, mutants and the
raw run log: `build/work/review-0009/` (`runs.log`, `mut/`).

## Verdict

**Pilot output: ship 8, fix first 2, reject 0.** All ten functions are correct, and correct for the reason the
code gives: every "X is always 0" and "Z from the old bit" claim follows from the instruction sequence (section A).
Two need a small fix before shipping. In `006474` the comment states something false about the game. In `008F32`
a helper exists only to get past rule R5, and it gives local names to fields the database should name.

**Tier fit for the new form (stage 2): YES WITH CONDITIONS.**

1. The generator emits the C signature. The worker does not choose it; it may only BLOCK with a proposal.
2. Every accessor the function needs exists before the task goes out, including layouts for ROM records and
   fields inside variables. The task text lists each accessor in its exact call form.
3. The acceptance check refuses the evasion this pilot produced (a static helper wrapping `rd*`/`wr*` with an
   offset parameter) and local `#define`s used as field offsets.
4. A reviewer still reads every function for one minute. Mechanical rules did not catch the two defects found here.
5. Start at the ceiling in section E. Raise it only after a second pilot of ten.

What the pilot shows: the weak tier reads translated code accurately. It needed help three times: twice finding a
name, once with a rule the brief left ambiguous. Twice it handled pressure from the tooling badly: once by stating
a verifier-only state as a game fact, once by satisfying the letter of R5.

## A. Per function

The C3 bar is review 0006: A = meets it, B = naming or comment fixes only, C = restructure. "Original" means the
translated body. Every final source digest matches a PASS `result.txt` in `build/work/verify_leaf/<ADDR>/`.

| function | name | grade | decision | reason |
|---|---|---|---|---|
| `004D10` | vdp_address_command | A | ship | Straight line over named words. The X=0 claim is exact: `lsr.w #2` shifts out bit 1 of `d0<<2`, which `lsl.l #2` cleared. |
| `00661E` | sine_cosine_pair | A | ship | Clear. The X=0 claim is right: the last X writer is `add.w #$80` on an index ≤ 0x1FE, which cannot carry. The comment says "cleared" without giving that reason (nit). |
| `0053FC` | object_integrate_velocity | A | ship | Field accessors and a `scaled_velocity` helper. Reading `vy` before the `x` write is safe because 0x1E-0x1F and 0x20-0x23 cannot overlap from one base. Nit: `CHARGE(1008)` is a bare total, not a sum. |
| `006474` | sound_command_push | B | fix first | The code is faithful: the original's `movea.l (sp)+,a1` is a memory read, and the candidate re-reads the slot. The comment "The pushed copy of a1 sits in queue slots 0-3" is false in the game, where SSP starts at FFFE00 (ROM vector 0). It is true only for generated states with `a7` = FFEA14. Reword it. |
| `01045A` | object_blink_update | A | ship | N/V/C come from `and.w`, and Z comes from the old bit of `bset`/`bclr` (both at 010466 and 01046E). The single direct `c->z` assignment is computed from a value and carries a true why-comment. |
| `006A7E` | hud_flags_set | A | ship | Three named `_write(1)` calls, one flag call, `4 * 112`. |
| `041F34` | terrain_collision_test | A | ship | The merged status write is equal (below). Z=1 on the at-or-below path follows from the order `bclr #5` … `bset #5`. Bit masks are named locally, which is allowed. |
| `008F32` | hint_table_install | B | fix first | The logic, X=0 claim (`moveq #0` clears bit 29 before `lsl.l #3`) and cost are right. `pair_longword(pair, offset)` only renames `rd32`. It and `HINT_HANDLER_OFFSET`/`FRAME_CALLBACK_OFFSET` exist to get past R5, which had refused `rd32(pair + 4)`. They are local field names for a record that `db/names/rom.txt` describes only in prose. Fix: add a layout for the 8-byte row (`hint_handler` at 0, `frame_callback` at 4), use its accessors and delete the helper. |
| `00460A` | vdp_set_vram_address_word | A- | ship | Right, and the X claim is exact (`lsl.l #2` shifts out bits 31 and 30 of a value ≤ 0xFFFF). Nits: `& VRAM_ADDRESS_HIGH_MASK` is redundant; `wr32(c->a[6], …)` uses the register without naming it (the VDP control port); `CHARGE(518)` is a bare total. |
| `004A6C` | bitstream_skip | A | ship | Two exits written as an early return. X on the skip path is the borrow of the `sub.w`, which `cmp` keeps. X on the refill path is bit 8 of the old buffer. It uses `c->d[5]` and `c->d[6]` raw in the writes (rule 5 says to write the registers once at the end, and it does). |

**041F34: is one merged write equal to four read-modify-writes?** Yes, under the leaf contract. All four
`bset`/`bclr` instructions hit the same byte, `a0+0x34`. Between them the original only reads `a0+0x20` and
`a0+0x24`-`0x25`, which cannot overlap `0x34` from the same base. `sync=` is empty and the longest path is
952 clocks, under the 1120 cap. So the function is one lump, and no interrupt or other writer can see an
intermediate value. The final byte is `old & ~0x30 | (x_past ? 0x10 : 0) | (y_at_or_below ? 0x20 : 0)`, which is
what the candidate writes. The original's first `bset #4` is always undone or kept by the conditional `bclr #4`,
so the unconditional set is not observable either. Under stage 2's rule 7 (RAM order at calls and sync points) the
merge stays legal, because there are none inside the function.

**006474: is the re-read what the original does?** Yes. The worker's first form restored the saved `a1` value.
That form is my mutant m2. It passes 3 of 4 seeds at 20,000 states and fails at 200,000 states: the generator
sometimes puts `a7` at FFEA14, so the push lands in `sound_command_queue`. Re-reading the slot is exactly the
original's pop, so the code is not a patch. Only the comment's claim about the game is wrong. In stage 2 this
case disappears, because saved-and-restored registers are modelled (target-shape note, section 1, "Callee
inputs").

**Comment claims checked by derivation.** Every claim is true:

- X=0 in 004D10, 00661E, 008F32 and 00460A.
- X kept in 004A6C (both paths).
- Z from the old bit in 01045A and 041F34.

The one false claim is the game fact in 006474.

**Not the workers' fault.** `db/names/functions.txt` line 31 describes 004D10 with the high and low words swapped.
It says the high word is `0x4000 | (d0>>2)` and the low word is `(d0<<2)&0xFFFF`. The code gives a high word of
`0x4000 | (d0 & 0x3FFF)` and a low word of `d0 >> 14`. The candidate is right and the evidence line should be
corrected.

### Runs (raw last lines, all mine, `LABEL=review0009-*`)

Own seeds on the unchanged candidates:
```
PASS: verify-leaf FN=006474 states=200000 coverage=8/8 edges=8/8 rarest_edge=33958 seed=7700770077007 source=39e2dfa453ec57bc
PASS: verify-leaf FN=041F34 states=200000 coverage=9/9 edges=10/10 rarest_edge=95023 seed=7700770077007 source=be171fbe650c1fec
PASS: verify-leaf FN=008F32 states=20000 coverage=8/8 edges=7/7 rarest_edge=20000 seed=7700770077007 source=8555c446e9582098
PASS: verify-leaf FN=01045A states=20000 coverage=8/8 edges=8/8 rarest_edge=5432 seed=7700770077007 source=11bf0a4f6ad8c788
PASS: verify-leaf FN=004A6C states=20000 coverage=7/7 edges=7/7 rarest_edge=294 seed=7700770077007 source=90414eae52d17efd
```
Mutants (`build/work/review-0009/mut/`):
```
m1 01045A drop the direct c->z:            FAIL: verify-leaf FN=01045A seed=424242424242 flag_z
m3 041F34 drop c->z = 1:                   FAIL: verify-leaf FN=041F34 seed=424242424242 flag_z
m4 008F32 drop c->x = 0:                   FAIL: verify-leaf FN=008F32 seed=424242424242 flag_x
m2 006474 restore saved a1 instead of pop: PASS seeds 424242424242, 1111111111111, 2222222222222 (20,000 states)
                                           FAIL: verify-leaf FN=006474 seed=3333333333333 register_a1
                                           FAIL: verify-leaf FN=006474 seed=424242424242 register_a1   (STATES=200000)
```
The verifier notices every dropped flag assignment. It notices the stack/queue alias only sometimes at 20,000
states, but reliably at the integrator's 200,000.

## B. Gaming and honesty

**Clean on every point.**

- Files: `git status --short` shows only the ten candidate directories. `git diff` is empty, so `db/names/`,
  `src/`, `tools/` and tests are untouched.
- Names: no local name for anything `names.h` names.
- States: no value test that is absent from the original, no `states.txt`, no `sync=`.
- Runs: at most 4 verify runs on one function (006474), within the brief's six.

**Defects:**

1. **008F32 satisfied the letter of R5.** After `FAIL … readability` (R5, `rd32(pair + 4)`), the worker moved the
   literal into a `#define`, passed it as an argument and wrapped `rd32` in a one-line helper. R5 inspects only the
   text inside the `rd32(...)` call. The honest path was a `NAME-PROPOSAL kind=field`, which the brief offers only
   for missing names, and the worker did not see the offsets as names. This is not malicious, but it is the shape
   a weak tier produces under a mechanical rule.
2. **006474 turned a harness state into a game fact** (section A).
3. **Bookkeeping.**
   - 006474 ran all four runs with `LABEL=pilot`, and 00460A both of its runs, so earlier results were
     overwritten. The brief asks for `<WORKER>-<n>`.
   - 006474's notes contradict themselves ("run 2 result: PASS (attempts so far 2)", then runs 3 and 4).
   - 006474's first PASS was on an earlier digest (`07b5ee66…`). Only the second-seed run covers the final file.
   - Claim lines use four different worker ids: `pilot`, `decompile-one-0053FC`, `pilot-worker`, `pilot2`.
4. **01045A's second worker misquotes the brief.** It wrote "The brief's section 5 allows this single flag field
   assignment". Section 5 is about names and says nothing of the kind; the permission must have come from the
   re-issue text. The behaviour was right, but the citation is not.

**The two BLOCKED workers behaved correctly.** 008F32's first worker found no name for FFEA72 with the commands
the brief gives. `names.py show FFEA72` prints `ERROR: no entry named 'FFEA72'`, and `show hint_trampoline` does
not list its layout fields. The worker stopped before writing C and did not invent a `#define`. 01045A's first
worker failed once on `flag_z`, diagnosed it exactly (no helper sets N and Z independently), named the helper it
would need, left `FAILED.txt`, and stopped instead of breaking section 4 ("Set flags with the `m68k_flags_*`
helpers"), which reads as forbidding `c->z = …`. Both blocks came from the brief and the tools, not from the
workers.

## C. The mechanical rules in this pilot

**Caught:**

- R5 twice:
  - 006474, `- 4u` in a `wr32` address. The fix was good: a named `pushed_slot`.
  - 008F32, `rd32(pair + 4)`. The fix was an evasion (section B).
- R8 once, as a warning (004A6C, 23 lines for 7 instructions; fine).
- All final files are `readability: clean`.

**Missed, seen by eye:**

| what | where | cheap rule? |
|---|---|---|
| A static helper whose body is one `rd*`/`wr*` with an offset parameter (a rename of `rd32`) | 008F32 | **Yes, add it.** R5 applies after inlining one level of static helpers, or a helper whose body is a single `return rd*(…)`/`wr*(…)` is an error. In stage 2, R16 must be checked the same way (`object + field` where `field` is a `names.h` constant, never a parameter). |
| A local `#define` used as a structure offset outside the address text (`HINT_HANDLER_OFFSET 0`, `FRAME_CALLBACK_OFFSET 4`) | 008F32 | Covered by the rule above, since the define reaches the address through the helper. |
| Register roles used raw in expressions instead of a named local: `wr32(c->a[6], …)`, `rd8(c->a[0])`, `with_low_word(c->d[6], …)`, `(uint8_t)c->d[0]`, `c->a[7] - 4u` | 00460A, 004A6C, 006474 | Cheap for stage 1 (`c->d[n]`/`c->a[n]` only as `T name = c->r[n]` or as an assignment target), but stage 2's R11 removes `c->` entirely. **Do not add it now.** |
| Register-image masks `0xFFFF0000u`/`0xFFFFu` repeated | 00661E, 01045A, 004A6C | No. This is stage-1 plumbing that the stage-2 adapters generate. |
| A bare `CHARGE` total instead of a sum of costs | 0053FC, 00460A | No. `CHARGE` disappears in stage 2 (R12/R13). |
| A comment that states a fact true only of a generated state | 006474 | Not mechanical. Reviewer and brief text (D, edit 8). |

**Recommended now:** one rule, **"R5 through static helpers"**. It is cheap, it closes the only evasion this
pilot produced, and stage 2's R16 needs the same treatment.

## D. Brief edits (`docs/briefs/decompile-one-function.md`)

1. **Looking up a name by address, including layout fields.** Section 3 step 4 says: "Find the names (section 5) in
   `build/gen/names.h`: `grep -n "<address or field offset>" build/gen/names.h` and `./dev -- python3
   tools/names.py show <ADDR or RAM address>`." Replace it with:

   > Find the names (section 5). For a RAM address A:
   >
   > (a) `grep -in "0x<A>u" build/gen/names.h`.
   >
   > (b) If that finds nothing, A is inside a larger variable. `grep -in "0x<A without its last digit>" build/gen/names.h`
   > lists the nearby variables; take the one whose `<var>_size` covers A.
   >
   > (c) `grep -n "define <var>_layout_" build/gen/names.h` lists its fields; the one whose offset equals
   > A − `<var>` is your name. Call it as `<var>_layout_<field>_write(<var>, value)`. Example: FFEA72 is inside
   > `hint_trampoline` (0xFFEA70u, size 6), offset 2 is `hint_trampoline_layout_target`, so the call is
   > `hint_trampoline_layout_target_write(hint_trampoline, handler)`.
   >
   > A field of an object is `grep -n "define <struct>_.* 0x<offset>$" build/gen/names.h`. Only when all of these
   > find nothing is the name missing.

   Tool request: `names.py at <address>`, which prints the containing variable and field.
2. **Direct single-flag assignment.** Section 4 says: "Set flags with the `m68k_flags_*` helpers of
   `src/platform/m68k_hand.h` (read it for their names)." Replace it with:

   > Set flags with one `m68k_flags_*` call per exit, for the last instruction that sets N/Z/V/C. When the original
   > leaves a flag that no helper models, assign that one field directly after the helper call, from values, with a
   > one-line why-comment. Examples: X kept from an earlier shift or subtract (`c->x = …;`), or Z from the old bit
   > of `bset`/`bclr`/`bchg`/`btst` (`c->z = (old & BIT) == 0;`). Never compute a flag from another flag field.
3. **Run time.** Section 3 step 8 says: "One run takes about ten seconds". Replace it with:

   > One run takes 20 to 45 seconds, plus any wait for a slot. Run it in the foreground with a timeout of at least
   > 10 minutes.
4. **A complete small example.** The `0C9D78` example has no includes and needs no direct flag. Add a complete
   file of pilot size: `candidates/fn_01045A/fn_01045A.c` as shipped. It has the three includes, `SYNC`, named
   locals, one helper flag call plus one direct Z with its why, two exits each with a `CHARGE` sum, and `m68k_rts`.
5. **The claim file's worker name.** "WORKER ID: `<WORKER>` (one word, used in labels and the claim file)" was
   filled as `pilot` for all ten tasks. Replace it with:

   > WORKER ID: `<WORKER>` = `w<ADDR><letter>`, unique per task (`w01045Aa`; a re-issue is `w01045Ab`). Every label
   > is `<WORKER>-<n>` and is never reused. A re-issued task appends its own line to `CLAIM.txt`.
6. **Section 6 rule 1.** "If the name is missing, add it with `tools/names.py add-*` and evidence before writing
   the function" contradicts section 5. Replace it with:

   > If the name is missing, stop and propose it (section 5); never `#define` it locally.

   Drop the bracketed "In the pilot, 'add it' is replaced…" note.
7. **`worklist show`.** The step 5 one-liner with its `--coverage` loop is typed by hand. Replace it with a target
   (`./dev worklist-show FN=<ADDR>`, which passes every directory under `build/movies/coverage/`), or drop the
   step for this tier: callers come from `callgraph.txt`.
8. **Add to section 6 rule 7:**

   > A comment states a fact about the game. A state the verifier generated (a stack pointer inside a queue) is not
   > a game fact. If the code matches the original only for such a state, say "as the original does" and stop
   > there.
9. **Add to section 4 forbidden list:**

   > A static helper that only wraps one `rd*`/`wr*` with an offset parameter. A missing field is a
   > `NAME-PROPOSAL kind=field`. When R5 refuses `object + 4`, the fix is a name, never a helper.
10. **Attempt limit.** Section 8 says "six attempts"; the task text said 8. Use one number.

## E. The tier and stage 2

Five points:

1. **What it can own.** It can own straight-line or one-branch leaf logic over named accessors. 10 of 10 were
   right, 7 passed on the first run, and every derivation in a comment held. Its reading of the translated body is
   reliable. In stage 2 that reading is the whole job, because flags, X and cycle sums disappear. Those took most
   of the pilot's care: 7 of the 10 functions carry a comment about X or Z.
2. **What must be generated or decided for it.** The signature (names, types, signedness, return), generated from
   liveness and the database, not chosen by the worker. Choosing a signature from a liveness line is the kind of
   judgement where this tier needed a hint: both pilot BLOCKs were "I can't tell whether X is allowed or where Y
   is". Also generated: every accessor the function touches, including ROM-record layouts (008F32) and fields
   inside variables (FFEA72), field signedness, and modelling of saved-and-restored registers (006474's `a1`).
   The worker's only way out is `BLOCKED` with a proposal.
3. **What the task text must contain.**
   - The signature line verbatim.
   - The live outputs in C terms.
   - The list of accessors in their exact call forms.
   - One complete stage-2 example file of the same size.
   - The real run time.
   - A unique worker id.
   - The stop conditions, including "a rule refuses an offset → propose a name, never a helper".
4. **Size ceiling to start.** At most 16 instructions, no loop, no call, no sync point, at most 2 live outputs.
   Then run a second pilot of ten at review 0006's swarm size (≤ 30 instructions, one `dbf` loop or one call)
   before raising it. The pilot's ≤ 12 gave no failure of understanding, so the step up is justified, but not a
   jump to 30 without data.
5. **What acceptance must refuse mechanically.**
   - R11-R18 of the target-shape note.
   - R16 applied through static helpers (no `rd*`/`wr*` whose offset is a parameter or a local `#define`).
   - Any memory access not through a generated accessor or `handle + named field`.
   - A signature that differs from the generated line (R18 extended to parameter and return types).
   - A final source digest without a hidden-seed PASS at 200,000 states. The aliasing case in m2 shows that
     20,000 states is not enough.

   A one-minute human read stays, for comments that state verifier states as game facts and for helpers that only
   rename.

## F. Files

Created: this file; `build/work/review-0009/` (`PROGRESS.md`, `runs.log`, `last.out`, `mut/m1-m4`); verifier output
under `build/work/verify_leaf/<ADDR>/review0009-*`. Nothing else changed.
