# Per-function verifier design

Status: adopted. This is the design for the hand-decompilation phase. It replaces the first version of this note after review 0003 (`docs/reviews/0003-verifier-design.md`). The History section at the end lists the review's findings V1-V15 and how this design answers each.

The design has three parts:

1. a contract for a hand-written replacement (section 2);
2. deferral, which keeps the game, the translated reference and the rig at the same sync points (section 3);
3. a fork-based verifier that compares a replacement with its translated body in the live platform (section 4).

Terms:

- translated body: the C that `tools/translate.py` emits for one 68000 function;
- replacement: hand-written C for one function, written to the contract in section 2;
- sync point: a 68000 instruction address at which a replacement calls `SYNC(pc)`;
- deferral set: for each replaced function, every instruction address of its body except its sync points;
- rig: `build/oracle/rig`, the oracle 68000 core (Musashi) running our platform layer;
- record-all tree: the translated tree for the verifier, with every in-image function's translated body (`orig_X`) and its wrapper; it is not the shipped game;
- verify runtime: the `m68k_rt.c` build with `M68K_DEFER` and the logging hooks;
- trace: the per-instruction record of `pc`, registers, SR and `cycles` that `m68k_trace` writes with `-DM68K_TRACE`.

All addresses in this document are six hexadecimal digits.

## 1. Goal and ground truth

The goal is to replace translated functions one by one with readable C, and to accept each replacement without a person reading it, while the game stays identical to the rig.

The project has one whole-game ground truth: the rig. The rig is an independent 68000 core on the same platform layer. It is not the reference emulator, and the verifier does not use the oracle. The verifier is a GAME-world test.

A replacement declares its sync points. Every other instruction address of that function is deferred. "Deferred" means: at that address the 68000 does not synchronise the hardware, does not accept an interrupt and does not write a trace record. The cost of the instruction is still charged. Section 3 gives the exact behaviour.

Let S be the deferral set of all current replacements. Three worlds must be equal:

1. the decompiled build: the translated tree `build/gen-decomp` with the hand-written replacements linked in (the exact build, `build/gen`, is the pure translation);
2. the translated game with S: the record-all tree with `M68K_DEFER`, which is the verifier's reference;
3. the rig with S: Musashi on our platform layer, with the same addresses deferred.

Equality means:

- all six frame columns (framebuffer, work RAM, VRAM, CRAM, VSRAM, VDP registers) are equal on every frame;
- the instruction trace is identical for exactly the non-deferred instructions, in order: the same `pc`, registers, SR and cycle time at each.

The per-function verifier proves 1 = 2 for the calls it selects (section 4). The D4 gate proves 2 = 3 on the untouched game, which validates deferral itself (section 7). After each wave, the whole-game checks compare 1 and 3 for every call in a movie (section 6).

Why not drop cycle exactness and re-baseline the rig after each replacement: the re-baselined "rig" would be the game compared with itself. The project would lose its only independent ground truth at the moment unreliable code starts arriving. That is a possible end state for later, after most code is hand-written and play-tested, but it is not the contract for the first hundred functions.

This design does not prove the C stack depth. A tail call turned into a normal call has the same CPU state but a deeper C stack. The candidate check requires a `musttail` at every `musttail` site of the original, and the whole-game run with `RISTAR_STACK_LOG` is the backstop.

## 2. The contract for replacement functions

A replacement is one function. It follows these rules. The numbers are used by the worker brief and by the verifier's reports.

1. Write one function `void hand_<ADDR>(struct cpu *c)` in `src/game/hand/fn_<ADDR>/fn_<ADDR>.c`, named for what it does in `meta.txt` (never `fn_` or `orig_`), and add one line `<ADDR> hand_<ADDR> sync=<A>,<B>,...` to `src/game/replacements.txt` listing every `SYNC` address except the entry (`sync=` empty when there is none).
   Why: the translator needs the symbol to build the wrapper, and the verifier and the rig need the declared sync points to derive the deferral set; the name must not collide with a generated symbol.

2. The first statement is `SYNC(0x<ADDR>);`, and the only ways to touch time are `SYNC(pc)` and `CHARGE(n)`: never write `c->cycles`, `c->pending` or `c->cycle_end`. `SYNC` and the call helpers contain a `return`, so they may appear only in the replacement's own `void` function body, never in a helper function: a helper that needs a sync point or a call returns a status, and the caller writes `if (helper(c)) return;` / `if (!helper(c)) return;`.
   Why: time is the platform's contract; a direct write bypasses deferred charging and the trace, and cannot be verified. The `return` must leave the replacement itself, otherwise the abandoned instruction boundary would still run code after the sync point.

3. `SYNC(0x<pc>)` goes immediately before the code of every instruction that can access an address from 0xA00000 to 0xDFFFFF, every instruction that writes SR, and at least one instruction inside every loop.
   Why: a hardware access must see the instruction's start time (`cycles` is stale inside a lump), an SR write can accept an interrupt inside the instruction, and a loop without a sync can wait forever on a flag that only an interrupt can set.

4. On every path, the cost charged from one sync point to the next sync point, call, tail call or return equals the sum of the original `INSN` costs and generated extras on that path, written as `CHARGE(<sum of the INSN literals and extras in master clocks>)`, and it is at most 1120.
   Why: the cycle total at the next comparison point must match the original, and the cap keeps the delay of a deferred interrupt inside the interrupt latency of the real 68000 (section 3).

5. At every `SYNC`, call, tail call, jump and return, d0-d7, a0-a7, the flags X N Z V C and all of work RAM hold exactly the values the translated code has at that instruction boundary.
   Why: these are the points at which the game, the trace and the verifier observe the CPU and memory; a difference there changes what the rig does next. A jump here is a jump to another function entry, not an internal branch.

6. Between those points, use C locals and structured control flow freely, and compute flags only when the next such point needs them.
   Why: this is what makes the result readable instead of a retyped translation; only the observable boundaries are constrained.

7. Every RAM read and write stays between the same two sync points or calls as in the original, and every hardware access keeps its address, size, value and order and happens after the `SYNC` of its own instruction.
   Why: the platform reads RAM at line starts (VDP DMA) and interrupt handlers read it at arbitrary boundaries, so a moved access can change what they see; hardware order and start time are observable.

8. A call is `CHARGE(<call cost>); if (!m68k_call(c, fn_<TARGET>, <RET>)) return;` with RET exactly the address the original pushes; an indirect call uses `m68k_call_indirect(c, target, <JSR pc>, <RET>)` with the target evaluated first; if the original continues in another function after the call, follow with `__attribute__((musttail)) return fn_<OWNER>(c);`. Both helpers return 0 when the called function abandoned its return address as well as when no function owns the continuation; the `if (!...) return;` is what unwinds the replacement.
   Why: the helper reproduces the push and the resume rule, including a callee that drops its return address and the reschedule of an interrupted function; a function pointer turns a wrong target into a link error instead of a run-time trap. The call may appear only in the replacement's own `void` function body (rule 2), because its `return` must leave the replacement.

9. A tail call or jump to another entry is `CHARGE(...); __attribute__((musttail)) return fn_<TARGET>(c);`, an indirect jump is `__attribute__((musttail)) return m68k_jump_to(c, target, <JMP pc>);`, and an RTS is `CHARGE(<rts cost>); m68k_rts(c); return;`.
   Why: `musttail` keeps the C stack bounded as the translated code does; `m68k_jump_to` sets the indirect-transfer diagnostics before the lookup; `m68k_rts` matches the generated RTS.

10. Read tables and data from ROM or RAM with `rd8`/`rd16`/`rd32` at run time; the only literals allowed are immediates, addresses and costs that appear in the original instructions.
    Why: a value folded from observed data is wrong for other inputs, and copying ROM tables into the source breaks AGENTS.md rule 1.

11. Use only `rd*`, `wr*`, `SYNC`, `CHARGE`, the `m68k_hand.h` helpers and plain C: no other platform function, no mutable static state, no I/O, no undefined behaviour (the verifier builds with UB traps at -O0 and -O2).
    Why: anything else is outside the compared state, bypasses the deferral, or makes the two builds disagree.

12. Name constants and RAM addresses by meaning, and write comments only to explain a why.
    Why: the replacement must be readable; a name that says what a value is is the documentation the decompilation is for.

13. `./dev verify-fn FN=<ADDR>` must end in `PASS:`; if it cannot, remove your line, release the claim and report the failing output.
    Why: an unverified replacement is not accepted, and a check is never weakened to make a worker green.

### 2.1 Helpers

The helpers live in `src/platform/m68k_hand.h` as `static inline` functions, so the production build is unchanged and the helpers compile into the replacement's object. D2 writes them and tests each against the translator's emitted block for the same instruction on random states.

- `SYNC(pc)` is `INSN(pc, 0)` plus the unwind: flush `pending`, sync and accept interrupts if due, set `insn_pc`, run the trace hook, and return from the replacement when the accepted interrupt abandoned its C frame. It may appear only in the replacement's own `void` function body (rule 2).
- `CHARGE(n)` adds `n` master clocks to `c->pending`. It subsumes the old `EXTRA(n)`, so a worker copies the `INSN` literals and the extra values into one sum.
- `m68k_call(c, fn_TARGET, ret)` takes a function pointer, not an address. It pushes `ret`, remembers the return slot, calls the function and runs the resume loop; it returns 0 when the 68000 abandoned the return address or left the function. `ret` carries the segment's high byte; the compare masks to 24 bits.
- `m68k_call_indirect(c, target, jsr_pc, ret)` evaluates the target in the caller, pushes `ret`, sets `c->pc`, `jump_from` and `jump_kind = 'c'`, calls `m68k_jump`, and runs the same resume loop with the same status. The target is evaluated before the push, as in the generated JSR.
- `m68k_jump_to(c, target, jmp_pc)` sets `pc` (masked), `jump_from` and `jump_kind = 'j'`, and ends in a `musttail` `m68k_jump`.
- `m68k_rts(c)` is `c->pc = rd32(c->a[7]); c->a[7] += 4;` with no mask, then returns. The name matches the instruction.
- `m68k_flags_logic(c, value, bits)`, `m68k_flags_add`, `m68k_flags_sub` and `m68k_flags_cmp` set exactly the flags the instruction sets and leave X where it does. They are tested against the emitters.
- `m68k_rtr`, `m68k_rte` and a segment-guard helper are not needed for the first hundred (section 5).

### 2.2 Worked example: 004E44

This is hand-written C for a replacement, not ROM data; it is safe to commit.

The translated function (`build/gen/gen_000.c`, `fn_004E44`): `lea $FFEA44.w,a1` (56), `movea.l #$C00004,a6` (84), `moveq #18,d7` (28), then `move.w (a1)+,(a6)` (84) and `dbf d7` (84, -14 when it loops, +14 when it expires) nineteen times, then `rts` (112). It writes the 19 VDP register words kept in RAM at FFEA44 to the VDP control port.

Sync points: the entry 004E44 and 004E50 (hardware write; loop head). Deferred: 004E48, 004E4E, 004E52, 004E56. Lumps: entry to first 004E50 168 clocks; 004E50 to 004E50 154; last 004E50 to return target 294. All below 1120.

`src/game/replacements.txt` line:

```
004E44 hand_004E44 sync=004E50
```

`src/game/hand/fn_004E44/fn_004E44.c`:

```c
#include "m68k.h"
#include "m68k_hand.h"
#include "bus.h"

#define VDP_CONTROL_PORT 0x00C00004u
#define RAM_VDP_REGISTER_SHADOW 0xFFFFEA44u
#define VDP_REGISTER_COUNT 19

void hand_004E44(struct cpu *c)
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

OPEN 10: rule 4 says the cost of a lump is written as one `CHARGE(<sum>)`; the example splits the last lump (182 clocks for the expired `dbf` plus 112 for the RTS) into the loop's `CHARGE` and a final `CHARGE(112)`. The verifier compares the sum at the return. Is a split `CHARGE` allowed, or must each lump be one call?

## 3. Deferral

Deferral is the part that makes the sync-point contract exact. Without it, a lumped `CHARGE` would move the hardware events relative to the rig.

### 3.1 The set

For every replaced function, the sync points are the entry plus the addresses in its `sync=` field. Every other instruction address of that body is deferred. The decompiled translation derives the set with `tools/translate.py` from `src/game/replacements.txt` and writes it to `build/gen-decomp/deferred.txt`; the exact translation (with `--no-hand`) writes the empty `build/gen/deferred.txt` (D3). The rig reads `build/gen-decomp/deferred.txt` with `--defer` in `check-hand`'s trace compare (`tests/verify/check_hand.py:222-224,234-235`); the leaf verifier reads no deferral file (its harness compares declared sync points and never syncs other addresses).

A deferred address changes three things:

1. no hardware sync: `hw_sync` is not called at that address;
2. no interrupt delivery: a pending interrupt is not accepted there;
3. no trace record: the instruction does not appear in the whole-game trace.

The instruction's cost is still charged. Nothing else changes: the instruction still reads and writes RAM, calls functions and sets registers exactly as before.

Decision (D3): one instruction address per line, uppercase six-digit hex,
ascending, with a newline after each. It contains every instruction address of
the in-image replaced functions that is neither the entry nor a declared sync
point; entry addresses never appear. A tree with no in-image replacement has
an empty file.

### 3.2 In the runtime and the reference run

The production game does not need a deferral hook: a replacement has no `INSN` at a deferred address, so it cannot sync there. The translated game with deferral is a verify build of `m68k_rt.c` with `M68K_DEFER`. In that build, `m68k_sync(c, pc)` returns 0 early when `pc` is in the deferral set: no `hw_sync`, no interrupt acceptance, no `cycle_end` change, no unwind. `INSN` has already added the previous instruction's cost to `cycles` and cleared `pending`; it still sets `insn_pc`. The next `INSN` sees `cycles >= cycle_end` again and retries the sync at its own address. Nothing is lost.

The verifier's reference child runs `orig_X` with this build and the same set. It logs only the non-deferred instructions. The candidate child runs the replacement; its `SYNC` calls are the only sync points it has. A missing `SYNC` in the candidate leaves a reference record unmatched; an extra `SYNC` gives a candidate record with no reference record. The first such difference is the report.

Decision (D4, resolves OPEN 1): the `M68K_DEFER` build does skip the trace record at a deferred PC. `INSN` and `SYNC` both call the one trace hook, so in that build `m68k_trace` tests its `pc` against the set and returns before writing a record when the address is deferred; a declared sync point is never deferred, so every comparison point keeps its record. `ristar-trace-defer` is built for the same set as the rig (`build/ristar-trace-defer`, selected by `DEFER=` in `oracle/trace.mk`), and the rig's `--defer FILE` filters its instruction hook in the same place. `trace-compare` itself is unchanged: two different sets produce different record streams (different `end` counts, and a different `pc` at the first index where one side skipped a record), which is what makes D4's negative self-test fail.

### 3.3 In the rig

The rig has a new option `--defer FILE` (D4). It reads one six-digit hex instruction address per line, ascending; an empty file is a valid empty set. At an instruction boundary whose PC is in the file:

- it does not call `hw_sync`, even when `cycles >= cycle_end`; `cycle_end` is left where it was, so the next non-deferred instruction processes every overdue event;
- it does not call `m68k_set_irq`, neither before nor after the instruction; the interrupt line stays at the level last offered at a non-deferred boundary;
- it does not write a trace record, but it still checks the opcode and counts the instruction;
- it still charges the instruction: the rig adds the executed cost to `cycles` after every instruction, exactly as the game's `INSN` flushes the previous instruction's `pending` at the next instruction. At the next non-deferred instruction `hw_sync` therefore sees the same accumulated time that the game's `m68k_sync` sees after the replacement's `CHARGE` lump, and the trace record there carries the same time. The rig needs no separate `pending` variable because it charges after execution, not before.

The delivery rule for interrupts after a deferred stretch follows from the loop: a level change that would have been computed inside the stretch has no effect until the next non-deferred instruction. There `hw_sync` runs at the accumulated time, processes the overdue events and recomputes `c->irq` from the VDP state at that time; if the level differs from the one last given, the rig calls `m68k_set_irq` and `m68k_execute(1)` accepts the interrupt before executing the instruction, stacking that instruction's own address. That is the game's behaviour at the next `SYNC`: `m68k_sync` calls `hw_sync`, then `m68k_irq(c, pc)` stacks the same address. If `cycles` has not reached `cycle_end` at the next non-deferred instruction, no event was due and no level can have changed, so neither side offers anything. No queue of intermediate levels is kept: only the level `vdp_irq_level()` reports after all overdue events have been processed is delivered, which is the same level the platform computes for a late `hw_sync` in the game.

If an instruction executed at a deferred PC makes a bus access to 0xA00000-0xDFFFFF, the rig aborts the run with `DEFER VIOLATION pc=<pc> address=<address>` and exit code 5, distinct from the trap exit code 4. A hardware access must see the instruction's start time; inside a lump `c->cycles` is stale, and the event could be delayed past a line start. The verifier enforces the same rule per call. The rig also aborts with exit 5 if the core accepts an interrupt while the instruction being executed is deferred (`DEFER VIOLATION pc=<pc> interrupt level=<n>`): a correct set cannot reach that state because an SR write is a sync point, and a raised line is only offered at a sync point.

The rig prints `RIG defer: deferred_instructions=<n> addresses=<m>` on stderr when `--defer` is given, so a gate can prove that the set actually executed. The loader rejects a malformed line, a seven-digit address or a non-ascending file with exit 2.

Limits: the rig checks the set against the instructions it actually executes; it cannot know whether the file is the set the game was built with, so a stale or wrong file is caught by the whole-game `trace-compare` (a different record stream), not by the rig alone. The 1120-clock lump cap is a static check on `build/gen/functions.json` (D6), not a rig check. The hardware rule is enforced only at the Musashi bus callbacks: a platform side effect reached without a bus access would not be seen (there is none today). A set that defers an instruction which writes SR is detected only if the core accepts an interrupt at that boundary, which aborts with exit 5; a set that defers a loop without any sync point is not detected by the rig and shows up as a hang or a divergence, which is why the contract requires a sync in every loop.

### 3.4 The 1120 limit

On any path, the cost charged between two consecutive sync points, calls, tail calls or returns is at most 1120 master clocks (160 CPU cycles). The static check computes it from `build/gen/functions.json`: the analysis's base cost plus the maximum data-dependent extra of each instruction (D6).

Why: deferral delays an event that falls due inside a lump to the next sync point. That is legal 68000 behaviour only while the delay stays inside the interrupt latency the real CPU already has. The longest 68000 instructions (DIVS and long MOVEM) take about 140-160 CPU cycles, so a delay of up to 160 cycles is a latency the hardware can show. A longer lump would be a delayed interrupt that no real 68000 produces.

The integrator also keeps the rig-against-reference numbers of `docs/STATUS.md` section 7 from getting worse after each wave. That catches a deferral that a raster effect is sensitive to.

## 4. The verifier

### 4.1 Fork replay

The verifier is a headless game built from the record-all tree, the verify runtime (deferral and logging) and the candidate. It does not link the oracle. It runs a movie like the headless game.

At a selected entry, the parent process forks two children from the live state:

- the reference child runs `orig_X`, the translated body, with the deferral set;
- the candidate child runs the replacement, with the same set.

`fork()` gives save and restore without a list of statics: the process image is the state. Memory is copy-on-write. The cost is one movie run plus about two frames per child, a few milliseconds each.

Each child logs:

- every non-deferred instruction: `pc`, d0-d7, a0-a7, `usp`, CCR, `imask`, `cycles`, and a hash of all 64 KiB of work RAM;
- every hardware access: address, size, value and `cycles`;
- the full CPU state and the RAM hash at the C return;
- the snapshot hashes at the end of the next frame.

Then it calls `_exit`, not `exit`: atexit handlers close trace files, and the child must not run them. The parent compares the two logs and continues as the reference. A perturbed variant whose reference child traps or exceeds the instruction budget is discarded. A candidate that traps or differs is a failure.

OPEN 3: the review says "at a selected entry" but does not say how real calls are selected. The old design's coverage-driven sampler (first 8, stale stop, attempt cap) is cut from the first slice. Are all calls of the function run, a fixed number of them, or a sample chosen for edge coverage?

OPEN 4: the review names `mk/verify.mk` and a verifier process, but no target that builds the verifier binary or the per-worker candidate. Which command builds them, and is there still a separate `verify-build` step or does `./dev build` produce the record-all tree?

### 4.2 What is compared, and where

- At every sync point: the full CPU state (d0-d7, a0-a7, `pc`, `usp`, CCR, `imask`, `s`, `irq`), `cycles`, the RAM hash, and the position in the instruction log.
- At every hardware access: address, size, value and cycle time, in order.
- At the C return: `pc`, d0-d7, a0-a7, `usp`, CCR, `imask`, `s`, `irq`, `cycles + pending`, `cycle_end`, and all 64 KiB of RAM. The verifier does not need a recorded post-state: both children start from the same state and their end states are compared.
- At the end of the next frame: the six snapshot hashes. This catches a difference that the C return does not see: a DMA that read RAM, a handler that ran later, a frame-end state.

The C return is not the end of the comparison. The C frame can include a tail-called function or a continuation the 68000 reached by `pea`/`rts` or a dropped return address (V9). The next frame end is the second point, and coverage counts only the function's own instruction addresses. The record wrapper's leave hook runs when `orig_X` returns in C and therefore brackets that C frame; it does not promise that the 68000 returned to the wrapper's caller.

### 4.3 Callees and accepted replacements

Callees run from the record-all tree, which is all-translated. Accepted replacements are represented by their translated body (`orig_X`) plus their deferral entries. Acceptance proved them equal, so the verification world has the behaviour of the decompiled build.

Decision (D3): an outside-image replacement such as `FFEA70` is linked as the
hand-written symbol in both children, because there is no translated body to
run instead. The record-all tree keeps its `fn_FFEA70` as the plain `musttail`
wrapper to `ram_FFEA70`, without record hooks: there is no `orig_FFEA70` to
bracket. Its entry and return are comparison points in the calling function;
nothing inside the hand-written symbol is compared, and a wrong symbol is a
failure of the whole-game comparison rather than of the per-function verifier.

This also means that a stale record-all tree or a wrong deferral set is the failure class "verification world differs from the shipped game". The tree is generated in the same `translate.py` run as `build/gen` and every `orig_X` body is checked to be textually identical (V8, D3).

Decision (D3): the old path is kept: `build/verify/gen`. One
`tools/translate.py` invocation emits the function bodies once and writes both
trees from those same lines; `--verify-out DIR` overrides the default, which is
`<parent of --out>/verify/gen`. The record-all tree has its own `gen.h` with
the `m68k_record_enter`/`m68k_record_leave` declarations, `gen_*.c`,
`gen_functab.c` and `gen_cycles.c`. `build/gen/functions.json` and
`build/gen/deferred.txt` belong to the game tree.

A call that takes an interrupt runs live in both children at the declared sync points. A DMA that reads RAM runs for real in both children; the RAM-at-sync-point rule and the frame-end compare cover it. RAM-segment code and shared tails are refused (section 5).

### 4.4 Coverage: edges, not instructions

The gate is edge coverage: every conditional branch both ways, every DBcc both continue and expire, and every jump-table target seen. Instruction coverage alone is not enough: `beq skip; addq; skip:` is fully covered by the not-taken path, and a function that is right only for the recorded values passes it.

Coverage is counted over real and perturbed calls, over the function's own instruction addresses only. 100 % is required. A function whose edges stay unreached waits; it is not accepted with a human exception. Perturbation reaches most of those edges cheaply, and the translated body is the specification for any input, reachable or not.

### 4.5 Perturbation, time shift and seeds

The real calls of a movie are not enough. A function can be right for the recorded values and wrong for others: 16-bit arithmetic done in 32 bits, a missing sign extension, a carry or X ignored, a constant folded from an observed RAM value.

Perturbed variants change the entry state:

- data registers are fully random;
- RAM bytes that the reference child read through the function's own instructions are replaced with random values and boundary values (0, 1, 0x7F/0x80, 0x7FFF/0x8000, 0xFFFF, 0xFFFFFFFF);
- address registers are kept.

All children of one variant get the same perturbation, so the live platform stays consistent. The parent forks from the live state; the children apply the same perturbation to their own copy, so the parent's run is not perturbed. A variant whose reference child traps or exceeds the budget is discarded; the candidate must match all valid variants. At least 32 valid variants per function and at least one per covered edge.

OPEN 11: the perturbation's RAM read set is described as "bytes that the reference child read". Is the set collected once from the unperturbed call, or does each perturbed variant extend it when its (different) path reads bytes the first call did not read?

Time shift: a variant adds a random 0-6840 master clocks to `c->cycles` before the call in both children, so line starts, refreshes and interrupts land at different sync points inside the call. This is the test for a RAM read hoisted across a sync point or a call (V11) and for the interrupt path the recordings rarely hit.

Seeds: the worker runs with a printed seed. The integrator re-verifies with a fresh seed it does not publish, a second movie, and a different time-shift set. A deterministic, worker-visible sample set is exactly what a worker tunes to; the hidden seed is the independent check (V13).

### 4.6 The candidate is built twice

The candidate is compiled twice, at `-O0` and at `-O2`, both with `-fsanitize=undefined -fsanitize-trap=undefined -Wall -Wextra -Werror`. Both builds must match the reference. This catches undefined behaviour on an unobserved path (an uninitialised local, a shift by 32, signed overflow) that passes at one optimisation level and breaks at another or in the wasm build. The trap form needs no sanitizer runtime.

### 4.7 Static checks on the candidate

- From `build/gen/functions.json`: every CFG cycle of the function contains a sync point; every lump on every path is at most 1120 master clocks; every instruction that writes SR is a sync point. SR-writing functions are not handed out in the first hundred (section 5).
- Candidate object symbols: `nm -u` must list only `rd8`/`rd16`/`rd32`, `wr8`/`wr16`/`wr32`, `m68k_*`, `fn_*` and libc `mem*`. The verifier links the full headless platform, so the old link-time exclusion of platform objects is gone; this symbol check replaces it.
- `musttail`: every `musttail` site of the original has one in the candidate. This kills a tail call turned into a normal call; the whole-game run with `RISTAR_STACK_LOG` is the backstop.
- Record-all tree body identity: every `orig_X` body in the tree is textually identical to the body in `build/gen`.
- Source lint: the replacement does not write `c->cycles`, `c->pending` or `c->cycle_end`; no direct `hw_`/`vdp_`/`io_`/`plat_`/`run_` calls; no mutable static state; no `exit` and no file I/O. The symbol check and the runtime comparison are the real checks; the lint gives a clearer error.

What the checks are for, most likely first for a weak worker:

| failure | defence |
|---|---|
| code right only for the recorded values | perturbation of registers and RAM bytes, boundary values |
| a branch direction never observed | edge coverage |
| flags wrong only at edge values | perturbation; flag helpers tested against the emitters |
| a RAM read hoisted across a sync point or call | contract rule 7; time shift |
| undefined behaviour on an unobserved path | double build with UB traps |
| a hardware access from an instruction not declared a sync point | rig abort; per-call check; static sync-point check |
| a tail call turned into a normal call | `musttail` count; stack log |
| verification world differs from the shipped game | same-run record-all tree; body-identity check |

Mutation testing (flip a comparison, change a ±1 constant, drop a statement in the candidate, and require the verifier to fail) is a periodic audit of the verifier on accepted functions, every tenth one. It is not a per-worker gate.

## 5. Which functions may be handed out

A function may be handed out when all of these hold:

- it is executed in at least one movie (`executed=1` in the worklist);
- `shared=0`: no instruction address of its body is also in another function. Deferral is per address and needs exclusive ownership;
- it is not in a RAM segment: the public guard helper does not exist yet;
- it contains no SR write, RTE, RTR, TRAP or STOP. These have their own protocol: in-instruction interrupt acceptance, exception entry and trap reporting. The contract does not cover them in the first hundred;
- it returns. A function that does not return is compared at the frame end, but it is not handed out in the first hundred;
- its entry is inside the ROM image. `FFEA70` has no `orig_X`; `./dev check-ram-trampoline` remains its check.

A replacement registered at one entry changes only that entry. A function whose body duplicates another entry's tail is refused (`shared > 0`), because the instruction log cannot tell which body ran.

The worklist shows the flags: `./dev worklist-next` prints `executed=`, `shared=`, `hardware=`, `calls=`, `indirect=` and `callers=`; `./dev -- python3 tools/worklist.py show <ADDR>` prints the ranges, callers, callees and tail calls. The integrator checks the list before handing out a function; the worker never picks a different function.

## 6. Worker loop and integrator loop

Commands that exist today are marked "exists". Commands that do not exist yet are marked "PLANNED" with the task that builds them.

### 6.1 The worker

1. The integrator hands out one eligible function (section 5) with its address. The worker receives the address, the symbol, the file name and the brief.
2. Claim:
   `./dev -- python3 tools/worklist.py claim <ADDR> <WORKER>` (exists)
   prints `claimed <ADDR> <WORKER> <DATE>`.
3. Read:
   `./dev -- python3 tools/worklist.py show <ADDR>` (exists)
   prints the ranges, callers, callees, tail calls and, as its last line, `status: claimed by <WORKER> on <DATE>`.
   `./dev worklist-next` (exists) lists the next candidates; `./dev worklist-summary` (exists) prints the progress lines. Neither is a check and neither prints `PASS:`.
4. Write `src/game/hand/fn_<ADDR>/fn_<ADDR>.c` and add one line to `src/game/replacements.txt`:
   `<ADDR> hand_<ADDR> sync=<A>,<B>,...`
5. Verify:
   `./dev verify-fn FN=<ADDR>` (PLANNED, D5)
   must end in `PASS: verify-fn FN=<ADDR> calls=<n> paths=<covered>/<total>` (the old design's line; OPEN 2).
6. If it fails, fix the C. If it cannot, remove the line and release:
   `./dev -- python3 tools/worklist.py release <ADDR>` (exists)
   prints `released <ADDR> <WORKER>`, and report the failing output.
7. The worker does not run `./dev build`, `./dev translate` or `./dev clean`. The build tree is shared (AGENTS.md rule 12). The verifier build is D5's (OPEN 4).

OPEN 2: the review changes the coverage gate from instructions to edges, but the old design's last line is `PASS: verify-fn FN=<ADDR> calls=<n> paths=<covered>/<total>`. Does `<total>` now count edges? What is the exact last line?

The old design also named `record-calls`, `verify-build` and `verify-recheck`. Fork replay removes the capture file and the sampler, the record-all tree is written by the normal translate run (D3), and the review describes the integrator re-check as a loop. None of those three names is given a task in the review.

### 6.2 The integrator

1. Re-verify with a hidden seed and the other movie:
   `./dev verify-fn FN=<ADDR> MOVIE=all` (PLANNED, D5; the hidden-seed option is OPEN 5).
2. Build: `./dev build` (exists). It prints no `PASS:` line; exit status 0 is the check. It makes `build/ristar`, `build/ristar-headless` and `build/ristar-trace`.
3. Run the headless game for the frame comparison:
   `./dev run-headless MOVIE=idle FRAMES=3000` (exists) writes `build/run/idle`.
4. Compare the whole game with the rig:
   `./dev trace-compare MOVIE=idle FRAMES=3000 TRACE_CYCLES=1` (exists; add `DEFER=build/gen/deferred.txt` when replacements are present, D4)
   must end in `PASS: trace-compare`.
   `./dev trace-compare MOVIE=level1 FRAMES=799 TRACE_CYCLES=1` (exists; level1 stops at frame 799 until `006C6C` is an entry).
5. Compare frames:
   `./dev -- python3 tools/compare_runs.py build/ref/idle build/run/idle --name after-<ADDR>-idle` (exists)
   must end in `PASS: compare after-<ADDR>-idle`, with all six columns equal.
6. Keep the rig-against-reference numbers of `docs/STATUS.md` section 7 from getting worse.
7. `./dev worklist-summary` (exists): `hand_decompiled` goes up by exactly one function and its bytes. `./dev -- python3 tools/worklist.py show <ADDR>` ends in `status: replaced by <SYMBOL>`.
8. `./dev test` (exists) must end in `PASS: test <n> checks`.
9. Commit (integrator only), then release the claim.

OPEN 5: D6 gives "integrator seed option" but no option name or syntax. Is it `SEED=<n>`, `--seed N`, or an environment variable?

Decision (D4, resolves OPEN 6): one make variable, `DEFER=FILE`, on the existing targets; no new target and no default that changes when a file exists.

- `./dev rig-run MOVIE=<name> DEFER=FILE` runs the rig with `--defer FILE` and writes `build/rig-defer/<movie>`; `MOVIE` selects one movie (default: every movie) and `compare-rig` follows the same directory.
- `./dev compare-rig MOVIE=<name> DEFER=FILE` compares `build/ref/<movie>` with `build/rig-defer/<movie>`.
- `./dev trace-compare MOVIE=<name> FRAMES=<n> TRACE_CYCLES=1 DEFER=FILE` passes `--defer FILE` to the rig and uses `build/ristar-trace-defer` for the game. The game binary is the game-side half's deliverable: it is built for the same set, and `trace-compare` passes no `--defer` to it. The negative self-test is two sides built with different sets, which must FAIL.
- With `DEFER` empty every command line is byte-for-byte what it was before: no `--defer`, `build/rig/<movie>`, `build/ristar-trace`.

The oracle half's own gate is `./dev check-rig-defer` (`PASS: check-rig-defer`). The combined game-against-rig gate is the `trace-compare` form above, ending in `PASS: trace-compare` (OPEN 7).

### 6.3 Commands from the first design that are not adopted

The first design named three commands that the review removes or describes differently:

- `./dev record-calls FN=<ADDR> MOVIE=<name>` ended in `PASS: record-calls <ADDR> calls=<n> paths=<covered>/<total>`. Fork replay has no capture file and no sampler, so the command is not part of this design.
- `./dev verify-build` built the frozen tree and the recorder. The record-all tree is now written by the normal translate run (D3), and the verifier build is D5's (OPEN 4), so this name is not adopted.
- `./dev verify-recheck FN=<ADDR>` ended in `PASS: verify-recheck`. D7 describes the integrator's re-check as a loop (hidden seed, the other movie, the whole-game checks), so this name is not adopted.

## 7. Tasks D1-D7

The review's order: D1, then D2 and D3 in parallel, then D4, then D5, then D6, then D7. No worker brief goes out before D4's gate and D5's self-test pass.

### D1 - adopt the contract

- Owner: strong worker, docs.
- World: docs.
- Files: `docs/notes/verifier_design.md`, `docs/DESIGN.md` section 5 and section 11 layer 5, `docs/briefs/decompile-function.md`, `docs/briefs/README.md`.
- Work: the sync-point contract, deferral, fork replay, coverage and perturbation; the RTS line in DESIGN section 5; the worker brief.
- PASS: a doc check that the brief contains the contract section and no placeholder (OPEN 12).
- Depends on: nothing.
- State: done by this document.

### D2 - helpers

- Owner: weak worker.
- World: GAME.
- Files: `src/platform/m68k_hand.h`, `tests/platform/test_hand.c`, one line in `mk/test.mk`.
- Work: `SYNC`, `CHARGE`, `m68k_call`, `m68k_call_indirect`, `m68k_jump_to`, `m68k_rts` and the flag helpers. Each is tested against the emitted block of the matching instruction on 10,000 random states; the implemented check runs 2,000 states per case.
- PASS: `./dev check-hand-helpers` (PLANNED) and `./dev check-platform-core` (exists).
- Depends on: D1.
- State: done in commit `27e9105` (logs/0020).  `./dev check-hand-helpers` passes with 65 cases and 2,000 states per case (logs/0020).

### D3 - record-all tree and static data

- Owner: weak worker.
- World: tools.
- Files: `tools/translate.py`, `tools/m68k/program.py`, `tools/worklist.py`, the translate and worklist make rules, the `check-verify-tree` driver.
- Work: `translate.py` writes the record-all tree in the same run as `build/gen`; `build/gen/functions.json` with each function's instructions, CFG edges, base cost and maximum extra; `build/gen/deferred.txt` from the `sync=` fields; the `replacements.txt` parser in translate and worklist accepts `sync=`; every record-all `orig_X` body is identical to `build/gen`.
- PASS: `./dev check-translate`, `./dev check-verify-tree` and `./dev check-sync-lists`.
- Depends on: D1.
- State: done; the code is in the working tree for the integrator to commit
  (`tools/translate.py`, `tools/m68k/program.py`, `tools/worklist.py`,
  `mk/verify.mk`, `tests/verify/`). `./dev check-translate`,
  `./dev check-verify-tree`, `./dev check-sync-lists`, `./dev check-worklist`
  and `./dev test` (21 checks) pass, and idle 3000 frames is equal to the rig in
  all six frame columns. `translate.py` writes both trees from one emitted body
  set; the record wrapper is `m68k_record_enter` / `orig_X` /
  `m68k_record_leave`; the bodies are checked textually; `functions.json` and
  `deferred.txt` have the formats decided above; the parser enforces the
  `sync=` rule; `worklist-next` lists only functions eligible by section 5 and
  `worklist-summary` prints the `eligible:` line. The wrapper's leave hook
  brackets the C frame only: finding V9's tail-called functions and resume
  continuations run inside it, which is why the verifier compares at the C
  return and again at the next frame end.

Decision (D3): an in-image replacement must carry the `sync=` field, possibly
empty (`004E44 name sync=` means the entry is the only sync point), because the
deferral set is derived from it. An outside-image replacement keeps the
two-field form `FFEA70 ram_FFEA70` and must not carry `sync=`; it has no
translated body and no deferral set. The existing line is unchanged and
`./dev check-ram-trampoline` still passes.

### D4 - deferral in the rig and the reference run

- Owner: strong worker.
- World: ORACLE (`oracle/rig/main.c`) plus GAME (`src/platform/m68k_rt.c` under `M68K_DEFER`).
- Files (oracle half): `oracle/rig/main.c`, `oracle/rig.mk`, `oracle/trace.mk`, `tests/rig/check_defer.sh`, `tests/rig/deferred_set.py`; docs in `docs/notes/verifier_design.md` and `docs/notes/trace_format.md`. Game half: the `M68K_DEFER` variant of `src/platform/m68k_rt.c` and `build/ristar-trace-defer`.
- Work: rig option `--defer FILE`: at a deferred PC no `hw_sync`, no `m68k_set_irq`, no trace record, cost still charged; interrupt levels are recomputed and offered at the next non-deferred instruction; abort with exit 5 on a hardware access from a deferred PC. Game side: `m68k_sync` returns early at a deferred PC; `m68k_trace` writes no record there; `ristar-trace-defer` from the translated tree.
- Gate (oracle half, as built and measured): `./dev check-rig-defer` runs
  (a) idle 600 frames with `--defer` on an empty file against no option: `hashes.txt` identical and the trace hash byte-identical (`end 7185457 a1fe2890a96eb084` on both sides);
  (b) idle 600 frames with the deferral set of the three untouched candidate functions (`02B758`, `015FC8`, `0C8A98`, every instruction except entry and declared sync): exit 0, no trap and no violation, 540 deferred instructions executed; against the undeferred run `fb`, `vram`, `cram`, `vsram` and `regs` are 600/600 equal and `ram` is 583/600 with the first difference at frame 236;
  (c) a one-address file `004E50` (`vdp_write_register_shadow`'s VDP control write): exit 5 with `DEFER VIOLATION pc=004E50 address=C00004`.
  The full gate (a) also passes on idle 3000 (`end 34123168 3e8f0b185d41e8dd`) and level1 3600 (`end 41477885 69e9b33136f160a3`), each byte-identical between the two runs. The full gate (b) on the same three movies: idle 3000 4700 deferred instructions, level1 3600 9000, round1_long 14000 38350; every run exited 0 with no trap and no violation; `fb`, `vram`, `cram`, `vsram` and `regs` are equal on every frame of all three movies, and `ram` first differs at frame 236 in all three (idle 2963/3000, level1 2503/3600, round1_long 8216/14000). The difference is the deferral itself, not an interrupt accepted at a deferred PC (the rig would have aborted): in the idle trace the first difference is a 14-master-clock DRAM-refresh charge moving to the next non-deferred instruction, and the refresh deadline re-bases on processing time (V3), so its phase drifts. The deferred-vs-undeferred comparison is a report, not an equality gate; the equality gate is the game against the rig with the same set.
- Gate (combined, game half): with deferral set {004E48, 004E4E, 004E52, 004E56}, `trace-compare` identical over idle 3000 frames and level1 799 frames, frames identical, rig-against-reference numbers recorded. Negative self-test: different sets on the two sides must FAIL. This is the game-side worker's half plus `./dev trace-compare ... DEFER=build/gen/deferred.txt`.
- PASS: `./dev check-rig-defer` for the oracle half; the combined gate ends in `PASS: trace-compare` with `DEFER=` set (OPEN 7). `check-rig-defer` is not in `./dev test`; it should be added to `TEST_CHECKS` in `mk/test.mk`, and to `HEAVY_TARGETS` in `dev`, by the integrator.
- Depends on: D2, D3.
- State: oracle half done. Game half: see "D4 game half" below.

#### D4 game half: decisions

G1. Deferral is a run-time property of a deferral-capable build, not of the translated code. `tools/translate.py` emits the same C for every set (an earlier draft emitted an `INSN_DEFER` macro at deferred addresses; it was discarded because it needs one translated tree and one full compile per set, and it puts the filter outside the trace hook). `src/platform/m68k_rt.c` compiled with `-DM68K_DEFER` links a table `m68k_defer_set[]`/`m68k_defer_len` generated from a set file; `m68k_sync` sets `c->pc = pc` and returns 0 for a deferred PC before its loop (no `hw_sync`, no interrupt, no `cycle_end` change, no unwind), and `m68k_trace` returns before writing anything. `INSN` is unchanged: it still adds `pending` to `cycles`, sets `insn_pc` and stores the cost. Every PC is masked to 24 bits before the binary search. This is the oracle half's list, points 1-5, exactly.
Why: the shipped game needs no hook. A replaced function has no instruction boundary at a deferred address, so `build/ristar`, `build/ristar-headless` and `build/ristar-trace` contain no deferral code at all, and any set costs one small table and a relink.

G2. What may be deferred (`tools/m68k/deferral.py`, applied by the translator to the derived set and by `deferral.py table` to any set file; a violation fails loudly with the address): an instruction start of exactly one function, not a function-table entry, not in a RAM segment, not a declared sync point, no static hardware operand, no SR write, not RTE/RTR/TRAP/STOP, and not the fall-through successor of an SR write. The last rule is the "interrupt return" case: `m68k_irq_in_insn` stacks that successor, so a handler returns there. The entry rule covers every other resume point: `m68k_jump`, `m68k_resume` and interrupt vectors only reach table entries, and an interrupt at a boundary is only accepted at a non-deferred PC.
Why: the shipped game has no run-time deferral, so a deferred address that any other path could reach would sync in the game and not in the rig.

G3. The set file is one six-digit uppercase hex address per line, LF, strictly ascending; empty file = empty set. The game side is stricter than the rig's loader (no lower case, blank lines or CR), so a file both accept means the same set on both sides.

G4. Interrupt at a `SYNC` inside a hand-written function: `SYNC` is `m68k_sync_point`, the same path as `INSN`. A handler that returns normally runs nested and the hand-written frame continues. A handler that abandons the interrupted frame makes `m68k_sync` return 1; `SYNC` returns from `hand_XXXXXX`; `fn_XXXXXX` is a `musttail` wrapper, so control is back in the caller's resume loop, which sees its popped slot (review 0004 U2), exactly as for a translated body. The trace build counts, per sync point, interrupts accepted there and abandoned frames (G8), so a movie that exercises either case shows it.

G5. The no-hand build is retired by side-build T2: `./dev nohand`, the `build/nohand/*` rules and `hand_shim.c` source no longer exist (stale pre-T2 artifacts under `build/nohand/` are removed by `./dev clean`). Until T2 it linked the same generated and platform objects as the game, plus `hand_shim.c` (`hand_XXXXXX` was a `musttail` call of the translated body `orig_XXXXXX`), the `-DM68K_DEFER` runtime and the game's own set (`NOHAND_DEFER`, default `build/gen/deferred.txt`), and it was run (b) of the gate below and had to equal the hand build frame for frame. Since T2 the exact build is the pure translation with no hand-written function, and the accepted hand-written functions are linked into the decompiled build only (`mk/game.mk:23-31`, `mk/decomp.mk:26,36`).

G6. Source of truth after acceptance (review 0005 P1). An accepted function is the directory `src/game/hand/fn_XXXXXX/` with `fn_XXXXXX.c`, `meta.txt`, optional `states.txt`, and `accepted.txt` (SHA-256 of each file and the verify-leaf PASS line). The directory has the candidate-directory layout, so `tools/verify_leaf.py verify --candidate src/game/hand/fn_XXXXXX` verifies the shipped bytes in place. `tools/hand_accept.py accept` (`./dev hand-accept FN=XXXXXX [STATES=n] [VERIFY_SEED=s]`) copies the candidate to `build/hand/accept/`, checks the preprocessor rules, runs the leaf verifier on the staged copy, copies exactly those bytes into `src/game/hand/fn_XXXXXX/`, records the hashes and adds or updates the `replacements.txt` line; re-accepting a rewritten candidate replaces the directory. Every build of the decompiled objects and binaries runs `hand_accept.py check-shipped` first (the stamp is an order-only prerequisite of those targets only, `mk/game.mk:166-173`, `mk/decomp.mk:63,68,73,78,82,86,91,101,113,118,123,128,133`; the stamp recipe runs `check-shipped` when the stamp is out of date, `mk/game.mk:169-173`): it fails when a file differs from its recorded hash, a line has no directory, a directory has no line, `meta.txt`'s `sync=` differs from the line, or the source breaks the preprocessor rules: only `#include "m68k.h"`, `"m68k_hand.h"`, `"names.h"` and `#define` of a non-reserved name; no conditional directive, line continuation, trigraph, string literal, `extern`, `asm`, `__` identifier, or attribute other than `musttail`.
Defines: the leaf verifier compiles with `-DM68K_TRACE`, the game without it and the trace binary with it. Those rules leave the platform headers' trace hook as the only difference, which is the hook the game already has in every translated function.

G7. The symbol is `hand_XXXXXX` (the leaf verifier's candidate convention); the readable name stays in `meta.txt` and the names database. `mk/game.mk` defines `GAME_HAND_SRCS` from `hand_accept.py list`, which reads `replacements.txt`, never a wildcard; only `mk/decomp.mk` links those sources (`mk/game.mk:23-31`, `mk/decomp.mk:26,36`).

G8. Execution counts (trace build only): `RISTAR_COUNT_PCS=<set-format file>` and `RISTAR_COUNT_OUT=<file>` make `m68k_rt.c` count, per listed address, trace records, interrupts accepted there and abandoned frames, written at exit. `./dev check-hand` lists every sync point of every hand-written function; calls = records + abandoned frames at the entry. The hook is in `m68k_rt.c`, not `m68k_hand.h`, so the leaf verifier's harness links unchanged.

G9. `build/ristar-trace-defer` is built by `./dev build` for `build/gen/deferred.txt`, or by `./dev trace-defer DEFER=FILE` for another set; `build/ristar-trace-defer.set` is a copy of the set it was built with. `trace-compare` does not rebuild it, so building for set A and comparing with `DEFER=B` is the negative test; whoever builds it for another set rebuilds the default afterwards (`./dev trace-defer`), and `check-hand` refuses to run when the copy differs from `build/gen/deferred.txt`.

G10. OPEN questions tied to D4: OPEN 1, 6 and 7 were resolved by the oracle half and the game half follows them unchanged (filter in the single trace hook; `DEFER=` selects `build/ristar-trace-defer`; the combined gate ends in `PASS: trace-compare`). The planned combined gate named the set {004E48, 004E4E, 004E52, 004E56} of the worked example; that function is not hand-written, so the gates below use the set the game ships, `build/gen/deferred.txt`, derived from the replacement lines.

G11. Which functions are linked. The pilot took 02B758, 015FC8 and 0C8A98. The trace build's per-address counters (G8) over all eight movies show that 02B758 and 015FC8 are executed by no movie; they stay (they pass the leaf verifier and cost nothing), but nothing about the plumbing rests on them. Six more candidates are linked because the movies execute them, chosen among the candidates the verifier-tool worker was not rewriting (it rewrites 01A7D2, 016E6A, 015FC8 and 0C8A98): 004E5E (a sync point beyond the entry, 004E68, inside a loop: 19 iterations per call), 0C9D78, 0C9D4E, 05844A, 0044AE and 0C8DC0 (the most frequent, about 55 000 calls in round1_long). 0C8A98 also has a loop sync point (0C8AA0) and runs in every movie. A seventh, 004C24, passed the leaf verifier, the hand/no-hand gate and the rig gate, and was removed again because of G13.
Why: a function no movie executes proves nothing about the replacement path, the deferral set or the trace filter; the end-to-end evidence must come from code the movies run.

G12. Review 0005 P3 (a RAM value reused across a `SYNC`), checked by reading until the leaf verifier tests it. Seven of the nine functions have the entry as their only sync point, so every read follows the only `SYNC`. 004E5E reads ROM and RAM only after `SYNC(0x004E68)` in the same iteration; 0C8A98 reads its RAM count before the loop and never again. No function reuses a RAM value across a `SYNC`. Two keep a register in a C local across their loop's `SYNC`: 004E5E keeps d7's count, 0C8A98 keeps d5's multiplier and d1's count. That is the same value only if every interrupt handler restores those registers, which a 68000 handler must do; `./dev check-hand` prints the interrupts accepted at each function's sync points, and a handler that did not restore them would also show up as a decompiled/exact frame difference.

G13. Deferral is not invisible to the game: finding from `./dev check-ref-pictures`. With 004C24 (`decompressor_save_context`) linked as `sync=` (entry only), frames equal to the reference fell from 3599 to 2086 of 3600 in level1, 3199 to 1757 in pause, 5999 to 2115 in random, 13995 to 1812 in round1_long and 3515 to 3512 in attract, while the hand build still equalled the no-hand build and the rig with the same set on every frame. Bisection with deferral-capable no-hand binaries over level1: the pilot set alone and the full set without 004C24's four addresses both give 3599; the full set without any other single function gives 2086. The explanation consistent with both experiments (not traced instruction by instruction): 004C24 saves the decoder context and then sets FFE5BC, the flag the level-6 interrupt handler reads to resume the Enigma decoder at 004C3E. An interrupt that hardware accepts inside the function, before the flag write, sees the flag clear; deferred to after the RTS it sees the flag set, so the decoder runs a frame early and the game's timing moves for good. Making 004C36 (the flag write) a sync point, the full set without that one address, restores level1 to 3599 and pause to 3199. Consequences: (1) 004C24 is not linked until its candidate declares `sync=004C36`; (2) a lump may not move a RAM write that an interrupt handler reads across an interrupt that hardware would accept before it, which the leaf verifier cannot see (no interrupts) and the rig cannot see (it models the same deferral): only the comparison with the reference emulator does, so `check-ref-pictures` is part of `./dev test` and is the gate for every new hand-written function.
Why this is recorded here: the deferral model's assumption that a lump of at most 1120 clocks only delays interrupts harmlessly is false when the handler and the lump share a flag; review 0005 P3 names the mirror case (a RAM read hoisted across a SYNC).

#### D4 game half: gates as measured (9 hand-written functions, 35-address set)

Measured on the tree with 015FC8, 0C8A98 and 02B758 re-accepted from their rewritten candidate files (`./dev hand-accept`, each `PASS: verify-leaf ... states=20000`); every shipped `.c` is byte-identical to its file in `candidates/`.

- (a) Empty set, no replacement: the committed translator (`git archive HEAD tools`) and the working one, same database and ROM, replacements file with only `FFEA70 ram_FFEA70`: 47 of 47 generated `.c`/`.h` files byte-identical, `deferred.txt` empty (`PASS: gate-a identical=47`). The only other differences are the two new files (`functions.json`, `deferred.txt`) and the report line `deferred instructions: 0`.
- (b) Deferral on untouched code (`build/nohand/ristar-headless`: translated bodies, the game's set at run time): idle 3000, level1 3600, round1_long 14000 run to the end, exit 0, no trap. The rig with `--defer build/gen/deferred.txt` on the same three: exit 0, no violation, deferred instructions executed 4764, 9090 and 38504.
- (c) `./dev check-hand`: hand build against no-hand build, all six hash columns equal on every frame of all eight movies (attract 9000, idle 3000, level1 3600, options 3400, pause 3200, random 6000, round1_long 14000, sound_test 1740).
- (d) `./dev trace-compare ... TRACE_CYCLES=1 DEFER=build/gen/deferred.txt` with the replacements active: idle 3000 (34118407 instructions), level1 3600 (41468814), round1_long 3000 (34792497), identical with time. Negative: the same game against the rig given the empty set fails at record 2195205, against the set without 0C8A9A at record 3000205.
- (e) Execution counts per movie are printed by `./dev check-hand`; 015FC8 and 02B758 are executed by no movie; 0C8DC0 runs 55585 times in round1_long, 0C8A98 7670 times (loop sync point 0C8AA0), 004E5E 2-4 times per movie (loop sync point 004E68, 19 iterations a call). No movie accepts an interrupt at a hand-written sync point, so the interrupt-at-`SYNC` path is covered only by `./dev check-hand-helpers` (`ok sync-unwind`: a handler that abandons the frame makes `SYNC` return without running the rest of the function).
- (f) `./dev check-ref-pictures` on the default build: every movie exactly at its floor (attract 3515/9000, idle 2624/3000, level1 3599/3600, options 3399/3400, pause 3199/3200, random 5999/6000, round1_long 13995/14000, sound_test 1739/1740).
- P1: appending one byte to a shipped `fn_0C8DC0.c` makes `./dev build` fail with `fn_0C8DC0.c differs from the verified bytes`.
- `./dev test`: `PASS: test 26 checks` in 969 s with a peak of 458 MB for the whole run (`RISTAR_MEM_REPORT=1`); each check prints a `measured: <check> seconds=<s> max_rss=<M>` line. The longest are check-hand (377 s), check-verify-leaf (217 s), check-ref-pictures (204 s) and check-translate (74 s).

G14. `check-translate` translates into its own tree, `build/check-translate/gen`. It used to rewrite the shared `build/gen` without the RAM segment, so the next target translated again and recompiled the whole game in the middle of `./dev test`, and other agents saw a `build/gen` that was not the game's for that time.

### D5 - fork verifier

- Owner: strong worker.
- World: GAME.
- Files: `tests/verify/*`, `tools/verify.py`, `mk/verify.mk`.
- Work: entry hook; reference and candidate children with deferral; sync-point log (registers, CCR, imask, cycles, RAM hash); hardware access log; state at return; continuation to the next frame end with snapshot hashes; report of the first difference. Candidates: 0044AE (smoke) and 004E44 with the replacement of section 2.2. Self-test: five wrong variants of the 004E44 replacement (wrong flags at the loop head, missing `SYNC`, write before `SYNC`, wrong `CHARGE`, `a1` not materialised) each FAIL with the right reason.
- PASS: `./dev check-verify` (PLANNED) and `./dev verify-fn FN=004E44` (PLANNED).
- Depends on: D4.
- State: not started.

### D6 - coverage, perturbation and static checks

- Owner: weak worker.
- World: tools.
- Files: `tools/verify.py` and its self-test data.
- Work: edge coverage; entry-state perturbation; time shift; printed seed; integrator seed option; static check from `functions.json` (every CFG cycle has a sync point, lumps at most 1120, SR writers declared); candidate object symbol check; double build with UB traps. Self-test: mutants of the 004E44 replacement (comparison flipped, `- 14` to `- 12`, `16` to `32` in the flag width) are killed.
- PASS: `./dev check-verify-defences` (PLANNED).
- Depends on: D5.
- State: not started.

### D7 - integrator loop

- Owner: strong worker (integrator).
- World: both (the integrator's world).
- Files: none of its own except the logs; finalises `docs/briefs/decompile-function.md`.
- Work: re-verify with a hidden seed and the other movie; `./dev build`; `trace-compare` (rig with `build/gen/deferred.txt`) over idle 3000 and level1 to the current stop; frame comparison; rig-against-reference not worse than `docs/STATUS.md` section 7; worklist. Finalise the brief. Wave 1: five functions (004E44, 006402 for calls and a tail call, two RAM-only leaves with branches, one RAM loop); then waves of twenty to one hundred.
- PASS: not one line (OPEN 7 resolved): `./dev test` plus the whole-game checks in section 6.2, each of which prints its own `PASS:`.
- Depends on: D6.
- State: not started.

## 8. Open questions

Every `OPEN:` above, in one list:

1. Resolved (D4): yes. The `M68K_DEFER` build filters in the single trace hook (`m68k_trace`), so a deferred PC has no record; the rig filters its instruction hook the same way. `trace-compare` needs no new mode. (Section 3.2.)
2. The `verify-fn` last line after the move to edge coverage. Does `paths=<covered>/<total>` count edges or instructions? What is the exact line? (Section 6.1.)
3. How real calls are selected for fork replay: all calls, a fixed number, or a sample chosen for edge coverage? The old sampler is cut from the first slice. (Section 4.1.)
4. Which command builds the verifier binary and the per-worker candidate? Is there still a separate `verify-build` step, or does `./dev build` produce the record-all tree? (Sections 4.1 and 6.1.)
5. The integrator's hidden-seed option: name and syntax (`SEED=<n>`, `--seed N`, environment variable?). (Section 6.2.)
6. Resolved (D4): `DEFER=FILE` on `rig-run`, `compare-rig` and `trace-compare`; empty leaves every command as before. The rig gets `--defer FILE`, the game is `build/ristar-trace-defer`. (Section 6.2.)
7. Resolved (D4) for the oracle half: `./dev check-rig-defer` ends in `PASS: check-rig-defer`. The combined world-model gate ends in `PASS: trace-compare` with `DEFER=` set. D7's integrator loop is not one check: its gate is `./dev test` plus the whole-game checks. (Sections 6.2 and 7.)
8. Resolved (D3): the record-all tree is `build/verify/gen` and is written by
   the same `translate.py` run from the same emitted lines; `--verify-out`
   overrides it. (Section 4.3.)
9. Resolved (D3): `build/gen/deferred.txt` is one deferred instruction address
   per line, ascending, and contains no entry addresses. (Section 3.1.)
10. Rule 4 says one `CHARGE(<sum>)` per lump; the 004E44 example splits the last lump into two calls. Is a split allowed? (Section 2.2.)
11. The perturbed variant's RAM read set: is it collected once from the unperturbed call, or extended by each variant's own reads? (Section 4.5.)
12. D1's PASS says the brief contains "no placeholder", but the brief is a template with `<ADDR>`, `<SYMBOL>`, `<FILE>` and `<WORKER>` that the integrator fills. Does "no placeholder" mean no unresolved verifier command or status marker, or a filled brief for one specific function? (Section 7, D1.)
13. Resolved (D3): an in-image replacement needs the `sync=` field (possibly
    empty); an outside-image replacement keeps the two-field form and may not
    carry it. (Section 7, D3.)
14. Resolved (D3): the verifier links the hand-written outside-image symbol in
    both children; the record-all tree keeps a plain `musttail` wrapper with no
    hooks, and the comparison points are the call and its return in the caller.
    (Section 4.3.)

## History

The first version of this note required a replacement to keep the translation's per-instruction `INSN(pc, cost)` sequence. Review 0003 rejected that rule: the whole-game trace hashes the registers and SR at every `INSN`, so the rule forces every intermediate value and turns the replacement into the translation retyped. The review specified the sync-point contract, deferral and fork replay. This version replaces the old text.

| finding | old design | this design |
|---|---|---|
| V1 unsound | per-`INSN` log compared only `(pc, cost, cycles, pending)`, while the trace hashes all registers, SR and `cycles`; a late register store passes `verify-fn` and fails `trace-compare` | compare the full CPU state (all registers, CCR, imask) and a RAM hash at every non-deferred instruction, both sides |
| V2 readability | `INSN`-exact forces every intermediate register and flag value in order; only C spelling is free | exact state only at sync points, calls, tail calls, jumps to another entry and returns; free C between them |
| V3 unsound | a lumped charge moves the refresh deadline (`refresh_deadline = c->cycles + REFRESH_PERIOD` at processing time) and all later timing | declare sync points; the rig and the reference run defer at the same addresses, so all three worlds sync together; 1120 limit |
| V4 unsound | RAM compared only at the end; the platform reads RAM at line starts (68000-to-VDP DMA) | RAM hash at every sync point and at the return; fork replay against the live platform so DMA runs |
| V5 unsound | instruction coverage misses a branch direction and data-dependent mistakes | edge coverage (both ways of every branch, both DBcc outcomes, every jump-table target) plus perturbation |
| V6 will not scale | with no perturbation, rare branches never pass; the remedy "add a movie" is expensive per branch | perturbed entry states reach most edges; a function whose edges stay unreached waits |
| V7 will not scale | transcript format, sampler, size limits, the delicate `hw_sync` fields, non-returning functions | fork replay against the live platform; no capture file; continue to the next frame end |
| V8 hygiene | `build/verify/gen` has `orig_X`; a second, separately built tree can drift | record-all tree in the same `translate.py` run as `build/gen`; body-identity check |
| V9 unsound | "end of call = C return" includes tail-called functions and continuations that run in the same C frame | compare at the C return and at the next frame end; coverage counts only the function's own addresses |
| V10 unsound | `m68k_call` by address, no continuation after a call, no `SYNC`/`CHARGE`/flag helpers | function-pointer helper, `musttail` continuation, `m68k_hand.h` helpers (D2) |
| V11 unsound | no rule against moving a RAM read across a sync point or call | contract rule 7; time-shift perturbation |
| V12 will not scale | T1 owned 12 files and the rig was in no task; its candidate proved only the wiring | D1-D7, one world and one PASS each; D4 proves the world model on the untouched game before any hand code |
| V13 unsound | a deterministic worker-visible sample set is exactly what a worker tunes to | worker runs with a printed seed; integrator re-verifies with a fresh hidden seed, the other movie and different time shifts |
| V14 hygiene | 7-digit addresses; DESIGN section 5 says RTS masks while the generated code does not; the `noinline` rationale was wrong | 6-digit addresses everywhere; the RTS line matches `c->pc = (ret0);`; no `noinline` rationale |
| V15 unsound | SR writes take a pending interrupt inside the instruction (`m68k_irq_in_insn`), and RTE/RTR/TRAP have their own protocol; the contract did not cover them | exclude these functions from the first hundred |
