# Timing behaviour specification 2: interrupt entry, divide/multiply, CPU stalls

This document specifies the parts of the reference emulator's timing that the current platform
layer does not reproduce: the phase-dependent 68000 interrupt entry cost, the data-dependent
divide and multiply costs, and every place where the reference stops or delays the 68000.  It is
written from measurements of the reference emulator (Genesis Plus GX, test oracle only) and of
the Musashi core the rig uses.  It contains no code.  A reader can implement everything below
without ever seeing the reference's source; the file:line notes are only for checking an
ambiguity.

The audience is the GAME world (`src/platform/`, the translator and the generated C) and the
ORACLE world (`oracle/rig`, `oracle/m68k`).  The two must stay identical to each other, so a
rule that both worlds charge must be implemented in both, and a rule that only one world can
express (an instruction cost that comes from the 68000 core itself) must be implemented in the
oracle core and in the translator together.  Section 5 says which is which.

All vectors were measured with the throwaway probes of section 7.  Nothing below was copied
from a reference table.

## 0. Conventions

- One master clock (`mclk`) is the time unit.  A 68000 cycle is 7 mclk.  A line is 3420 mclk.
  A frame is 262 lines = 896040 mclk (NTSC).
- `t` is the platform's CPU master-clock counter: the counter that `hw_line_mclk()`,
  `vdp_io.c` and the trace time field read.  It is frame-relative: at every frame end the
  reference subtracts 896040 from it, and `src/platform/sched.c` does the same.  The first
  instruction after reset runs at `t = 784462`.
- `S` is an instruction's **start time**: the value of `t` when the instruction begins, before
  its own cost is added.  `C` is the instruction's cost in mclk.
- The reference's per-instruction model, which every rule below uses:

  > While an instruction runs, every bus access, every VDP-port access and every VDP register
  > write sees `t = S`.  A port model may move `t` forward during the instruction (FIFO hold,
  > DMA freeze).  The instruction's own cost `C` is added **after** the instruction body, so the
  > next instruction starts at `S + C` plus any forward move the body made.  A forward move to
  > an absolute time `H` therefore ends the instruction at `max(S, H) + C`, not at `H`.

  This is also the current platform's convention: `INSN` adds the *previous* instruction's
  pending cost at the top of the next instruction, so port handlers run with `S` in
  `g_cpu.cycles` and the cost is charged afterwards.
- A "vector" is a measured quadruple `(situation, start, end, delta)` where `end` is `t` after
  the instruction and `delta = end - start`.  Times are mclk unless a column says CPU cycles.
- `phase(t) = floor(t / 7) mod 10`.

## 1. Interrupt entry cost

### 1.1 The quantity that decides the cost

The reference charges an interrupt entry cost that depends on the **phase of the 68000 cycle
counter within a 10-cycle pattern**:

```
phase = (t / 7) mod 10          (floor division; t frame-relative, in mclk)
cost_mclk = 7 * cost_cycles(phase)
```

The counter is the same `t` as everywhere else: it advances by 7 mclk per 68000 cycle, and it is
rebased by -896040 at every frame end.  It is **not** a separate E-clock counter and it is not
an absolute power-on count: because 896040 is not a multiple of 70 (896040 mod 70 = 40), the
phase at a fixed frame position advances by 40 mclk per frame, i.e. by 5 or 6 CPU cycles
depending on the counter's low bits.  The phase of the first instruction after reset is
floor(784462/7) mod 10 = 112066 mod 10 = 6.

The only use of this phase in the reference is this interrupt cost.  No instruction, no
peripheral access and no other exception synchronises to it: the YM2612 busy window uses a
42-mclk grid, the Z80 resynchronisation a 15-mclk grid, and the VDP slots are absolute line
offsets.  A port needs the phase counter for nothing else.

### 1.2 Cost table

Measured by accepting a pending level-6 and a pending level-4 request at ten consecutive
phases, with nothing else due (section 1.8 has the raw lines):

| phase | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 |
|---|---|---|---|---|---|---|---|---|---|---|
| cost (CPU cycles) | 50 | 59 | 58 | 57 | 56 | 55 | 54 | 53 | 52 | 51 |
| cost (mclk) | 350 | 413 | 406 | 399 | 392 | 385 | 378 | 371 | 364 | 357 |

Equivalently `cost_cycles = 50 + ((10 - phase) mod 10)`.

The cost does not depend on the level: level 4 and level 6 produce the same ten values (measured
for both).  It does not depend on the absolute value of `t`, only on `phase`: a request accepted
at `t = 700`, `703`, `704` and `706` all cost 350 mclk (phase 0), and one at `t = 70000` also
costs 350.  A request accepted at `t = 707` costs 413 (phase 1).

### 1.3 When the acceptance moment is sampled

The phase is taken from the counter value **at the acceptance check**, before the cost of the
instruction that is about to run (or that is running) is added.  There are three acceptance
points in the reference:

1. **At the top of each per-line CPU run.**  This is where the VINT request of the frame and
   the HINT request of a line are normally taken, and where a request left pending by a masked
   interrupt is taken as soon as a run starts with the mask low enough.  The counter here is the
   end time of the last instruction of the previous run, which may be past the line boundary;
   the phase is that value's phase (the same value is the start of the instruction that would
   have run next).
2. **Inside an instruction that writes the SR**, at the moment the new mask is installed.  Here
   `t` is still the **start** of the SR-writing instruction: the cost of that instruction is
   added after the check.  This is the case that matters for this game: the first interrupt is
   taken from `move.w #$2500,sr`.
3. **At the end of the VDP's delayed-raise path** (section 1.7).

Measured for case 2 with `move.w #$2500,sr` (16 CPU cycles = 112 mclk) pending level 6, for the
ten phases of the instruction's *start*:

| start `t` | 700 | 707 | 714 | 721 | 728 | 735 | 742 | 749 | 756 | 763 |
|---|---|---|---|---|---|---|---|---|---|---|
| total delta (mclk) | 462 | 525 | 518 | 511 | 504 | 497 | 490 | 483 | 476 | 469 |
| subtract 112 -> entry | 350 | 413 | 406 | 399 | 392 | 385 | 378 | 371 | 364 | 357 |

If the phase were sampled at the **end** of the SR-writing instruction, `t = 700` would give
phase (700+112)/7 mod 10 = 6 and a total of 490, not the measured 462.  So the sampling point is
the start, unambiguously.

The handler's first instruction therefore starts at

```
S + C(interrupted instruction) + entry(phase(S)) + refresh(if due at the handler's first
instruction; 14 mclk)
```

**Correction (Measured against the reference (`./dev check-timing-vectors`, vectors in `tests/timing_lead/expected_vectors.txt`, 2026-12-10)):** for case 2, `S` here is the counter *after* the refresh charged at
the SR-writing instruction's own start (section 3.4), i.e. `S + R` in the notation of section
3.8.  Vectors, `move.w #$2500,sr` with level 6 pending and the refresh due at the instruction's
start: start 700 gives 560 = 14 (refresh) + 112 + 406 (phase of 714 = 2) + 28 (the handler's
NOP); start 707 gives 553 = 14 + 112 + 399 (phase of 721 = 3) + 28.  With the phase of the
pre-refresh 700 the first would be 504.

The refresh term is the ordinary per-instruction refresh of section 3.4 and is charged before the
handler's first fetch, after the entry.

### 1.4 What the acknowledge does and when

The video chip's acknowledge side effects run at the old `t`, **before** the entry cost is
added, and before the 3-word exception frame is pushed:

- the VINT latch and status bit 7 are cleared at `t`;
- if a line interrupt is still pending and enabled the level falls to 4, otherwise to 0 (the
  line pending flag itself is unchanged);
- the 68000's interrupt mask is set to the accepted level, S is set, the return PC and SR are
  pushed, and the PC is loaded from the autovector (vector 30 for level 6, 28 for level 4).

Consequences a port must reproduce:

- a status read executed by the handler sees bit 7 already clear, because the ack happened
  before the entry cycles;
- a level-4 request created by acknowledging level 6 is not taken immediately: the reference
  checks for interrupts only at the three points above, so the level-4 request waits for the
  next per-line run (or the next SR write).  With the 68000 mask at the accepted level this is
  normally invisible (level 4 <= 6), but a level-6 handler that lowers the mask with an SR write
  can take it inside that write.

### 1.5 Interrupt acceptance against the refresh charge

When a refresh is due at the same instant as an interrupt acceptance, the **interrupt is
accepted first** and the refresh is charged at the handler's first instruction:

| vector | start | entry | refresh | NOP | end | delta |
|---|---|---|---|---|---|---|
| level 6, refresh due at 700, run to 1051 | 700 | 350 | 0 | 28 | 1078 | 378 |
| same, `refresh_cycles = 700` | 700 | 350 | 14 | 28 | 1092 | 392 |

The second line is 392 = 350 + 14 + 28: the entry used phase 0 of 700, and the 14-mclk refresh
landed at the handler's first instruction.  Had the refresh come first, the entry would have
used `t = 714` (phase 2, 406) and the total would be 448.

This ordering matters for a port because `src/platform/m68k_sync` currently processes the
refresh event (`hw_sync`) before it tests `c->irq > c->imask`.  At an interrupt boundary the
interrupt test must come first, and the refresh must be charged at the handler's first
instruction.

### 1.6 Level 4 and level 6

Identical, as measured in section 1.2.  The only difference is the vector number (28 vs 30) and
the mask value installed (4 vs 6).

### 1.7 The delayed-raise path

Two VDP register writes do not raise the level immediately when they enable an interrupt whose
pending flag is already set:

- writing register 1 with bit 5 changing from 0 to 1 while the VINT pending flag is set;
- writing register 0 with bit 4 changing from 0 to 1 while the line pending flag is set.

In both cases the reference charges the current (register-write) instruction's full cost at
once, executes exactly one more instruction, then raises the level and checks for acceptance
with `t` still equal to `S(write) + C(write)` (the extra instruction's cost is added afterwards).
The phase used for the entry is therefore the phase of `S(write) + C(write)`, not of the extra
instruction's start.

This is read from the reference's behaviour, not vectorised here: the idle movie first enables
VINT while its mask is 7, so the delayed raise only moves a level that cannot be accepted, and
the case is not exercised in frames 0..168.  It is listed because a port that raised the level
immediately at the register write would differ by one instruction whenever the case occurs.

### 1.8 Measured vectors

Raw probe output (probe `int` = acceptance at the top of a run, `intsr` = acceptance inside
`move.w #$2500,sr`; both with a NOP at the handler address, so the printed cost is the entry
alone for `int` and the entry + 112 for `intsr`):

```
INTR level=4 start=700 phase=0 cost_cpu=50 cost_mclk=350
INTR level=4 start=707 phase=1 cost_cpu=59 cost_mclk=413
INTR level=4 start=714 phase=2 cost_cpu=58 cost_mclk=406
INTR level=4 start=721 phase=3 cost_cpu=57 cost_mclk=399
INTR level=4 start=728 phase=4 cost_cpu=56 cost_mclk=392
INTR level=4 start=735 phase=5 cost_cpu=55 cost_mclk=385
INTR level=4 start=742 phase=6 cost_cpu=54 cost_mclk=378
INTR level=4 start=749 phase=7 cost_cpu=53 cost_mclk=371
INTR level=4 start=756 phase=8 cost_cpu=52 cost_mclk=364
INTR level=4 start=763 phase=9 cost_cpu=51 cost_mclk=357
INTR level=6 start=700 phase=0 cost_cpu=50 cost_mclk=350
...
INTR level=6 start=763 phase=9 cost_cpu=51 cost_mclk=357
INTRSR level=6 start=700 phase=0 cost_cpu=66 cost_mclk=462
INTRSR level=6 start=707 phase=1 cost_cpu=75 cost_mclk=525
...
INTR level=6 start=703 phase=0 cost_cpu=50 cost_mclk=350
INTR level=6 start=704 phase=0 cost_cpu=50 cost_mclk=350
INTR level=6 start=706 phase=0 cost_cpu=50 cost_mclk=350
INTR level=6 start=707 phase=1 cost_cpu=59 cost_mclk=413
INTR level=6 start=70000 phase=0 cost_cpu=50 cost_mclk=350
```

## 2. Divide and multiply instructions

The rig's core charges a fixed worst case for both divides (140 CPU cycles for DIVU, 158 for
DIVS, plus the effective-address time).  The reference computes a data-dependent cost.  Both
take a 32-bit dividend in a data register and a 16-bit divisor from a source operand, and both
store the 16-bit quotient in the low half and the 16-bit remainder in the high half of the
destination data register (measured: `0x12345678 / 3` overflow leaves D0 unchanged and sets V;
`0xFFFF / 2` gives `0x00017FFF`, i.e. remainder 1, quotient 0x7FFF).

### 2.1 DIVU

Cost = `76 + E` CPU cycles plus the effective-address time, where `E` is produced by a
restoring division of the 32-bit dividend `D` by the 16-bit divisor `d`:

```
R = D
E = 0
repeat 15 times:
    if bit 31 of R is set:
        R = (R << 1) - (d << 16)      ; no cost term
    else:
        R = R << 1
        E = E + 4
        if R >= (d << 16):
            R = R - (d << 16)
            E = E - 2
cost = 76 + E
```

(`R` is a 32-bit register, `d << 16` is the divisor in the high half.)  The cost range is 76 to
136 CPU cycles for a non-overflow divide.  Measured range over the sweep: min 76, max 136.

- **Overflow** (the true quotient does not fit in 16 bits, i.e. `D >> 16 >= d`): the reference
  charges **10 CPU cycles** and sets V; the destination is unchanged.  This is far below the
  76..136 range and below any published 68000 figure; it is the reference's behaviour and a
  port must reproduce it.
- **Divide by zero**: 38 CPU cycles (the zero-divide trap) **plus the effective-address time**,
  V undefined, destination unchanged; the same for DIVS.  (Measured against the reference (`./dev check-timing-vectors`, vectors in `tests/timing_lead/expected_vectors.txt`, 2026-12-10): `divu.w (a0)` by
  zero 42, `-(a0)` 44, `d16(a0)` 46, `d8(a0,Xn)` 48, `abs.L` 50, `#imm` 42; the earlier text gave
  38 from the `Dn` form only.)

### 2.2 DIVS

Cost = `12 + 110 + adjustments + E` CPU cycles plus the effective-address time, with the same
15-iteration structure but on signed magnitudes.  Stated as a formula that reproduces every
measured vector (including the reference's `INT_MIN` wrap, below):

```
base = 12
if D < 0: base = base + 2                       ; negative dividend
if (|D| >> 16) < |d|:                           ; no overflow
    q = |D| / |d|                               ; signed division, truncating
    base = base + 110
    if d >= 0:
        base = base - 2 if D >= 0 else base + 2
    E = 0
    repeat 15 times:
        q = q >> 1                              ; arithmetic
        if bit 0 of q is 0: E = E + 2
    cost = base + E
else:                                           ; overflow
    cost = base + 4
```

For a non-overflow divide this is 120..156 CPU cycles (measured min 120, max 156).  `|D|` and
`|d|` are the signed magnitudes; the comparison is signed.

- **Overflow**: the reference charges 16 CPU cycles for a non-negative dividend and 18 for a
  negative one (the sign adjustment is applied before the overflow branch).  Destination
  unchanged, V set.  Again far below the published worst case; reproduce the reference.
- **Divide by zero**: 38 CPU cycles, same as DIVU.
- **Dividend `0x80000000`**: the reference's magnitude of `INT_MIN` wraps and the overflow test
  sees a negative value, so this dividend takes the *non-overflow* branch even when the true
  quotient overflows.  The measured costs are not 16/18: `/1 = 156`, `/2 = 156`, `/3 = 140`,
  `/0x7FFF = 126`, `/0x8000 = 154`, `/0xFFFF = 154` (all plus the EA time).  **Correction (Measured against the reference (`./dev check-timing-vectors`, vectors in `tests/timing_lead/expected_vectors.txt`, 2026-12-10)):**
  no special case is needed: the formula above reproduces all six when `|D|` is computed with
  32-bit wrap-around (so `|0x80000000|` stays `0x80000000`, a negative signed value), the overflow
  test `(|D| >> 16) < |d|` is a signed comparison with an arithmetic shift, and `q` is that
  wrapped magnitude divided by `|d|`.  Only bits 1..15 of `q` are examined by the 15 steps, so a
  logical or an arithmetic shift of `q` gives the same count.
- **The non-overflow cost does not mean the division fits**: the cost formula's overflow test is
  on the magnitudes, the result's overflow test is on the true quotient.  `0x0000FFFF / 1` costs
  120 (non-overflow timing) but overflows (V set, destination unchanged); likewise
  `0x00010000 / 2` costs 148 and overflows.  Time and result are decided separately.

### 2.3 Effective-address time

The divide cost above is the register-source form `DIVx.W <ea>,Dn` with `<ea>` = `Dn`.  Every
other source form adds the ordinary EA time to it.  Measured with `D = 0x12345678`, `d = 3`
(overflow, so the divide term is the constant 10 for DIVU and 16 for DIVS):

| form | DIVU | DIVS |
|---|---|---|
| `Dn` | 10 | 16 |
| `(An)` | 14 | 20 |
| `-(An)` | 16 | 22 |
| `d16(An)` | 18 | 24 |
| `abs.L` | 22 | 28 |

i.e. +4, +6, +8, +12 for the EA forms, exactly as for other instructions.

### 2.4 Measured DIVU vectors

`D` = 32-bit dividend, `d` = 16-bit divisor, cost in CPU cycles for the `Dn` form.  All 30
measured lines are listed; the model of 2.1 reproduces every one.

| D | d | cost | D | d | cost |
|---|---|---|---|---|---|
| 00000000 | 0001 | 136 | 0000FFFF | FFFF | 136 |
| 00000001 | 0001 | 136 | 00010000 | FFFF | 136 |
| 00000002 | 0001 | 134 | 7FFFFFFF | FFFF | 134 |
| 00000003 | 0001 | 134 | 80000000 | FFFF | 132 |
| 0000000F | 0001 | 130 | FFFFFFFF | FFFF | 10 |
| 000000FF | 0001 | 122 | 12345678 | 1000 | 10 |
| 00000100 | 0001 | 134 | 0000FFFF | 8000 | 136 |
| 0000FFFF | 0001 | 106 | 00010000 | 1234 | 130 |
| 00000000 | 0002 | 136 | 00010000 | 0002 | 134 |
| 00000001 | 0002 | 136 | 00000006 | 0003 | 134 |
| 0000FFFF | 0002 | 108 | 0000000A | 0003 | 134 |
| 00010000 | 0002 | 134 | 00000064 | 0003 | 134 |
| 00000000 | 0003 | 136 | 00001000 | 0007 | 130 |
| 00000000 | FFFF | 136 | 00001234 | 0000 | 38 (trap) |
| 0000FFFF | 0000 | 38 (trap) | 00010000 | 0000 | 38 (trap) |
| 80000000 | 0000 | 38 (trap) | | | |

### 2.5 Measured DIVS vectors

| D | d | cost | D | d | cost |
|---|---|---|---|---|---|
| 00000000 | 0001 | 150 | 0000FFFF | FFFF | 122 |
| 00000001 | 0001 | 150 | 00010000 | FFFF | 16 (overflow) |
| 00000002 | 0001 | 148 | 7FFFFFFF | FFFF | 16 (overflow) |
| 00000003 | 0001 | 148 | 80000000 | FFFF | 154 (INT_MIN) |
| 0000000F | 0001 | 144 | FFFFFFFF | FFFF | 154 |
| 000000FF | 0001 | 136 | FFFFFFF0 | 0002 | 154 |
| 00000100 | 0001 | 148 | 0000FFFF | 8000 | 152 |
| 0000FFFF | 0001 | 120 | 00010000 | 0002 | 148 |
| 00000000 | 0002 | 150 | 80000000 | 0001 | 156 (INT_MIN) |
| 00000001 | 0002 | 150 | 80000001 | 0001 | 18 (overflow) |
| 0000FFFF | 0002 | 122 | 80000000 | 0002 | 156 (INT_MIN) |
| 00010000 | 0002 | 148 | 80000000 | 0003 | 140 (INT_MIN) |
| 00000000 | 0003 | 150 | 80000000 | 7FFF | 126 (INT_MIN) |
| 00000006 | 0003 | 148 | 80000000 | 8000 | 154 (INT_MIN) |
| 0000000A | 0003 | 148 | 00001234 | 0000 | 38 (trap) |
| 00000064 | 0003 | 148 | 0000FFFF | 0000 | 38 (trap) |
| 00001000 | 0007 | 144 | 12345678 | 0000 | 38 (trap) |

### 2.6 Relation to the published algorithm

For the non-overflow path the reference's numbers **are** the published shift/subtract divide
timing: base 76 for DIVU and 122 for DIVS, plus 2 cycles for each of the 15 division steps that
takes the short path (the formulas of 2.1 and 2.2 give the exact count).  They are **not** the published table extremes:
the reference's measured maximum is 136 (DIVU) and 156 (DIVS), while the published worst-case
figures are 140 and 158, and the reference's minimum for DIVS can be 120 rather than 122.  Use
the algorithm above, not the published min/max.  The overflow and zero-divide paths are the
reference's own and are much faster than any published figure (10/16/18 and 38 cycles).

### 2.7 MULU and MULS

Both take a 16-bit source and a 16-bit destination low half and produce a 32-bit result.  Cost
= `38 + 2n` CPU cycles plus the EA time, with different `n`:

- **MULU**: `n = popcount(src & 0xFFFF)`.  The rig's core uses the same formula and agrees with
  the reference for all 20 sampled values and for the sweep's register and `(An)` forms.
- **MULS**: `n = popcount((((src & 0xFFFF) << 1) ^ (src & 0xFFFF)) & 0xFFFF)`, i.e. the number
  of 01/10 transitions of the 16-bit value plus the implicit 0 below bit 0 and the sign bit
  above bit 15.  This is the published algorithm.  The rig's core misses the final 1->0
  transition above the highest set bit when the value is not sign-extended, so it is 2 cycles
  low for every `0 < src < 0x8000` and agrees for `src = 0` and `src >= 0x8000`: measured
  `src = 1: ref 42, rig 40`; `src = 3: ref 42, rig 40`; `src = 0xAAAA: ref 68, rig 68` (typo `0xAAA` corrected; measured against the reference, vector `muls_d1=AAAA`, `./dev check-timing-vectors`, 2026-12-10);
  `src = 0x8000: ref 40, rig 40`; `src = 0xFFFF: ref 40, rig 40`.

Measured MULS sweep (`muls.w D1,D0`, D0 = 0):

```
src=0 ref 38 rig 38      src=1 ref 42 rig 40      src=2 ref 42 rig 40
src=3 ref 42 rig 40      src=4 ref 42 rig 40      src=5 ref 46 rig 44
src=7 ref 42 rig 40      src=0x10 ref 42 rig 40   src=0xFF ref 42 rig 40
src=0x155 ref 58 rig 56  src=0x8000 ref 40 rig 40 src=0xAAAA ref 68 rig 68
src=0xFFFE ref 40 rig 40 src=0xFFFF ref 40 rig 40
```

### 2.8 Other opcodes whose reference cost differs from the rig's

The whole 68000 opcode space was run in isolation on both cores with the same register and
memory state (`probe_ref opcodes` and `probe_rig_insn opcodes`), and the two costs were compared
per opcode.  41 267 opcodes agree, 22 262 are excluded (they trap, are privileged, leave the
test cell or stop), and 2 007 differ.  The differing opcodes collapse into these groups; "ref"
and "rig" are measured CPU cycles for the same instruction, "table" is
`build/oracle/musashi_cycles.bin` (which is also what the translator charges).

| group | ref | rig | table |
|---|---|---|---|
| `ADD.B #imm,Dn`, `ADD.W #imm,Dn` | 8 | 10 | 10 |
| `ADD.L Dn,Dn`, `ADD.L An,Dn` | 8 | 6 | 6 |
| `ADDA.W #imm,An` | 12 | 14 | 14 |
| `ADDA.L Dn/An,An` | 8 | 6 | 6 |
| `ADDQ.W #imm,An` | 8 | 4 | 4 |
| `AND.B/.W #imm,Dn` | 8 | 10 | 10 |
| `AND.L Dn,Dn` | 8 | 6 | 6 |
| `ANDI.L #imm,Dn` | 16 | 14 | 14 |
| `BCHG #imm,Dn` | 10 | 12 | 12 |
| `BCLR #imm,Dn` | 12 | 14 | 14 |
| `BSET #imm,Dn` | 10 | 12 | 12 |
| `BTST Dn,#imm` (invalid EA) | 10 | 8 | 8 |
| `OR.B/.W #imm,Dn` | 8 | 10 | 10 |
| `OR.L Dn,Dn` | 8 | 6 | 6 |
| `SUB.B/.W #imm,Dn` | 8 | 10 | 10 |
| `SUB.L Dn/An,Dn` | 8 | 6 | 6 |
| `SUBA.W #imm,An` | 12 | 14 | 14 |
| `SUBA.L Dn/An,An` | 8 | 6 | 6 |
| `TAS.B (An)`, `(An)+` | 14 | 18 | 18 |
| `TAS.B -(An)` | 16 | 20 | 20 |
| `TAS.B d16(An)`, `abs.W` | 18 | 22 | 22 |
| `TAS.B d8(An,Xn)` | 20 | 24 | 24 |
| `TAS.B abs.L` | 22 | 26 | 26 |
| DIVU/DIVS (section 2.1/2.2) | data | 140/158 | 140/158 |
| MULS (section 2.7) | data | ref-2 sometimes | 38 |
| MULU (section 2.7) | data | same | 38 |

The first groups are all cases where the reference is the correct 68000 timing and the Musashi
table is not: `ADDQ.W #n,An` is 8 on a real 68000, `ADD.L Dn,Dn` is 8, the immediate
ADD/SUB/AND/OR forms are 8 (16 for `.L`), `ANDI.L` is 16, and `TAS` memory forms are 14/16/18/20/22.

`ANDI.L #imm,Dn`: the reference's opcode table marks its 16 with a reference to "Yacht.txt"
(the public cycle-by-cycle 68000 timing document), against the User's Manual's 14.  No hardware
is available here, so which one a real 68000 does is not settled by measurement; the project
follows the reference (16), as decided for this fix.

Complete check (Measured against the reference (`./dev check-timing-vectors`, vectors in `tests/timing_lead/expected_vectors.txt`, 2026-12-10)): the reference's whole per-opcode base table equals the rig core's
(`build/oracle/musashi_cycles.bin`, which `tools/m68k/cycles.py` must equal) on every 68000
opcode, except where the two put a run-time part on different bases with equal totals:
`MULU`/`MULS` (reference EA only, rig 38 + EA, both add `2n`), `CHK` (reference EA, rig 10 + EA,
reference adds 10 when in bounds), `TRAP`/`TRAPV` (reference 0, the exception or the 4 cycles of
a `TRAPV` that does not trap added at run time).  `DIVU`/`DIVS` hold the EA time only on both.
The `BTST Dn,#imm` group is an invalid encoding that the decoder reports as an immediate
destination; the game does not use it.  The DIVU/DIVS/MULU/MULS groups are data-dependent and
covered above.

### 2.9 BSET, BCHG and BCLR on a data register depend on the bit number

Source: measured against the reference (`docs/notes/timing_lead.md`, level1 trace: 598
`bset #n,Dn` and 509 `bclr #n,Dn`, all with bit numbers below 16, each 2 cycles cheaper
than the translator's table); the bit-number dependence is the reference's rule and
matches the M68000 User's Manual, which lists these times as maximum values.

For the forms with a data-register destination (static `#n,Dn` and dynamic `Dm,Dn`), let
`b = bit number mod 32`:

| form | `b` < 16 | `b` >= 16 |
|---|---|---|
| `BCHG #n,Dn`, `BSET #n,Dn` | 10 | 12 |
| `BCLR #n,Dn` | 12 | 14 |
| `BCHG Dm,Dn`, `BSET Dm,Dn` | 6 | 8 |
| `BCLR Dm,Dn` | 8 | 10 |

(CPU cycles.)  The static rows are the section 2.8 groups for `b` < 16.  **Confirmed
(Measured against the reference (`./dev check-timing-vectors`, vectors in `tests/timing_lead/expected_vectors.txt`, 2026-12-10))** for both forms, with `b` = 3, 15, 16, 19, 31, 35, 51 and a register value
`0xFFFFFFF3`: the static form uses the immediate mod 32 (`#35` costs as `#3`, `#51` as `#19`),
the dynamic form the register mod 32 (`0x23` costs as 3, `0xFFFFFFF3` as 19).  `BTST` (10
static, 6 dynamic, for every `b`) and the memory forms (`bset Dm,(An)` 12, `bset #n,(An)` 16) do
not depend on the bit number.

## 3. Everything that stops or delays the CPU

### 3.1 The four ways the CPU counter moves outside the instruction cost

1. **FIFO-full hold** on a VDP data-port write (section 3.2);
2. **68K-bus DMA freeze** on a VDP control-port write (section 3.3);
3. **RAM refresh**, one 14-mclk charge at an instruction start (section 3.4);
4. **Z80 bus access latency**, +7 mclk per access (section 3.5).

Two more cases stop the CPU completely and are not exercised by this game: `STOP`/`HALT`
(`m68k_run` snaps the counter to the end of the current run, i.e. the next line or frame event)
and an access to an illegal area (the 0x80..0x9F blocks, and the 0xC0..0xDF blocks that are not
one of the four VDP mirrors), which does the same.  The rig rejects `STOP` at load time and the movies never reach an illegal area.

### 3.2 FIFO-full hold: section 2.5 of `platform_spec.md` is incomplete

The existing section 2.5 gives the correct hold target ("the smallest multiple of 7 at or after
`O`") but does not say how the instruction ends.  The complete rule:

- A data-port write sees `t = S` (the instruction start), not the instruction end.
- With `O` = the completion time of the oldest entry and `N` = that of the newest:
  - if `S >= N`, the FIFO is empty; no hold, the slot starts from `S`;
  - if `O <= S < N`, the FIFO is partly full; no hold, the slot starts from `N`;
  - if `S < O` and `S < N`, the FIFO is full; the counter is moved to
    `H = 7 * ceil(O / 7)`, the slot still starts from `N`, and the instruction ends at
    `H + C`, not at `H`.
- A write exactly at `O` is not held; a write exactly at `N` is not held.
- The status bits and the completion time are otherwise as in sections 2.2-2.4 and 2.6.

This contradicts `docs/notes/platform_fixes.md` item 12.2 ("the reference sets the counter to
the slot completion time inside the data-port handler and adds the instruction's own cost
afterwards, so a stalled write ends `cost` mclk later than the slot"): the platform's `INSN`
adds the *previous* instruction's pending cost at the top of the next instruction, so
`g_cpu.cycles` inside a port handler is already the instruction start, and `cpu_hold_until`
followed by the pending cost produces exactly the reference's `H + C`.  The vectors below
confirm it; the suspected defect is not present in the current code.

Measured with `move.w D0,(A0)`, A0 = 0xC00000, H40 active display, reg15 = 2, four writes at
`t = 0, 56, 112, 168` (completions 820, 1076, 1460, 1844) and a fifth write at:

| fifth write start | measured end | delta | rule |
|---|---|---|---|
| 170 | 882 | 712 = (826-170) + 56 | full: hold to 826, cost after |
| 224 | 882 | 658 = (826-224) + 56 | full: same hold, same end |
| 830 | 886 | 56 | partly full (`O`=820 <= 830 < `N`=1844): no hold |
| 1844 | 1900 | 56 | `S == N`: empty, no hold |

The 170 and 224 rows both end at 882, which is the signature of "hold to the absolute time
826, then add the instruction cost": a port that advanced the counter to the hold target and
stopped would end at 826; a port that advanced to `max(S+C, 826)` would end at 826 for the 224
row (because `S+C` = 280 is below 826), not at 882; only "move to 826, then add the 56-mclk
cost" gives 882 for both.

### 3.3 68K-bus DMA freeze

The existing section 4.4 of `platform_spec.md` says the CPU counter is advanced to the end time.
Complete rule:

- The budget of a 68K-bus transfer armed by a control-port write is computed from `t = S` of the
  arming instruction, not from its end.
- The freeze moves the counter to the absolute budget end `E` (line start + 3420 for an
  unclamped budget, or `S + floor(units*3420/rate)` for a clamped one).
- The arming instruction ends at `E + C`, not at `E`.
- The number of units in the first budget therefore depends on `S`, not on `S + C`.

Measured with `move.l #$40000080,(A0)` (one 20-cycle instruction that writes both control words,
A0 = 0xC00004), H40 active display, work-RAM source, VRAM destination (9 words/line, 380 mclk
per word), length and start as shown:

| length | start `S` | measured end | transfer |
|---|---|---|---|
| 9 | 0 | 3560 | completes (regs 19/20 = 0, source +9): budget granted 9 units, so it used `S` |
| 10 | 0 | 3560 | 9 units, 1 left (regs unchanged) |
| 9 | 100 | 3560 | 8 units, 1 left (regs unchanged) |
| 0xFFFF | 0 | 3560 | freeze to line end 3420, then +140 |
| 5 | 0 | 2040 | clamped: 5*3420/9 = 1900, then +140 |
| 200 | VBLANK | 6845 | 200*3420/102 = 6705, then +140 |

The 3560 rows are `3420 + 140` (line end + instruction cost); 2040 is `1900 + 140`; 6845 is
`6705 + 140`.  The 9-unit/8-unit pair is the start-time evidence: with `S = 0` the budget gives 9 units and
length 9 completes; if the budget had used the instruction end (140 mclk, i.e. `S+C`),
`floor((3420-140)*9/3420)` = 8 units and length 9 would not complete.

### 3.4 RAM refresh

- Once per instruction at most, at the instruction start: if `t >= refresh_deadline` then
  `refresh_deadline = t + 896` (from the **pre-charge** `t`) and `t += 14`.
- It is charged after the opcode fetch and before the instruction body, so the instruction's bus
  accesses see `t + 14`.  The opcode fetch itself happens at the pre-charge time.
- Measured: a NOP at `t = 0` with `refresh_deadline = 0` ends at 42 (delta 42 = 14 + 28); with
  no refresh due it ends at 28.  After a charge at `t = 0` the new deadline is exactly 896: a
  NOP at start 895 does not charge (delta 28, end 923), a NOP at 896 charges (delta 42, end
  938).  So the next deadline is not `t + 14 + 896`.
- At an interrupt acceptance the refresh is charged after the entry (section 1.5).

`m68k_refresh` in `src/platform/m68k.h` implements this rule (`refresh_deadline = c->cycles
+ 896` before `c->cycles += 14`, at the instruction start after the interrupt test; `sched.c` rebases the deadline by
-896040 at the frame end).

### 3.5 Z80 bus access latency

Each 68000 access to `0xA00000..0xA0FFFF` while the bus is granted adds **7 mclk (one CPU
cycle)** to the counter during the access; the instruction cost is added afterwards.  It is not
7 CPU cycles.  Measured with `move.b $A00010,D0` (16 CPU cycles):

| bus granted | delta |
|---|---|
| no | 112 mclk |
| yes | 119 mclk |

`src/platform/io.c` already adds `MCLK_PER_CPU_CYCLE` per access and matches this.

### 3.6 VDP status reads are evaluated at the end of the read instruction

This is not in `platform_spec.md` section 3, which says "the read time".  The reference computes
status bits 1, 2, 7, 8 and 9 at `t = S + C(read instruction)`, i.e. the time the reading instruction
finishes, while the read side effects (clear the command latch, clear SCOL/SOVR) happen at the
read.  Measured with `move.w $C00004,D0` (16 CPU cycles = 112 mclk), H40, line 10, HBLANK window
228..871:

| start | end | bit 2 |
|---|---|---|
| 115 | 227 | 0 |
| 116 | 228 | 1 |
| 759 | 871 | 1 |
| 760 | 872 | 0 |

So a port must pass the instruction's cost (or its end time) to the status entry point.  A
status read at a fixed start gives a different HBLANK/FIFO/VINT answer if it is evaluated at the
start instead of the end.

### 3.7 The YM2612 busy bit (found while measuring section 4)

The reference's YM2612 status read returns bit 7 = 1 while the chip is busy.  This is not a CPU
stall, but it changes poll loops: a driver that polls bit 7 waits, and a platform that always
returns 0 does not.  It is the first cause of the frame-168 divergence (section 4), so it must
be specified even though it is outside the three rules.

- A **data-port write** to the YM2612 (`0xA04001` or `0xA04003`, byte or word, while the Z80 bus
  is granted) sets the busy end to
  `ceil(write_t / 42) * 42 + 1344` mclk, i.e. 1344..1385 mclk after the write, rounded up to the
  42-mclk (6 CPU cycle) grid.
- A read of `0xA04000` at `t` returns bit 7 = 1 if `t + 7 < busy_end` (the +7 is
  the Z80 bus latency of section 3.5, applied by the read itself), and bit 7 = 0 otherwise.  The
  other status bits are the YM2612's timer flags; they are 0 in a freshly reset chip and the game
  only tests bit 7.
- Measured: write at `t = 1000` (predicted busy end 2352); read at `t = 2300` returns `0x80`
  (busy), read at `t = 2407` returns `0x00` (not busy).
- The current platform returns `0x00` for the first four bytes of the YM2612 area, so a port
  must add this rule to reproduce the reference's poll-loop timing.

### 3.8 Refresh skipped after long instructions (MEASURED against the reference)

Source: measured against the reference with a per-instruction trace of its 68000 clock
and refresh deadline (`docs/notes/timing_lead.md`; `build/oracle/timing_lead/refemu-time
--m68k-time-trace`): 8,129 occurrences in level1 frames 0..413, the first at frame 3,
`movem.l (a6),d0-d7/a0-a6` at `00028A`.  It is the reference's refresh model (section
3.4), not a published 68000 timing.

Section 3.4 charges 14 mclk at the start of the first instruction at or after the
deadline.  In addition, after these instructions the deadline can move on without a
charge:

- `MOVEM.L` in either direction, every addressing mode (not `MOVEM.W`), also with an empty
  register list (`X` = 0, which can never fire);
- `ASL/ASR/LSL/LSR/ROL/ROR/ROXL/ROXR` with the count in a register, `.B/.W/.L`, when the
  count (register value mod 64) is not 0 (not the immediate-count or memory forms);
- `DIVU` except the zero-divide and overflow paths;
- `DIVS` except the zero-divide path: **the overflow path makes the test too** (correction,
  below).

Rule: let `S` be the instruction's start, `R` = 14 if section 3.4 charged a refresh at this
start and 0 otherwise, and `X` the instruction's data-dependent part in mclk:

| instruction | `X` |
|---|---|
| `MOVEM.L` | 56 x (number of registers moved) |
| register-count shift or rotate | 14 x count |
| `DIVU` / `DIVS` | the whole divide time of sections 2.1/2.2 (the 76/122-cycle base plus the steps), without the effective-address time |
| `DIVS` overflow | the overflow cost of section 2.2: 16 cycles (non-negative dividend) or 18 (negative), 112/126 mclk |

If `S + R + X >= deadline` then `deadline += 896`.  Nothing is charged and the
instruction's cost is unchanged.  The test happens once per instruction, **after the
instruction body**: if the body moved the counter (a Z80-area access, a FIFO-full hold or a
DMA freeze of a `MOVEM.L` to the VDP, sections 3.2-3.5), the test uses the moved counter in
place of `S + R`.  (The reference makes the test inside the instruction, after the
data-dependent part and before the table part of the cost is added.)

The reference also moves the deadline by 896 after every `RESET` instruction, without a test
and without a charge.  The game does not use `RESET`.

Measured vector (level1, frame 3, master clocks from power-on): a refresh charged at
3,368,386 sets the deadline to 3,369,282; `movem.l (a6),d0-d7/a0-a6` starts at 3,368,736,
`X` = 15 x 56 = 840, 3,368,736 + 840 = 3,369,576 >= 3,369,282, so the deadline becomes
3,370,178 and the next instruction (`move.w #$2700,sr`, 3,369,660) is not charged.  A
platform without the rule charges 14 at 3,369,660 and is 14 mclk late from there.

**Settled (Measured against the reference (`./dev check-timing-vectors`, vectors in `tests/timing_lead/expected_vectors.txt`, 2026-12-10)):**

- The effective-address time is **not** in `X` and not in the tested counter.
  `divu.w #$1234,d0` with `D = 0x10000` (`X` = 130 cycles = 910 mclk, EA 4 cycles = 28):
  deadline at `S + 910` is skipped (deadline after = `S + 1806`), at `S + 911` and at
  `S + 938` (= `X` + EA) it is not.  The same for `divu.w (a0),d0` (`S + 938` not skipped)
  and `divu.w 2(a0,d2.w),d0` (EA 10 cycles; `S + 980` not skipped).
- `DIVS` overflow tests: `divs.w d1,d0` with `0x12345678 / 3` (16 cycles): deadline at
  `S + 112` skipped, `S + 113` not; `0x80000001 / 1` (18 cycles): `S + 126` skipped.  `DIVU`
  overflow (10 cycles) does not test: deadline at `S + 70` stays.  A zero divide (either)
  does not test.  `divs.w` `0x80000000 / 0xFFFF` (154): `S + 1078` skipped.
- `R` counts: with the refresh due at `S`, `movem.l (a0),d0-d7/a0-a6` (15 registers,
  `X` = 840) is not skipped (14 + 840 < 896; deadline after = `S + 896`) and the 16-register
  form (`X` = 896) is (deadline after = `S + 1792`).
- Shift counts are mod 64 with no further reduction: `lsl.w` by 69 tests `X` = 70, `roxr.l`
  by 40 tests `X` = 560, `asr.l` by 63 tests `X` = 882; `lsl.w #5` and `lsl.w (a0)` do not
  test.

## 4. Effect at frame 168 of the idle movie

### 4.1 Measured times

The reference's first level-6 interrupt of the idle movie is at frame 168 (the same frame as the
rig).  Both runs start frame 168 at the same PC, `0x0C97DE`:

| quantity | reference | rig |
|---|---|---|
| first instruction of frame 168 (`0x0C97DE`) | t = 10 | t = 24 |
| `move.w #$2500,sr` at `0x0004C6` (mask 7 -> 5) | t = 891744 | t = 864381 |
| first handler instruction (`0x004284`) | **t = 892262** | **t = 864815** |
| difference | | **27 447 mclk** |

The reference's entry at that acceptance: `t(0x4C6) = 891744`, phase = (891744/7) mod 10 = 2,
entry = 406 mclk; 891744 + 112 (move.w) + 406 = 892262, with no refresh in the window.
The rig: 864381 + 112 + 308 + 14 (refresh) = 864815.

### 4.2 Where the 27 447 comes from

It is **not** the interrupt rule.  The two instruction streams are identical for the first
8 706 instructions of frame 168 (every PC matches), and differ by at most 14 mclk until then
(the refresh charge lands one instruction earlier or later).  The first divergence is at
frame-168 index 8706:

| index | PC | reference t | rig t |
|---|---|---|---|
| 8705 | `0C9996` (`bne.s 0C9992`) | 723152 | 723152 |
| 8706 | `0C9992` (`btst #7,(0xA04000)`) | 723222 (bit 7 = 1, loops) | 723208 (bit 7 = 0, falls through) |

`0x0C998C..0x0C99A6` is a routine that polls bit 7 of `0xA04000` before each write of a byte
to the YM2612 data port, waiting until the chip is not busy.  The reference returns the busy bit (section 3.7) and
executes the poll loop (115 visits in the stretch up to `0x4C6`); the rig and the game, whose
platform returns `0x00`, execute it 16 times.  The accumulated wait and the different data
written afterwards shift the whole rest of the frame: by `0x4C6` the reference is 27 363 mclk
later, and the two frame-168 instruction streams have different lengths (reference 10 169
instructions, rig 9 841).

Accounting of the measured 27 447:

| contribution | mclk |
|---|---|
| YM2612 busy-bit poll divergence from index 8706 to `0x4C6` (first cause: bit 7 of 0xA04000) | +27 363 |
| interrupt entry: reference 406 vs rig 308 | +98 |
| refresh in the rig's entry window but not the reference's | -14 |
| **total** | **+27 447** |

With the YM2612 bit modelled the two streams would reach `0x4C6` together and the handler entry
would differ by the interrupt rules alone: the rig would be 84 mclk (98 - 14) earlier than the
reference.  Conversely, an isolated measurement of the interrupt rule (probe `int`/`intsr`,
section 1.8) gives exactly 406 vs 308 at this phase.

The reference harness has no per-instruction trace; the reference-side times above come from
`probe_frame`, which links the reference objects and installs the core's execute hook (the hook
gives the PC and `m68k.cycles` before every instruction), and the rig times come from
`build/oracle/rig --trace-cycles`, whose record 2269883 carries 864815 (as in
`docs/notes/trace_format.md`).  Both are the same quantity: `t` at the start of the handler's
first instruction, frame-relative.

### 4.3 What this means for the three suspected causes

- Interrupt entry cost: real, 406 vs 308 at this acceptance, but only 84 mclk of the measured
  27 447.  It cannot move the frame-168 comparison on its own.
- Divide/multiply: no DIVU/DIVS/MULU/MULS executes before the divergence at index 8706 (the
  stream is identical), so these rules do not contribute to the frame-168 first difference.
- FIFO stall exit: the current platform's rule already matches the reference (section 3.2) and
  the streams are identical up to the YM poll, so the FIFO cannot explain the divergence.  It
  does not contribute.
- The first cause of the frame-168 drift is the YM2612 busy bit (section 3.7), which is none of
  the three suspected causes.  It must be fixed first, or none of the three can be observed at
  frame 168.

## 5. How to verify an implementation

### 5.1 The existing comparisons and what should move

The comparison command is `./dev compare-rig` (it reports both movies; there is no `MOVIE=`
argument).  It prints, per movie and column, the number of equal frames and the first differing
frame.  The last recorded report is the "After" block of `docs/notes/platform_fixes.md`:

```
level1: fb equal=2085 first_diff=413  ram equal=209 first_diff=168
        vram equal=1580 first_diff=181  cram equal=3600 first_diff=-
        vsram equal=3599 first_diff=796  regs equal=3597 first_diff=168
idle:   fb equal=2593 first_diff=413  ram equal=488 first_diff=168
        vram equal=2496 first_diff=181  cram equal=2958 first_diff=2578
        vsram equal=2585 first_diff=2577  regs equal=2999 first_diff=168
```

The rules above predict:

1. **YM2612 busy bit (section 3.7) — implement first.**  The frame-168 stream then follows the
   reference past index 8706.  `ram` and `regs` first_diff must move from 168 to at least 169
   (the difference at frame 168 was the snapshot landing on either side of the `$43EA` DMA
   block; with the polling aligned, the frame-168 boundary should land at the same instruction
   in both runs, so the 3-byte stack difference at `$FFFDB7..B9` should disappear and the
   `equal` counts should rise by at least one).  `vram` first_diff should move from 181 to a
   later frame.  `fb` (413) and `cram`/`vsram` (2578/2577 in idle) are not expected to move
   until the later differences are fixed.
2. **Interrupt entry cost (section 1) — implement second.**  With the streams aligned, the
   level-6 handler start moves from 864815+... to the reference's 892262, i.e. the residual
   84-mclk offset at the first interrupt and 42..105 mclk at each later interrupt go away.
   The expected visible effect is that `idle`/`level1` keep their frame-168 equality and the
   next unmodelled behaviour (not the interrupt) becomes the first difference; the entry rule
   alone, before the YM fix, may move nothing because the streams have already diverged.
3. **VDP status end-time rule (section 3.6)** — the game reads the status in its HBlank/VBlank
   waits; a boundary read can differ by 112 mclk.  This is a likely candidate for the next
   first-difference after 1 and 2.
4. **Divide/multiply exactness (section 2)** — cannot be verified by `compare-rig` until the
   instructions execute in the compared frames; the unit test is a per-instruction vector
   comparison (section 5.2).  It changes no frame-boundary state directly, only loop timing.

`./dev trace-compare MOVIE=idle FRAMES=170 TRACE_CYCLES=1` is the sharper check once the game
implements `--trace-cycles`: after rule 1 alone the game and rig traces stay identical (both
have the same YM model, or lack of it); after rule 1+2 the game and rig stay identical and the
*reference* probe's 892262 is the outside target.  The reference is not part of
`trace-compare`; use `probe_frame` for that side.

### 5.2 Unit checks that do not need the movies

- Interrupt cost: a test that sets a pending level-6 request at ten consecutive counter values
  (section 1.8) and checks the ten entry costs and the handler start time.  The same test must
  be run with an SR write as the accepting instruction (the 462..469 table) and with a refresh
  due at the acceptance (the 378/392 pair).
- DIVU/DIVS: the vectors of sections 2.4/2.5, including the overflow, zero-divide and
  `0x80000000` cases.
- FIFO hold: the four rows of section 3.2.
- DMA freeze: the six rows of section 3.3.
- Refresh: the 42/28 pair and the 895/896 pair of section 3.4.
- Status read: the four rows of section 3.6.
- YM2612: the write-at-1000 / read-at-2300 / read-at-2407 vector of section 3.7.

### 5.3 Which layer changes, and which order

| rule | where | why |
|---|---|---|
| YM2612 busy bit | `src/platform/io.c` (status value) and the same in the rig (shared) | a bus/status value, not a core cost |
| interrupt entry cost and phase | `src/platform/m68k_rt.c` (`m68k_irq`, `m68k_irq_in_insn`, `m68k_sync`) and `oracle/rig/main.c` (`rig_int_ack`) | both charge from the platform counter `S`; no core change |
| acceptance before refresh | `src/platform/m68k_rt.c` `m68k_sync` | ordering of the platform's own scheduler |
| status read end time | `src/platform/vdp_io.c` and the port-call convention (the instruction cost must reach the status entry point) | platform |
| FIFO hold end time | already correct in `src/platform/vdp_io.c`/`m68k.h`; only the wording of spec 2.5 is missing | platform |
| DMA freeze end time and budget start | `src/platform/vdp_io.c`/`sched.c`; already uses the instruction start because `INSN` charges last | platform |
| refresh | already correct in `src/platform/sched.c` | platform |
| DIVU/DIVS/MULU/MULS exact costs | **oracle core** (`$MUSASHI_SRC/m68k_in.c` DIVU/DIVS/MULS handlers, permissively licensed) **and** the translator (`tools/m68k/cycles.py` + `tools/translate.py` + generated C) | the cost comes from the instruction implementation itself; the platform layer only reads the result |

Order: 1. YM2612 busy, 2. interrupt entry cost, 3. acceptance-before-refresh ordering, 4. status
read end time, 5. divide/multiply exactness (core + translator together), 6. the delayed-raise
path (only if the game ever enables an interrupt with its flag already pending).  Do not start
with 5: it cannot be seen until 1 and 2 are in, and it is the only rule that changes the oracle
core, so it is also the one that can make the rig and the game diverge if only one side is done.

## 6. What was not determined

- The delayed-raise path (section 1.7) was read from the reference's behaviour, not vectorised;
  it is not exercised in frames 0..168 of either movie.
- The exact YM2612 status bits other than bit 7 (timer overflow) were not measured; only bit 7
  is used by the sound driver in the compared range.
- The reference-side times come from the execute hook, not from a per-instruction trace of the
  reference (it has none).  The hook gives the PC and `m68k.cycles` before each instruction, so
  it is equivalent for the handler-start question; it cannot show bus cycles inside an
  instruction.
- Whether modelling only the YM2612 busy bit makes frame 168 byte-identical was not verified:
  the rules of this document may only be implemented outside `src/`, so the test was not run.
  The measured stream identity up to index 8706 and the first divergence at the poll make it the
  necessary first step, not a proven sufficient one.
- The dynamic use of DIVU/DIVS/MULU/MULS in the compared frames was not established.  The static
  `build/gen/used_ops.txt` lists them as present in the code; if any executes, the game (fixed
  140/158/38 table) and the rig (Musashi's data-dependent value) are not identical for that
  instruction, independently of the reference.
- The exact number of units a VDP DMA transfers when the budget is clamped by a mid-line arming
  was measured only at the six points of section 3.3; the general rule is the existing
  `platform_spec.md` section 4.3 formula with `t = S`.

## 7. Probes

All probes are throwaway files under `build/diag/timing2/` (not project files); they were built
and run through `./dev -- ...` one at a time.  The reference probes link the objects of
`build/oracle/refemu-obj` (all but `main.o`) with `build_ref.sh`; the rig probe links the
Musashi objects with `build_rig.sh`.

- `probe_ref` — a synthetic 1 MiB ROM (vector table in ROM, test code in work RAM), the
  reference's `system_init`/`system_reset`, then single-instruction stepping: `one`, `pair`,
  `pairs`, `opcodes`, `divu`, `divs`, `int`, `intat`, `intsr`, `runto`, `ref2`, `fifo`, `fifow`,
  `dma`, `status`, `z80`, `ym`.  It prints the counter before/after, the resulting PC/SR and,
  where useful, the VDP registers and ring.
- `probe_rig_insn` — the same modes for `divu`, `divs`, `pair`, `pairs`, `opcodes`, on Musashi
  with a flat 16 MiB memory and `m68k_execute(1)` returning the instruction's cycles.
- `probe_frame` — the reference with the movie loaded and the core's execute hook installed,
  recording `(frame, pc, cycles, sr)` for frames 166..169 (`--from/--to`), used for section 4.
- The rig side of section 4 is `build/oracle/rig --trace-cycles` with
  `--trace-from 2269860 --trace-count 40` (see `docs/notes/trace_format.md`).
- The 65536-opcode sweep is `probe_ref opcodes FILE` + `probe_rig_insn opcodes FILE`, 12-byte
  records `(opcode, flags, cost)`; the comparison is a Python script over the two files, the
  grouped result is `build/diag/timing2/opcode_groups.txt`.

Re-measuring the interrupt table needs only `probe_ref int 4 6` (top-of-run acceptance) and
`probe_ref intsr 6` (SR-write acceptance); the frame-168 numbers need `probe_frame` and the rig
trace command above.
