# Review 0004: unwinding C frames whose 68000 return address is gone

Scope: `docs/notes/c_stack_depth.md` (the measurement and its sketched rule), `tools/m68k/program.py`
(`ProgramFlow.call`, `call_indirect`, `_resume`, `after_sr_write`, tail calls, `ret`), `src/platform/m68k.h`
(`INSN`), `src/platform/m68k_rt.c` (`m68k_sync`, `m68k_interrupt`, `m68k_irq`, `m68k_irq_in_insn`, `m68k_jump`,
`m68k_resume`, `m68k_run`), `src/platform/m68k_hand.h`, `src/platform/sched.c` / `run.c` (frame end), and the
generated code in `build/gen` for $0004EC/$000508, $004284-$004314, $004C3E-$004CA6, $006490/$006C60-$006C8E,
$0557A4. Read-only review; nothing was built or run.

## 0. What the generated code actually does in the leaking case

All facts below are read from `build/gen`:

- Main loop, `fn_0004EC` / `fn_000508` (gen_000.c:1195-1310): `andi #$F8FF,sr` (mask 0), then at $0004EC
  `move.l #$FFFE00,sp` **on every iteration**, ..., `jsr $006490` at $000504 (return slot $FFFDFC holds $000508),
  `bra $0004EC`.
- $006490 continues (as one function chunk) to $006C60: `move.w FFEA0A,FFEA08`, `tst.b FFE5BC`, `bne $006C74`,
  else tail call `fn_006C6C`.
- $006C74-$006C8E (gen_000.c:18727-18768): restore a0-a2 from FFE6B6, d0-d3/d6 from FFE6C2, `a3 = (FFE6CE)`,
  `move.b #$FF,FFE5BC`, `move (FFE6CC),sr` (R3 check with next = $006C8E), `jmp (a3)`. **A7 is neither saved nor
  restored.** The decoder therefore always runs at A7 = $FFFDFC, i.e. inside the main loop's `jsr $006490`.
- Decoder $004C3E-$004CA6: because every boundary is now a `jmp (a3)` target, every instruction is its own
  function and they are chained by `musttail`. There is **no call and no write to A7** in the range (grep for
  `a[7]` and `fn_..(c);` non-tail calls: none). An interrupt can never land inside a callee of the decoder.
- Level-6 handler `fn_004284` (gen_000.c:1367-1660): `tst.b FFE5BC; bmi $0042EA`. Deferral path: `(sp)` → FFE6CC
  (SR), `(2,sp)` → FFE6CE (PC), d0 / a0-a2 → RAM, `move.l #$6C6C,(2,sp)` at $004302, `move.b #1,FFE5BC`,
  `bra $00428A` (the normal handler body), ..., `rte` at $0042E8 → $006C6C with A7 back at $FFFDFC.
- $006C6C: `tst.w FFEA08; bne $006C6C; rts` → pops $000508 from $FFFDFC, A7 = $FFFE00.

C stack today, per event: `m68k_run` → main loop frame (waits $000508) → decoder fn (replaced `fn_006490`'s
frame by `musttail`) → `INSN` → `m68k_sync` → `m68k_irq` → `m68k_interrupt` → handler (returns, pc $006C6C) →
resume loop runs `fn_006C6C` (returns, pc $000508) → resume loop runs `fn_000508` **nested inside
`m68k_interrupt`**, which never returns. Next event nests one more copy: +352 bytes.

The only other A7 writes that are not push/pop/movem/relative are the two copies of $0004EC (constant $FFFE00).
The game does not switch stacks.

## 1. The rule

### Definitions

- A **waiting frame** is a C activation that has transferred control to 68000 code and will continue only when
  `c->pc` comes back to a known address. There are exactly three kinds: a generated call site (direct or indirect
  `jsr`/`bsr`), a hand-written `m68k_call`/`m68k_call_indirect`, and `m68k_interrupt`.
- Its **RET** is the address it waits for: the pushed return address (calls) or `ret_pc` (interrupts), compared
  masked to 24 bits, as today.
- Its **slot** is the 68000 address of the 32-bit return address it pushed, i.e. the value of A7
  - for a call: **immediately after** the 4-byte push of RET;
  - for an interrupt: **immediately after** the 4-byte push of `ret_pc` and **before** the 2-byte SR push
    (equivalently: A7 at entry minus 4; the SR word below it is not part of the slot).
- **Slot popped**: `(c->a[7] & 0xFFFFFF) > (slot & 0xFFFFFF)`. Masked because the game may address RAM as
  `$00FFxxxx` or `$FFFFxxxx` (`move.l #$FFFE00,sp` vs a sign-extended `lea $xxxx.w,sp`).

### Statements

- **U1 (owner).** When a waiting frame regains control and `c->pc` (masked) equals its RET, it continues exactly as
  today (`goto L_RET`, guaranteed tail call into the owner of RET, or `m68k_interrupt`'s normal exit). This is the
  fast path and is unchanged.
- **U2 (dead).** When a waiting frame regains control, `c->pc != RET` and the slot is popped, the frame is dead: it
  returns to its C caller immediately, **without touching any `struct cpu` field, the bus, `pending` or the trace**.
  An interrupt frame reports "unwound" to its caller (U4).
- **U3 (alive).** When `c->pc != RET` and the slot is not popped, the frame is still alive and resumes `c->pc`
  nested with `m68k_resume`, as today; if no function owns `c->pc` it returns (generated code, hand helpers) or traps
  (`m68k_interrupt`), as today.
- **U4 (propagation out of an instruction boundary).** Unwinding that starts inside `m68k_interrupt` must leave the
  generated function that was executing at the interrupted boundary without running anything of that boundary:
  `m68k_interrupt` → `m68k_irq`/`m68k_irq_in_insn` → `m68k_sync` return 1; `m68k_sync` returns 1 at once (no
  further loop iteration: its `pc` is stale), and the caller returns from the C function at once. No other
  propagation exists: generated functions stay `void`, and each waiting frame re-applies U1-U3 by itself when its
  callee returns. There is no global "unwinding" flag.
- **U5 (where execution continues).** Unwinding stops at the first C frame (innermost first) that is either the
  owner of `c->pc` (U1), alive (U3, resumes `c->pc` with the same table lookup the dead frame would have done
  today), or `m68k_run` (dispatches `c->pc` with the same lookup). The table is unchanged, so **the set of addresses
  that must be function entries can only shrink**: no new trap is possible, and an unknown continuation still traps
  through the existing paths (rule 13).

### Classification of the idioms (slot = s, RET = r)

| idiom | state when the frame regains control | verdict | correct? |
|---|---|---|---|
| normal `rts` | pc = r | U1 owner | yes |
| `pea X; rts` dispatcher in the callee (0557B2, 055828, 0C8xxx) | pc = X, A7 = s | U3 alive, resume X nested; X later `rts`es to r | yes, transient as today |
| callee drops its return (`addq #4,sp; rts`, e.g. $050584) | pc = r_caller, A7 = s + 8 | U2 dead; the caller's caller's frame (slot s + 4) sees pc = its RET: U1 owner | yes, and no longer depends on r_caller *not* being an entry |
| callee drops its return and jumps on (`addq #4,sp; jmp X`, X ends in `rts` to r_caller) | when X's chain returns: pc = r_caller, A7 = s + 8 | U2 dead → caller's caller U1 | yes (see risk R5 for the case where X never returns) |
| callee replaces its slot in place (`move.l #Y,(sp); rts`, or `addq #4,sp; pea Y; rts`) | pc = Y, A7 = s + 4 | U2 dead → caller frame: A7 = its slot, so U3 alive, resumes Y nested | yes. **The note's "limitation" is wrong**: the `rts` pops the replaced slot, so A7 = s + 4 > s. |
| handler rewrites its exception PC ($004302) and `rte`s | pc = $006C6C, A7 = s + 4 (SR and PC popped) | U2 dead, detected at the `rte`, before $006C6C runs | yes; the interrupted PC lives on in RAM (FFE6CE), not in the C stack |
| handler ends in `pea X; rts` (existing test) | pc = X, A7 = s - 2 | U3 alive | yes |
| handler `addq #2,sp` then `rts` to ret_pc | pc = ret_pc | U1 | yes |
| recursion: two frames both waiting r, the inner one's slot dropped, the outer's popped | inner frame sees pc = r | U1 (wrong C frame, right 68000 behaviour); the outer one is reclaimed when control returns to it | yes; the C frame identity never influences 68000 state |
| `move.l #$FFFE00,sp` at $0004EC | no frame regains control here | nothing happens | see R5 |

**A7 alone is sufficient; no shadow return-address stack is needed.** The waiting frame already knows RET (a
constant at the call site) and its slot (one C local). A shadow stack would duplicate exactly that, cost stores on
every call and return on the fast path, and would need its own unwinding. The only thing a shadow structure could add
is detection at points where *no* frame regains control (R5); that is phase 2, not needed for the measured leak.

Why misclassification can never change 68000 behaviour (both directions):

- *false alive* (frame kept although dead): today's behaviour; costs C stack only.
- *false dead* (frame dropped although the 68000 will still return to r through slot s): possible only if code
  lowers A7 back over a popped slot without rewriting it (reading below SP, unsafe on real hardware with interrupts
  enabled), or switches to a stack region above the frame's slot and later back. Then r arrives later with no frame
  waiting, so `m68k_resume`/`m68k_run` must find r in the table: a `TRAP`/`UNKNOWN TARGET`, never a wrong result.
  Ristar does neither (section 0).

## 2. Mechanism: cooperative unwind, no `setjmp`/`longjmp`

### Choice

Cooperative unwinding by plain `return`, with checks only on paths that are already slow:

- `INSN`: inside the existing `if (c->cycles >= c->cycle_end)` branch (taken a few times per scanline, not per
  instruction). The fast path is unchanged: **zero extra instructions per 68000 instruction**.
- R3 sites (`m68k_irq_in_insn`): inside the existing `if (c->irq > c->imask)` branch.
- Resume loops: only when `c->pc != RET` after a call (abandonment events: about 4000 per 3600 frames).

`setjmp`/`longjmp` is rejected:

1. There is no valid landing place. A `longjmp` to `m68k_run` discards *live* frames too (in level1 the main loop's
   frame waiting for $000508 is alive) and then needs `c->pc` to be a function entry; continuations are return
   addresses, normally mid-function. Landing at the nearest live frame needs a `setjmp` per call site: a
   `returns_twice` call per 68000 call, and clang will not guarantee `musttail` out of a function that called
   `setjmp`.
2. Emscripten: the default (JS) setjmp/longjmp routes every call in a `setjmp`-calling function through `invoke_*`
   JS trampolines and unwinds by throwing a JS exception through wasm frames; the wasm-EH variant needs
   `-fwasm-exceptions` in every object. Either interacts with the JSPI suspension in `plat_pace_frame()` (a
   suspended stack containing a pending `longjmp` target) in ways we would have to test separately, for no gain:
   the cooperative check is free on the hot path.
3. Cooperative unwinding keeps guaranteed tail calls untouched (`return;` in a `void` function is not a call), at
   -O0, -O2 and under `-mtail-call`.

### Runtime (`src/platform/m68k.h`, `m68k_rt.c`)

```c
/* m68k.h */
__attribute__((warn_unused_result)) int m68k_sync(struct cpu *c, uint32_t pc);
__attribute__((warn_unused_result)) int m68k_irq(struct cpu *c, uint32_t ret_pc);
__attribute__((warn_unused_result)) int m68k_irq_in_insn(struct cpu *c, uint32_t ret_pc);

static inline int m68k_slot_popped(const struct cpu *c, uint32_t slot)
{
  return (c->a[7] & 0xFFFFFFu) > (slot & 0xFFFFFFu);
}

#define INSN(pc_, cost_) do { \
  c->cycles += c->pending; \
  c->pending = 0; \
  if (c->cycles >= c->cycle_end && m68k_sync(c, (pc_))) return; \
  c->insn_pc = (pc_); \
  M68K_TRACE_HOOK(c, (pc_)); \
  c->pending = (cost_); \
} while (0);
```

The early `return` is before steps 3 and 4: the interrupted instruction gets no `insn_pc`, no trace record and,
critically, does not overwrite `pending`, which still holds the cost of the last executed instruction (the `rte`)
for the next `INSN` to charge.

```c
/* m68k_rt.c */
int m68k_sync(struct cpu *c, uint32_t pc)
{
  c->pc = pc;
  for (;;) {
    c->cycles += c->pending;
    c->pending = 0;
    if (c->cycles >= c->cycle_end) hw_sync(c);     /* + the trace-build frame-end probe, unchanged */
    if (c->irq <= c->imask) return 0;
    if (m68k_irq(c, pc)) return 1;                  /* c->pc is the continuation; pc is stale */
  }
}

static int m68k_interrupt(struct cpu *c, uint32_t ret_pc, int inside_instruction)
{
  ... unchanged up to and including the PC push ...
  uint32_t slot = c->a[7];                         /* after the PC push, before the SR push */
  ... SR push, imask, ack, 44 cycles, flush, cycle_end rule R2, vector load: unchanged ...
  m68k_jump(c);
  while ((c->pc & 0xFFFFFFu) != (ret_pc & 0xFFFFFFu)) {
    if (m68k_slot_popped(c, slot)) return 1;       /* no flush: the next INSN charges pending */
    if (!m68k_resume(c)) { ... existing trap "interrupt handler returned to %06X instead" ... }
  }
  c->cycles += c->pending;
  c->pending = 0;
  return 0;
}

int m68k_irq(struct cpu *c, uint32_t ret_pc)         { return m68k_interrupt(c, ret_pc, 0); }
int m68k_irq_in_insn(struct cpu *c, uint32_t ret_pc) { return m68k_interrupt(c, ret_pc, 1); }
```

`m68k_jump`, `m68k_resume`, `m68k_run` do not change. `m68k_run` already treats a returning function as "dispatch
`c->pc`". The planned `M68K_DEFER` verify build returns **0** from `m68k_sync` at a deferred PC.

### Generated code (`tools/m68k/program.py`)

One local per function that contains a call (only one call of a C frame is in progress at a time, so all call
sites of the function share it; declare it only when used so the generated code stays warning-free):

```c
void fn_XXXXXX(struct cpu *c)
{
  uint32_t return_slot;
  ...
    L_0042B6: INSN(0x000042B6, 126) {
    c->a[7] -= 4;
    wr32(c->a[7], 0x000042BAu);
    return_slot = c->a[7];
    fn_006580(c);                                   /* or: c->pc = ...; jump_from; jump_kind; m68k_jump(c); */
    #ifdef M68K_TRACE
    if ((c->pc & 0xFFFFFFu) != 0x000042BAu) m68k_stack_abandon(c, return_slot);
    #endif
    while ((c->pc & 0xFFFFFFu) != 0x000042BAu) {
      if (m68k_slot_popped(c, return_slot) || !m68k_resume(c)) return;
    }
  }
```

`call_indirect` evaluates the target first, as today, then the same lines. The continuation after the loop
(`goto` or `musttail`) is unchanged.

`ProgramFlow.after_sr_write` (used by `move to sr`, `andi/ori/eori sr`, and `rte` in `families/system.py`):

```c
if (c->irq > c->imask && m68k_irq_in_insn(c, NEXT)) return;
```

For `rte` this `return` must come before `c->pc = pc0;` (it already does: the R3 check is emitted before the PC
store). Without it, an unwound in-instruction interrupt would overwrite the continuation with `pc0`.

`TestFlow` (difftest) emits nothing for R3 and is unaffected. The difftest and rig stubs of `m68k_sync`/`m68k_irq`
(`oracle/difftest/difftest.c:313-318`, `oracle/rig/main.c:105-112`) must change their return type to `int` to
match the header: a signature-only edit in the oracle world that the implementing task must list explicitly
(AGENTS.md rule 3), or the integrator must do it.

### Hand-written replacements (`src/platform/m68k_hand.h`)

```c
static inline int m68k_sync_point(struct cpu *c, uint32_t pc)
{
  c->cycles += c->pending;
  c->pending = 0;
  if (c->cycles >= c->cycle_end && m68k_sync(c, pc)) return 1;
  c->insn_pc = pc;
  M68K_TRACE_HOOK(c, pc);
  c->pending = 0;
  return 0;
}
#define SYNC(pc_) do { if (m68k_sync_point(c, (uint32_t)(pc_))) return; } while (0)

static inline int m68k_call(struct cpu *c, m68k_fn *target, uint32_t ret)
{
  c->a[7] -= 4;
  wr32(c->a[7], ret);
  uint32_t return_slot = c->a[7];
  target(c);
  /* trace probe as today, passing return_slot */
  while ((c->pc & 0xFFFFFFu) != (ret & 0xFFFFFFu)) {
    if (m68k_slot_popped(c, return_slot) || !m68k_resume(c)) return 0;
  }
  return 1;
}
/* m68k_call_indirect: same change */
```

New contract rule for `docs/notes/verifier_design.md` (amend rules 2 and 8): `SYNC` and `if (!m68k_call...) return;`
may only appear in the replacement's own `void` function body, never in a helper function, because their `return`
must leave the replacement. A helper that needs to sync returns the status and the caller writes
`if (helper(c)) return;`.

## 3. Interaction with what is exact today

- **Deferred charging (`pending`).** On every unwind path nothing writes `cycles` or `pending`: `m68k_interrupt`
  skips its tail flush, `m68k_sync` returns before another iteration, `INSN` returns before `c->pending = cost`. The
  next instruction executed is the continuation's `INSN`, whose step 1 charges the `rte`/`rts` cost, exactly as the
  continuation's `INSN` does today when it runs nested.
- **R1 (sync loop).** Today, in the abandon case, the loop of the interrupted `m68k_sync` never runs again (it is
  buried under the nested main loop); the next sync is done by the continuation's `INSN` with the right PC. After
  the change the same holds, and the stale-PC iteration is explicitly impossible. On a normal return (U1) the loop
  continues exactly as today.
- **R2 (no sync before the handler's first instruction)** and **R3 (interrupt inside an SR write)**: entry logic is
  unchanged. R3 sites gain only the early return.
- **Trace hook.** Records are written only by `INSN`/`SYNC` of executed instructions; the unwind path writes none.
  The sequence of `INSN`s executed (address, effect code, cost) is identical: the same instruction emitted in two
  functions (e.g. $0004EC in `fn_0004xx` and `fn_000508`, or $006C6C as label and entry) uses the same emitter and
  the same `cycles_by_opcode` cost; only the C frame running it differs.
- **Frame boundaries.** `frame_end()` → `run_frame_done()` → `plat_pace_frame()` runs inside `hw_sync`, inside
  `m68k_sync`, inside whatever `INSN` reached the deadline: mid-function, at a PC that is in general not a function
  entry. `m68k_run` never returns and cannot be made to return per frame (it would need every instruction boundary
  to be an entry, i.e. an interpreter-like table). The browser build therefore still needs JSPI or the worker
  fallback exactly as DESIGN.md section 12 says; this change does not alter that. What it changes is the depth at
  which the stack is suspended: bounded (about 250 bytes at frame end plus transient call chains, measured max 1096
  on idle), so `-sSTACK_SIZE` can be set from a measured bound instead of growing with the number of level loads.
  Dead frames can still be present *below* a frame end transiently (between the handler's write at $004302 and its
  `rte`), which is harmless.
- **Hand-written replacements.** Covered in section 2; the verifier forks run the same runtime, so they inherit the
  rule.
- **`exit(0)`/`exit(3)`** from the frame end and traps: unchanged.

## 4. Behaviour must stay bit-identical — why it does, and what proves it

Argument: the change only decides *which C frame* executes the next instruction and *when a C function returns*.
Every path it adds (U2, U4) performs no store to `struct cpu`, the bus, the trace or the platform; the instruction
that then executes is `INSN(c->pc)` of the same 68000 address with the same generated effect code, reached either
by `goto` in the owner or by the same table lookup the old nested path did (U5). So the 68000-visible sequence
(registers, RAM, hardware accesses and their times, interrupt acceptances, trace records) is unchanged.

Checks (all must pass, with real output in the task report):

1. `./dev test` → `PASS: test ...` (difftest, check-translate including the new cases, check-platform-core,
   check-hand if it exists by then, check-game-objects).
2. `./dev trace-compare MOVIE=level1 FRAMES=3600 TRACE_CYCLES=1` → `identical instructions=41484520 (time
   included)`; and `MOVIE=idle FRAMES=3000` → `identical instructions=34126904`.
3. `compare_runs.py build/rig/level1 build/run/level1` and idle: all six columns `equal=compared`.
4. `--trace-cycles` 3-frame hash `end 24380 3a36f136e8c81b86` unchanged.
5. Depth: `RISTAR_STACK_LOG` on level1 3600 and idle 3000: frame-end depth after frame 1300 within ±64 of the
   pre-transition baseline (232-248 bytes, not 36152); max below 4 KiB; the 102 events at $0042E8 are logged as
   `dead` and none of the dispatcher events are.
6. Optional sanity: with the new rule, the `db/entries.txt` line for $000508 is no longer needed for level1. Do not
   remove it in this task; record the observation.

## 5. Tests to write first (red, then green)

Translation tests (`tests/translate/run_tests.py`; each at -O1 and the soak tests also at -O0). Depth is measured
from the test `main` by registering a hand-written probe function as a replacement/external wrapper at a 68000
address (the existing `replacements` mechanism) that records
`base - (uintptr_t)__builtin_frame_address(0)` and then does `m68k_rts(c)`.

| name | scenario | assertions |
|---|---|---|
| `replace_slot_unwinds` | 0x200: `jsr 0x300; moveq #1,d1; rts`. 0x300: `move.l #0x400,(sp); rts`. 0x400 (entry): `moveq #2,d2; rts` to SENTINEL | d1 unchanged, d2 = 2, pc = SENTINEL, A7 = STACK; probe at 0x400 shows the depth of one frame, not two (fails today: nested resume inside fn_000200) |
| `drop_return_to_entry` | like `drop_return`, but the caller's caller RET is also a function entry | final state as `drop_return`; depth at the continuation equals the caller's caller depth |
| `drop_return_jump_on` | callee `addq #4,sp; jmp 0x500`; 0x500 `rts` to the caller's caller | state, depth |
| `pea_rts` (existing) + depth | unchanged program | still resumed nested; result unchanged |
| `irq_handler_pea_rts` (existing) | unchanged | `m68k_irq` returns 0 |
| `irq_handler_rewrites_pc` | level1 shape in miniature: main loop `move.l #STACK,sp; jsr 0x300; bra`; 0x300: if `flag` resume the job with `movea.l saved,a3; move saved_sr,sr; jmp (a3)`, else `rts`; job: a loop of single-instruction entries that bumps d5; level-6 handler: copy `(2,sp)`/`(sp)` to RAM, `move.l #stub,(2,sp)`, set `flag`, `rte`; stub: `rts`. Interrupt from the test's `hw_sync` stub every K clocks | after N events: d5 and RAM equal the values computed by a C model of the same program; `m68k_irq` returned 1 at each deferral; no `insn_pc`/trace record of the interrupted instruction at that time |
| `irq_in_sr_write_unwinds` | the same, but the deferring interrupt is accepted inside `move to sr` (R3) and inside an `rte` | `c->pc` after the generated instruction is the stub, not `pc0`/next |
| `recursion_same_ret` | recursive function, depth 3, innermost drops two slots | results equal the expected values (U1 picks the inner frame; behaviour right) |
| `unwind_to_run_unknown` | dead frame, continuation is neither an entry nor any frame's RET | same `UNKNOWN TARGET ... kind r` exit 3 as today |
| `soak_replace_slot_100k` | `replace_slot_unwinds` in a loop of 100000 iterations (counter in d7, exit through a probe that ends the test) | max depth after 100000 iterations == max depth after 10 iterations, and < 4096 bytes; -O1 and -O0. Before the fix this must fail (depth grows / SIGSEGV) — show the red run |
| `soak_irq_deferral_100k` | `irq_handler_rewrites_pc` with 100000 deferrals | same depth assertions; same red-before-green requirement |

Platform tests (`tests/platform/test_core.c`):

| name | scenario |
|---|---|
| `irq-return-reports-continue` | existing handler that returns to `ret_pc`: `m68k_sync` and `m68k_irq` return 0, cycles exactly as `test_irq_charge` |
| `irq-rewritten-pc-reports-unwound` | handler writes a new PC into its frame and `rte`s: `m68k_sync` returns 1, `c->pc` is the new PC, `pending` holds the `rte` cost (not flushed), the sync loop did not run again even though a second interrupt is still asserted (`irq > imask`): no second acceptance, `cycles` unchanged after the return |
| `irq-pea-rts-not-unwound` | handler ends in `pea X; rts`, X `rte`s to `ret_pc`: returns 0 |
| `irq-in-insn-unwound` | `m68k_irq_in_insn` with a rewriting handler returns 1 |
| `insn-returns-before-interrupted-insn` | a tiny function with two `INSN`s and an interrupt due at the second: after the unwind, `insn_pc` is the first, the trace index advanced once, `pending` is the handler's last cost |

Hand helper tests (`tests/hand`): `m68k_call` returns 0 for a dead frame and for an unknown continuation, 1 for a
normal return; `SYNC` leaves the replacement on unwind (a replacement with code after `SYNC` that would write a
marker: marker untouched); `tests/hand/check.py`'s comparison of `SYNC` with the emitted `INSN` block updated to
the new `INSN`.

Game measurement (trace build): extend `m68k_stack_abandon(c, slot)` to log `dead`/`alive`, then run the two
movies as in section 4 item 5 and append the numbers to `docs/notes/c_stack_depth.md`.

## 6. Risks and other findings

- **R1. Stale `pc` in `m68k_sync`.** The one way to break bit-identity is to let `m68k_sync` iterate again after an
  unwind: it would accept a pending interrupt with the *interrupted* PC as `ret_pc`. The `return 1` must be
  immediate. Covered by `irq-rewritten-pc-reports-unwound`.
- **R2. `rte` R3 site.** Missing the early return after `m68k_irq_in_insn` silently overwrites the continuation
  with `pc0`. Covered by `irq_in_sr_write_unwinds`.
- **R3. Hand code ignoring the status.** `warn_unused_result` on `m68k_sync`/`m68k_irq*`, the `SYNC` macro with
  built-in `return`, and the new contract sentence. The verifier's fork children would also expose it (the
  candidate would execute an instruction the reference did not).
- **R4. Oracle stubs.** `oracle/rig/main.c` and `oracle/difftest/difftest.c` define `m68k_sync`/`m68k_irq` with
  `void`; they must become `int` (signature only). The task brief must name these two files, or the integrator does
  it.
- **R5. Dormant dead frames (not fixed by this rule, phase 2 if ever needed).** Detection happens only when a frame
  regains control. A callee that drops its return address and jumps (`musttail`) into code that never returns —
  typically `addq #4,sp; jmp main_loop`, or a mode change that `jmp`s to $0004EC whose `move.l #$FFFE00,sp` pops
  everything — leaves the frames below alive forever, and if the target calls the same routine again, each event adds
  one frame (an unbounded tail-call recursion, the same leak class). The probe cannot see this shape (it logs only at
  returns). It does not occur measurably in idle or level1 (frame-end depth is flat apart from the deferral window).
  Trigger for phase 2: after this change, a frame-end depth that still climbs in any movie. Phase 2 sketch: keep the
  innermost waiting slot in `struct cpu` (`c->wait_slot`, saved/restored around each call), and at every jump to a
  function entry (`musttail` site and `m68k_jump`) do `if (m68k_slot_popped(c, c->wait_slot)) { c->pc = target;
  return; }`: the target is an entry, so U5 holds. Cost: two stores per call and one compare per tail call (the
  decoder now tail-calls once per instruction), hence not worth doing without evidence.
- **R6. The resume targets of `jmp (a3)` at $006C8E.** The reasoning for the 16 inferred boundaries is right (the
  handler saves `(2,a7)` whatever it is), and the decoder has no calls, so no saved PC can be inside a callee.
  Two consequences to know: (a) every decoder instruction is now its own function chained by `musttail`; correct,
  but the hot decompression loop now pays a call per instruction; (b) the list is not complete: `FFE5BC` is set to
  $FF at $006C84 *before* the `move (FFE6CC),sr` at $006C8A, with the main loop's mask 0, so a vertical interrupt
  accepted at the boundary $006C8A or inside the SR write (R3, `ret_pc` $006C8E) takes the deferral path and saves
  $006C8A/$006C8E as the "decoder PC". The resume would then be `jmp (a3)` to $006C8A/$006C8E with a3 =
  $006C8A/$006C8E, a game-level livelock that the real console would also enter. The translation would trap
  (`UNKNOWN TARGET 006C8A/006C8E from 006C8E kind j`), which is the right outcome (rule 13); do not add those targets
  speculatively. Similarly $004CA6 is listed but unreachable as a saved PC (FFE5BC is already 0 there); harmless.
- **R7. Trap message change.** When a handler abandons its frame and the continuation is not an entry, the report
  changes from `interrupt handler returned to X instead` to `UNKNOWN TARGET X ... kind r` from `m68k_run` (or no
  trap at all if a live owner waits for X, as $000508 now). Tests asserting the old message for an *abandoning*
  handler must be updated; the message for an alive frame with an unknown target is unchanged. `jump_from` is stale
  on that path; setting `c->jump_from = c->insn_pc; c->jump_kind = 'u';` before returning 1 from `m68k_interrupt`
  would make such a report point at the `rte`, at no cost to behaviour (these two fields are diagnostic only).
- **R8. A7 aliases.** The masked compare handles `$00FFxxxx` vs `$FFFFxxxx`. A stack placed in a RAM mirror
  ($E0xxxx-$FExxxx) mixed with $FFxxxx addresses would compare wrong (false alive or false dead, both safe per
  section 1). Ristar uses $FFFE00 only.
- **R9. -O0 frame size.** One `uint32_t return_slot` per function that calls, not one per call site, so -O0 frames
  grow by at most 4-8 bytes.
- **R10. Documentation to update in the same task:** DESIGN.md section 5 (call shape, RTE/R3 shape, `INSN` step 2,
  the "drop my return address" sentence now explained by U2), `docs/notes/verifier_design.md` (rule 8, `SYNC`
  semantics, the helper-function restriction), `docs/notes/c_stack_depth.md` section 4 (correct the "replaces its
  slot in place" limitation; new measurements).

## 7. Files the implementing task owns

`tools/m68k/program.py`, `src/platform/m68k.h`, `src/platform/m68k_rt.c`, `src/platform/m68k_hand.h`,
`tests/translate/run_tests.py`, `tests/platform/test_core.c`, `tests/hand/*`, `docs/DESIGN.md` (section 5),
`docs/notes/verifier_design.md`, `docs/notes/c_stack_depth.md`; plus the two oracle stub signatures (R4) if the
brief allows it. It needs `./dev translate`/`./dev build` permission (the generated code changes). Check command:
`./dev test` followed by the two `trace-compare` runs and the stack-log measurement of section 4.
