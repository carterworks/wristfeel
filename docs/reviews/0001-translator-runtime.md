# Review 0001: translator and runtime core

Scope: `aff0aad..1862ac0` (decoder, emitters, families, cycles, analysis, jump tables, image, program,
translate) plus `src/platform/m68k.h`, `src/platform/m68k_rt.c`, `src/game/ram_trampoline.c` at HEAD.
The rig (`oracle/rig/main.c`, untracked) and `tools/m68k/families/misc.py` (untracked) were read only
where a finding depends on them. Experiments were hand-assembled programs run through the real
`tools/translate.py` + `m68k_rt.c` + `bus.c`, using the `tests/translate/run_tests.py` harness
(outputs in `build/diag/review0001/cases/`).

## Verdict

The core is in good shape. The single-instruction emitters are well verified. Every committed family
passes the Musashi difftest including cycle extras. I found no undefined shifts, no signed overflow and
no double reads of memory in the generated C. The whole-program model also holds up: all CPU state
lives in `struct cpu`, so the resume rule is semantically sound whichever C frame picks up a return
address. Jump-table recovery can only add or miss function entries, and every indirect transfer is
looked up at run time, so a wrong table splits a function (harmless) or traps loudly with the
address. I found one silent wrong-code path in the program layer. After a `bsr`/`jsr`, the generated
C falls into whatever block comes next in address order, not into the return address (F1). Today's
analysis has no live instance of it. 35 calls sit one step away, where the call is the function's
last block and the return address is another function's entry. It turns live when new entries are
added (db growth, replacements). The other important finding is about timing parity with the rig.
The game charges an instruction's cost before its memory accesses, and the rig charges it after. So
VDP status, HV counter and FIFO-wait results differ by one instruction time between the two (F2).
Layer 4 will report this as translation divergence. Finally, `./dev test` runs no instruction
difftest at all (F3). The rest are loud-failure or portability issues.

## Findings

### F1 - call does not continue at its return address (silent wrong code)
- Severity: major (silent; latent: 0 live instances, 35 near-instances in today's analysis). Status: CONFIRMED.
- Where: `tools/m68k/program.py:96-118` (`ProgramFlow.call`, `call_indirect`). `emit_insn` only calls
  `fallthrough` for `flow == "next"`, and the BSR/JSR emitters never call it, so after
  `while (c->pc != RET) {...}` the C code falls into the next label in sorted order.
- Scenario (hand-assembled, run through the real translator), entry 0x206 added via `db/entries.txt`:
  ```
  000200  beq.s  $210        ; Z=0, not taken
  000202  bsr.w  $400        ; RET = 0x206
  000206  moveq  #1,d0       ; entry of another function (H)
  000208  rts
  000210  moveq  #2,d1       ; part of fn_000200 (reached by the beq)
  000212  rts
  000400  rts
  ```
  Expected d0=1, d1=0. Produced: d0=0, d1=2. After the call, `fn_000200` falls into `L_000210`.
- Today's ROM: 35 calls (e.g. `jsr $5176` at 0x0312AE in fn 030F0A, `bsr.w $6130` at 0x006124 in fn 00611C) have
  RET = another function's entry and are the last block of their C function. They work only because the function
  returns with `pc = RET` and the caller's resume loop calls `fn_RET` one C frame deeper. This breaks if the
  caller is `m68k_irq` (F4). If a later block is ever added to such a function, the code silently runs that block instead.
- Fix: end `call` and `call_indirect` with `self.fallthrough(ctx)`. That emits nothing when RET is the next block,
  `goto` when RET is elsewhere in the function, and a musttail tail call when RET is another entry.
- Test: add the program above to `tests/translate/run_tests.py`. Also add a translate-time assertion that every
  block without a terminal transfer is followed by the block at `addr + length`.

### F2 - game and rig disagree on the time at which an instruction's I/O happens
- Severity: major (makes layer-4 comparisons diverge on timing-sensitive reads; also changes the game's view of VDP
  status relative to refemu). Status: CONFIRMED by code path (both sides read `g_cpu.cycles`).
- Where: `src/platform/m68k.h:57`: `INSN` does `c->cycles += cost` before the instruction body. In the rig
  (`oracle/rig/main.c:368-382`), Musashi runs the body during `m68k_execute(1)`, and only afterwards does
  `g_cpu.cycles += used*7`. `vdp_read_status`, HV reads (`line_offset()`), `fifo_schedule_write` (which may move
  `g_cpu.cycles` forward for a FIFO wait) and the DMA start all use `g_cpu.cycles`.
- Scenario: `move.w ($C00004).l,d0` (0x3039, 16 cycles) starting at line offset `HBLANK_START - 50` clocks. The rig
  reads the status at T and sees H-blank = 0. The game reads at T+112 and sees H-blank = 1. FIFO-full/empty bits and
  DMA-busy differ the same way, and a FIFO wait stalls from different reference points, so the two total times differ too.
- Fix (pick one convention and use it in both): make the rig charge the table base in its instruction hook, before
  execution, and add only `used - base` afterwards. That matches the game, where extras are almost all on
  non-I/O instructions. Or make `INSN` charge after the body (costlier: every emitter's exits would need it).
  Check which convention refemu (Genesis Plus GX) uses, so layer 3 agrees as well.
- Test: a rig-vs-game micro-run that polls `$C00004` in a loop across an H-blank edge, with matching trace hashes.

### F3 - `./dev test` never runs the instruction difftests
- Severity: major (a check that gives false confidence). Status: CONFIRMED by reading the target list (not run
  with a mutated emitter).
- Where: `mk/test.mk:1-4`. `TEST_CHECKS` contains only `check-difftest-selftest`. `check-translate`
  (`tests/translate/check.py`) only translates, compiles and runs 16 program-level cases with
  `cycle_end = 2^60` (no interrupts, no cycle assertions).
- Scenario: change `flag_sub` in `tools/m68k/emit.py` to compute C from the masked result. `./dev test` still prints
  `PASS: test` (no check executes an emitter against Musashi).
- Fix: add `check-difftest`, running `FAMILY=all CYCLES=1` (all committed families, cycle extras included), to
  `TEST_CHECKS`. Add a program-level test where `cycle_end` is small and a stub hardware raises an IRQ.

### F4 - interrupt entry does not apply the resume rule
- Severity: minor (loud, but a false trap that would stop boot). Status: CONFIRMED.
- Where: `src/platform/m68k_rt.c:41`. `m68k_irq` calls `m68k_jump` once and then traps if `c->pc != ret_pc`. Calls
  in translated code use `while (c->pc != RET) { if (!m68k_resume(c)) return; }`.
- Scenario: level-4 autovector at 0x300: `pea ($310).l; rts`, and at 0x310 (entry): `moveq #5,d3; rte`. Same code
  through `jsr` works (test `pea_rts`). Through `m68k_irq(&g_cpu, SENTINEL)` it produces
  `TRAP pc=EEEEEE: interrupt handler returned to an unexpected address`. The same trap happens for any handler
  whose top-level function ends in an F1-style call.
- Fix: `while (c->pc != ret_pc) if (!m68k_resume(c)) m68k_trap(c, ret_pc, "...");`
- Test: the program above, as a run_tests case that calls `m68k_irq`.

### F5 - unbounded C stack where tail calls are not guaranteed
- Severity: minor (native `-O2` is fine; `-O0`, sanitizer builds and the planned wasm build are not). Status: CONFIRMED.
- Where: `tools/m68k/program.py:77` emits `if (cond) return fn_X(c);` without musttail (63 sites in today's gen).
  `src/platform/m68k_rt.c:61` (`m68k_jump`: `if (fn) fn(c);`) is a plain call that generated code reaches through
  `musttail return m68k_jump(c)`.
- Scenario: A at 0x200: `subq.l #1,d0; bne.s $210; rts`, and B (entry) at 0x210: `bra.s $200`, with d0 = 3,000,000.
  At `-O0` the program segfaults (exit -11). At `-O2` it passes. The game build is `-O2`, and objdump shows
  `m68k_jump` ending in `jmp *%rax`, so native is fine today. Also, `musttail` on wasm32 without `-mtail-call` is a
  compile error ("WebAssembly 'tail-call' feature not enabled"): loud, but the web build must pass `-mtail-call`.
- Fix: emit `if (cond) { __attribute__((musttail)) return fn_X(c); }`. In `m68k_jump`, write
  `if (!fn) m68k_trap_unknown(c); __attribute__((musttail)) return fn(c);`.
- Test: the loop above, compiled at `-O0`, in check-translate.

### F6 - return PCs are not masked to 24 bits
- Severity: minor (loud). Status: PLAUSIBLE (no instance found).
- Where: `tools/m68k/program.py:126-128` (`ret` stores the raw popped long). The checks `c->pc != RET` in the resume
  loop and in `m68k_irq` compare all 32 bits. `m68k_find` masks, so only the equality checks are affected.
- Scenario: `move.l #$80000206,-(sp); rts` back into a caller expecting 0x000206. On hardware it returns normally.
  Here no C frame matches, every frame unwinds, and `m68k_run` traps `UNKNOWN TARGET 000206 ... kind r`.
- Fix: `c->pc = (addr) & 0xFFFFFFu` in `ret`, and mask the vector in `m68k_irq`.
- Test: the two-instruction program above.

### F7 - after interrupt entry, the game may sync before the handler's first instruction; the rig cannot
- Severity: minor (rare timing divergence). Status: PLAUSIBLE.
- Where: `m68k_irq` adds 44*7 clocks and then the handler's first `INSN` checks `cycles >= cycle_end`. The rig takes
  the interrupt at the top of `m68k_execute(1)` and runs the handler's first instruction in the same call, with no
  sync (`oracle/rig/main.c:253-257, 348-368`).
- Scenario: an event (line start, V-int point at 788 clocks, refresh deadline) falling within 308 clocks after the
  sync that delivered the interrupt. The game runs `hw_sync`, and possibly a nested interrupt, before the handler's
  first instruction. The rig does it one instruction later. Trace hashes differ.
- Fix: in the rig, perform the `cycle_end` check from the instruction hook, so both sides sync at every instruction
  start including the handler's first.
- Test: a scheduler unit test with two events 200 clocks apart, comparing game and rig traces.

### F8 - difftest blind spots that matter for I/O-heavy code
- Severity: minor (no defect today; no protection against one). Status: CONFIRMED by reading
  `oracle/difftest/difftest.c:263-290, 309-311, 442`.
- What it cannot see:
  - It compares the final set of written bytes, sorted by address. It does not compare the order of writes, the
    number of accesses, or any reads. A regression that reads a VDP port twice, or writes the two halves of a long
    in the wrong order, would pass.
  - `random_address()` is always even and all displacement/absolute variants are even. Odd byte addresses only
    arise through an odd index register.
  - Index variants are fixed: the word index is always the D register with the base's number, the long index is
    always A(n+1), and an address register is never used as a word index.
  - imask and S never vary (only the CCR is random).
  - Memory is a flat 16 MiB: ROM write-ignore, the RAM mirror and I/O side effects are not modelled. This is acceptable,
    since the bus code is shared with the rig.
- I scanned every block in `build/gen/gen_*.c`. Only MOVEM blocks perform more than two memory accesses, and no block
  reads the same address twice. So the emitters are fine today.
- Fix: log reads and the access sequence (address, size, R/W) in both runs and compare the sequences. Add an
  address-register word-index variant.

### F9 - RAM segment guard is entry-only and costs a 2218-byte memcmp per call
- Severity: minor. Status: PLAUSIBLE.
- Where: `tools/m68k/program.py:175-187, 229-230`. The guard runs once at the entry of `fn_FF9000`.
- Scenario: RAM code that patches its own immediates after entry (for example an operand of a later instruction)
  runs with the build-time constants, silently. I found no evidence that the FF9000 block does this. Separately,
  every call pays a full memcmp of the segment.
- Fix: guard only the bytes of instructions in the function. If self-modification is ever observed, guard per
  patched instruction. Record the patch sites in `db/ramcode.txt`.

### F10 - hand-written replacements have no cycle/sync contract
- Severity: minor now (only `ram_FFEA70` exists, and it does call `INSN`). It becomes major once decompilation starts.
  Status: PLAUSIBLE.
- Where: `tools/m68k/program.py:237-251`. The `fn_X` wrapper is a plain musttail call into the replacement.
  Nothing charges cycles, calls `INSN` (interrupt delivery) or applies the resume rule after calls made by the
  replacement. Layer 4 (game vs rig trace) and timing will diverge as soon as a replacement runs.
- Fix: define and document the contract (for example, a replacement must call `INSN` with the original address and
  cost of every replaced instruction, or charge a verified total), and check it in layer 5.

### F11 - "left supervisor mode" trap reports a stale address
- Severity: minor. Status: CONFIRMED by reading.
- Where: `src/platform/m68k_rt.c:17` uses `c->jump_from`, which is the last indirect-jump source, not the
  instruction writing SR.
- Fix: pass the instruction address into `m68k_set_sr`.

## Checked and found correct
- Resume rule: CPU state is only in `struct cpu`, and C locals are scoped to one instruction. Continuing at RET
  in any frame (including a frame of another function that duplicates the tail) executes the same 68000 code. The
  push+rts script dispatcher (`pea $557B2; rts` handlers, `jmp ($557B8,pc,d1.w)`) runs iteratively in the caller's
  resume loop, with no C stack growth.
- Main loop at 0x4E8: it reloads `a7 = $FFFE00` every frame but loops with `goto` inside one C function. That is the
  only absolute SP load in the analysed code, so it causes no C stack leak.
- Jump tables (`jumptables.py`): the `before` list is address-ordered rather than path-ordered, but because all
  indirect transfers go through `m68k_jump`'s run-time lookup, a wrong table can only add entries (function
  splits, which tail calls make semantically neutral) or miss them (loud trap with from/to addresses). Overlaps and
  `illegal reached` fail `analyze`.
- External and odd targets, unresolved indirect sites and unknown RAM targets all end in `m68k_jump` → `m68k_trap_unknown`.
- RAM code: one segment (FF9000, 2218 bytes) plus the FFEA70 trampoline. The 'x' edges of the idle and level1 runs
  touch nothing else. The only RTE edge to a non-instruction-start (0x42E8 → FFEA70) is an H-int taken right after
  the V-int RTE. The translation handles it because `ram_FFEA70` starts with `INSN`.
- Emitters: source is read before the destination. Pre-decrement/post-increment are applied once, with the A7 byte
  step of 2. `jsr (An)` evaluates the target before pushing, and `pea` materialises the address before `a7 -= 4`.
  Every variable shift is guarded, so no shift is >= width; the 64-bit paths cover counts of 32. DIVS avoids
  INT_MIN/-1. All operands are `uint32_t` locals, so there are no promotion traps. The flag formulas match Musashi.
- Cycles: `check-cycles` compares all 65536 base entries with Musashi. Difftest with `CYCLES=1` passed for move,
  arith, flow, logic, shift, bit, muldiv and bcd (logs 0011/0012). A Bcc to the next instruction still charges its
  extra. Interrupt entry costs 44 cycles, acknowledged before the charge, on both sides. The trampoline costs 12
  cycles, matching `jmp abs.l`. CPU stalls for 68000→VDP DMA end at the same time on both sides.
- Native `-O2`: `m68k_jump` compiles to a tail `jmp` (objdump of `build/game-obj/src/platform/m68k_rt.o`).
- Hard rules: `ram_FFEA70` reads one opcode word as a guard and the target long as data, which is not a decode loop.
  Segment arrays exist only in `build/gen`. `docs/notes` contain only short idiom excerpts. No `src/` file includes
  `oracle/`.
- DIVS 0x80000000/-1 follows Musashi's special case (Dn=0, N=Z=V=C=0), not real hardware. That is acceptable
  because the rig and refemu share it.

## Open questions
- `families/misc.py` is uncommitted and was not reviewed. It is already picked up by `load_families()`. It needs the
  same review for RTE (pending interrupts after an RTE that does not return through `m68k_irq`), SR writes
  (`while (irq > imask) m68k_irq(c, NEXT_PC)`, and the I/O-time question of F2), and MOVEM (base register in the
  list, predecrement order, A7).
- Which cycle convention does Genesis Plus GX use for memory accesses inside an instruction? This decides the
  correct fix direction for F2.
- Does Ristar ever store something other than `jmp abs.l` (for example `rte`) at FFEA70? `ram_FFEA70` traps loudly if it does.
- Are the 4 unresolved indirect sites (0x127FC, 0x2DE64, 0x3467C, 0x38894) reachable? They trap loudly if reached.
- `check-translate` translates without the FF9000 segment and compiles at `-O1`, while the game uses `-O2` with the
  segment. The RAM function's generated code is therefore only compiled by the game build.
