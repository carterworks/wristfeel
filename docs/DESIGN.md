# Design

## 1. Pipeline
```
rom/ristar.md --(tools/analyze.py + db/)--> build/gen/analysis.json     functions, blocks, data
              --(tools/translate.py)-------> build/gen/*.c               one C function per 68000 function
src/platform/*.c + build/gen/*.c + src/game/*.c --clang--> build/ristar, build/ristar-headless, build/ristar-trace
```
- GAME: translated C (`build/gen/`, a build product, never committed), hand-decompiled C (`src/game/`), hand-written platform layer (`src/platform/`).
- ORACLE (`oracle/`, tests only): `refemu` = headless Genesis Plus GX; Musashi 68000 core for instruction differential tests and for the `rig`.
- The game loads the ROM image at run time (`--rom`, default `rom/ristar.md`) because translated code reads its data tables from it.

Two builds from one source tree (the owner's decision of 2026-12-10, "option C"; section 5, "Two builds"):
- the EXACT build (`build/ristar`, `build/ristar-headless`, `build/ristar-trace`) is the static translation; it is what `./play` runs and what is compared with the reference emulator; its standard is frame-identical in the sound configuration (since pass 0021p met on 21 of the 22 default movies, the exception `play_round2_1` is in docs/STATUS.md). It plays the role a matching ROM plays for other decompilation projects: the proof of fidelity. It stays pure translation.
- the DECOMPILED build (`build/ristar-decomp`, built by `./dev decomp`; `docs/notes/side_build.md`) is the build that holds the accepted hand-written functions beside the translated ones; it is not what `./play` runs.

## 2. Directory layout
```
dev flake.nix Makefile mk/*.mk   build entry points (Makefile includes mk/*.mk and oracle/*.mk)
db/            analysis database inputs: committed facts (entry points, indirect targets, names)
tools/         Python tools; tools/m68k/ = 68000 decoder, C emitters, cycle table
src/platform/  platform layer   src/game/  hand-decompiled functions
oracle/        test oracles     tests/     test drivers
movies/        input movies     docs/      documentation   logs/  check logs written by integrator tasks
build/         all outputs (gitignored): build/gen, build/oracle, build/ref, build/rig, build/run
```

## 3. CPU state (`src/platform/m68k.h`)
```c
struct cpu {
  uint32_t d[8], a[8];        /* a[7] is the supervisor stack pointer; the game never leaves supervisor mode */
  uint32_t pc;                /* set at transfers and by m68k_sync, see section 5 */
  uint32_t usp;               /* user stack pointer; the game moves it but stays in supervisor mode */
  uint8_t x, n, z, v, c;      /* condition flags, each exactly 0 or 1 */
  uint8_t imask;              /* interrupt mask 0..7 */
  uint8_t s;                  /* supervisor bit, always 1 */
  uint8_t irq;                /* interrupt level currently asserted by the hardware, 0 = none */
  int64_t cycles, cycle_end;  /* time in master clocks (7 per 68000 cycle); cycle_end = next hardware event */
  int64_t pending;            /* cost of the instruction in progress; the next INSN adds it to cycles */
  uint32_t insn_pc;           /* address of the instruction in progress, for trap reports */
  uint32_t jump_from;         /* source and kind of the last indirect transfer, for trap reports */
  uint8_t jump_kind;
};
extern struct cpu g_cpu;      /* the one CPU; every translated function receives &g_cpu as `c` */
```
SR value = `(s<<13) | (imask<<8) | (x<<4) | (n<<3) | (z<<2) | (v<<1) | c`.

## 4. Memory (`src/platform/bus.h`)
`rd8/rd16/rd32(addr)` and `wr8/wr16/wr32(addr, value)`. Addresses are masked to 24 bits. Everything is big-endian.
A 32-bit access is two 16-bit accesses, high word first (this matters for hardware ports).
- 0x000000-0x3FFFFF ROM (`rom[]`, reads beyond the image return 0xFF, writes ignored)
- 0xA00000-0xA0FFFF Z80 area, 0xA10000-0xA1FFFF I/O and control, 0xC00000-0xDFFFFF VDP: handled by `io_read8/16`, `io_write8/16` in the platform layer
- 0xE00000-0xFFFFFF work RAM, 64 KiB mirrored (`ram[addr & 0xFFFF]`, stored big-endian byte by byte)
When compiled with `-DM68K_BUS_EXTERN` the six functions are only declared (test harnesses provide their own).

## 5. Translated functions
One C function per 68000 function: `void fn_XXXXXX(struct cpu *c)` (XXXXXX = entry address, 6 hex digits, upper case).
Each instruction becomes: a label, the `INSN` macro, then C statements for its effect.
```c
L_00031A: INSN(0x00031A, 56)            /* INSN(address, cost in master clocks) */
  { ...effect of the instruction... }
```
`INSN(pc, cost)` runs four steps in this order: (1) add the previous instruction's cost from `c->pending` to `c->cycles`; (2) if `c->cycles >= c->cycle_end`, call `m68k_sync(c, pc)`; a status of 1 means the interrupt accepted there abandoned its C frame, so `INSN` returns from the translated function before steps 3 and 4; (3) record `pc` in `c->insn_pc` and run the trace hook (only with `-DM68K_TRACE`); (4) store this instruction's cost in `c->pending`. The cost is therefore charged when the next instruction starts, so the hardware always sees the time at which an instruction starts, as the rig and the reference do.  Data-dependent extra cycles (for example one per MOVEM register) go to `c->pending` too, through `Flow.add_extra_cycles`, so all bus accesses of one instruction see the same start time.  The differential harness runs one instruction without `INSN` and compares the extras alone; `TestFlow` does not override `add_extra_cycles`, so it inherits `Flow.add_extra_cycles` and the extras are charged to `c->pending` in both flows (tools/m68k/emit.py).

Control flow:
- branch inside the function: `goto L_xxxxxx;`
- BSR/JSR to a known function: push the return address (masked to 24 bits, or with the RAM segment's high byte, see below) on the 68000 stack, remember the address of that slot, call, then run the callee's continuation:
  `c->a[7] -= 4; wr32(c->a[7], RET); return_slot = c->a[7]; fn_TARGET(c); while ((c->pc & 0xFFFFFF) != RET) { if (m68k_slot_popped(c, return_slot) || !m68k_resume(c)) return; }`
  and continue at RET with `goto` when RET is a label of this function, or with a guaranteed tail call into the function that owns RET (review F1).
  `m68k_resume(c)` looks `c->pc` up in the function table and calls that function; it returns 0 when no function owns the address. `m68k_slot_popped(c, slot)` is `(c->a[7] & 0xFFFFFF) > (slot & 0xFFFFFF)`: A7 has moved above the frame's return slot, so the 68000 abandoned that return address and the C frame returns without executing anything more (review 0004 rule U2). A frame whose slot is still on the stack resumes `c->pc` nested, as before.
- RTS: `c->pc = rd32(c->a[7]); c->a[7] += 4; return;`  The value is the logical PC and is not masked: a return address pushed by code in a RAM segment keeps its high byte. Every comparison of `c->pc` masks to 24 bits (the resume loop and `m68k_resume`), and the trace records the masked address (review F6, G5).
  The resume loop after a call makes the common trick "drop my return address, then RTS" work: the callee returns to its caller's caller, so the caller returns too. When the callee pops the caller's slot itself, `m68k_slot_popped` sees it and the caller returns at once without touching any CPU field; this is what bounds the C stack when the level-6 handler rewrites its exception PC and the interrupted job's return address is never reached (review 0004).
- branch/jump/fall-through to the entry of ANOTHER function is a tail call: `__attribute__((musttail)) return fn_TARGET(c);`
- indirect JMP: `c->pc = target; __attribute__((musttail)) return m68k_jump(c);`
- indirect JSR: push RET, `c->pc = target; m68k_jump(c);`, then the same resume loop and continuation as a direct call.
- `m68k_jump(c)` looks `c->pc` up in the generated table of function entries and calls that function. Unknown target: `m68k_trap_unknown(c)` prints the target and the jumping instruction's address, appends `kind from to` to the file named by the environment variable `RISTAR_UNKNOWN_LOG` when it is set (no file is written otherwise), and exits with status 3. It never interprets anything. The lookup and the call are a guaranteed tail call, so dispatching does not grow the C stack (review F5).
- RTE: pop SR (16 bit), pop PC (32 bit), apply the SR, check for an interrupt inside the instruction (below), then `c->pc = PC; return;`. If that in-instruction interrupt unwinds, the generated RTE returns before writing `c->pc`, so the abandoned handler's destination is not replaced by the popped PC (review 0004 risk R2).
- a write to SR calls `m68k_set_sr(c, value)`. A write that sets the trace bit traps with "trace mode" (the game never enables tracing), and a write that clears the supervisor bit traps. The trap reports `c->insn_pc`, the address of the instruction being executed (review F11).
- a write to SR that leaves a pending interrupt acceptable takes it inside the instruction: `system.py` calls `c->flow.after_sr_write(ctx, next_pc)` after `move to sr`, `andi sr`, `ori sr`, `eori sr` (next = the following instruction) and after the SR load of `rte` (next = the popped PC). `ProgramFlow` emits `if (c->irq > c->imask && m68k_irq_in_insn(c, next_pc)) return;`; the `return` leaves the generated instruction before it stores its continuation when the accepted handler abandoned its frame. `TestFlow` emits nothing because the harness has no interrupt source (review 0002 rule R3).  A CCR-only write does not check.
- STOP, RESET, TRAP, TRAPV, CHK failure, division by zero, illegal opcodes: call `m68k_trap(c, pc, "reason")` (prints and exits with status 3).

A RAM segment has a logical program counter.  The FF9000 block is entered by `jmp $9000.w`, so the 68000 keeps `$FFFF9000`: PC-relative operands and pushed return addresses of that segment use high byte `$FF`, while every `c->pc` comparison and every function-table lookup masks to 24 bits.  `tools/translate.py` takes the high byte from a static transfer into the segment, or from a fourth `--segment` field (section 10).  The trace dump records the masked address.

`m68k_reset` sets supervisor mode, interrupt mask 7 and Z, which is SR 2704, the oracle's starting state.  It clears `usp`, `pending` and `irq`.  `src/platform/main.c` calls it before loading the reset vector.  `move An,usp` and `move usp,An` copy 32 bits and change no flags.

Interrupts are delivered at instruction boundaries, and inside an SR-writing instruction as described above.
The boundary path is `m68k_sync(c, pc)`, a loop (review 0002 rule R1):
`c->pc = pc; for (;;) { c->cycles += c->pending; c->pending = 0; if (c->cycles >= c->cycle_end) hw_sync(c); if (c->irq <= c->imask) { m68k_refresh(c); return 0; } if (m68k_irq(c, pc)) return 1; }`
`m68k_refresh` charges the DRAM refresh at the instruction about to run, after the interrupt test (section 6).
`m68k_irq` and its in-instruction twin `m68k_irq_in_insn` run `m68k_interrupt`, which pushes `ret_pc` (32 bit, masked to 24 bits) and SR (16 bit), sets `imask = level`, calls `hw_irq_ack(c, level)`, adds the entry time `m68k_interrupt_entry_mclk(c->cycles)` (50 CPU cycles plus 0-9 for the E-clock phase at the acceptance, 350-413 master clocks; docs/hw/timing_spec_2.md 1.2), flushes `pending`, and on a boundary acceptance charges a due refresh after the entry (1.5) and sets `c->cycle_end = c->cycles + 1` if an event was already due, so the handler's first instruction does not sync while the second one does (rule R2, review F7/G3).  It then loads the autovector at `0x60 + 4*level` (masked to 24 bits) into `c->pc` and runs the handler through `m68k_jump`.  When the handler returns it runs the same resume loop as a call, so a handler that ends in a call or in `pea`/`rts` still works; it traps only when `c->pc` is not `ret_pc` and no function owns it (review F4).
The exception frame's slot is the value of A7 immediately after the PC push and before the SR push. If the handler returns with `c->pc` different from `ret_pc` and that slot has been popped, the handler abandoned its exception frame: `m68k_interrupt` sets `jump_from`/`jump_kind` for the diagnostic report and returns 1 without running the resumed code or flushing `pending` (review 0004 rules U2/U4, risk R7). `m68k_sync` then returns 1 at once, `INSN`/`SYNC` return from the interrupted instruction before it runs, and each waiting call frame re-applies the slot test as it regains control; `m68k_run` dispatches any remaining `c->pc` through the same function table, so the set of entries that must exist can only shrink.
Any hardware write that changes the interrupt line sets `c->cycle_end = c->cycles + 1` so the next instruction boundary syncs.

### Two builds (the owner's decision of 2026-12-10)

The owner decided, verbatim: "okay. option C". Meaning, as given by the owner's coordinator:

1. Two builds from one source tree. The exact build is what `./play` runs and what is compared with the reference emulator; its standard is frame-identical to the reference in the sound configuration. The decompiled build (`build/ristar-decomp`) is intended to become the program made of hand-written C, with its own timing, never confused with the exact build and never what `./play` runs until the owner says so; on the current tree it is the translation plus the accepted hand-written functions (`./dev worklist-summary` counts them; `docs/notes/side_build.md`). Its standard is separate: per-function equivalence for every function in it; the whole program equal to the original code observed at the same sync points, record for record with time, on every movie (`./dev check-hand-corpus`: the rig under the decompiled deferral set); every movie reaches its end with no trap; picture agreement with the exact build measured and reported per movie (a measurement, not a gate).
2. The exact build stays pure translation. The quiet-call contract (hand-written functions kept frame-exact by running the translation as a shadow) is shelved, not built; its design note and review stay as a recorded option. The exact build has no hand-written code: the two accepted one-instruction functions (fn_0044AE, fn_0C8DC0) are linked into the decompiled build only, and checks guard that the exact build has none (`docs/notes/side_build.md`).
3. The road in the decompiled build, in order: leaf functions first, from a cheaper tier of workers; then the verifier extension for functions that call others; then functions that touch hardware; and, long term, the game's timing-dependent behaviours (the background decompressor that works until the interrupt, frame overrun and lag, sound handshakes) as explicit rules in the decompiled build, scheduled when the per-movie agreement numbers show where the decompiled build first leaves the exact one.
4. Switching `./play` to the decompiled build is the owner's decision, later, on evidence.

### Hand-written replacement functions (inside the exact build: superseded)

SUPERSEDED by "Two builds" above: hand-written functions no longer replace translated ones inside the exact build; they live in the decompiled build, which is the only build that links them (`mk/decomp.mk:26,36`). This section describes the mechanism the decompiled build uses.

In the decompiled build, a translated function may be replaced by readable hand-written C. A replacement is one function `void <name>(struct cpu *c)` in `src/game/hand/fn_XXXXXX/fn_XXXXXX.c`, registered by one line in `src/game/replacements.txt`:

```
004E44 vdp_write_register_shadow sync=004E50
```

In the decompiled translation, the generated `fn_004E44` becomes a guaranteed tail call to the replacement, and the translator keeps the translated body as `orig_004E44` for the verifier.

A replacement does not keep the per-instruction `INSN` sequence. It declares sync points: the 68000 addresses at which it calls `SYNC(pc)`. The entry is always one; the `sync=` field lists the others. `SYNC(pc)` is `INSN(pc, 0)` plus the unwind check: it flushes `pending`, syncs the hardware and accepts interrupts if due, sets `insn_pc`, runs the trace hook and returns from the replacement when the accepted interrupt abandoned its C frame. `SYNC` and the call helpers contain a `return`, so they may appear only in the replacement's own `void` function body, never in a helper; a helper that needs one returns a status and the caller writes `if (helper(c)) return;`. Between sync points the replacement adds the original cost with `CHARGE(n)`, a sum of the original `INSN` literals and data-dependent extras. Every other instruction address of the replaced function is deferred: at those addresses the game, the verifier's reference run and the rig do not sync the hardware, do not deliver interrupts and do not write a trace record. The 68000 registers, flags and all of work RAM must be exact at every sync point, call, tail call, jump to another entry and return.

The contract has thirteen rules; `docs/notes/verifier_design.md` is the full design. The rules that matter for the rest of this document:

- every instruction that can access 0xA00000-0xDFFFFF and every instruction that writes SR is a sync point, and every loop contains one;
- the cost charged between two sync points (or a call, tail call or return) equals the original cost on that path and is at most 1120 master clocks (160 CPU cycles);
- RAM accesses stay between the same two sync points or calls as in the original; hardware accesses keep their address, size, value and order and happen after the `SYNC` of their own instruction;
- calls use `m68k_call`/`m68k_call_indirect` (both return 0 when the call's return address was abandoned), tails and jumps use `musttail`, RTS uses `m68k_rts`;
- the replacement uses only `rd*`/`wr*`, `SYNC`, `CHARGE`, the helpers in `m68k_hand.h` and plain C, with no mutable static state and no undefined behaviour.

Why the deferral: the DRAM refresh is charged only at a synced instruction start and re-bases its deadline on that time (`m68k_refresh`, section 6), so moving any sync point shifts all later timing. The rig and the verifier's reference run honour the same deferral set, so all three worlds sync at the same addresses. The reference emulator has no deferral: it tests the refresh at every instruction start, the deferred addresses included. Refresh inside a deferred region is therefore not modelled, and a replacement with deferred addresses can move the game's refresh grid against the reference's (docs/notes/timing_lead.md section 12). That is the decompiled build's own timing ("Two builds", point 1): from the first refresh or interrupt that falls inside a hand-written function its clock leaves the exact build's by a refresh step or by the distance to the next sync point, and a recorded movie can fall out of step with it, so the decompiled build is gated against the original code under its own deferral set (`build/gen-decomp/deferred.txt`) and only measured against the exact build. Until 2026-12-18 a guard (`check-deferral-empty`) kept that set empty and `check-hand` gated on frame identity with the exact build, which no function longer than one instruction can meet; both went when the first such functions landed. The 1120 limit keeps the delay inside the interrupt latency the real 68000 already has. The whole-game check is `./dev trace-compare` with the deferral set plus the six frame columns; the per-function check is the fork verifier in the design note.

## 6. Timing
Time unit: master clock. One 68000 cycle = 7. One scanline = 3420. One NTSC frame = 262 lines.
The base cost of an instruction comes from its first opcode word: `build/gen/cycles_by_opcode.bin` (65536 bytes, 68000 cycles) is produced by `tools/m68k/cycles.py` (docs/hw/timing_spec_2.md 2.8). The translator bakes `cost*7` into `INSN`, plus 2 cycles for `BCHG`/`BSET`/`BCLR #n,Dn` when bit 4 of `n` is set, which it reads from the extension word (2.9). Data-dependent extras (the divide and multiply times, a dynamic bit number of 16-31, a register shift count) are added to `c->pending` at run time (section 5). At every synced instruction start `m68k_refresh` charges the DRAM refresh, 14 master clocks, when `c->cycles` has reached `c->refresh_deadline`, and sets the deadline 896 after the pre-charge time (3.4). After `MOVEM.L`, a register-count shift, a non-overflow `DIVU` or a `DIVS` by a non-zero divisor, `m68k_refresh_skip` moves the deadline on by 896 without a charge when the instruction's busy time reaches it (3.8). The rig runs the oracle core one instruction at a time and charges the cycles the core reports for that instruction; it loads the same table only to reject opcodes it does not know and for its optional per-opcode statistics. Interrupt entry costs 50-59 CPU cycles depending on the E-clock phase, in the game, the rig and the reference emulator (timing_spec_2.md 1.2).
`hw_sync(c)` runs all hardware events whose time is <= `c->cycles` (line start: H-interrupt counter, render the line; line 224: vertical blank, V-interrupt; end of frame: snapshot, present, next frame) and sets `c->cycle_end` to the next event. See docs/hw/ for exact hardware behaviour.
The trace binaries accept `--trace-cycles` (`src/platform/main.c`): the dump appends the platform clock of each instruction and the hash mixes it in, which is what `./dev trace-compare ... TRACE_CYCLES=1` compares (docs/notes/trace_format.md).

## 7. Platform layer (`src/platform/`)
| file | content |
|---|---|
| m68k.h, m68k_rt.c | CPU state, flag helpers, INSN, m68k_sync, m68k_irq, m68k_jump, traps, trace |
| bus.h, bus.c | memory map, ROM loading |
| hw.h, sched.c | hw_reset, hw_sync, hw_irq_ack, frame schedule |
| vdp.h, vdp_io.c, vdp_render.c | video chip state: ports, registers, DMA; line renderer |
| io.c | controller ports, Z80 bus control, misc registers |
| platform.h | host interface: video present, audio submit, pad poll, pacing, quit |
| backend_headless.c, backend_sdl.c | the two implementations of platform.h; only backend_sdl.c includes SDL headers |
| movie.h, snapshot.h | input movie reader; per-frame dump writer (shared with the oracle so runs are comparable) |
| main.c | command line, start-up |
Sound: until the Z80 sound driver is statically translated the game is silent. No Z80 interpreter is allowed in the game.

The SDL binary's audio start-up first runs a copy of itself as a probe: an internal start-up step of the SDL game binary, not a test hook. `main` calls the weak `plat_audio_probe_entry` (`src/platform/platform.h:15`, `src/platform/main.c:30`), which only the SDL back end defines (`plat_audio_probe_entry` in `src/platform/backend_sdl.c`; the headless and browser builds have none). The option `--internal-audio-probe` is accepted only when the game itself started the process: `argv[1]` is that option, `argv[2]` is `3`, `argv[3]` is the parent's pid (`getppid`), and descriptor 3 is a pipe (FIFO) (`audio_probe_requested` in `src/platform/backend_sdl.c`); otherwise it is rejected like any unknown option, and it is not in the usage text (`src/platform/run.c:28-55`). The probe process runs no game code: it only tries audio start-up, writes its answer through descriptor 3, and leaves by `_exit` (`probe_process` in `src/platform/backend_sdl.c`). In `audio_probe_before_open` (`src/platform/backend_sdl.c`) the parent blocks every signal around `fork` and restores its mask afterwards; the child keeps them blocked until `execv`. In `probe_process` the probe unblocks them as its first step, sets the parent-death signal, checks its parent, and then writes the identity line `probe` on descriptor 3 with `probe_write_line` before any call into the sound library. Every line the probe writes goes out in one `write`: the identity line `probe`, the answers `nodriver <error>`, `init <driver>`, `fail <error>` and `ok`, and the forked child's `noexec` after a failed `execv`.

## 8. Run directories and comparison
`refemu`, `rig` and `ristar-headless` all write the same layout to their `--out DIR`:
`hashes.txt` (one line per frame: `frame fb ram vram cram vsram regs`, CRC32 each), `frames/NNNNNN.ppm`, `state/NNNNNN.bin` (ram 65536, vram 65536, cram 128, vsram 80, vdp regs 24, cpu 18*4 bytes).
`tools/compare_runs.py A B` compares two run directories.
Input movies (`movies/*.txt`): lines `<frame> <buttons>`, buttons from `UDLRABCS` or `.`; a line holds until the next line's frame.

## 9. Oracles
- `build/oracle/refemu`: Genesis Plus GX, independent truth for hardware behaviour, golden frames/RAM, executed-code coverage (`coverage.bin`) and indirect jump/call edges (`edges.txt`, lines `kind from to`; kinds: j = indirect jmp, c = indirect jsr, r = rts, e = rte, x = executed from RAM).
- Musashi: `./dev check-decode` (our decoder vs Musashi's disassembler), `./dev difftest` (each translated instruction vs Musashi executing the same bytes from the same random state).
- `build/oracle/rig`: Musashi driving OUR platform layer. It is the test rig for the platform layer and, through per-instruction traces (`--trace-hash`), the exact reference for the translated game: both must execute the same non-deferred instruction sequence with the same register values (section 5).

## 10. Analysis database
Committed inputs in `db/` (edited only through `tools/db.py`, which validates): `entries.txt` (extra code entry points), `indirect.txt` (indirect jump/call edges imported from oracle runs or from the game's `unknown_targets.txt`), `names.json` (function and RAM variable names), and `ramcode.txt` (the code blocks the game unpacks into work RAM: ROM source address, RAM base, size and name).
`tools/analyze.py` does recursive-descent disassembly from the vector table and db entries and writes `build/gen/analysis.json`.
Function entries: reset vector, interrupt vectors, every static BSR/JSR target, every indirect target, and every static jump, branch, call or fall-through that crosses into another segment. A function's body is every instruction reachable from its entry without passing through another function's entry (shared tails are duplicated).

RAM segments.  `tools/ramcode.py` decompresses the blocks listed in `db/ramcode.txt` into `build/gen/ramcode_<name>.bin`.  `mk/ramcode.mk` builds the file; `mk/analyze.mk` and `mk/translate.mk` pass `--segment FF9000:build/gen/ramcode_ff9000.bin:ff9000` to analyze and translate.  The FF9000 block is 2,218 bytes and comes from ROM address 008A96 (`db/ramcode.txt`).  A function whose instructions lie in a segment starts with a guard: `memcmp` of the RAM bytes against the translated block, trap on a difference (tools/m68k/program.py).
Each segment has a logical PC high byte.  `tools/translate.py` infers it from a static transfer into the segment (`jmp $9000.w` gives `$FF`) or takes it from a fourth `--segment` field `BASE:FILE:NAME:PC_HIGH`; PC-relative operands and pushed return addresses use it, while function-table lookups mask the PC to 24 bits (tools/translate.py, tools/m68k/program.py; docs/translator.md section 10).

## 11. Verification layers
1. decoder vs Musashi disassembler (all 65536 opcodes)
2. instruction semantics vs Musashi (differential tests per instruction family)
3. platform layer: rig run vs refemu run (frames, VRAM, CRAM, RAM)
4. translated game vs rig: per-instruction trace hashes must be identical for the non-deferred instructions (the deferral set of the current replacements)
5. hand-decompiled function vs translated function: fork replay against the live platform at the function's calls, with the same deferral set; compare the full CPU state, flags, imask, cycles and a RAM hash at every sync point, every hardware access, the state at the return and the frame end (docs/notes/verifier_design.md)

## 12. Frame loop, blocking and the browser build
Decision: the game runs single-threaded and the translated code is the main flow of control. It never blocks in game or shared platform code. The only place a frame is "waited for" is the backend function `plat_pace_frame()`, called from `run_frame_done()` once per frame.

- native SDL backend: `plat_pace_frame()` sleeps until the next 60 Hz tick.
- headless backend: `plat_pace_frame()` returns immediately.
- browser backend (planned, `./dev web`): the same C code compiled with Emscripten. `plat_pace_frame()` suspends the WebAssembly stack until the next animation frame using stack switching (JSPI: `-sJSPI`), so the browser tab gets control back once per frame. Asyncify is not the fallback: it is unlikely to work with guaranteed tail calls. If JSPI is not available, the fallback is a Web Worker whose `plat_pace_frame()` blocks on `Atomics.wait` and posts each frame to the main thread (it needs COOP/COEP headers). No OS threads in shared code, no blocking waits in game or shared platform code, no coroutine library in shared code.

Reason: translated functions call each other as ordinary C calls and interrupts are nested C calls, so the "wait for the next frame" point is deep inside the C stack. Suspending that one stack in the backend keeps game and platform code identical for all three backends.

Rules that follow from this:
1. Game code and shared platform code (everything in `src/` except the `backend_*.c` files) must not call sleep functions, threads, or SDL.
2. Files: shared code may use C stdio only for (a) loading the ROM image through `bus_load_rom()` and (b) the optional dump/trace/log outputs of headless test runs. In the browser the user picks their own ROM file; the page writes it into Emscripten's in-memory file system and passes that path as `--rom`. The ROM and anything derived from it (including translated C and the wasm bundle) are local build products and are never committed or published.
3. The browser build is ahead-of-time compiled code like the native build: no interpreter of game code, and the `check-game-objects` rule (no oracle objects in the game) applies to it too.
4. A browser smoke test runs the wasm build under node with the headless backend and compares frame hashes with the native headless build.

For the wasm build: `-mtail-call` is required for the guaranteed tail calls (review 0001 F5; review 0002 section E). `-sSTACK_SIZE` comes from the measured deepest native stack plus a 4x margin; the measurement is in progress and `docs/notes/c_stack_depth.md` is not in the repository. `-sEXIT_RUNTIME=1` or a JS handler makes `exit(0)`/`exit(3)` from the frame end and the traps show a message instead of a dead page.

<!-- END OF DESIGN -->
