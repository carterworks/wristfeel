# Review 0002: review-0001 fixes, misc/system families, uncommitted runtime changes, main

Scope:
- commit 9f9e17a: `tools/m68k/program.py`, `src/platform/m68k.h`, `src/platform/m68k_rt.c` and their tests;
- `tools/m68k/families/misc.py` and `tools/m68k/families/system.py` (b10d830, 00f5b08);
- 56f59f2: `write_predecrement_long` in `tools/m68k/emit.py`;
- the uncommitted working tree in `m68k.h`, `m68k_rt.c` (`usp`, `m68k_reset`), `main.c`, `system.py`
  (`move usp`), `oracle/difftest/difftest.c` (usp), `mk/test.mk`, `mk/translate.mk`;
- `src/platform/main.c`, `src/platform/run.c` (only where the frame loop and snapshots are concerned) and `mk/game.mk`.

Not reviewed: `vdp_io.c`, `io.c`, `sched.c` (being rewritten). I read `sched.c` only to see how `hw_sync`,
`hw_irq_ack` and `cycle_end` behave today. I read Musashi under `$MUSASHI_SRC` (`m68k_execute`,
`m68k_set_irq`, `m68ki_set_sr`, `m68ki_check_interrupts`, `rte`, `addx`, `movem`) and `oracle/rig/main.c`.
I did not read the reference emulator's source. Nothing was built or run. Every finding below comes from
reading the code. The ones marked CONFIRMED have a complete code path that I traced on both sides
(game and rig).

## Verdict on the review-0001 fixes

| finding | verdict |
|---|---|
| F1 call continuation | **Correctly fixed.** `call`/`call_indirect` now end in `goto(RET)`, which emits nothing, a `goto`, or a musttail call into the function that owns RET. `_require_continuation` turns any future silent fall-through into a translate-time error. I checked every shape: RET in the same function, RET at another function's entry, RET owned by no function (`m68k_jump` → loud trap), callee that drops its return address (resume fails → `return` → the outer frame's loop matches), `pea X; rts` (resumed iteratively in the caller's loop), and recursion where an inner frame matches an outer RET. All are semantically correct, because all CPU state lives in `struct cpu`. |
| F2 I/O time | **Fixed for base costs, with one exception (G4).** With `pending`, hardware sees the instruction's start time, as in the rig. But extra cycles are still added directly to `c->cycles`, and MOVEM adds them *before* its bus accesses. |
| F4 interrupt resume | **Correctly fixed.** `m68k_irq` runs the same resume loop and traps only when no function owns `c->pc`. |
| F5 guaranteed tail calls | **Correctly fixed.** Conditional tail calls, `m68k_jump` and the replacement wrappers are all musttail. The only remaining plain calls are calls on purpose (BSR/JSR, `m68k_resume`, `m68k_run`), and their depth is bounded by the 68000 call depth. |
| F6 24-bit return PCs | **Correctly fixed** for every writer of `c->pc` (ret, indirect jump/call, static targets, vector, pushes). Masking introduced a parity question that review 0001 could not see: the rig keeps the PC's upper byte (G5). |
| F11 trap address | **Correctly fixed** (`c->insn_pc`). |

Deferred charging (`pending`): I traced every path: INSN, `m68k_sync`, both flushes in `m68k_irq`, a function
returning across C frames, `m68k_resume`, `m68k_run`, a trap (it exits), the RAM-segment guard (it runs before
the first INSN and touches no hardware), `hw_sync`'s refresh cost, FIFO/DMA stalls that move `g_cpu.cycles`
forward, and the frame rebase `cycles -= FRAME_MCLK`. I found no path that loses or double-charges a cycle.
What can go wrong is *when* things happen relative to sync points: G1, G2, G3 and G4. Replacements charge nothing
(F10, still open; see section F).

## Findings

### G1 - after an interrupt handler returns, the interrupted instruction runs without a sync check
- Severity: **wrong timing** (CONFIRMED by both code paths; probably hit within the first few frames of a real run).
- Where: `src/platform/m68k_rt.c:28-34` (`m68k_sync`) and `src/platform/m68k.h:61-68` (`INSN`).
- What happens: INSN(P) calls `m68k_sync` once. `m68k_sync` runs `hw_sync`, then
  `while (irq > imask) m68k_irq(c, P)`. The handler runs, and `m68k_irq` adds the RTE's cost on the way out. If
  that cost (or the whole handler, if its last instructions did not sync) carries `cycles` past `cycle_end`,
  nothing syncs again: INSN goes on and instruction P runs before the event is processed. In the rig, the RTE
  ends one `m68k_execute(1)`, and the next loop iteration checks `cycles >= cycle_end` and runs `hw_sync`
  *before* P (`oracle/rig/main.c:348-366`). If that sync raises an interrupt, the rig takes it with return address
  P. The game takes it one instruction later, with return address P+len.
- Scenario: the V-interrupt handler ends in `rte` (20 cycles = 140 clocks) that starts 60 clocks before a line start.
  The rig processes the line start (H-interrupt counter, render the line) before P. The game runs P first. If P
  reads `$C00004` or `$C00008`, the two runs read different values. The instruction traces differ at P+len (game)
  versus H-interrupt entry (rig). Each frame has about a 4 % chance of this (140/3420 per handler return).
- Fix (one function): make `m68k_sync` a loop that re-checks both conditions after each handler:
  ```c
  void m68k_sync(struct cpu *c, uint32_t pc)
  {
    for (;;) {
      c->cycles += c->pending;
      c->pending = 0;
      if (c->cycles >= c->cycle_end) hw_sync(c);
      if (c->irq <= c->imask) return;
      m68k_irq(c, pc);
    }
  }
  ```
- Test (`tests/platform/test_core.c`): a stub `hw_sync` records the cycle of each call, and a stub handler (a
  hand-made `m68k_fn`) adds `pending` so that its end crosses `cycle_end`. Assert that a second `hw_sync` happens
  before control returns to the caller of `m68k_sync`.

### G2 - a pending interrupt is not accepted when an SR write or RTE lowers the mask
- Severity: **wrong timing** (CONFIRMED; it happens in the reference runs: the `e` edge 0x42E8 → FFEA70 in
  `docs/notes/ram_code.md` is an H-interrupt accepted by an RTE).
- Where: `tools/m68k/families/system.py:28-37, 100-108` (`_apply_sr`, `emit_rte`); `src/platform/m68k_rt.c:20-26`.
- What happens: Musashi's `m68ki_set_sr` calls `m68ki_check_interrupts()`, so `move #$2300,sr`, `andi #$f8ff,sr`,
  `eori`/`ori` to SR and `rte` take a pending interrupt inside the instruction. The return address pushed is the
  next instruction (for RTE, the popped PC). The native `m68k_set_sr` only stores the mask, and the interrupt waits
  for the next sync, which can be a whole line (3420 clocks) later.
- Scenario: the H-interrupt becomes pending while the V-interrupt handler runs at mask 6. The handler's `rte` pops
  SR 0x2300. The rig enters the H-interrupt immediately: `FFEA70`, pushed PC = the popped PC. The game resumes
  the main loop and enters the H-interrupt at the next line start, with a different PC and different register
  values on the stack.
- Fix: section D, rule R3.
- Test: section D.

### G3 - F7 is still open: the game may sync before an interrupt handler's first instruction; the rig never does
- Severity: **wrong timing** (CONFIRMED by reading Musashi: `m68k_execute` takes the interrupt at its top and then
  runs one instruction in the same call, with no sync in between).
- Where: `src/platform/m68k_rt.c:36-60`.
- Scenario: the same as F7 in review 0001: an event falls within 308 clocks after the sync that delivered the
  interrupt.
- Fix: section D, rule R2.

### G4 - MOVEM charges its per-register extra before its bus accesses
- Severity: **wrong timing** (CONFIRMED by reading; the difftest cannot see it, because it checks the order of
  accesses, not the time of each one).
- Where: `tools/m68k/families/misc.py:96-98`. The root cause is `Ctx.add_cycles` (`tools/m68k/emit.py:36`), which
  writes `c->cycles` directly.
- What happens: `movem.l d0-d3,(a6)` with a6 = `$C00000` (data port) emits `c->cycles += 32*7` and then the eight
  word writes. The VDP sees every write 224 clocks later than in the rig, where all accesses of one instruction
  happen at its start time. With a FIFO stall the end times also differ: the game gives
  `max(slot, T0+extra) + base`, the rig gives `max(slot, T0) + base + extra`. No other family emits an extra before a
  memory access: muldiv reads its source first, and Bcc/DBcc/Scc touch no memory.
- Fix (one line): make `add_cycles` emit `c->pending += (amount) * 7;`, so all extras are deferred like the base
  cost. In the difftest harness, compare `cycles + pending` (or flush `pending` after the case function). Add an
  assertion to `tools/m68k/emit.py` or a unit test: no emitted block writes `c->cycles` directly.
- Test: a program-level case in `run_tests.py`: `movem.l d0-d1,$C00000` with a bus stub that records
  `g_cpu.cycles` at each write. All four writes must see the same T0.

### G5 - RAM code entered through `jmp $9000.w` runs with PC = $FFFF9000 in the rig and $00FF9000 in the game
- Severity: **wrong result for comparisons** (register traces and the stack in RAM). The game's own behaviour is
  unaffected unless code compares addresses. PLAUSIBLE: the code path is certain, but the instruction was not
  executed in a trace comparison.
- Where: `tools/m68k/decode.py:122-139` resolves `pcdisp`/`pcindex` from the 24-bit address of the instruction. So
  do the BSR/JSR return addresses pushed by `_push_return` and the `ret` pushed by `m68k_irq`. Musashi's
  `m68ki_jump` keeps all 32 bits of the PC, and `jmp $9000.w` sign-extends to `$FFFF9000`.
- Scenario: frame 1714, the FF9000 block, `lea ($5e,pc),aN` (docs/notes/ram_code.md). The rig loads
  `$FFFF9074`, the game loads `$00FF9074`, and the first layer-4 trace comparison that reaches it stops there. An
  interrupt taken inside the block pushes `$FFFF9xxx` in the rig and `$00FF9xxx` in the game. Whether the reference
  (and the real 68000) keeps the upper byte is a question for the platform specification. Answer it from a
  refemu RAM dump, not from its source.
- Fix: add a `pc_high` byte per RAM segment to `db/ramcode.txt` (FF for the FF9000 block, 00 for FFEA70, which is
  entered through a vector holding `00FFEA70`). Use it for the `EA.value` of `pcdisp`/`pcindex`, for pushed return
  addresses, and for the `ret` of an interrupt taken inside the segment. Keep the masked value for every
  `c->pc` comparison. If the reference turns out to drop the byte, make the rig mask Musashi's PC instead.
- Test: a `run_tests.py` case that translates a tiny RAM segment with `pc_high = FF`, runs `lea (2,pc),a0` and
  `bsr`, and checks `a0` and the pushed long.

### G6 - snapshots record a stale PC
- Severity: **wrong result for comparisons** (state files, `regs` column of the CPU block). CONFIRMED.
- Where: `src/platform/run.c:165` writes `g_cpu.pc`. In the game, `c->pc` is only set at transfers, so at a frame
  end it holds the last return or jump target. The rig refreshes `g_cpu.pc` from Musashi before every
  `hw_sync` (`save_musashi_state`).
- Fix: `m68k_sync` sets `c->pc = pc;` first. This is safe: every reader of `c->pc` (resume loops, the `m68k_irq`
  loop, `m68k_run`, `m68k_jump`) reads it right after a writer, with no INSN in between. Mask the PC in the snapshot
  on both sides, or follow G5.
- Test: compare `state/000001.bin` cpu words of game and rig in a short headless run once boot works. A unit test:
  after `m68k_sync(c, 0x1234)`, `c->pc == 0x1234`.

### G7 - trace mode (T1) is accepted silently in the game, and interrupt entry does not clear it
- Severity: **latent** (the game never sets T1).
- Where: `tools/m68k/families/system.py:33` stores T1 in bit 2 of `c->s` so that the difftest can compare SR reads.
  `m68k_irq` pushes it and keeps it, while a 68000 clears T on exception entry. Trace exceptions are not
  translated, so in the game this would run on silently instead of stopping loudly.
- Fix: the game's `m68k_set_sr` traps with "trace mode" when bit 15 is set. The difftest harness has its own
  `m68k_set_sr` and keeps the current behaviour.

### G8 - `check-game-objects` does not prove what it claims
- Severity: **hygiene** (it becomes **latent** for the wasm build).
- Where: `mk/game.mk`, `check-game-objects`.
- Problems:
  1. The path tests loop over `$(ALL_GAME_OBJS)`, the makefile's own list, which is under `build/game-obj` by
     construction. They can never fail. They would not detect `#include "../../oracle/m68k/…c"` in a `src/` file, or
     an extra object passed through `LDFLAGS`.
  2. `nm … 2>/dev/null || true`: if `nm` fails (wrong format, a `.wasm`, a missing tool), the symbol list is
     empty and the check passes.
  3. The symbol pattern is a denylist of names.
- Fix: compile game objects with `-MMD`. Fail if any dependency of any game object lies outside `src/`,
  `$(BUILD)/gen/` or the compiler/SDL system include directories. Link with `-Wl,--trace` (both ld.lld and wasm-ld
  support it), and fail if any linked input is not in the allowlist. Treat a non-zero `nm` status as FAIL. For
  wasm, run `llvm-nm` on the objects or use `--emit-symbol-map`.

### G9 - `m68k_trap_unknown` writes `build/run/unknown_targets.txt` by default
- Severity: **hygiene** (DESIGN.md section 12 rule 2: shared code may write files only for opt-in test outputs).
- Where: `src/platform/m68k_rt.c`, `m68k_trap_unknown`.
- Fix: write the log only when `RISTAR_UNKNOWN_LOG` or a `--unknown-log` option is given, and make the run targets
  pass it.

### G10 - bus-access differences from the real 68000 that the rig shares
- Severity: **hygiene** (document them). They matter only when the operand is an I/O port, and the rig, built on
  Musashi, has the same behaviour, so layer 4 cannot see them. The reference might not.
  - MOVEM memory→registers: a real 68000 reads one extra word after the last register. The game and Musashi do not.
  - MOVE from SR to memory: a real 68000 reads the destination before writing (like CLR). The game and Musashi do not.
  - ADDX.L/SUBX.L `-(Ay),-(Ax)`: the game follows Musashi (high word first for the destination write).
- Fix: list them in `docs/translator.md` section 10 next to the CLR note.

### G11 - small items in the uncommitted changes
- Severity: **hygiene**.
- `mk/test.mk`: `check-difftest` prints `PASS: difftest` as its last line, not `PASS: check-difftest` (AGENTS.md
  convention). `check-ram-trampoline` joins `TEST_CHECKS`, and STATUS.md says it fails at 2c0ae93. Make sure the
  working-tree test fix lands in the same commit, or `./dev test` goes red.
- `src/platform/m68k_rt.c`, `m68k_reset`: the comment says "The 68000 leaves Z set at reset". The CCR is undefined
  after a real reset. The reason for Z is to match the oracle (Musashi's initial flag state, SR 2704). Reword the
  comment. Also reset `pending`, `irq` and `usp`, so that tests reusing a `struct cpu` start clean.
- The usp difftest transfer (`difftest.c`) is correct: `M68K_REG_USP` is written after the SR write, so Musashi
  stores it in `REG_USP`. The `move usp` emitter is correct for both directions. `mk/translate.mk` (excluding
  `db/claims.txt`) is correct.

### Checked and found correct (B, C)
- `misc.py`: MOVEM predecrement order (A7…D0, low word first through `write_predecrement_long`). When the base
  register is in a predecrement list, its initial value is stored. When the base register is in a postincrement
  load, the final address wins. `movem.w` loads sign-extend into data registers. Empty lists leave the base
  unchanged. MOVEP byte lanes. LINK/UNLK with A7 (`link a7` stores the decremented A7, `unlk a7` loads without +4),
  SWAP, EXT, EXG and TAS flags all match Musashi. TAS is not used by Ristar; note that real Mega Drive hardware does
  not complete TAS's write cycle, which matters only if it is ever used.
- `system.py`: SR/CCR immediates mask correctly. RTE pops SR, then PC. RTR touches only the CCR. CHK/TRAPV trap
  only on their condition. ALWAYS_TRAPS are loud and none is executed in the reference runs. Address wrap at 24
  bits is handled by the bus on every access, and the A7 byte step lives in the shared EA helpers.
- `write_predecrement_long`: it materialises the value once, writes `addr+2` then `addr`, and is used only for
  `move.l …,-(An)` and `movem.l …,-(An)`, which is exactly Musashi's set (`m68ki_write_32_pd` and the MOVEM
  loop).

## D. Interrupt acceptance: the rule the native runtime should implement

What the rig does (Musashi + `oracle/rig/main.c`) at every instruction boundary:
1. If `cycles >= cycle_end`: `hw_sync`, then pass `g_cpu.irq` to Musashi.
2. `m68k_execute(1)`: if `irq > mask`, take the interrupt. The acknowledge happens at the current `cycles`, +44·7
   is charged in the callback, and then **the handler's first instruction runs in the same call, with no sync**.
   Otherwise one instruction runs.
3. Inside that instruction, an SR write or RTE that leaves `irq > new mask` takes the interrupt immediately. The
   acknowledge happens at the instruction's *start* time (the rig charges after `execute`), the pushed PC is the
   next instruction (for RTE, the popped PC), and the pushed SR is the new SR. `execute` then returns, so a sync
   (step 1) **may** happen before the handler's first instruction.
4. `cycles += cost` (minus the 44 already charged), and propagate `g_cpu.irq` to Musashi.

`m68k_set_irq` never takes an interrupt by itself, and `g_cpu.irq` changes only in `hw_sync` and in the acknowledge.
So outside rule 3, an interrupt can only become acceptable right after a sync. The native "interrupts at sync
points" model is therefore complete once R1-R3 are added:

- **R1 (boundary, fixes G1):** `m68k_sync(c, P)` is the loop shown in G1. Flush `pending`; if
  `cycles >= cycle_end`, call `hw_sync`; if `irq <= imask`, return; otherwise `m68k_irq(c, P, IRQ_AT_BOUNDARY)`
  and repeat. It also sets `c->pc = P` (G6).
- **R2 (no sync before the first handler instruction after a boundary acceptance, fixes G3/F7):** in `m68k_irq`,
  after `cycles += 44*7`, and only in mode `IRQ_AT_BOUNDARY`:
  `if (c->cycle_end <= c->cycles) c->cycle_end = c->cycles + 1;`
  The handler's first INSN then sees `cycles < cycle_end` (its `pending` is 0) and does not sync. Its second INSN
  has `cycles >= first instruction's cost > 1` past that point, so it syncs, and `hw_sync` recomputes the true
  `cycle_end`. This is exactly the rig's step 2 followed by step 1 of the next iteration. Condition: nothing but
  INSN and `hw_sync` may interpret `cycle_end` (true today: only `sched.c` and `m68k.h` use it; the platform
  rewrite must keep it so, and `hw_update_irq`'s `cycles + 1` stays compatible).
- **R3 (acceptance inside SR-writing instructions, fixes G2):** add a Flow hook `after_sr_write(ctx, next_pc_expr)`.
  `system.py` calls it after `_apply_sr` in `move_to_sr`, `andi_sr`, `ori_sr`, `eori_sr` (next = `insn.addr +
  insn.length`) and in `rte` (next = the popped PC, before `flow.ret`). `ProgramFlow` emits
  `if (c->irq > c->imask) m68k_irq(c, NEXT, IRQ_IN_INSN);`. `TestFlow` emits nothing, because the harness has no
  interrupt source. In `m68k_irq`, move the `pending` flush to *after* `hw_irq_ack`, so that the acknowledge happens
  at the instruction's start time as in the rig. The end time is identical either way. No R2 suppression in this
  mode. When the handler returns, an SR write falls through to the next instruction's normal INSN, and an RTE
  returns with `c->pc` = the popped PC. The outer `m68k_irq` or resume loop then matches it, and R1 re-checks a
  sync. CCR-only writes (`move to ccr`, `andi/ori/eori ccr`, `rtr`) do not check, as in Musashi.
- Unchanged: a hardware write that changes the interrupt line keeps setting `cycle_end = cycles + 1` (it already
  equals the rig: the next boundary syncs, then accepts).

Unit tests that pin the rule (`tests/platform/test_core.c` with stub `hw_sync`/`hw_irq_ack` recording
`(event, cycles)`; hand-made handlers as `m68k_fn`; or translated snippets in `tests/translate/run_tests.py`):
1. R1: a handler whose RTE crosses `cycle_end` → `hw_sync` is called again before `m68k_sync` returns, and a level
   raised by that sync is accepted with return address P.
2. R2: an event 100 clocks after the accepting sync → no `hw_sync` at the handler's first INSN. `hw_sync` happens at
   the second INSN with `cycles = T + 308 + cost1`, and `cycle_end` afterwards equals the stub's next event.
3. R2 negative: the event 400 clocks later → no artificial change to `cycle_end`.
4. R3 move to SR: `irq = 4`, `imask = 7`, `move #$2300,sr; moveq #1,d0` → acknowledged once at `T0`; stacked
   PC = address of `moveq`; stacked SR = `$2300 | ccr`; the handler's first INSN starts at `T0 + (12+44)*7`;
   `moveq` runs after the handler.
5. R3 RTE: a level-6 handler returns to SR `$2300` while `irq = 4` → the level-4 handler runs before P, its stacked
   PC is P, and C stack depth returns to the starting depth.
6. R3 negatives: `ori #$0700,sr` with `irq = 4` (no acceptance); `andi #$fdff,sr` that sets mask 5 with `irq = 4`
   (no acceptance); `move #$2400,ccr`-style CCR writes never accept.
7. Layer 4: add `cycles` to the trace record on both sides (game: after INSN's flush; rig: `g_cpu.cycles` in the
   hook, which already includes the +44). Then run hand-assembled ROM snippets through the rig and the game. Any
   timing divergence then shows at the first instruction, instead of frames later in a RAM hash.

(Alternative: change the rig so that it syncs before a handler's first instruction. Musashi's API cannot do that
cleanly, because the interrupt and the first handler instruction happen inside one `m68k_execute`, so R2 is the
cheaper side to change.)

## E. Frame loop, binaries and the wasm build

- `main.c` ends in `m68k_run` (never returns), and the frame point is `plat_pace_frame()` deep inside the C stack
  (`run_frame_done` ← `frame_end` ← `hw_sync` ← INSN). For the browser this needs stack switching. **JSPI is the only
  viable option with guaranteed tail calls:** Binaryen's Asyncify transform does not handle `return_call`, as far as
  I know (verify with a 20-line test before relying on it). It would also have to instrument essentially all 5125
  translated functions, because any INSN can reach `plat_pace_frame`. Recommended fallback instead of Asyncify: run
  the game in a Web Worker whose `plat_pace_frame` blocks on `Atomics.wait` and posts the frame to the main thread
  (needs COOP/COEP headers). Both keep game and shared code unchanged.
- Stack: Emscripten's default `STACK_SIZE` is 64 KiB. Native depth = 68000 call depth + resume nesting + nested
  interrupts, each frame a large generated function. Measure the deepest native stack over both movies (record
  the lowest address of a local in `m68k_sync`) and set `-sSTACK_SIZE` with a 4× margin. The largest function today
  has 388 instructions and the generated C is 25 MB; both are fine for wasm engines' limits, but expect a long
  first compile.
- Required flags: `-mtail-call` (musttail), `-sEXIT_RUNTIME=1` or a JS handler, so that `exit(0)`/`exit(3)` from
  `run_frame_done` and the traps show a message instead of a dead page.
- File system: `bus_load_rom` and opt-in outputs are allowed. `m68k_trap_unknown`'s default log path is not (G9).
  `getenv` is fine.
- SDL: only `backend_sdl.c` includes SDL; the grep in `check-game-objects` enforces it. It catches
  `#include "SDL.h"` and `<SDL2/…>`.
- `check-game-objects`: see G8. As written, it would pass a wasm build that links an oracle object.
- `mk/game.mk` otherwise: every object depends on every header (correct and simple). The trace binary is a full
  `-DM68K_TRACE` rebuild (correct). `-O2 -g` is fine for wasm too.

## F. Advice for the per-function verifier (and F10)

Capture at the `fn_X` wrapper. Every entry goes through it: JSR, tail call, fall-through from another function,
`m68k_resume`, interrupt vector. A capture taken only at JSR sites misses most entries. Record the complete runtime
state: d/a/usp, flags, imask, `irq`, `cycles`, `cycle_end`, **`pending`** (it holds the cost of the JSR/BSR that
entered, which is not yet charged), all 64 KiB of RAM (the function reads caller arguments above SP), and the
platform state the callee subtree can touch (VDP registers, FIFO, DMA, counters, I/O).

Define the end of a call as "the C call `fn_X(c)` returns". Compare `c->pc` there too. A function may leave by
dropping its return address, by `pea`/`rts`, or by tail-calling into another function, and the replacement must do
the same. Compare `cycles + pending`, not `cycles`. Also compare the *sequence* of hardware accesses with the cycle
of each one.

Replay with `cycle_end = INT64_MAX` only for captures whose real execution did not sync (cycles at exit <
`cycle_end` at entry). For calls that did sync inside (the callee subtree reaches INSN with `cycles >= cycle_end`:
frame end, `plat_present`, snapshot, even `exit`), replay against a recorded transcript of hardware reads instead
of the live platform, and stub `hw_sync` so that it asserts it is called at the same cycles. Rebase absolute times:
`frame_end` subtracts `FRAME_MCLK` from `cycles`.

The contract for replacements (closing F10) has to be explicit:
1. Enter with `pending` untouched, leave with the RTS's cost in `pending` and `c->pc` set exactly as the original
   (`& 0xFFFFFF`).
2. Every call to another function goes through one runtime helper that pushes the return address, calls, runs the
   resume loop, and returns whether the 68000 left this function. A plain C call silently breaks the
   dropped-return idiom.
3. Before every hardware access and at every loop back-edge, call `INSN(original_pc, original_cost)` (or a
   `SYNC_POINT` with the same semantics). Straight-line RAM-only code may use one `CHARGE(total)`, but only if the
   verifier proves equal `cycles + pending` on every captured path.
4. Layer-4 traces cannot stay instruction-exact across a replaced function. Record function entry/exit (pc,
   cycles) in the trace and compare at those points.

Coverage: report which `orig_X` blocks the captured states exercised, and refuse to accept a replacement whose
uncovered blocks are not argued in the brief.
