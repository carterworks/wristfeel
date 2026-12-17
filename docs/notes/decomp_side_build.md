# The decompiled side build (`build/ristar-decomp`)

Superseded by `docs/notes/side_build.md`: this note assumes typed functions under `src/game/decomp/` and tools that are not in the tree; the decompiled build as delivered keeps hand-written functions under `src/game/hand/` and links them only into `build/ristar-decomp*` (`docs/notes/side_build.md`). Nothing else in this note changes.

Status: design note, revision 1d, 2026-12-10. Revised after review 0014 (`docs/reviews/0014-decomp-side-build.md`,
ADOPT WITH CHANGES): its 4 must-fix and 10 should-fix findings are folded in; section 10 maps them. Reading and
light read-only scripts only; nothing was built for it. The implementation follows it, starting from main after
integration pass 0021n has landed the timing fix.

This note follows the coordinator's re-sequencing:
- the exact build stays the pure translation plus today's two exact functions, `fn_0044AE` and `fn_0C8DC0`;
- the quiet-call proof of concept in `stage2_exact_timing.md` is parked until the owner chooses;
- a side build that is never what `./play` runs collects hand-written functions under its own, weaker standard.

Line references marked (TF) are to the timing-fix worktree, whose runtime 0021n lands. (LV) marks the
leaf-verifier worktree. Function counts come from LV `build/gen/functions.json`, `build/analysis/callgraph.json`
and `build/gen/liveness.txt`: 5,202 functions and 470,828 per-function bytes. `worklist-summary`'s 5,298 counts
differently.

## 0. Summary

- **What it is.**
  - A worker writes a typed C function with no `struct cpu`, no flags, no time and no addresses, plus a one-file
    signature.
  - The translator generates a plain adapter between the 68000 calling convention and that function. The adapter
    charges a generated cost; there are no shadows and no fallbacks in the side binaries.
  - Only the side binaries link these adapters. They are built from their own generated directory,
    `build/gen-decomp/`, so the exact build's generated files never depend on the decomp list.
  - The exact binaries' replacement list is frozen and guarded.
- **Its standard, named "decomp side standard".** It is weaker than the exact one and stated as such in STATUS:
  1. every function in it passes the leaf verifier with a hidden seed, under `CONTRACT=decomp`;
  2. in-game comparison: every function matches its translation on every call of the **exact game's**
     trajectory, on every movie (`DRIVE=translation`, section 6). This is required before any cheaper-tier
     function is listed;
  3. every decomp-listed function is in the liveness poison set, and `check-liveness` passes;
  4. every movie runs to its last frame with no trap and no hang (watchdog).

  Each pass also appends a measurement per movie: the first frame whose picture differs from the exact build, and
  the number of equal frames. That measurement is not a gate.
- **Logic and timing are separated.** A mismatch with `DRIVE=translation` is logic, because the trajectory is the
  exact game's. A drift with a clean `DRIVE=translation` is timing, and `CHARGE=measured` shows how much of it the
  cost model causes.
- **Beyond leaves.** Four verifier steps take it from about 850 leaves to 5,015 of 5,202 functions (95.1% of
  bytes) as an upper bound. The step-1 figure is honestly **294 to 2,492** until measured (7.3). The other 187
  functions stay translated, as do polling loops.

## 1. Is there any reason left to build the quiet call?

Suppose the owner picks "both builds", with the exact build staying the pure translation. Then no technical
reason is left. The quiet call never removes the translation from the exact build: the translated body still
decides every call's path and time, and runs in full on fallback calls. It only makes hand-written code execute
on some calls of `./play`, at about twice the per-call cost, with no difference anyone can observe.

Its one technical by-product is evidence about hand-written bodies on the exact game's trajectory.
`DRIVE=translation` (section 6) gives exactly that in a check binary, without any timing prediction. Review 0014
agrees. The one remaining reason is presentational: being able to say that the shipped exact game runs
hand-written code. That is the owner's choice (end state A). The parked design stays the answer if they make it.

## 2. The adapter generator (A)

### 2.1 Input: the typed function and its signature

Each function has a directory `src/game/decomp/fn_XXXXXX/`. It is a new directory, separate from
`src/game/hand/`, which keeps the exact build's stage-1 files. The directory holds:

- `fn_XXXXXX.c`: one non-static function named with the database name of its address (rule R18), plus static
  helpers. Memory is reached through the `names.h` accessors.
- `fn_XXXXXX.sig`, the signature:

```
function object_step_against_motion
in     a0     object_slot  object
out    d0.l   int8_t       return
```

Syntax:
- `in LOC CTYPE NAME`, `out LOC CTYPE NAME` and `inout LOC CTYPE NAME`.
- LOC is a data register with a width (`d0.b`, `d0.w`, `d0.l`), an address register (`a0`..`a6`, always `.l`),
  or a flag (`X N Z V C`, CTYPE `bool`).
- CTYPE is `int8_t`, `uint8_t`, `int16_t`, `uint16_t`, `int32_t`, `uint32_t`, `bool`, or a handle type from
  `src/game/decomp/types.h`.
  - A handle carries **all 32 bits** of the register. The game holds RAM pointers as `0xFFFFxxxx`, and the
    verifier seeds that form on purpose.
  - Only the accessors mask to 24 bits (S4). A function that returns a modified pointer, or compares two
    pointers, therefore needs no masking tricks.
- At most one `out` is named `return`; it is the C return value. Any other `out` is a pointer parameter the
  function must write on every path.
- An `inout` is a pointer parameter **preloaded with the entry value**. It is written back at the declared width,
  so a path that does not touch it returns the entry value.
- The generated prototype goes to `build/gen-decomp/decomp.h`.

The meaning of a location's width:
- an input takes the low `.b`/`.w`/`.l` bits, converted to CTYPE (signed types sign-extend);
- an output writes only the low byte, the low word or all 32 bits, converted from CTYPE by its signedness. The
  rest of the register keeps its entry value.

**Where a signature comes from (M1).** `./dev decomp-sig-propose FN=X` writes a draft from three sets that
`tools/liveness.py` computes:
- **live-in** = `live_in(F, live_out[F])`, the locations read before written *given what is live at the exit*.
  This is not GEN, which assumes nothing is live at the exit (LV `liveness.py:786-807`).
- **live outputs** = live-out ∩ may-write.
- **KILL** = written on every path to every exit.

Each location gets one item:
- `in`: in live-in and not a live output;
- `out`: a live output that is in KILL;
- `inout`: a live output that is not in KILL. It is written on some paths, so the others must pass the entry
  value through.

In 149 of the 850 leaves (93 with known context) at least one location is `inout`. Examples are `005176` (815
callers: `d0:FFFF0000`, `X`) and `005050`.

The checker refuses:
- a `.sig` whose locations differ from the draft's;
- an `out` where `inout` is required.

The worker only renames and chooses types.

**What liveness must provide.** `liveness.txt` gains a `gen=` column and an `inout=` column (`liveness.md`, "What
steps 2 and 3 need", already asks for them). That is a change to LV's `tools/liveness.py`, made after its step 1
lands (section 9).

**Dead outputs.** Liveness mode is in LV step 1, and the side build waits for it.
- Dead registers and flags are never in a signature, and the adapter leaves them at their entry values.
- The verifier compares live state only (`LIVE=1`).
- The mask itself is tested by M2's poison set (5.1).

**Unknown context.** A function whose context is unknown has every written location live. Its signature lists
them all, with `inout` where needed. That is wide, not wrong.

### 2.2 Output: generated C in `build/gen-decomp/`

`tools/decomp_sig.py` (new) writes two forms of each adapter.

The **game form** goes into `wrap_decomp.c`, the one the side binaries link. For 015FC8:

```c
void fn_015FC8(struct cpu *c)
{
  SYNC(0x015FC8);
  DECOMP_ENTER(0x015FC8);
  int8_t result = object_step_against_motion((object_slot)c->a[0]);
  c->d[0] = (uint32_t)(int32_t)result;
  DECOMP_LEAVE();
  CHARGE(420);
  m68k_rts(c);
}
```

How the game form behaves:
- Translated callers call `fn_015FC8(c)` as today.
- The entry `SYNC` is a real instruction boundary.
- The typed body runs without boundaries. This is why polling loops stay translated (M4).
- `DECOMP_ENTER` and `DECOMP_LEAVE` record the function being run, for the watchdog (5.2).
- `CHARGE` takes the generated cost (section 3).
- `m68k_rts` pops the return address (`m68k_hand.h:259-264` (TF)).

The **check form** goes into `wrap_decomp_check.c`: `decomp_check_X(const struct cpu *entry, struct cpu *out)`.
- It unpacks `entry`, calls the typed function, and packs the result into `out`.
- It has no `SYNC`, no `CHARGE` and no return.
- It is the interface the shadow comparison (section 6) and the verifier (step 3) call. Both therefore test the
  same generated packing as the game form.

**Rule 5.** Everything is decided when the file is generated: the signature, the cost literal and the entry
address. The adapter reads no ROM or opcode bytes at run time.

### 2.3 What it reuses, replaces, or leaves alone

| existing piece | under the side build |
|---|---|
| `src/game/replacements.txt` | the **exact** list. It is frozen at `FFEA70 ram_FFEA70`, `0044AE`, `0C8DC0`, and guarded (4.3) |
| `src/game/decomp/functions.txt` | **new**: the decomp list, `ADDRESS NAME` per line. It has no `sync=` field, and translate refuses one. An address may be in only one list |
| `build/gen/` | **unchanged by the decomp list** (S2): it is translated from `replacements.txt` alone, as today |
| `build/gen-decomp/` | **new**: for each `gen_NNN.c` that defines a decomp-listed function, a copy in which that body is named `orig_X`; plus `wrap_decomp.c`, `wrap_decomp_check.c` and `decomp.h` |
| `program.py` `name_of`, `game_wrapper_code` (TF `:283-284`, `:401-409`) | reused for the copies in `gen-decomp`. The exact path is unchanged |
| `tools/hand_accept.py` | reused with `--list decomp`. `accepted.txt` records digests of the `.c`, the `.sig`, both adapter forms, `orig_X`, the liveness line and the verifier lines |
| `CHARGE` form of `hand_0044AE`, `hand_0C8DC0` | unchanged and exact. The side build links them too |
| `names.py` | a decomp-listed address gets no `#define name fn_XXXXXX`. This fails safe: an exact hand file using such a name stops compiling |
| `record_wrapper_code`, `record_all` (TF `translate.py:271-275`) | untouched. They read `build/gen` paths only (S1) |

**Reconciliation with `decompile_target_shape.md`.**

These parts **stand**:
- the stage-2 shape;
- a signature as the single source of the calling convention;
- generated adapters;
- the `names.py` change (T2);
- liveness masks (T1, `tools/liveness.py`);
- rules R11-R12 and R14-R18, with R13 as a readability-review item;
- "the stage is computed, not declared";
- the weak tier's inputs.

These parts are **superseded**:
- **Exact time and the machine shadow in shipped code.** Side-build time is a generated cost (section 3). Shadows
  exist only in the check binary (section 6).
- **Recommendation 7, the owner decision about shadows in the shipped game.** It is moot.
- **Lumps, the 1,120-clock cap, deferred entries and `sync_point()` in typed code.** None exist. Typed code never
  waits (M4).
- **`__LINE__` return-address tables.** Replaced by 7.2.
- **"Convert the 9 shipped functions and 35 candidates".** The exact list keeps its two. A pilot batch, in its own
  pass, proves the chain (section 9).
- **Where the signature lives.** It is now a `.sig` file per function.
- **Signature inputs from GEN.** They now come from live-in, with `inout` (M1).

## 3. Approximate cost (B)

**Choice (S3).**
- **Executed functions:** the constant is the function's **measured mean cost per call**. It comes from the exact
  build's `ristar-trace` with `TRACE_CYCLES=1` over all movies: the cycles at the return minus the cycles at the
  entry.
  - The table goes to `build/decomp/costs.txt`, written by `./dev decomp-costs`. It is regenerated when the
    translation or the movies change.
  - Addresses and cycle counts are not ROM content, but the table stays in `build/` because it is generated.
- **Functions no movie executes:** the midpoint of the cheapest and the most expensive acyclic entry-to-exit path,
  with each loop body counted once.
  - For 015FC8 that is 420, the midpoint of 350 and 490 (`decompile_target_shape.md` 2.1).
  - The midpoint is low for loops and for data-dependent extras: 157 of 850 leaves have a loop and 245 have extras.
    That is why measured means come first.
- **Before `decomp-costs` exists:** the midpoint for everything. It is not a blocker. The pilot pass shows which
  model is needed.

The worker never sees the number.

**Measured to know it is good enough:**
- `cost_error` per movie, computed as `Σ |constant − actual| / Σ actual` over replaced calls;
- the `CHARGE=measured` mode (section 6), which charges the shadow's exact path cost for each call.

If `CHARGE=measured` does not substantially shrink a movie's drift, the cost model is not the cause.

## 4. The build (C)

### 4.1 Objects

Translate writes `build/gen/` exactly as today, from `replacements.txt`. In a second step,
`tools/decomp_gen.py` (new) reads `functions.txt` and writes `build/gen-decomp/`:
- the renamed copies of the units that hold listed functions;
- both adapter forms and `decomp.h`.

That second step is cheap: re-emitting a handful of units. The exact objects never depend on the decomp list.

| binary | gen objects | decomp objects | hand objects |
|---|---|---|---|
| `build/ristar`, `ristar-headless`, `ristar-trace`, `nohand/*`, `ristar-trace-defer`, web (exact) | `build/gen/*` | none | exact list |
| `build/ristar-decomp` (SDL), `build/ristar-decomp-headless` | `build/gen/*` minus the copied units | `gen-decomp/gen_*.o`, `wrap_decomp.o`, `decomp_watchdog.o` | exact list + `src/game/decomp/*` |
| `build/ristar-decomp-check` (section 6) | as the decomp row | + `wrap_decomp_check.o`, `shadow_*.o`, `decomp_check.o` | as above; the typed objects built with `-DM68K_BUS_EXTERN` |

Other points:
- `DECOMP_ONLY=<file>` writes `wrap_decomp.c` with game-form adapters for a subset, and `fn_X → musttail orig_X`
  for the rest. A bisect step is then one small compile and a link (5.4).
- **Inventory of `build/gen` consumers (S1).** These all read `build/gen` only, so the decomp list cannot reach
  them:
  - web (`mk/web.mk:30`, `WEB_GEN_OBJS` from `GAME_GEN_SRCS`);
  - the liveness poison build (LV `mk/liveness.mk:2-5`, which copies `build/gen/*.c`);
  - `record_all` (TF `translate.py:271-275`);
  - the no-hand and deferral builds.

  Step 1's check asserts it, below.

### 4.2 Files

- `mk/decomp.mk` (new): targets `decomp` (the decomp binaries; heavy), `check-decomp`, `decomp-accept`,
  `decomp-accept-batch`, `decomp-costs`.
- `mk/decomp_check.mk` (new, separate so that a second worker can own it): `decomp-check` (the check binary) and
  `check-decomp-shadow`.
- `mk/game.mk` only includes the two.
- `./play`, web and the exact rules are unchanged.

### 4.3 Guards that the exact build contains none of it

1. **`check-exact-list`** (new, in `check-game-objects`). `src/game/replacements.txt` must equal the committed
   fixture `tests/decomp/exact_replacements.txt`. Changing either needs the integrator and an owner decision.
2. **`check-game-objects`, extended** (`tools/check_game_objects.sh`):
   - no exact binary links an object from `src/game/decomp/` or `build/gen-decomp/`;
   - no exact binary defines a symbol declared in `decomp.h` (`nm`);
   - no file under `build/gen/` defines `orig_X` for a decomp-listed X;
   - no file outside `build/gen-decomp/` and `src/game/decomp/` includes `decomp.h` or `types.h` (grep);
   - the decomp binaries get the existing oracle check.
3. **`check-deferral-empty`**, unchanged.
4. **Exact objects are byte-identical across a decomp-only pass (S2).** `check-decomp` records the digests of
   `build/gen/*.c` and compares them with the previous pass when only `functions.txt` and `src/game/decomp/`
   changed. Then the exact-side checks (`check-movies`, `check-timing-lead`, `trace-compare`) need not rerun on a
   decomp-only pass.
5. **`check-decomp EMPTY=1`.** With an empty decomp list, the decomp binary equals the exact build frame for frame
   on every movie. This is the wiring self-test.

## 5. Acceptance and the report (D)

### 5.1 Commands a decomp pass runs (the integrator; heavy steps one at a time)

```
./dev decomp-accept-batch LIST=build/work/<pass>/decomp_rows.txt   # per function: decomp-verify (LIVE=1,
                                                                    # CONTRACT=decomp, hidden seed, O2 and
                                                                    # sanitizer builds), sig check, lint, digests
./dev decomp                  # gen-decomp, the decomp binaries
./dev decomp-check            # the check binary
./dev check-game-objects      # includes check-exact-list
./dev check-deferral-empty
./dev check-liveness POISON_EXTRA=src/game/decomp/functions.txt   # M2: every listed function poisoned
./dev check-decomp-shadow     # DRIVE=translation: frame-identical to exact; mismatches=0 on every movie
./dev check-decomp            # every movie, sound configuration; watchdog; appends the report rows
```

Notes:
- A pass that changed `build/gen` (a translator or database change) also runs `./dev translate`, `./dev build`,
  `check-movies`, `check-timing-lead` and `trace-compare`. A decomp-only pass does not (4.3 point 4).
- `check-liveness` runs on every decomp pass, and whenever the digest of `liveness.txt` changes. `accepted.txt`
  records the liveness line, so the change is visible (M2).

### 5.2 The standard and the report

**Gate.**
- **`check-decomp-shadow`** with `DRIVE=translation` (section 6). The run must be frame-identical to the exact
  `ristar-headless` on every movie, and show `mismatches=0`. It also fails on `skipped_hw > 0` for any listed
  function (S5).
- **`check-liveness`** with the poison set ⊇ the decomp list (M2).
- **`check-decomp`.** Every movie in `movies/` runs all `# frames:` frames on `ristar-decomp-headless`, in the
  **sound configuration only**, with no trap and no hang.
  - Sound only, because that is the game as played, and end state B is about it. The held configuration doubles
    the time and was a test aid for exact comparison.
  - **Watchdog (M4).** `check-decomp` runs each movie under a wall-clock limit of
    `60 s + frames / 100 s` (the exact build runs about 600 frames per second). The decomp binaries link
    `decomp_watchdog.o`. On `SIGALRM` it prints the last `insn_pc` and the function inside `DECOMP_ENTER`, and the
    process exits. The check then ends in `FAIL: check-decomp <movie> hang in <function or pc>`. No process
    outlives the check (AGENTS rule 14).

**Report: per movie, per pass** (`logs/decomp/movies.tsv`, appended):

| pass | movie | frames | ran_to_end | trap or hang (first line) | first_picture_difference | equal_frames | same_place | measured_charge_first_difference | cost_error |
|---|---|---|---|---|---|---|---|---|---|

- `first_picture_difference` and `equal_frames` compare the frame-buffer column with the exact build.
- `same_place` compares a few named RAM variables (game mode, round, act; from `db/names`) at the last frame.
- `measured_charge_first_difference` is the same picture comparison under `CHARGE=measured`.
- These columns are reported, not gated.

**Per pass** (`logs/decomp/passes.tsv`, appended):

| pass | functions | bytes | bytes % | executed share (low, high) | movies ran_to_end | shadow compared / mismatches | poisoned |
|---|---|---|---|---|---|---|---|

**Executed share.** It is measured in the exact build.
1. `tools/movie_coverage.py measure --counts` keeps a per-PC instruction count from `ristar-trace --trace-dump`.
2. *Low* = count at instruction starts owned only by listed functions ÷ all 68000 instructions executed.
3. *High* = count at instruction starts owned by any listed function ÷ the same total. The two differ because of
   shared tails.

**Not blocking the first passes:** the executed share, `cost_error` and the worklist ordering.

**The sentence for STATUS:**

> The decompiled side build (`build/ristar-decomp`) is accepted by its own, weaker standard, the decomp side
> standard: every function in it is equal to its translation on generated states (the leaf verifier, hidden
> seed) and on every call of the exact game's trajectory in every movie (the in-game comparison), its liveness
> masks pass the poisoned build, and every movie runs to its last frame without a trap or a hang. It is not
> frame-identical to the reference or to the exact build: its timing is approximate, and how soon each movie's
> picture departs from the exact build is a measurement, not a requirement. `./play` runs the exact build, which
> is the reference standard.

### 5.3 Why the gate is no stronger

The logic-frame state standard of end state B is not built now. `DRIVE=translation` already makes every logic
error in a listed function visible on the exact trajectory. What is left is timing, which is measured.

### 5.4 When something fails

1. **A `DRIVE=translation` mismatch** is a logic bug.
   - The dump names the function, the frame and the state.
   - The function is withdrawn, the state becomes a verifier fixture, and the gap goes to the verifier owner.
   - No bisect is needed: the comparison is per call.
2. **`check-liveness` fails on a listed function.** The mask is wrong. The function is withdrawn, and the
   liveness owner gets the finding.
3. **A hang.** The watchdog names the function, which is withdrawn. If it was a polling loop the eligibility rule
   missed, the rule is fixed (section 8).
4. **A trap with a clean `DRIVE=translation`.**
   - Inside typed code or an adapter: withdraw that function and add a verifier fixture.
   - `UNKNOWN TARGET` or another trap in translated code: this is the drifted game reaching code the analysis has
     not seen. It goes to the analysis database as a finding (rule 13). It is **not** a reason to withdraw a
     function.

   The movie's gate is then held open with the finding logged until the database is fixed. The integrator
   decides whether the pass lands.
5. **Drift (reported, not gated).** It is labelled "timing" only when `DRIVE=translation` is clean.
   `CHARGE=measured` then shows how much the cost model contributes.
6. **Bisect.** Use `DECOMP_ONLY` with `DRIVE=typed` only for hangs or traps that do not name a function.
   - Timing effects are not monotone, so a bisect may find no single culprit. If none reproduces the failure,
     the batch is withdrawn as an interaction and logged.
   - Cost: log2(100) ≈ 7 steps × (compile `wrap_decomp.c`, link, run ≤ 20,520 frames at about 600 fps), about
     8-10 minutes (S7).

## 6. In-game shadow comparison (E)

**What.** `build/ristar-decomp-check` runs the game with every listed function in check form. On each call:
1. Copy the CPU state. That is `struct cpu`: `d`, `a`, the five flags, `s`, `usp`, `pending`; about 150 bytes.
   No RAM is copied.
2. Run `shadow_X` on the copy, with its stores going to an overlay. This gives the translation's result and its
   path cost (`INSN` adds it to a local).
3. Run `decomp_check_X` (2.2) on a second copy. The typed object is built with `-DM68K_BUS_EXTERN`, so its
   `rd*`/`wr*` go to a second overlay through logging out-of-line functions.

   Both loads read their overlay, then live memory, which neither side has changed.
4. Compare the two results.
5. Then **drive** the game with one side:

| mode | what drives the game | time charged | what it proves |
|---|---|---|---|
| `DRIVE=translation` (the gate) | `musttail orig_X`, the real translated body: exact, with syncs | its own | the binary is the exact build, so it must be frame-identical to `ristar-headless`; every typed function is compared on every call of the exact trajectory; any mismatch is logic |
| `DRIVE=typed` | the game-form adapter | the constant | the side build itself, with comparisons on its own trajectory |
| `DRIVE=typed CHARGE=measured` | the game-form adapter | the shadow's path cost for this call | isolates the cost model's share of the drift |

The mode is set by a command-line option, so one binary serves all three.

`DRIVE=translation` is refuted as an instrument if it is not frame-identical to `ristar-headless`. That would
mean the check wrapper leaks state, for example a load with a side effect. Section 4.3 point 5 is the same test
for the plain decomp binary.

**`shadow_X`** is the translated body compiled a second time under a check macro set. It uses the technique of
the verifier's `emit_original` (`tools/verify_leaf.py:2165` (TF)). `tools/m68k/shadow.py` emits it from the
`gen-decomp` copies.
- `INSN` adds the cost to a local and never syncs or traces.
- The overlay follows the bus: byte-granular; RAM keyed on `addr & 0xFFFF`; ROM stores dropped; a word at FFFF
  wraps; 32-bit accesses as two halves.
- **An access outside ROM and RAM aborts before reaching the live bus** (S5). VDP and Z80 reads have side effects.
  The typed side's logging bus applies the same rule.
- `m68k_trap` and `m68k_trap_unknown` are redirected to the abort in the shadow's compile. In the game they exit
  the process (DESIGN 5).

**Compare.**
- Live registers and live flags, from the liveness mask.
- The final value of every byte either side wrote, with RAM mirrors normalised (`E0xxxx` and `FFxxxx` to
  `addr & 0xFFFF`). The stack below the entry A7 is excluded.
- Order is not compared: typed code has no boundary inside it.
- **Dead locations that differ are counted per function** and reported (M2). They do not fail the check. They
  show where a wrong mask would bite.

**Per function:**
- `skipped_hw > 0` is a **failure** of that function (S5). Its `hw=unknown` accesses are real and untested, so it
  is withdrawn and stays translated.
- `skipped_trap` (a divide by zero on both sides, for instance) is counted.
- Overlay overflow is counted, and the capacity is reported.

**Output.** Per movie: calls, compared, skipped by reason, mismatches, and dead-location differences per function.
A mismatch dump goes to `build/decomp/shadow/<movie>/`. The last line is
`PASS: check-decomp-shadow drive=translation movies=<n> frames_equal=<n>/<n> compared=<n> mismatches=0`.

**Size and cost.**
- About 3 times a translated call, for listed functions only. `DRIVE=translation` runs the shadow, the typed
  function and then the real body.
- Implementation: about 3-4 worker-days. It can start once step 2 has fixed the check-form interface and
  `gen-decomp`.

**In the gate before any cheaper-tier function is listed.** The cheaper tier may write and self-verify from the
day steps 1-4 land. Nothing of theirs enters `functions.txt` until `check-decomp-shadow` with
`DRIVE=translation` is in the gate. The pilot pass may precede it.

## 7. Past leaves (F)

### 7.1 What the verifier needs, option by option

**Prerequisite for every non-leaf step:** liveness must model hand-written callers (`liveness.md` S11). A typed
caller's live-out at a call site must come from the typed code's actual reads, not from the translated caller's
(M2).

| option | what must be built | size | verdict |
|---|---|---|---|
| **callee tree run as translation inside the harness** | `emit_original` for the callee closure; a generated call stub from typed code to `fn_Y` that, in the harness, calls `orig_Y`; both sides run the same translated callee | about a week | **first** |
| bottom-up order (callees already verified) | nothing for evidence: a verified callee equals its translation. It matters only for native typed-to-typed calls without a stub | small, after row 1 | a later readability step |
| **call events** for callees not runnable in the harness | the harness records each call (callee, live inputs, a hash of RAM) and answers it with **seeded register values and seeded writes over the callee's may-write memory** (S6), identical on both sides; call sequences must be equal. This is sound modulo every callee behaviour, with no callee contract. The cost is the valid-state rate (garbage pointers become invalid states) | about a week | **second** |
| in-game shadow comparison as primary evidence | for a non-leaf, the shadow would run callees on a copy, and they reach hardware | none | secondary evidence |
| **indirect calls and computed jumps** | events keyed by the target address, which typed code computes from a named table through a generated `call_indirect(target)` | small, after call events | **third** |
| **own hardware accesses** | a platform interface for ports (stage 3), plus harness I/O events: writes recorded with order, reads answered with seeded values, a fuel bound for polls | a design of its own, then about a week | **fourth** |
| interrupt handlers, decoder job, A7 or return-address irregular, SR writes, RAM code, `rte`/`trap` exits, **polling loops** | each needs its own model | a design of its own each | **stay translated** |

Two kinds of exit need handling:
- **Tail exits** are tail events (`m68k_tail`) in the stubs.
- **Functions that never return** stay translated.

### 7.2 Call stubs (typed code → translated callee)

A stub is generated per (caller, callee) pair.
- It sets the callee's live-in from its arguments and pushes the return address of the original's first site for
  that pair.
- It calls `fn_Y(&g_cpu)` through `m68k_call` and reads the callee's live outputs.
- If `m68k_call` reports an abandoned frame, it traps (rule 13).

Which site's address is pushed does not matter: a regular callee's `rts` returns to whatever was pushed
(`m68k_hand.h:266-280` (TF)). Callees that read or move their return address are refused when the stub is
generated.

### 7.3 Unlocking table

Every row includes the rows above it. Counts from this note's script, with review 0014's independent recount in
brackets. The recount treats a self "tail" edge as a loop, which gives one leaf more per such function (S10).

| step | rule | functions | non-leaves | bytes (% of 470,828) | executed in idle or level1 |
|---|---|---|---|---|---|
| 0 | leaves, `hw` not `yes`, non-hard, shared tails allowed | 845 [850] | 0 | 40,834 [41,100] (8.7%) | 174 |
| 1 | + direct calls whose whole callee tree is harness-runnable | 2,492 [2,495] | 1,647 | 170,622 (36.2%) | 265 |
| 2 | + direct calls to any callee (call events) | 3,798 [3,804] | 2,953 | 328,288 (69.7%) | 475 |
| 3 | + indirect calls and computed jumps | 4,505 [4,502] | 3,653 | 381,808 (81.1%) | 573 |
| 4 | + own hardware accesses | 5,015 | 4,099 | 447,846 (95.1%) | 663 |
| - | stays translated: 63 return-address or A7 irregular, 52 decoder job, 49 SR writes, 19 interrupt handlers, 3 `rte`/`trap` exits, 1 RAM code | 187 | | 22,982 (4.9%) | |

Polling loops come on top of the stay-translated row. Today that is one RAM poll outside hardware functions,
`006C6C`.

**Honest reach (S8).** These counts take `hw=unknown` functions as eligible:
- step 0 is 250 `hw=no` + 600 `hw=unknown`;
- step 1 with every function of the callee tree `hw=no` is **294 functions, 9,880 bytes**;
- the harness discards states that reach hardware and FAILs below the valid-state minimum
  (`harness.c:2095-2100`).

So the real step-1 number lies between 294 and 2,492. STATUS and the owner page quote that range until it is
measured: an original-against-original verifier sweep over the step-1 set, counting the functions that reach the
valid-state and coverage thresholds. The same applies to steps 2-4.

Other caveats:
- Shared-tail leaves need the verifier change of step 3 (S10).
- Unknown context (about 350 leaves, 2,535 of step 2) gives wide signatures.

**Recommended order of unlocking**, after liveness models hand-written callers:

| order | step | functions reachable after it (upper bound) |
|---|---|---|
| 1 | 1 | 2,492 (294 measured lower bound) |
| 2 | 2 | 3,798 |
| 3 | 3 | 4,505 |
| 4 | 4 | 5,015 |

## 8. Eligibility tooling for the cheaper tier (G)

| rule | under the side build |
|---|---|
| E1 no call, only `rts` exits | stays for step 0. **A self "tail" edge counts as a loop, not a call** (S10); the leaf rule reads the CFG, not the call graph's edge kind |
| E2 no SR write, STOP, RESET, TRAP, TRAPV, ILLEGAL | stays |
| E3 not `hw=yes` | stays until step 4. A function with `skipped_hw > 0` in the shadow comparison becomes ineligible |
| E4 not RAM code, not an interrupt handler | stays. **The shared-tail exclusion falls away** once step 3 removes it from `collect_eligible` (LV `verify_leaf.py:3284`) and `emit_original` is confirmed for shared bodies |
| E5 A7 regular | stays |
| E6, E7 (quiet check) | fall away |
| **new P1: no polling loop (M4)** | defined below |
| D1 liveness context | not a gate; it orders the work list |

**P1: what counts as a polling loop.** A loop, found as a strongly connected component of the CFG (`edges` in
`functions.json`, self tail edges included), whose body:
- writes no memory;
- and writes no register or flag that is live at the loop head, except those set by a compare or test of a
  value just loaded.

Such a loop's exit can depend only on memory it reads, which only an interrupt or hardware can change.
- The detection uses `tools/liveness.py`'s per-instruction use/def, not the call graph's edge kinds.
- `006C6C`, which polls FFEA08, is the known case.
- Polling loops stay translated.
- The brief states the rule in words: typed code never waits on anything an interrupt or hardware changes.

**The worker's commands:**
- `./dev decomp-eligible FN=X` prints one line, for example:
  - `ELIGIBLE: 015FC8 object_step_against_motion step=0 context=known in=a0 out=d0.l inout=none hw=no loops=0 executed=no`;
  - `NOT ELIGIBLE: 006C6C polling loop at 006C6C`;
  - `NOT ELIGIBLE: 00460A hw=yes:00461C`.
- `./dev decomp-sig-propose FN=X` writes the draft `.sig`.
- `./dev decomp-verify FN=X` runs the sig check, both adapter forms, `verify-leaf LIVE=1 CONTRACT=decomp` and the
  lint (R11, R12, R14-R16, R18 on the typed file only). It ends in `PASS: decomp-verify FN=X ...`.

**Worklist order (`./dev decomp-next`; not a blocker, a static list does at first):**
1. Class A: known context, no live flag output, no loop, no `inout`.
2. Class B: known context, with any of those.
3. Class C: unknown context.

Within a class, functions the movies execute come first. Then fewer bytes first.

## 9. Implementation plan (H)

**[LV]** marks a step that touches the leaf-verifier worker's files (`tools/verify_leaf.py`,
`tests/verify_leaf/harness.c`, `tools/liveness.py`, `mk/liveness.mk`, `tools/hand_accept.py`). Such a step is
made after LV step 1 has landed on main, or handed to that worker as a patch. **[2nd]** marks the piece that a
second worker can own without file overlap.

| # | step | files | check, expected last line | hours |
|---|---|---|---|---|
| 1 | `gen-decomp` generation, decomp list, decomp binaries, watchdog, guards, consumer inventory | `tools/decomp_gen.py` (new), `tools/m68k/program.py` (rename helper only), `mk/decomp.mk` (new), `mk/game.mk` (include lines), `tools/check_game_objects.sh`, `tests/decomp/exact_replacements.txt` (new), `src/game/decomp/functions.txt` (new, empty), `src/platform/decomp_watchdog.c` (new) | `PASS: check-decomp EMPTY=1 movies=<n> ran_to_end=<n> equal_to_exact=<n>/<n> hangs=0`; `PASS: check-game-objects ...` | 10 |
| 2 | signature with `inout`, proposer, both adapter forms, `names.py`, `types.h`; liveness `gen=`/`inout=` columns **[LV: liveness.py]** | `tools/decomp_sig.py` (new), `tools/names.py`, `src/game/decomp/types.h` (new), `tests/decomp/sig/` (fixtures 015FC8, 01A7D2, 005176; refusals), `tools/liveness.py` | `PASS: check-decomp-sig fixtures=3 refusals=<n>` | 10 |
| 3 **[LV]** | verifier `CONTRACT=decomp`: candidate = typed file + check-form adapter; time not compared; loop-coverage rule kept, plus an access budget for typed code (a poll with no `INSN` must end); shared tails allowed; mutants: typed poll of 006C6C, `out` for `inout` (005176), wrong width, sign extension, 24-bit-masked handle | `tools/verify_leaf.py`, `tests/verify_leaf/harness.c`, `tests/verify_leaf/mutants/decomp-*`, `tests/verify_leaf/accepted/decomp_015FC8/` | `PASS: check-verify-leaf accepted=<n> mutants_rejected=<n>/<n> open_attacks=<n>` | 12 |
| 4 **[LV: hand_accept.py]** | acceptance for the decomp list | `tools/hand_accept.py` (`--list decomp`, digests), `mk/decomp.mk` (`decomp-accept`, `decomp-accept-batch`) | `PASS: check-decomp-accepted functions=<n>` | 5 |
| 5 **[LV: liveness]** | minimal `check-decomp` (ran to end, first picture difference, watchdog) and the poison set ⊇ decomp list | `tools/decomp_report.py` (new), `mk/decomp.mk`, `logs/decomp/` (new), `tools/liveness.py` + `mk/liveness.mk` (`POISON_EXTRA`) | `PASS: check-decomp movies=<n> ran_to_end=<n> hangs=0`; `PASS: check-liveness mask_violations=0 poisoned=<n> decomp_poisoned=<n>` | 8 |
| 6 | eligibility with P1 and the worker brief | `tools/worklist.py` (`decomp-eligible`, `decomp-sig-propose` wiring), `mk/worklist.mk`, new `docs/briefs/decompile-typed-leaf.md`, `docs/briefs/README.md`, `docs/briefs/integrate-candidates.md` (5.1, 5.4) | `PASS: check-worklist ...`; `decomp-eligible FN=006C6C` prints `NOT ELIGIBLE ... polling loop`; brief reviewed by a fresh agent | 6 |
| 7 **[2nd]** | in-game comparison, three modes | `tools/m68k/shadow.py` (new), `src/platform/decomp_check.c` (new), `mk/decomp_check.mk` (new), `tests/decomp/shadow/` (a planted-mismatch fixture) | `PASS: check-decomp-shadow drive=translation movies=<n> frames_equal=<n>/<n> compared=<n> mismatches=0`; the planted fixture FAILs | 24-30 |
| 8 | pilot batch in its own integrator pass: 015FC8, 01A7D2, 005176 (`inout`), and 3-5 of the 13 un-shipped candidates in typed form | `src/game/decomp/fn_*/` | 5.1 in full, every line PASS | 8 |
| 9 | not blocking: `decomp-costs` (measured means), executed share (`movie_coverage.py --counts`), `cost_error`, `CHARGE=measured` report column, worklist classes, STATUS sentence and DESIGN section (the integrator's) | `tools/decomp_report.py`, `tools/movie_coverage.py`, `tools/worklist.py` | report rows filled; `PASS: check-decomp ...` | 8 |
| 10 **[LV]** | past leaves: liveness models hand-written callers, then 7.3 step 1 | per 7.1 | `check-verify-leaf` with non-leaf fixtures | a design and about a week each |

**Order and blockers before the first cheaper-tier batch:**

    0021n → LV step 1 → 1 → 2 → 3 → 4 → 5 → 6 → pilot pass (8) → [7 in the gate] → first cheaper-tier pass

- Step 7 starts after step 2 and lands before the first cheaper-tier pass.
- The pilot pass (8) may precede step 7.
- **Blockers: 10.**
  - **External (2):** 0021n; LV step 1.
  - **This plan (8):** steps 1-6, the pilot pass 8, and step 7 in the gate.
- **Not blocking:** step 9.

**Parallel split.**
- A second worker can own step 7 alone, with no file overlap. Its files are `tools/m68k/shadow.py`,
  `src/platform/decomp_check.c`, `mk/decomp_check.mk` and `tests/decomp/shadow/`.
- It reads `build/gen-decomp/` and the check-form adapters through the interface fixed in 2.2, but writes none of
  them.
- It needs step 2 merged, or at least the `decomp_check_X` prototype and the `gen-decomp` layout frozen.
- Its only shared touch point is the include line for `mk/decomp_check.mk` in `mk/game.mk`. Step 1 adds that line,
  so the second worker never edits `mk/game.mk`.

## 10. Review 0014 findings and where they are handled

| finding | done | where |
|---|---|---|
| M1 live-in and `inout` | yes | 2.1; step 2 fixtures and refusals; step 3 mutant |
| M2 liveness common mode | yes | 0 point 3; 5.1 `check-liveness POISON_EXTRA`; 6 dead-location counts; 7.1 prerequisite |
| M3 logic and timing | yes | 6 three modes; 5.2 gate; 5.4; step 7 in the blockers |
| M4 waiting and watchdog | yes | 2.2; 5.2 watchdog; 8 rule P1; step 3 mutant and access budget |
| S1 consumers of `build/gen` | yes | 4.1 inventory; made moot by S2 |
| S2 exact rebuilt every pass | yes | `build/gen-decomp/`; 4.3 point 4 |
| S3 measured costs | yes | 3 |
| S4 32-bit handles | yes | 2.1; step 3 mutant |
| S5 shadow gaps | yes | 6 |
| S6 call events with memory | yes | 7.1 |
| S7 bisect | yes | 5.4 point 6 |
| S8 honest reach | yes | 0; 7.3 |
| S9 pilot in its own pass | yes | 9 |
| S10 shared tails, self tails | yes | 7.3; 8 E1, E4 |
