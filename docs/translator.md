# Static translator

## 1. What it does and where

`tools/m68k/` turns one decoded 68000 instruction into C. Every choice that
depends on the instruction -- size, addressing mode, registers, immediates,
displacements -- is made in Python at translation time. The generated C is
straight-line code over `struct cpu *c` with the constants baked in; nothing
decodes an opcode at run time.

- `tools/m68k/decode.py`: the decoder (`decode(rom, addr)`, `EA`, `Insn`,
  `format_insn`). Emitters only consume it.
- `tools/m68k/emit.py`: `Ctx`, the `@op` registry, effective-address helpers,
  flag helpers, `Flow` and `TestFlow`.
- `tools/m68k/families/`: one module per family; `__init__.py` maps every op
  name to a family and contains the shared case generator.
- `tools/difftest_gen.py`: writes the `difftest_cases[]` file used by
  `oracle/difftest/`; `./dev difftest FAMILY=<name>` compiles and runs it.
- `tools/m68k/cycles.py` (another layer) produces the per-opcode base cycle
  table used for `INSN(pc, cost)`.

## 2. Emitter interface

A family module registers a function per decoder op name:

```python
from ..emit import Ctx, Insn, ea_read, ea_write, op

@op("add", "addi")
def emit_add(ctx: Ctx, insn: Insn) -> None:
    ...
```

- `emit_insn(insn, flow) -> list[str]` returns the lines of one `{ ... }`
  block; the block keeps locals of different instructions apart.
- `supported(insn)` is true when the op has an emitter.
- `Ctx` exposes `insn`, `flow`, `emit(line)`, `new(hint)` and
  `add_cycles(amount)`. `new()` returns a fresh name (`src0`, `res1`, ...)
  unique inside the instruction.
- `ctx.add_cycles(x)` adds a data-dependent extra. For program translation it
  emits `c->pending += (x) * 7;`, so the extra is charged together with the
  instruction's base cost and every bus access of the instruction still sees
  its start time. The differential harness runs one instruction without
  `INSN` and compares the extras alone, so its `TestFlow` keeps
  `c->cycles += (x) * 7;`.
- Emitters never write `return`, `goto`, `c->pc = ...` or labels. Control
  transfers go through `flow` only (section 5).

`emit_insn` calls `flow.fallthrough(ctx)` after the emitter when
`insn.flow == "next"`. Bcc/DBcc call `branch_if` and then `fallthrough`
themselves; every other flow value (`call`, `callind`, `jump`, `jumpind`,
`ret`, `trap`, `stop`, `rte`, `illegal`) belongs to that op's emitter.

## 3. Effective addresses

EA helpers live in `emit.py` and take an `EA` plus the operand size in bytes.
The address is computed once, so read-modify-write instructions do not repeat
post-increment/decrement side effects.

- `ea_addr(ctx, ea, size)` returns a C address expression. `ind` is `a[n]`;
  `postinc` saves `a[n]` in a local then adds the size; `predec` subtracts
  first and returns `a[n]`. A byte access through A7 moves by 2 both ways.
  `disp` is `a[n] + sign_extended_16`; `index` adds the sign-extended 8-bit
  displacement and `Xn` (data or address register, sign-extended when word,
  full when long); `pcdisp`/`pcindex` are the extension-word address plus the
  displacement, already resolved by the decoder into `EA.value`; `absw` is
  sign-extended, `absl` is 32-bit; `imm` has no address.
- `ea_read(ctx, ea, size, addr=None)` / `ea_write(ctx, ea, size, value,
  addr=None)` read or write an operand, reusing `addr` when given.
- `ea_preload_addr(ctx, ea, size)` computes a memory destination address and
  returns `None` for registers/immediates.
- `ea_read_modify(ctx, ea, size) -> (addr, value_expression)` is the
  read-modify-write form; materialize the expression before using it twice.
- `materialize(...)` reads an operand into a `uint32_t` local;
  `materialize_expression` does the same for any expression;
  `sign_extend_word` extends 16 to 32 bits; `mask_result` masks to the size.
- A data-register write keeps the upper bits for byte and word. An
  address-register write is always 32-bit; a word write sign-extends.
- Operands are read source before destination, the 68000's bus order; this
  matters when both operands name the same address register.

## 4. Flags

`c->x`, `c->n`, `c->z`, `c->v`, `c->c` are separate 0/1 bytes.

- `set_nz(ctx, value, size, accumulate=False)`: N from the sign bit, Z from
  the masked value. `accumulate=True` emits `z = z && (value == 0)`, which is
  how ADDX, SUBX and NEGX only clear Z when a result is nonzero.
- `set_vc_clear(ctx)`: V = C = 0 (MOVE, MOVEQ, CLR, TST, logical ops); X is
  untouched.
- `flag_add(ctx, src, dst, result, size, extend=None, accumulate=False)`:
  X = C = 64-bit sum (plus `extend`) exceeds the size mask; V from
  `((S^R) & (D^R))`; N/Z from the result.
- `flag_sub(...)`: X = C = `dst < src + extend` in 64-bit arithmetic; V from
  `((S^D) & (R^D))`; N/Z from the result.
- `flag_cmp(...)`: same arithmetic as `flag_sub`, but X is left unchanged
  (CMP, CMPA, CMPI, CMPM).
- `cond_expr(cond)` gives the C expression for one of the 16 conditions from
  `decode.CC_NAMES`.

These are the formulas the Musashi oracle implements, including the
undefined-by-manual corners. NEG is `0 - operand`, so C is set when the
operand is nonzero; NEGX's V is the sign bit of `operand & result`.

## 5. Flow

Every control transfer goes through a `Flow` object, so one emitter works for
the differential tests and for whole-program translation:

- `goto(ctx, target)`: unconditional static branch/jump.
- `branch_if(ctx, cond_c_expr, target)`: conditional branch.
- `call(ctx, target, return_addr)`: static BSR/JSR.
- `call_indirect(ctx, addr_c_expr, return_addr)`: JSR through a register.
- `jump_indirect(ctx, addr_c_expr)`: JMP through a register.
- `ret(ctx, addr_c_expr)`: RTS/RTR/RTE after the emitter popped the address.
  The popped long is kept as it is (the 68000 keeps the PC's upper byte);
  `c->pc` comparisons in resume loops mask to 24 bits.
- `trap(ctx, reason)`: the game's trap path.
- `fallthrough(ctx)`: PC = `insn.addr + insn.length`.
- `after_sr_write(ctx, next_pc)`: called after a write to SR (not CCR):
  `move to sr`, `andi_sr`, `ori_sr`, `eori_sr`, and RTE after the popped SR is
  applied. `next_pc` is the next instruction address, or a C expression
  holding the popped PC for RTE. `ProgramFlow` emits
  `if (c->irq > c->imask) m68k_irq_in_insn(c, NEXT);`, so a pending interrupt
  is accepted inside the instruction, at the instruction's start time, with
  the next instruction as the return address. `TestFlow` emits nothing.
- `pc_relative(value)`: resolves a decoder PC-relative operand for the running
  program. `ProgramFlow` adds the RAM segment's logical high byte (G5);
  `TestFlow` returns the value unchanged.

`TestFlow` is the implementation for `oracle/difftest/`: every transfer sets
`c->pc` and returns from the case function. `call` pushes the return address
like the hardware (A7 -= 4, 32-bit write, high word first) before setting PC.
`call_indirect` evaluates the target before pushing, because a JSR through A7
must use the old A7. `trap` calls `m68k_trap(c, insn.addr, reason)`.
`ProgramFlow` (in `tools/m68k/program.py`) is the implementation for the
game: labels of the same function, tail calls to other translated functions,
indirect dispatch through `m68k_jump`. It pushes the logical return address of
a RAM segment and compares a resumed `c->pc` only after masking to 24 bits.
Emitters must not care which one is in use.

## 6. Cycles

`INSN(pc, cost)` charges the fixed base cost from
`build/gen/cycles_by_opcode.bin`, indexed by the first opcode word. The
emitter adds only the data-dependent extra with `ctx.add_cycles(...)`, which
goes into `c->pending` together with the base cost, so an instruction's bus
accesses all happen at its start time and its total cost is charged when the
next instruction starts. The harness check (`CYCLES=1`) verifies the extra
alone: `TestFlow` adds extras directly to `c->cycles`, because the harness
executes one instruction without `INSN`. On the 68000 the extras in this
layer are:

| instruction | extra (CPU cycles) |
|---|---|
| Bcc, byte displacement, not taken | -2 |
| Bcc, word displacement, not taken | +2 |
| DBcc, condition false, counter not expired (branch) | -2 |
| DBcc, condition false, counter expired (fall through) | +2 |
| Scc on a data register, condition true, except `st` | +2 |

`st` has its own oracle handler whose base cost (6) already includes the
"true" cost, so it adds nothing; `sf` never adds.

Everything in `system` has a constant cost: CHK, TRAPV, RTE, RTR, the SR/CCR
moves and the immediate forms have no data-dependent extra, so `system.py`
adds no cycles; `CYCLES=1` passes with `cycles_checked=1`. MULU/MULS and
DIVU/DIVS do have data-dependent extras (see section 10).

## 7. Adding a family

1. Create `tools/m68k/families/<name>.py`; register emitters with `@op("...")`
   using the op names from `decode.py`.
2. Use only the EA, flag and flow helpers. Do not write PC, `return` or `goto`
   in emitted C.
3. Provide `def cases(rng): yield from coverage_cases("<name>", rng)`. A family
   whose instructions have extension words that are not operands (`movem`'s
   register mask, `link`'s displacement, `movep`'s displacement) writes its own
   `cases()` instead; the audit judges the final list either way.
4. Add new op names to `FAMILY_OF` in `families/__init__.py`; the loader
   imports every family module that exists and ignores missing ones. It also
   verifies at load time that every op the decoder can produce has a family.
5. Run `./dev difftest FAMILY=<name>` until it prints `PASS: difftest`, then
   add the family to section 9 and its oracle quirks to section 10.
6. Run `./dev -- python3 tools/difftest_gen.py --audit`; every shape of every
   family you own must be covered.

### The shared case generator

`coverage_cases` enumerates all 65536 first words with `decode.py`, drops the
`illegal` results, and groups the rest by `(op, size, source mode,
destination mode)` (plus condition and branch length for Bcc/DBcc/Scc).
For each group it picks operand register choices and then adds a case for the
missing `_same_register`, A7-source, A7-destination, A7-both and same-base
variant when that shape has one. An operand counts as A7 only in a mode that
names an address register (`areg`, `ind`, `(An)+`, `-(An)`, `(d16,An)`,
`(d8,An,Xn)`); `d7` is not A7. This is what tests `(A7)+`/`-(A7)` byte
stepping by 2 and two-operand evaluation order. The audit requires an A7
variant only where A7 has its own behaviour: `areg`, `(An)+` and `-(An)`
(the stack pointer, its byte step and operand order). `(a7)`, `(d16,a7)` and
`(d8,a7,Xn)` cases are generated as well, but are not required: A7 there is
just another base register.

The number of extension words is derived from what the decoder consumed
(`insn.length`), never guessed from the operand size:

- an immediate embedded in the opcode word (`moveq`, `addq`/`subq` counts,
  shift counts) or held in a non-EA extension word (bit numbers, the
  andi/ori/eori/move forms to CCR and SR) consumes no size-derived words; the
  immediate slot takes exactly what the decoder read: 0, 1 or 2 words;
- EA extension words are then filled per mode: word or long index, a small
  positive and a sign-extended negative displacement, word/long absolute;
- every candidate is decoded back and accepted only when its op, size, length
  and operand modes equal the template, so a wrong extension-word count can
  never produce a case.

One-word immediates use 0, 0x00FF and 0x0001; two-word immediates use
0x80000000 and 0x00000001. Families that need more values (`bit`'s bit
numbers, `system`'s CCR/SR values, `muldiv`'s divisors, `shift`'s counts) add
their own encodings in their module.

`--list` prints `<family> ops=<n> implemented=<n> cases=<n>` and appends
`always_trap=<n> ops` for a family that declares `ALWAYS_TRAPS`; `--audit`
prints `family <f>: shapes=<n> covered=<n> missing=<n>
a7_variants_missing=<n>` and lists every missing shape and A7 variant. It
exits 1 when anything is missing, except that ops listed in a family's
`ALWAYS_TRAPS` are reported separately and are not counted.

## 8. Running the tests

```
./dev difftest FAMILY=move
./dev difftest FAMILY=all
./dev difftest FAMILY=move CYCLES=1
./dev difftest FAMILY=all CYCLES=1
./dev difftest FAMILY=all CYCLES=1 ACCESS=1 ODD=1 IMASK=1
./dev -- python3 tools/difftest_gen.py --list
./dev -- python3 tools/difftest_gen.py --audit
./dev check-decode
```

`CYCLES=1` also compares the extra cycles, `ACCESS=1` the order, width and
value of every bus access (a 32-bit access is two 16-bit cycles), `ODD=1`
puts address registers on odd addresses for byte cases, and `IMASK=1` varies
the interrupt mask. The options combine; all four together are the strictest
run.

The harness puts the instruction at 0x1000 and runs each case against 64
random CPU/memory states, including all-zero and all-one edge states, and
compares d0-d7, a0-a7, PC, SR and every memory write with Musashi. The case
function must leave `c->pc` at the address of the next instruction.

The make rule for `<family>_cases.c` depends on `tools/difftest_gen.py` and
every `tools/m68k/*.py` and `tools/m68k/families/*.py`, so editing a family
or the generator regenerates the cases and rebuilds the binary on the next
`./dev difftest`; do not delete stale binaries by hand.
`tools/difftest_gen.py` has to exist before the first `./dev difftest`.

## 9. Families

`--list` says `opcodes: supported=45799 of valid=45799`: every valid 68000
opcode word has an emitter. `--audit` reports `missing=0
a7_variants_missing=0` for every family, so every `(op, size, src, dst)`
shape and every required A7 variant is covered. Case counts are the
`--list` output of the completed generator.

| family | ops | cases | status |
|---|---|---|---|
| move | move movea moveq lea pea clr tst | 2492 | implemented |
| arith | add adda addi addq addx sub suba subi subq subx cmp cmpa cmpi cmpm neg negx | 2079 | implemented |
| flow | bra bcc bsr dbcc scc jmp jsr rts nop | 608 | implemented |
| logic | and andi or ori eor eori not | 1262 | implemented |
| shift | asl asr lsl lsr rol ror roxl roxr | 680 | implemented |
| bit | btst bchg bclr bset | 546 | implemented |
| muldiv | mulu muls divu divs | 197 | implemented |
| bcd | abcd sbcd nbcd | 52 | implemented |
| system | move_from_sr move_to_sr move_to_ccr andi_ccr ori_ccr eori_ccr andi_sr ori_sr eori_sr move_usp rte rtr trapv chk; `ALWAYS_TRAPS`: trap stop reset illegal | 213 | implemented; 4 ops always trap |
| misc | movem movep link unlk swap ext exg tas | 571 | implemented |

Ops that stop loudly by design: `trap #n` (the trap exception), `stop` (the
CPU halts), `reset` (the hardware reset path has no emulation and the game
never uses it), `illegal` (line A/F and every invalid word; the decoder has
no separate op name), a `divu`/`divs` by zero, a failing `chk`, and `trapv`
with V set. The exception instructions `trap`, `stop`, `reset` and `illegal`
always stop, so `system.cases()` leaves them out and `--list`/`--audit` report
them as `always_trap=4 ops`. `chk` and `trapv` only stop on some states and
are tested normally: the harness compares a trap with the oracle's exception
vector.

## 10. Oracle notes

- Where the manual leaves a flag undefined the emitter follows Musashi, the
  differential oracle; section 4 gives the exact formulas.
- Musashi treats every `0x6?FF` word as invalid on the 68000 (it reads it as
  the 68020 Bcc.L encoding). `decode.py` matches that; there is no 0xFF
  byte-displacement branch on this CPU.
- `dbt` has an oracle handler that does not decrement its counter; `dbf` does.
  Both are the same `dbcc` op; the generic condition-and-decrement emitter
  reproduces both, including their cycle extras.
- `st`/`sf` have dedicated oracle handlers; see section 6.
- The harness executes exactly one instruction. A branch case checks the
  target PC, not the code there; a JSR/BSR case checks the pushed return
  address and new PC but does not execute the callee. This is a harness
  limitation, not an emitter limitation.
- 32-bit writes are two 16-bit writes, high word first; the harness logs and
  compares them that way.
- A predecrement long store is the one exception: `move.l <ea>,-(An)` and
  `movem.l <list>,-(An)` reach the bus low word first, at the higher address,
  so `write_predecrement_long` in `emit.py` emits the two 16-bit writes itself;
  every other long store, `clr.l -(An)` included, stays high word first.
- PC-relative operands are resolved at translation time to a fixed address
  (extension-word address plus displacement), exact because translated code
  never moves. In a RAM segment the 68000 keeps the upper byte of the jump
  target that entered the segment: code entered by `jmp $9000.w` runs at
  `$FFFF9000`, so `pcdisp`/`pcindex` values and pushed return addresses use
  `$FFxxxxxx` (G5). `tools/translate.py` takes the high byte from a static
  transfer into the segment (or a fourth `--segment` field), keeps it per
  segment, and `m68k_functab`/`m68k_find` keep masking to 24 bits for
  lookups. The trace dump records the 24-bit address, as the rig does.
- Three bus-access differences from a real 68000 are shared with the rig and
  invisible to layer 4: MOVEM memory→registers does not read the extra word
  after the last register; MOVE from SR to memory does not read the
  destination first (as CLR does); ADDX.L/SUBX.L `-(Ay),-(Ax)` writes the
  high word first, as Musashi does.
- The differential harness keeps T1 in bit 2 of `c->s`; the game traps on a
  write that sets bit 15 of SR (section 11).
- Musashi's IMUL/DIV base times are the table's maximum; `muldiv.py` adds the
  data-dependent part the oracle charges on top (the popcount/bit-transition
  extra) and reproduces its special cases (`0x80000000 / 0xFFFF`).
- CHK's non-trapping path sets Z from the low word of Dn, clears V and C and
  leaves N and X alone; N is set from `Dn < 0` only on the way into the
  exception (Musashi's undocumented behaviour). `chk` compares the low word
  of Dn signed against the sign-extended source.
- MOVE from SR is not privileged on the 68000 in Musashi, so it is a normal
  read of the SR word; MOVE to SR and RTE are privileged and the game is
  always supervisor.
- Musashi's trace emulation is configured off (`oracle/m68k/m68kconf.h`), but
  a write to SR still stores T1 and `M68K_REG_SR` reports it. The native
  `struct cpu` has no T bit; the system emitters keep T1 in bit 2 of `c->s`,
  which `m68k_get_sr` shifts by 13, so SR reads match the oracle exactly and
  SR-write cases can be compared. The game never sets T1. See section 11.
- BCD undefined corners (V from `~low & result`, N from bit 7, Z accumulating)
  are Musashi's, not the manual's; `nbcd` only updates flags and memory when
  the raw result differs from 0x9A.
- Shift register counts are masked to 6 bits, an immediate count of 8 is
  encoded as 0, and a zero count copies X to C for ROXL/ROXR, clears C
  otherwise, clears V and leaves N/Z from the unchanged operand. ASL with a
  count at or above the width sets V when the source is nonzero and C only
  when the count is exactly the width.
- Static bit numbers are not masked by the instruction word; the bit position
  is `n & 31` for a data register and `n & 7` for memory, and only Z changes.
- AND/OR/EOR (and NOT) set N/Z from the result and clear V/C; X is untouched.
- The 68000 discards bit 14 of an SR write (Musashi's `CPU_SR_MASK` is
  0xA71F), so only T1 can appear in an SR read.

## 11. Exceptions and supervisor mode in the native game

The native game is always in supervisor mode: `c->s = 1`, `c->a[7]` is the
supervisor stack pointer, and SR value = `(s << 13) | (imask << 8) | CCR`.
Exceptions are not emulated. Where the 68000 would take one, the generated
code calls `m68k_trap(c, pc, "reason")`, which prints the reason and exits:
TRAP, STOP, RESET, illegal/line A/F, a failing CHK, division by zero and
TRAPV with V set. A write that sets T1 (bit 15) also traps, with reason
`trace mode`; trace exceptions are not translated.

Interrupts are accepted at two places only. `m68k_sync(c, P)` is the
instruction-boundary loop: it flushes `pending`, runs `hw_sync` when the
program counter reaches the next hardware event, accepts every level above
the mask with return address P, and repeats both checks after the handler
returns (G1). `m68k_irq` also sets `c->pc = P` for the frame snapshot. When
the boundary acceptance charges the 308-clock entry it pushes `cycle_end` out
to `cycles + 1` if the entry overtook it, so the handler's first instruction
does not sync; the rig runs it in the same execute call (R2/G3). An SR write
(`move to sr`, `andi/ori/eori sr`, RTE) calls `m68k_irq_in_insn` after the new
SR is in place, which acknowledges at the instruction's start time and uses
the next instruction as the return address (R3/G2). CCR-only writes never
accept. `m68k_reset` clears `pending`, `irq` and `usp`; its CCR is Z because
that is the oracle's starting SR 2704 (a real reset leaves the CCR
undefined).

`m68k_set_sr` (in `src/platform/m68k_rt.c` and in the difftest harness)
copies S, the interrupt mask and the CCR, and then traps with reason
`left supervisor mode` when bit 13 of the new SR is clear. The system
emitters therefore do not check the supervisor bit themselves: a write that
would leave supervisor mode already stops loudly. `oracle/difftest/difftest.c`
turns exactly that trap into a skipped state when the oracle's resulting SR
also has S clear, so SR writes that leave supervisor mode are counted as
`skipped_states` and not compared.

The `system` family is used to exercise this: `./dev difftest FAMILY=system
CYCLES=1` reports `case_pass=213 case_fail=0` and about 2000 skipped states
(about half of the states of the cases that write SR, because a random source
value has S clear about half the time; the exact count depends on the shared
state RNG, which is not reset between families). Until the harness copies
`usp` into and out of the reference core, the three `move usp,An` cases fail
with the reference's leftover value; the `move An,usp` cases pass because
`usp` itself is not compared.

`move_usp` copies between `An` and `c->usp`, a plain 32-bit storage field:
the game is always in supervisor mode, so `c->a[7]` is the only active stack
pointer and nothing swaps it. It changes no flags, and the base cost comes
from the opcode table like every other instruction. The ROM contains one
`move_usp` (used once in the reference runs), `move a6, usp` at 0x00023A in
function 0x000206, and four `trap #n` (never executed in the reference runs);
see `build/gen/used_ops.txt`. The rest of what the game uses from this family
is real: `move_from_sr` (40 static/25 executed), `move_to_sr` (45/29),
`ori_sr` (57/31), `andi_sr` (16/5) and `rte` (28/3).
