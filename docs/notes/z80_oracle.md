# Z80 oracle

A test-only wrapper around the Z80 core that ships inside the reference emulator's source tree. Its
job is the same as `oracle/m68k`'s: execute one instruction from a complete processor state, so a
translated instruction (or a translated Z80 program step) can be compared against a reference.

Nothing here is linked into the game. `build/oracle/libz80oracle.a` is only used by
`build/oracle/z80/z80_selftest` and `build/oracle/z80/z80_opcode_table`, and
`./dev check-game-objects` already forbids `z80_run` in the game binaries.

## Files

| file | what |
|---|---|
| `oracle/z80/z80_oracle.h` | the public API |
| `oracle/z80/z80_oracle.c` | wrapper: memory, access log, port callbacks, reset, one-step |
| `oracle/z80/selftest.c` | 90 cases, `./dev check-z80-oracle` |
| `oracle/z80/opcode_table.c` | generates the opcode/T-state table |
| `oracle/z80.mk` | targets `oracle-z80`, `oracle-z80-table`, `check-z80-oracle` |
| `build/oracle/z80_opcodes.txt` | generated table (gitignored, not committed) |

The core itself is compiled in place from `$GPGX_SRC/core/z80/z80.c`; no source file is copied into
the repository. `$GPGX_SRC` is the store path pinned by `flake.nix`.

## API

```c
void     z80_oracle_init(void);                     /* once, before anything else */
void     z80_oracle_reset(void);                    /* registers, 64 KiB memory, log, IRQ */
uint8_t *z80_oracle_memory(void);                   /* the flat 64 KiB the CPU sees */

void     z80_oracle_get_state(z80_oracle_state *s);
void     z80_oracle_set_state(const z80_oracle_state *s);

int      z80_oracle_step(void);                     /* one instruction, returns T-states */
void     z80_oracle_set_irq(int asserted);
void     z80_oracle_set_nmi(int asserted);

void     z80_oracle_log_clear(void);
size_t   z80_oracle_log_count(void);
const z80_oracle_log_entry *z80_oracle_log_at(size_t index);
unsigned z80_oracle_log_dropped(void);

void     z80_oracle_set_port_in(z80_oracle_port_in_fn fn, void *ctx);
void     z80_oracle_set_port_out(z80_oracle_port_out_fn fn, void *ctx);
uint64_t z80_oracle_total_tstates(void);
```

`z80_oracle_state` carries `a f b c d e h l`, the whole shadow set (`a2 f2 b2 c2 d2 e2 h2 l2`),
`ix iy sp pc`, `wz`, `i`, `r`, `r2`, `iff1`, `iff2`, `im`, `halted` and `after_ei` (the EI shadow
flag). `wz` is the core's MEMPTR register; `r2` is the one bit of the refresh register that the core
keeps outside `r` (see "Refresh register" below).

`reset` is a full cold reset: the wrapper re-runs the core's own init, sets `f = 0x40` (the core's
reset value), zeroes `pc i r r2 im iff1 iff2 halted after_ei wz`, zeroes the 64 KiB memory, clears the
interrupt line and the log, and sets the T-state total to zero. It does not reset the installed port
callbacks.

`step` executes exactly one instruction. A prefixed instruction (`CB`, `ED`, `DD`, `FD`, `DD CB`,
`FD CB`) is one step and includes the prefix in its T-states. If the IRQ line is asserted, `IFF1` is
set and the processor is not in the EI shadow, the step accepts the interrupt instead of executing an
instruction; the return value is the interrupt's cost (13 for IM 1). This is the only event that is
not an instruction. `step` clears the access log first, so after it returns the log holds exactly the
accesses of that instruction.

`set_irq(1)` asserts the line; the core samples it at the start of each step and never acknowledges it
itself (the line stays asserted until `set_irq(0)`), so a caller must deassert it explicitly.

## Access log

Entries are `{ kind, address, value }` with `kind` one of `'R'` (data read), `'W'` (write), `'I'`
(port input), `'O'` (port output), in execution order. Capacity is 4096 entries per step;
`z80_oracle_log_dropped()` counts entries that did not fit.

What is logged is everything the core routes through its memory and port callbacks:

- every read and write of the flat memory (`RM`/`WM`, including the bytes of `LD r,(HL)`,
  `LD (HL),r`, pushes, pops, block moves, `EX (SP),HL`, `RLD`/`RRD`);
- every port read and write (`IN`, `OUT`, the `ED` block-I/O instructions).

Instruction fetches and the operand bytes that `LD r,n`, `JP nn`, `CALL nn`, `JR e`, prefixed
displacements and similar read are **not** in the log. The core fetches them through its pagetable
fast path, which is a direct array read with no callback; the reference file has no hook for it and
patching the third-party source was not an option. For the sound driver this is harmless: fetches read
RAM, while every side-effecting access (the YM window at `0x4000-0x4003`, the bank register at
`0x6000`, the mailbox at `0x1FEA-0x1FFF`, port I/O) is a data access or a port access and is logged.
A differential test should compare this log as "data accesses", not as "all bus cycles".

A translation-side implementation must be able to produce the same sequence. The natural form is: log
the address and value of every memory read/write and port access the translated code performs, then
compare with the oracle's `step` log.

Port addresses: `IN A,(n)` and `OUT (n),A` use `(A << 8) | n`, where `A` is the accumulator value
before the instruction; `IN r,(C)` and `OUT (C),r` use `BC`. With no port-in callback installed a
read returns `0xFF` (an unconnected bus). The port-out callback is optional; the access is logged
either way.

## Using it for a differential test

```c
z80_oracle_init();

/* per case */
z80_oracle_reset();
memcpy(z80_oracle_memory(), image, 0x10000);
z80_oracle_set_state(&before);
z80_oracle_set_irq(irq_line);
tstates = z80_oracle_step();
z80_oracle_get_state(&after);
```

Then compare, field by field: the whole `z80_oracle_state`, the returned T-states, and the access log
(count, then each entry). The state comparison must include `wz` and `after_ei`; they are part of the
architectural state that a translated instruction sequence has to reproduce even though no normal
instruction reads them directly. For a whole program, loop `step` and compare after each step; the
oracle has no "run for N cycles" entry point, on purpose, so that both sides stop at the same
instruction boundary.

The wrapper's memory is the only memory the core sees; writes persist between steps, so a case can
build a stack or a buffer with direct stores before the first step.

`z80_oracle_total_tstates()` is a monotonically increasing sum of the T-states returned by `step`,
useful for placing a step on a timeline. It is not the core's internal counter (that counter is in
master clocks; see below).

## Cycle unit

The reference core keeps its cycle counter in **master-clock cycles**, and every entry of its cycle
tables is written as `n*15`. The wrapper reports plain Z80 **T-states**: it divides the counter delta
by 15. The division is exact by construction, because all instruction costs in the tables are
multiples of 15. The factor 15 is the Genesis ratio between the master clock (53.693175 MHz) and the
Z80 clock (3.579545 MHz). `Z80_ORACLE_MASTER_CLOCKS_PER_TSTATE` is 15 in the header.

The wrapper zeroes the core's counter before each step and sums the deltas in a 64-bit total, so a
long run cannot wrap the core's 32-bit counter.

## Refresh register

The core stores `R` as an 8-bit counter in `r` that wraps at 256 as the normal instruction stream
runs, plus `r2` which holds bit 7 for `LD A,R`. `LD R,A` loads both from `A`; after that, `r`
increments and `r2` stays put, so `LD A,R` returns `(r & 0x7F) | r2`. On real NMOS/CMOS Z80s the
whole 8-bit refresh counter is readable and increments; the frozen bit 7 is this core's model. The
driver image does not read `R`, so this is a note for completeness, not a correctness issue for the
sound translation.

Refresh increments per step: 1 for an unprefixed opcode, 2 for a single `CB`/`ED`/`DD`/`FD` prefix
and for `DD CB`/`FD CB`. Chained prefixes (`DD DD ...`, `DD FD ...`) do not add their own increment,
which differs from hardware but again is invisible to this game. An accepted interrupt does not
increment `R` at all, although a real Z80 increments it during the interrupt-acknowledge M1 cycle.

The self-test asserts `wz` and `r2` as well as the documented registers. The Zilog manual does not
document MEMPTR; the `wz` values in the cases are the core's MEMPTR results (target address for
jumps/calls/`RST`, effective address for `(IX+d)`/`(IY+d)` and `EX (SP),HL`, `PC+1` for a repeating
block instruction, `BC+1` for `IN`/`OUT`). They are listed so that a translated sequence that copies
the oracle reproduces them; a clean-room author can treat them as "the core's MEMPTR", not as a Zilog
requirement.

## Flags bits 3 and 5: a specification

Bits 3 (`XF`, 0x08) and 5 (`YF`, 0x20) are the undocumented flags. This core assumes the **ZiLOG NMOS**
model, as its own header says. A clean-room implementation that wants to match this oracle should
implement them as follows.

- **Results of 8-bit operations.** `INC`, `DEC`, `ADD`, `ADC`, `SUB`, `SBC`, `AND`, `OR`, `XOR`,
  `CPL`, `DAA`, the `CB` rotates/shifts and `NEG` copy bits 3 and 5 from the 8-bit result.
  `CP` copies them from the **operand** (`n` or the register/memory byte), not from the difference.
- **16-bit arithmetic.** `ADD HL,rr` copies them from the high byte of the 16-bit result and keeps
  `S`, `Z`, `P/V`. `ADC HL,rr` and `SBC HL,rr` copy them from the high byte of the 16-bit result as
  well and set `S`, `Z`, `H`, `P/V`, `N`, `C` from the full 16-bit operation.
- **Accumulator rotates.** `RLCA`, `RRCA`, `RLA`, `RRA` copy them from the new `A`; `S`, `Z`, `P/V`
  are preserved, `H` and `N` are cleared, `C` is the bit rotated out.
- **`SCF`.** `X` and `Y` are `(old F | A) & 0x28`: a bit that was already set in either the flags or
  the accumulator stays set. `H` and `N` are cleared, `C` is set, `S/Z/P/V` are unchanged. This is
  the SGS/Sharp/ZiLOG NMOS rule; NEC NMOS uses `old F & A & 0x28` instead, and this core does not
  model that variant.
- **`CCF`.** `X` and `Y` are `(old F | A) & 0x28` by the same rule. `H` becomes the old `C`, `C` is
  inverted, `N` is cleared, `S/Z/P/V` are unchanged.
- **`BIT b,r`.** `H` is set, `N` is cleared, `C` is preserved, `P/V` equals `Z`, and `S` is bit 7 of
  the tested value only when testing bit 7 (otherwise 0). `X` and `Y` come from the tested value.
  For `BIT b,(HL)` they come from the high byte of `WZ`; for `BIT b,(IX+d)`/`BIT b,(IY+d)` from the
  high byte of the effective address. `WZ` is set to the effective address by the `DD CB`/`FD CB`
  step, so for a sequence the previous `WZ` content matters for `BIT b,(HL)`.
- **Block moves and compares.** `LDI`/`LDD`/`LDIR`/`LDDR` clear `H`/`N`, preserve `S/Z/C`, set `P/V`
  while the counter is non-zero after the decrement, and take `X` from bit 3 and `Y` from bit 1 of
  `A + transferred byte`. `CPI`/`CPD`/`CPIR`/`CPDR` take `X`/`Y` from the adjusted subtraction result
  and derive `H` from the borrow of bit 4.
- **Block I/O.** `INI`/`IND`/`OUTI`/`OUTD` and their repeats set `S`, `Z` and `X`/`Y` from the
  decremented `B`, `N` from bit 7 of the transferred byte, `H`/`C` from the carry of
  `C+1+byte` (for `INI`/`IND`) or `L+byte` (for `OUTI`/`OUTD`), and `P/V` from the parity expression
  the core uses.
- **`IN r,(C)`.** `S`, `Z`, `X`, `Y` and `P/V` come from the input byte; `H` and `N` are cleared;
  `C` is preserved. `IN A,(n)` does **not** change the flags (only `IN r,(C)` does).
- **Everything else** that is documented as "flags unaffected" leaves `F` untouched, including
  `LD`, `EX`, `PUSH`/`POP`, `JP`, `CALL`, `RET`, `DJNZ`, `LD I,A`, `LD R,A`, `IM`, `DI`, `EI`,
  `RST`, and the 16-bit loads/stores.

## Opcode table

`./dev oracle-z80-table` runs every opcode of every prefix group through `step` and writes
`build/oracle/z80_opcodes.txt`. Format:

```
group opcode tstates alt class
op    00     4       0   D
ed    B2     25      20  D
```

`tstates` is measured from a base state (`F=00`, `BC=0202`, `IX=3200`, `IY=3400`); `alt` is the
first different value from a second state (`F=FF`, `BC=0100`) or a third (`B=01`, `BC=0101`), and is
0 when no state changes the cost. For conditional instructions the two values are the two branch
outcomes (either order); for `DJNZ` and the block repeats they are the repeat and final-iteration
costs. `class` is `D` documented, `U` undocumented but implemented, `I` illegal/no-op.

Counts from the current run (1792 rows total):

| group | documented | undocumented | invalid |
|---|---:|---:|---:|
| unprefixed | 256 | 0 | 0 |
| CB | 248 | 8 | 0 |
| ED | 58 | 20 | 178 |
| DD | 32 | 224 | 0 |
| FD | 32 | 224 | 0 |
| DDCB | 31 | 225 | 0 |
| FDCB | 31 | 225 | 0 |

The 8 undocumented CB opcodes are the `SLL` group (`CB 30-37`); DDCB `36`/FDCB `36` are the
`SLL (IX+d)`/`SLL (IY+d)` forms. The ED undocumented set is the duplicate `NEG`/`RETN`/`RETI`/`IM`
encodings plus `IN (C)` (`ED 70`) and `OUT (C),0` (`ED 71`); `ED 63`/`ED 6B` are the documented
`LD (nn),HL`/`LD HL,(nn)` forms. The other 178 ED opcodes (0x00-0x3F, 0x80-0x9F, 0xA4-0xA7 and their
neighbours, 0xC0-0xFF, plus `ED 77`/`ED 7F`) execute as two-byte no-ops. The DD/FD undocumented rows
are the prefix applied to an unprefixed opcode (which this core executes as that opcode with the
prefix's cycle cost), the `IXH`/`IXL` forms, the DDCB/FDCB register-copy forms, and prefix chains.

The table's T-states can be trusted as the core's behaviour; they are the numbers the translator
should reproduce. The two places where they differ from the published Z80 tables are in the next
section.

## Disagreements with the documented expectation

The self-test compares against values taken from the Z80 documentation, not from the core. Two cases
disagree; the check prints them as `DISAGREE` lines and still passes, and they are listed here rather
than hidden:

1. **`INI`/`IND` and `INIR`/`INDR` cost 4 T more than documented.** The self-test cases
   `ed_ini_documented_16` and `ed_inir_documented_21` expect 16 and 21 T. The core returns 20 and 25.
   The core's cycle table gives the `ED` instruction 16 T and adds a 4 T "I/O port read" extra to
   `INI`/`IND`; repeats add the usual 5 T. The stated intent in the core's header is cycle-accurate
   `INI`/`IND` for SMS emulation, so this looks deliberate rather than an accident, but a plain Z80
   is documented as 16/21. Judgement: **the core's 20/25 are what this oracle must be compared
   against** (the oracle is the reference for the differential test), while a hardware-faithful
   translation of `INI`/`INIR` should be 16/21. This game's driver has no `IN`/`OUT` instructions at
   all (`docs/notes/z80_driver.md`), so the difference does not affect the sound translation today.
   If the translator ever needs I/O, use the core's numbers for the oracle comparison and document
   the 4 T as a known oracle bias.
2. **`HALT` leaves `PC` on the `HALT` byte.** On a real Z80 the program counter is incremented past
   `HALT` and the CPU executes internal NOPs; the address pushed on interrupt is the byte after
   `HALT`. This core decrements `PC` on entry to the halted state and re-fetches the same `HALT`
   opcode on every step, so the exposed `pc` is the address of `HALT` (the self-test's `halt` case
   expects `0x1000`, not `0x1001`). The interrupt path adds the missing increment before pushing, so
   the pushed return address and every T-state are correct; only the exposed `pc` while halted
   differs. Judgement: this is a representation choice, not an emulation error, but a differential
   test must use the core's convention or normalise `pc` while `halted` is set. The self-test asserts
   the core's convention and says so here.

There are also two behaviours that are not asserted as documentation checks but that a translator
should know:

- The refresh register model described above (7-bit counter plus frozen bit 7; chained prefixes add
  no increment).
- `OUT (C),0` outputs 0, the NMOS behaviour; a CMOS Z80 outputs 0xFF. `ED 70` (`IN (C)`) discards
  the byte but sets the flags from it.

## What is not covered

- **No banked memory.** The 64 KiB is flat. The game's driver writes the bank register at `0x6000`
  and reads samples through the `0x8000-0xFFFF` window; the oracle records those as ordinary
  reads/writes to `0x6000`/`0x8000-0xFFFF` and does not change banks. A differential test of the
  driver must compare the access sequence (address, value) and let the translated side's banking be
  tested separately, or the harness must mirror the bank into the oracle's memory before each step.
- **No YM2612, PSG or YM status byte.** The oracle's memory is RAM; reads from `0x4000-0x4003` return
  whatever byte is stored there (zero after reset), not a busy flag. Memory-mapped YM behaviour is
  the translator's/platform's responsibility and is observed through the access log.
- **No 8 KiB Z80 RAM mirroring.** The real Z80 space mirrors the 8 KiB RAM across `0x0000-0x3FFF`
  and places the YM at `0x4000`; the oracle is a plain 64 KiB. Tests must place code and data at the
  addresses the driver really uses and model mirroring outside the oracle if a case needs it.
- **No interrupt modes 0 and 2 as hardware.** IM 1 is modelled exactly (13 T, push, `0x0038`,
  `IFF1=IFF2=0`, `WZ=0x0038`). IM 2 takes its vector from a callback that always returns `0xFF`, so
  the vector is `(I << 8) | 0xFF`; IM 0 only implements the core's "RST/CALL/JP from a 24-bit
  vector" path, which the wrapper does not expose. The driver never enables interrupts (no `EI`, no
  `IM` in the image), so IM 1 is the only mode the sound work needs.
- **No NMIs at instruction boundaries.** The core takes an NMI inside `z80_set_nmi_line` and charges
  11 T there, so it is not a `step` and its cost is not returned. The driver uses no NMI.
- **No bus timing, contention or wait states.** Costs are the core's instruction-level T-state
  tables, not per-M-cycle bus activity. That is the same granularity the 68000 oracle provides.
- **Instruction fetches and operand fetches are not in the access log** (see above).
- **No mid-instruction stop.** `step` always completes one instruction (or accepts one interrupt).
- **No Z80 variant selection.** The core is fixed to the ZiLOG NMOS model for the undocumented
  flags and for `OUT (C),0`.

## Licence

The core is `$GPGX_SRC/core/z80/z80.c` (with `z80.h`). Its own header, lines 1-31, says:

> Copyright Juergen Buchmueller, all rights reserved.
> - This source code is released as freeware for non-commercial purposes.
> - You are free to use and redistribute this code in modified or unmodified form, provided you
>   list me in the credits.
> - If you modify this source code, you must add a notice to each modified source file that it has
>   been changed.
> - If you wish to use this for commercial purposes, please contact me at pullmoll@t-online.de
> - The author of this copywritten work reserves the right to change the terms of its usage and
>   license at any time, including retroactively
> - This entire notice must remain in the source code.

The file also carries the Genesis Plus GX changes by Eke-Eke and is distributed inside the Genesis
Plus GX tree, whose own `$GPGX_SRC/LICENSE.txt` is a non-commercial licence that requires source
publication when the code is modified. For this project that is acceptable because the core is
ORACLE-only: it is compiled into `build/oracle/libz80oracle.a` and the two test binaries, and never
into `build/ristar`, `build/ristar-headless` or `build/ristar-trace`. `./dev check-game-objects`
enforces that (`z80_run` is a forbidden symbol in the game binaries). No core source file is copied
into this repository; the build compiles it from `$GPGX_SRC` in place.
