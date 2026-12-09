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
  uint32_t pc;                /* only meaningful at call/return boundaries, see section 5 */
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
`INSN(pc, cost)` runs four steps in this order: (1) add the previous instruction's cost from `c->pending` to `c->cycles`; (2) if `c->cycles >= c->cycle_end`, call `m68k_sync(c, pc)`; (3) record `pc` in `c->insn_pc` and run the trace hook (only with `-DM68K_TRACE`); (4) store this instruction's cost in `c->pending`. The cost is therefore charged when the next instruction starts, so the hardware always sees the time at which an instruction starts, as the rig and the reference do.

Control flow:
- branch inside the function: `goto L_xxxxxx;`
- BSR/JSR to a known function: push the return address (masked to 24 bits) on the 68000 stack, call, then run the callee's continuation:
  `c->a[7] -= 4; wr32(c->a[7], RET); fn_TARGET(c); while (c->pc != RET) { if (!m68k_resume(c)) return; }`
  and continue at RET with `goto` when RET is a label of this function, or with a guaranteed tail call into the function that owns RET (review F1).
  `m68k_resume(c)` looks `c->pc` up in the function table and calls that function; it returns 0 when no function owns the address.
- RTS: `c->pc = rd32(c->a[7]) & 0xFFFFFF; c->a[7] += 4; return;` (review F6)
  The resume loop after a call makes the common trick "drop my return address, then RTS" work: the callee returns to its caller's caller, so the caller returns too.
- branch/jump/fall-through to the entry of ANOTHER function is a tail call: `__attribute__((musttail)) return fn_TARGET(c);`
- indirect JMP: `c->pc = target; __attribute__((musttail)) return m68k_jump(c);`
- indirect JSR: push RET, `c->pc = target; m68k_jump(c);`, then the same resume loop and continuation as a direct call.
- `m68k_jump(c)` looks `c->pc` up in the generated table of function entries and calls that function. Unknown target: `m68k_trap_unknown(c)` prints the target and the jumping instruction's address, appends it to `build/run/unknown_targets.txt`, and exits with status 3. It never interprets anything. The lookup and the call are a guaranteed tail call, so dispatching does not grow the C stack (review F5).
- RTE: pop SR (16 bit) then PC (32 bit), `return`.
- a write to SR calls `m68k_set_sr(c, value)`. A write that clears the supervisor bit traps, and the trap reports `c->insn_pc`, the address of the instruction being executed (review F11).
- STOP, RESET, TRAP, TRAPV, CHK failure, division by zero, illegal opcodes: call `m68k_trap(c, pc, "reason")` (prints and exits with status 3).

Interrupts are delivered only at instruction boundaries:
`m68k_sync(c, pc)` = `hw_sync(c); while (c->irq > c->imask) m68k_irq(c, pc);`
`m68k_irq(c, ret)` charges `c->pending` first, pushes `ret` (32 bit, masked to 24 bits) and SR (16 bit), sets `imask = level`, calls `hw_irq_ack(c, level)`, adds 44 CPU cycles (308 master clocks), loads the autovector at `0x60 + 4*level` (masked to 24 bits) into `c->pc`, and runs the handler through `m68k_jump`. When the handler returns it runs the same resume loop as a call, so a handler that ends in a call or in `pea`/`rts` still works; it traps only when `c->pc` is not `ret` and no function owns it (review F4).
Any hardware write that changes the interrupt line sets `c->cycle_end = c->cycles + 1` so the next instruction boundary syncs.

## 6. Timing
Time unit: master clock. One 68000 cycle = 7. One scanline = 3420. One NTSC frame = 262 lines.
The cost of an instruction depends only on its first opcode word: `build/gen/cycles_by_opcode.bin` (65536 bytes, 68000 cycles) is produced by `tools/m68k/cycles.py`. The translator bakes `cost*7` into `INSN`. The rig runs the oracle core one instruction at a time and charges the cycles the core reports for that instruction; it loads the same table only to reject opcodes it does not know and for its optional per-opcode statistics. Interrupt entry costs 44 CPU cycles (308 master clocks) on both sides.
`hw_sync(c)` runs all hardware events whose time is <= `c->cycles` (line start: H-interrupt counter, render the line; line 224: vertical blank, V-interrupt; end of frame: snapshot, present, next frame) and sets `c->cycle_end` to the next event. See docs/hw/ for exact hardware behaviour.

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

## 8. Run directories and comparison
`refemu`, `rig` and `ristar-headless` all write the same layout to their `--out DIR`:
`hashes.txt` (one line per frame: `frame fb ram vram cram vsram regs`, CRC32 each), `frames/NNNNNN.ppm`, `state/NNNNNN.bin` (ram 65536, vram 65536, cram 128, vsram 80, vdp regs 24, cpu 18*4 bytes).
`tools/compare_runs.py A B` compares two run directories.
Input movies (`movies/*.txt`): lines `<frame> <buttons>`, buttons from `UDLRABCS` or `.`; a line holds until the next line's frame.

## 9. Oracles
- `build/oracle/refemu`: Genesis Plus GX, independent truth for hardware behaviour, golden frames/RAM, executed-code coverage (`coverage.bin`) and indirect jump/call edges (`edges.txt`, lines `kind from to`; kinds: j = indirect jmp, c = indirect jsr, r = rts, e = rte, x = executed from RAM).
- Musashi: `./dev check-decode` (our decoder vs Musashi's disassembler), `./dev difftest` (each translated instruction vs Musashi executing the same bytes from the same random state).
- `build/oracle/rig`: Musashi driving OUR platform layer. It is the test rig for the platform layer and, through per-instruction traces (`--trace-hash`), the exact reference for the translated game: both must execute the same instruction sequence with the same register values.

## 10. Analysis database
Committed inputs in `db/` (edited only through `tools/db.py`, which validates): `entries.txt` (extra code entry points), `indirect.txt` (indirect jump/call edges imported from oracle runs or from the game's `unknown_targets.txt`), `names.json` (function and RAM variable names).
`tools/analyze.py` does recursive-descent disassembly from the vector table and db entries and writes `build/gen/analysis.json`.
Function entries: reset vector, interrupt vectors, every static BSR/JSR target, every indirect target. A function's body is every instruction reachable from its entry without passing through another function's entry (shared tails are duplicated).

## 11. Verification layers
1. decoder vs Musashi disassembler (all 65536 opcodes)
2. instruction semantics vs Musashi (differential tests per instruction family)
3. platform layer: rig run vs refemu run (frames, VRAM, CRAM, RAM)
4. translated game vs rig: per-instruction trace hashes must be identical
5. hand-decompiled function vs translated function: replay captured pre-states through both, diff registers and memory

## 12. Frame loop, blocking and the browser build
Decision: the game runs single-threaded and the translated code is the main flow of control. It never blocks in game or shared platform code. The only place a frame is "waited for" is the backend function `plat_pace_frame()`, called from `run_frame_done()` once per frame.

- native SDL backend: `plat_pace_frame()` sleeps until the next 60 Hz tick.
- headless backend: `plat_pace_frame()` returns immediately.
- browser backend (planned, `./dev web`): the same C code compiled with Emscripten; `plat_pace_frame()` suspends the WebAssembly stack until the next animation frame using stack switching (JSPI: `-sJSPI`, with Asyncify as the fallback), so the browser tab gets control back once per frame. No OS threads, no blocking waits, no coroutine library in shared code.

Reason: translated functions call each other as ordinary C calls and interrupts are nested C calls, so the "wait for the next frame" point is deep inside the C stack. Suspending that one stack in the backend keeps game and platform code identical for all three backends.

Rules that follow from this:
1. Game code and shared platform code (everything in `src/` except the `backend_*.c` files) must not call sleep functions, threads, or SDL.
2. Files: shared code may use C stdio only for (a) loading the ROM image through `bus_load_rom()` and (b) the optional dump/trace/log outputs of headless test runs. In the browser the user picks their own ROM file; the page writes it into Emscripten's in-memory file system and passes that path as `--rom`. The ROM and anything derived from it (including translated C and the wasm bundle) are local build products and are never committed or published.
3. The browser build is ahead-of-time compiled code like the native build: no interpreter of game code, and the `check-game-objects` rule (no oracle objects in the game) applies to it too.
4. A browser smoke test runs the wasm build under node with the headless backend and compares frame hashes with the native headless build.

<!-- END OF DESIGN -->
