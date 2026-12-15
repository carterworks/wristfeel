# Platform behaviour specification

This document specifies the behaviour that a clean-room reimplementation of the platform
parts listed in `docs/notes/licence_audit.md` must have.  It is written from measurements of
the current implementation (which matches the reference emulator on frames 0..167 of both
test movies) and from `docs/hw/gpgx_behaviour.md`, which is a description of the reference's
behaviour.  It contains no code and no reference function or variable names.

The reimplementation must keep `tests/platform/test_vdp_io.c` and
`tests/platform/test_sched.c` passing and must keep the end-to-end comparison at least as good
as it is today (frames 0..167 equal in `fb`, `ram`, `vram`, `cram`, `vsram` and the VDP
register file for both movies).  The test vectors below are stated in the same vocabulary the
tests use: master clocks, line numbers, offsets in a line, FIFO entries, register bytes and
status bits.

## 0. Conventions

- One master clock (`mclk`) is the time unit.  A 68000 cycle is 7 mclk.  A line is 3420 mclk.
  A frame is 262 lines = 896040 mclk (NTSC).
- A frame is described in the order the hardware produces it: line 224 first (the VINT line),
  then 225..260 (vertical blanking), then 261 (the last blanking line), then the active lines
  0..223.  The frame starts at the beginning of line 224.
- The frame-relative start of line `L` is
  `F(L) = ((L + 38) mod 262) * 3420` mclk.  So `F(224) = 0`, `F(261) = 37 * 3420 = 126540`,
  `F(0) = 38 * 3420 = 129960`, `F(223) = 261 * 3420 = 892620`.
- "The current line" is the line whose start is the largest `F(L)` not after the time in
  question.  "The line offset" is `time - F(L)` and is in `0..3419`.
- All times are values of the CPU master-clock counter at the moment the port operation is
  performed.  The translator charges the instruction's own cost separately; a port model
  never adds the cost of the instruction that performs the access.  A port operation may move
  the counter forward (FIFO hold, DMA freeze); it never moves it backwards.
- "Display enabled" means register 1 bit 6 = 1.  "VBLANK" means status bit 3 = 1.
  "Active display" means display enabled and not VBLANK.
- The VDP register file is 24 bytes, registers 0..23.  Register 15 is the auto-increment.
  CPU-visible register numbers above 23 are ignored; registers 11..23 are ignored while
  register 1 bit 2 (Mode 5) is 0.
- A VDP data-port write's destination is selected by the low four bits of the code register:
  0x01 VRAM, 0x03 CRAM, 0x05 VSRAM; other values write nowhere but still consume FIFO time,
  except that the FIFO byte width is two slots whenever bits 2 and 1 of the code are both 0
  (this covers 0x00, 0x01, 0x08, 0x09) and one slot otherwise (including 0x03 CRAM and 0x05
  VSRAM).
- The FIFO's completion times are held in master clocks counted from the start of the frame.
  They are cleared at the frame boundary (the first VDP access of a new frame sees an empty
  FIFO).  They are not changed by a status read.
- The measured numbers in this document were produced by the throwaway probes described in
  section 8.  Section 8 also gives the black-box procedure for each table, so the values can
  be re-measured without the current source.

## 1. Frame and line model (context for sections 2..5)

The platform layer runs hardware events when the CPU counter reaches them.  The order within
one line matters for the implementations covered here.  `docs/hw/gpgx_behaviour.md` sections 1
and 2 describe the same line order, VINT delay, status-latch timeline and interrupt rules; the
numbers below are the ones this port must use and the places where the port is narrower than
that description (Mode 4, interlace) are listed in section 9.

### 1.1 Line 224 (frame start)

At `F(224)`:

1. The VBLANK status bit is set.
2. The active display height for this frame is taken from register 1 bit 3: 224 lines when 0,
   240 lines when 1 (and 192 lines in Mode 4).  Call it `H`.
3. A DMA update is performed with CPU time 0, line start 0 and height `H`.
4. The H-interrupt counter is ticked once (section 5).
5. The pad snapshot for the frame is taken.
6. At line offset 770 (H32) or 788 (H40) the VINT point is reached: the VINT latch and status
   bit 7 are set, and a level-6 request is made if register 1 bit 5 is set.  This is a separate
   event later in the same line; it is not part of the frame start.
7. The CPU runs for the rest of the line.

### 1.2 Lines 225..260

At each `F(L)`: the CPU runs for one line.  The VBLANK bit stays set.  There is no H-interrupt
tick and no DMA update and no rendering on these lines.

### 1.3 Line 261

At `F(261)`:

1. The H-interrupt counter is reloaded from register 10.
2. The VBLANK status bit is cleared.
3. A DMA update is performed with the line start as both the line start and the budget start
   (one line of budget at the current, non-blanking, rate).
4. The CPU runs for the line.

### 1.4 Lines 0..223 (active display)

At each `F(L)`:

1. A DMA update is performed (one line of budget).
2. The line is rendered from the register and VRAM state left by the previous line's CPU time.
   A later colour-memory write or register 7 write in the first 860 mclk of the line may
   recolour the row already drawn, without redrawing its planes, sprites or scrolling; see
   section 11.
3. The H-interrupt counter is ticked once.
4. The CPU runs for the line.

The scheduler renders and ticks lines 0..223 regardless of `H`; `H` only changes the DMA
budget granted at the frame start.

### 1.5 Reset state

At power-on/reset:

- All VDP registers are 0.  `H = 192` (Mode 4 is selected by register 1 bit 2 = 0).
- The status latch is 0.  The FIFO completion times are 0.  The command latch is clear.
- The H-interrupt counter is 0.  The VINT and HINT pending flags are 0.
- The H/V latch is armed with H = 0 (section 7.4).
- The CPU's first instruction is at master clock 784462: 229 lines plus 1004 mclk, rounded
  down to a multiple of 7, plus the 40-cycle reset exception.  The first real frame starts with
  the CPU already at line 191, so frame 0 is not a steady-state frame; the tests that check
  per-frame patterns start at frame 1.

## 2. Data-port write timing and the FIFO

`docs/hw/gpgx_behaviour.md` section 5.3 describes the same data-port write path.  The slot
table, the four-entry ring, the full-FIFO hold and the status bits are the facts this port must
reproduce; this section gives them as rules and vectors.

### 2.1 State

The VDP data port accepts one 16-bit word per write.  Four FIFO entries exist, in a ring.  Each
entry has a completion time, the master clock at which the VDP finishes consuming it.  The
write position selects the entry that the next write occupies.

A write at time `t` uses two times from the ring:

- `O`, the completion time of the oldest entry, i.e. of the entry at the write position.
  Until the ring has wrapped since it was last cleared, the entry at the write position still
  holds its cleared value 0.
- `N`, the completion time of the newest entry, i.e. the entry immediately before the write
  position.  If nothing has been written since the ring was cleared, `N` is 0.

An entry is consumed at its completion time.  With `t >= N` every entry has been consumed and
the FIFO is **empty**.  With `t < N` and `t < O` four entries are pending and the FIFO is
**full**.  The remaining case is **partly full**.

The destination memory is updated immediately by the write; the completion time is only the
VDP's internal access bookkeeping (it controls the CPU hold and the status bits).  A status
read never advances or consumes entries.

### 2.2 Access slots

Within a line the VDP has a fixed set of byte-access slots.  The offsets are measured facts:

| mode | number of slots | offsets in the line (mclk) |
|---|---|---|
| H32 | 16 | 230, 510, 810, 970, 1130, 1450, 1610, 1770, 2090, 2250, 2410, 2730, 2890, 3050, 3350, 3370 |
| H40 | 18 | 352, 820, 948, 1076, 1332, 1460, 1588, 1844, 1972, 2100, 2356, 2484, 2612, 2868, 2996, 3124, 3364, 3380 |

A CRAM or VSRAM write consumes one slot.  A VRAM write consumes two consecutive slots (the VDP
fetches and writes the two bytes).  This is why a VRAM word written at line offset 0 in H40
completes at 820 (the second slot), while a CRAM word written at the same offset completes at
352 (the first slot).

### 2.3 Scheduling a write

A write that happens while the FIFO is schedulable (section 2.6) is assigned its completion
time as follows.

1. **Starting point.**  If the write is at or after `N`, the starting point is `t` (the FIFO is
   empty or the pending entries are older than now).  Otherwise the FIFO still holds entries
   and the starting point is `N`; the new entry cannot be consumed before the newest pending
   one.
2. **Full-FIFO hold.**  If the write is before `N` and also before `O`, the CPU is held until
   the smallest multiple of 7 at or after `O`.  The starting point remains `N` (the hold does
   not change the VDP's own schedule).
3. **Slot.**  Let `p` be the line offset of the starting point and let `L` be its line.  The
   chosen slot is the first slot in `L` whose offset is **strictly greater** than `p`.  If no
   slot satisfies this, the chosen slot is the first slot of the next line.
4. **Byte width.**  For a VRAM destination, the completion is the slot after the chosen one
   (moving to the first slot of the next line if the chosen slot is the last one).  For CRAM
   and VSRAM the completion is the chosen slot itself.
5. **Record.**  The completion time is `F(L') + slot`, where `L'` is the line after any wrap
   from step 3 or 4.  This time is stored in the entry at the write position, and the write
   position advances by one entry.

The strict comparison in step 3 is observable: a write exactly at a slot time does not use that
slot, it uses the next one.  A write one mclk before a slot uses that slot.

### 2.4 Status bits

At any time `t`, with the ring state of section 2.1:

- bit 9 (FIFO empty) is 1 iff `t >= N`;
- bit 8 (FIFO full) is 1 iff `t < N` and `t < O`;
- both are 0 otherwise.

### 2.5 CPU hold

When a write finds the FIFO full (step 2 of 2.3), the CPU counter is advanced to the smallest
multiple of 7 that is at or after `O`.  Examples (measured): `O = 820` gives 826; `O = 1076`
gives 1078; `O = 1844` gives 1848; `O = 2484` gives 2485; `O = 510` gives 511; `O = 970` gives
973; `O = 1450` gives 1456; `O = 2410` gives 2415.  The CPU resumes at that time; the VDP entry
is still completed at its slot time, which may be later.

### 2.6 When the FIFO is not used

No completion is scheduled, and no CPU hold is possible, when the display is disabled
(register 1 bit 6 = 0) or the VBLANK bit is set.  In those states the data is still written to
the destination immediately, the four-word data ring is updated and the address advances, but
no completion time is recorded; the reported FIFO state is not changed by the write.  The
write position advances on every data-port write, schedulable or not, so the next active write
uses the next ring entry.  This holds on blanking lines and
with the display disabled.  The frame boundary clears all completion times, so an entry that
would have completed in the next frame does not leak into it.

### 2.7 Test vectors

All vectors start with a cleared VDP (status 0, FIFO clear), register 1 = 0x54 (Mode 5,
display enabled, DMA enabled), register 12 = 1 for H40 or 0 for H32, register 15 = 2, and a
VRAM command pointing at 0 unless stated.  "Completion" is the time at which status bit 9
becomes 1 after the write.

| # | situation | expectation |
|---|---|---|
| 1 | H40, active display, empty FIFO, one VRAM word at line offset 0 | completion 820; CPU time unchanged |
| 2 | H40, same, VRAM word at offset 351 | completion 820 |
| 3 | H40, same, VRAM word at offset 352 (a slot) | completion 948 (strictly later slot) |
| 4 | H40, same, CRAM word at offset 0 | completion 352 |
| 5 | H40, same, CRAM word at offset 352 | completion 820 |
| 6 | H40, same, VRAM word at offset 3364 | completion 3772 (line + 1, first slot 352, plus one slot) |
| 7 | H40, same, VRAM word at offset 3380 (last slot) | completion 4240 (line + 1, slot 820) |
| 8 | H32, active display, empty FIFO, one VRAM word at offset 0 | completion 510 |
| 9 | H32, same, CRAM word at offset 0 | completion 230 |
| 10 | H32, same, VRAM word at offset 3370 (last slot) | completion 3930 (line + 1, slot 510) |
| 11 | H40, four VRAM words at offset 0 in a row | completions 820, 1076, 1460, 1844; bit 8 set at 0, clears at 820; bit 9 sets at 1844 |
| 12 | H40, a fifth VRAM word at offset 0 after vector 11 | CPU held from 0 to 826; completion 2100; bit 8 stays set until 1076; bit 9 sets at 2100 |
| 13 | H32, four VRAM words at offset 0 in a row | completions 510, 970, 1450, 1770; bit 8 set at 0, clears at 510; bit 9 sets at 1770 |
| 14 | H32, a fifth VRAM word at offset 0 after vector 13 | CPU held from 0 to 511; completion 2250; bit 8 until 970; bit 9 at 2250 |
| 15 | H40, four VRAM words at offset 3400 | completions 4240, 4496, 4880, 5264 |
| 16 | H40, a fifth VRAM word at offset 3400 after vector 15 | CPU held from 3400 to 4242; completion 5520; bit 8 until 4496; bit 9 at 5520 |
| 17 | H40, CRAM words at offset 3400, three writes | completions 3772, 4240, 4368 |
| 18 | H32, VRAM words at offset 3399, three writes | completions 3930, 4390, 4870 |
| 19 | H40, first word at offset 0, second at 500 | second completion 1076 |
| 20 | H40, first word at offset 0, second at 1000 | second completion 1332 |
| 21 | H40, first word at offset 0, second at 1600 | second completion 1972 |
| 22 | H40, first word at offset 0, second at 2100 | second completion 2484 |
| 23 | H40, VBLANK line 230, six VRAM words at offset 500 | CPU stays at the write time; status stays `0x20C` (empty + VBLANK + HBLANK); no completion recorded |
| 24 | H40, display disabled (register 1 = 0x14), six words at offset 500 | same as vector 23: no hold, empty reported |
| 25 | H32, VBLANK line 230, six words at offset 500 | same as vector 23 with the H32 HBLANK window |

The completion times in vectors 11..18 were measured by polling status bit 9 after the burst;
the slot table in section 2.2 was measured by scanning every line offset with one write of each
destination (see section 8).

## 3. VDP status register

`docs/hw/gpgx_behaviour.md` section 3 lists the bit meanings and the cycle-accurate HBLANK/VINT
behaviour.  This section gives the values this port must return and the side effects the tests
pin.

A read of the control port at offset 0x04 returns a 16-bit value.  The upper six bits (10..15)
are 0 in this port; the tests compare the low ten bits.

### 3.1 Bits

| bit | name | value at a read |
|---|---|---|
| 0 | PAL/NTSC | always 0 (NTSC) |
| 1 | DMA busy | the busy latch after the end-of-transfer check below |
| 2 | H blanking | 1 when the line offset is in the mode's window (table below) |
| 3 | V blanking | the VBLANK latch, forced to 1 when the display is disabled |
| 4 | odd field | always 0 (no interlace) |
| 5 | sprite collision | the collision latch (returned and cleared by the read) |
| 6 | sprite overflow | the overflow latch (returned and cleared by the read) |
| 7 | V interrupt | the VINT latch (returned, not cleared by the read) |
| 8 | FIFO full | computed from the FIFO at the read time |
| 9 | FIFO empty | computed from the FIFO at the read time |

H-blanking windows (inclusive start, exclusive end):

| mode | start | end |
|---|---|---|
| H32 | 280 | 860 |
| H40 | 228 | 872 |

So H32 bits are set at offsets 280..859, H40 at 228..871; the first offset after the window is
the first clear one.

### 3.2 Where the latched bits come from

- Bit 3 is set at the start of line 224 and cleared at the start of line 261.  It is therefore
  1 on lines 224..260 and 0 on lines 261..223.  It is a latch, not a function of the line
  number: a read on a blanking line sees it set even though the H counter still runs.
- Bit 7 is set at the VINT point of line 224 (offset 770 in H32, 788 in H40).  A read earlier
  in line 224 sees 0; a read at or after the point sees 1 until the level-6 interrupt is
  acknowledged.  Acknowledging VINT clears the latch and the level falls to 4 if a line
  interrupt is still pending and enabled, otherwise to 0.  It does not clear the line-interrupt
  pending flag.
- Bits 5 and 6 are latched by the renderer.  This port's renderer never sets them, so in a run
  they read 0; the register must still return and clear them so that a caller that sets them
  sees the documented behaviour.
- Bit 1 (DMA busy) is set when a fill is programmed and while a fill or copy is in progress.
  It is not set by a 68K-bus transfer (the CPU is frozen instead, so it cannot read the
  status).  Before the returned value is formed, a set busy latch is cleared if no transfer
  remains (length 0) and the read time is at or after the end time of the last granted
  budget.  A fill that has been programmed but whose triggering data write has not happened
  yet stays busy indefinitely.

### 3.3 Read side effects

A status read:

- clears the two-word command latch (the next control-port write is a first word);
- copies bits 5 and 6 into the returned value and then clears those two latches;
- clears the busy latch under the rule above;
- does **not** change the VBLANK latch, the VINT latch or the FIFO entries.

### 3.4 Test vectors

All vectors start with a cleared VDP, status 0, empty FIFO and register 1 = 0x54 unless stated.
`0x200` is the empty-FIFO bit and is present in every vector with an empty FIFO.

| # | situation | returned value |
|---|---|---|
| 1 | H40, active line 10, offset 0 | 0x200 |
| 2 | H40, same, offset 227 | 0x200 |
| 3 | H40, same, offset 228 | 0x204 |
| 4 | H40, same, offset 871 | 0x204 |
| 5 | H40, same, offset 872 | 0x200 |
| 6 | H32, active line 10, offset 279 | 0x200 |
| 7 | H32, same, offset 280 | 0x204 |
| 8 | H32, same, offset 859 | 0x204 |
| 9 | H32, same, offset 860 | 0x200 |
| 10 | H40, line 230 (VBLANK), offset 100 | 0x208 |
| 11 | H40, line 230, offset 500 | 0x20C |
| 12 | H40, display disabled, line 10, offset 0 | 0x208 |
| 13 | H40, display disabled, line 10, offset 228 | 0x20C |
| 14 | status latch = 0x00E8, read at line 10 offset 0 | returned 0x2E8; latch becomes 0x088 (bits 5/6 cleared, bits 3/7 kept) |
| 15 | status latch has bit 7 set by the VINT point; read twice at the same position | both reads return bit 7 = 1; the latch keeps it |
| 16 | after vector 15, acknowledge level 6 with a line interrupt pending and enabled | bit 7 clears; the interrupt level becomes 4; the line pending flag is unchanged |
| 17 | four VRAM words at offset 0 in H40, read at 0 / 820 / 1844 | bits 8/9: 0x100 / 0x000 / 0x200 |
| 18 | five VRAM words at offset 0 in H40, read at 0 / 1076 / 2100 | bits 8/9: 0x100 / 0x000 / 0x200 |
| 19 | a fill of 0x40 bytes programmed and triggered at offset 0 in H40 active display, read at 0 | 0x002 (busy set, no FIFO bits: the trigger entry completes at 820) |
| 20 | the same fill after its last budget (ends at 12540), read at 12540 | bit 1 = 0 |
| 21 | a copy of 0x40 bytes triggered at offset 0 in H40 active display, read at 0 | 0x202 (busy plus empty) |
| 22 | the same copy at its end (24320) | bit 1 = 0 |
| 23 | status latch = 0xF3FC, word read of 0xC00004 | 0x03FC (bits 10..15 are not returned; bit 1 is clear in this latch) |
| 24 | first control-port word written, then a status read, then another control word | the second control word is treated as a first word (the command latch was cleared) |

The exact end times in vectors 20 and 22 follow section 4; the probe observed the clear at the
first sample at or after those times.

## 4. DMA

`docs/hw/gpgx_behaviour.md` section 5.5 describes the same DMA model (types, rate table, budget,
freeze, register updates, fill and copy).  The numbers below are the values this port uses.

### 4.1 Types and programming

A transfer is armed by a control-port write with code bit 5 (DMA) set while register 1 bit 4
(DMA enable) is set.  Register 23 bits 7-6 select the type:

| register 23 bits 7-6 | type | unit | destination |
|---|---|---|---|
| 0 or 1 | 68K bus to CRAM/VSRAM | word | code 0x03/0x05 |
| 0 or 1 | 68K bus to VRAM | word | code 0x01 |
| 2 | fill | byte | code 0x01/0x03/0x05 |
| 3 | copy | byte | VRAM |

For the two 68K-bus forms the destination code's bit 2 (value 0x04) distinguishes CRAM/VSRAM
(type 0) from VRAM (type 1): destination code 0x03 or 0x05 selects the one-slot form, code
0x01 the two-slot form.

Programmed values:

- length = register 20 << 8 | register 19.  A programmed length of 0 means 65536.
  The unit is words for the 68K-bus forms and bytes for fill and copy.
- source = register 22 << 8 | register 21.  For the 68K-bus forms this is a word address; the
  byte address is `(register 23 << 17) | ((source << 1) & 0x1FFFF)`.  For copy it is a VRAM
  byte address.
- register 23 bits 6-4 also select the source area for the 68K-bus forms: 0..3 external
  (cartridge) area, 4/6/7 work RAM, 5 the I/O area.  The low 17 bits of the byte address wrap
  after every word; the area bits do not change during the transfer.
- A copy starts immediately (the budget is granted at the arming write).  A fill only sets
  the busy latch when it is armed and waits; the transfer starts at the next data-port write
  (section 4.6).

### 4.2 Rates

The rate is the number of units the VDP can transfer per line.  "Blank" means VBLANK or
display disabled.

| type | unit | active H32 | active H40 | blank H32 | blank H40 |
|---|---|---|---|---|---|
| 68K bus to CRAM/VSRAM | word | 16 | 18 | 161 | 198 |
| 68K bus to VRAM | word | 8 | 9 | 83 | 102 |
| fill | byte | 16 | 18 | 166 | 204 |
| copy | byte | 8 | 9 | 83 | 102 |

The 161/198 values replace 166/204 for the one-slot 68K-bus form whenever the blank rate is
selected, both in VBLANK and with the display disabled.  The halving for the two-slot forms is
the reason a VRAM word takes twice the line time of a CRAM word.

### 4.3 Budget

A DMA update is performed at three scheduled points:

- frame start (line 224) with CPU time 0, line start 0 and height `H`;
- line 261 start;
- every active line 0..223 start.

A transfer armed by a control-port write is a fourth kind of update, at the arming CPU time.

At the frame start, with the VBLANK bit set, the budget is

`(262 - H - 1) * 3420 - cpu_time`.

With `cpu_time = 0` this is 37 lines for H = 224, 21 lines for H = 240 and 69 lines for
H = 192.  At all other update points, and at a mid-line arming, the budget is

`line_start + 3420 - cpu_time`.

At the three scheduled points the CPU-time argument is the line start, so the whole line is
granted even if the CPU reaches the event late.  A mid-line arming uses the actual CPU time at
the arming instruction and the current line start, so it gets only the rest of the line.

Units to transfer in this budget:

`units = floor(budget * rate / 3420)`.

If `units` exceeds the remaining length, the transfer is clamped: `units = remaining` and the
budget becomes `floor(units * 3420 / rate)`.  If `units` is 0, nothing is transferred, but a
positive budget still takes its time (the 68K-bus forms hold the CPU to the end of the budget,
because the VDP keeps the bus for that time).  A zero or negative budget takes no time.

### 4.4 End time, CPU freeze and busy

The end time of the budget is `budget_start + budget`.  For the fill trigger,
`budget_start` is the CPU time plus the fill adjustment of section 4.6; otherwise it is the CPU
time of the update.

- For the 68K-bus forms, the CPU is frozen: the CPU counter is advanced to the end time if that
  is later than the current value.  The transfer itself happens in this call; the CPU resumes
  at the end time (or at the actual finish time when the length is shorter than the budget).
  The status busy bit is not set.
- For fill and copy, the CPU is not frozen; the update sets the status busy bit and moves the
  data in this call (the bit is also set when no units are moved).  A status read can clear it
  only when the length has reached 0 and the read time is at or after the end time of the
  budget in which the transfer finished.

### 4.5 Register contents during and after a transfer

While a transfer is in progress:

- registers 19 and 20 hold the programmed length, unchanged;
- registers 21 and 22 hold the programmed source, unchanged.

At the update in which the remaining length reaches 0:

- registers 19 and 20 become 0;
- registers 21 and 22 become `(original source + original programmed length) mod 65536`;
- for a fill this happens too, even though no source is read;
- the destination address register has advanced by `reg15` per unit transferred.

A length of 0 is programmed as 65536, and the final source value therefore adds 65536 modulo
65536, i.e. it is unchanged in that case.

### 4.6 Fill

Arming a fill (type 2) sets the busy latch and records that a fill is pending; it does not read
the length and does not transfer.  The next data-port write stores its word and advances the
destination address by register 15; the fill then starts at that new address.  The length is
read at the trigger (0 means 65536), and the first budget is granted with an adjustment:
replace the CPU time `t` by `t + 2 * floor(3420 / rate)` before the budget calculation.  For
H40 active this is +380 mclk (giving 16 bytes in the first budget); for H32 active +426 mclk
(14 bytes); for H40 blank +32 mclk (202 bytes); for H32 blank +40 mclk (164 bytes).

Fill value and addresses:

- VRAM destination: the repeated byte is the high byte of the data word that triggered the
  fill.  It is written to `length` consecutive destination addresses, starting at the address
  after the triggering word, advancing by register 15 per byte.
- CRAM destination: the repeated word is the FIFO entry at the current read position (the
  oldest pending entry), stored with the 9-bit colour mask (0x0EEE in this port's 16-bit CRAM
  representation), advancing by register 15 per byte.
- VSRAM destination: same as CRAM with the 11-bit mask 0x07FF, and addresses whose index is at
  or above 0x50 are not stored (the address still advances).
- The FIFO entries are cleared at reset, so a CRAM/VSRAM fill triggered by the first data write
  after reset repeats 0.  This is observable: a trigger word of 0x0ABC produces the normal
  data write (0x0AAC at CRAM index 0) and then zeros at indices 1..4.

### 4.7 Copy

A copy is armed by a control word with code bits 5 and 4 set, register 23 bits 7-6 = 3 and DMA
enabled.  It starts immediately with the source register as a VRAM byte address.  Each byte is
read from the source, written to the destination address, the source advances by 1 and the
destination advances by register 15.  At the end the source registers hold
`original source + original length`.  If code bit 4 is clear the copy does nothing (the
hardware would lock up; this port does not model the lockup).

### 4.8 Test vectors

"CPU end" is the CPU counter immediately after the arming call.  Address changes use register
15 = 2.  All vectors start at line offset 0 with an empty transfer.

| # | situation | expectation |
|---|---|---|
| 1 | H40 active, 68K to CRAM, 8 words, source 0x1234 | 8 words transferred, address +16, CPU 0 to 1520, registers 19/20 = 0, 21/22 = 0x123C |
| 2 | H40 active, 68K to VRAM, 8 words, source 0x1234 | 8 words, address +16, CPU 0 to 3040, source registers 0x123C |
| 3 | H32 active, 68K to VRAM, 8 words | 8 words, CPU 0 to 3420, source registers +8 |
| 4 | H40 active, 68K to CRAM, 18 words | all 18 in one line, CPU 0 to 3420, source registers +18 |
| 5 | H40 blank (VBLANK), 68K to VRAM, 0x1000 words | first budget 3774 words, address +7548 (0x1D7C), CPU 0 to 126540; the rest continues at the active rate (9 words per line) once line 261 clears VBLANK |
| 6 | H32 blank, 68K to VRAM, 0x1000 words | first budget 3071 words, address +6142 (0x17FE), CPU 0 to 126540; the rest continues at 8 words per line |
| 7 | H40 blank, 68K to CRAM, 0x1000 words | all 4096 words in the first budget, CPU 0 to 70749 |
| 8 | H32 blank, 68K to CRAM, 0x1000 words | all 4096 words, CPU 0 to 87008 |
| 9 | H40 display disabled (register 1 = 0x14, VBLANK clear), 68K to CRAM, 0x1000 words | 198 words in the first line, then 198 per line |
| 10 | H40 display disabled, 68K to VRAM | 102 words per line |
| 11 | H32 display disabled, 68K to CRAM | 161 words per line |
| 12 | H32 display disabled, 68K to VRAM | 83 words per line |
| 13 | H40 active, fill 0x1000 bytes | trigger line: 1 word from the data write plus 16 fill bytes; later lines 18 bytes; address advances 2 per byte; registers unchanged until the end |
| 14 | H32 active, fill 0x1000 bytes | trigger line: 14 fill bytes; later lines 16 bytes |
| 15 | H40 display disabled, fill 0x4000 bytes | trigger line: 202 fill bytes (203 including the data write's address step); later lines 204 bytes |
| 16 | H32 display disabled, fill | 164 then 166 bytes per line |
| 17 | H40 active, VRAM fill, length 4, register 15 = 1, command address 0x0100, trigger word 0xAB00 | VRAM[0x100] = AB (word write), VRAM[0x101..0x104] = AB (fill), address 0x105, length registers 0, source registers 0x0004 |
| 18 | CRAM fill, trigger word 0x0ABC | CRAM[0] = 0x0AAC from the word write; CRAM[1..4] = 0 because the FIFO read position holds a cleared entry |
| 19 | VSRAM fill, trigger word 0x0ABC | VSRAM[0] = 0x02BC; VSRAM[1..4] = 0 |
| 20 | copy, source 0x0100 containing A0 A1 A2 A3, destination 0x0200, length 4, register 15 = 1 | VRAM[0x200..0x203] = A0 A1 A2 A3, address 0x204, source registers 0x0104, length registers 0 |
| 21 | copy, 8 bytes, source 0x0100, length 8, register 15 = 1 | destination 8 bytes; source registers 0x0108 |
| 22 | fill 0x200 bytes, H32, display disabled, register 15 = 1 | after the trigger: 164 fill bytes, address 165 (the trigger word advances to 1), registers 19/20 still 0x0200, source 0; after three line updates: address 0x201 (1 + 0x200), registers 19/20 = 0, source registers 0x0200 |
| 23 | H40 active, fill 0x40 bytes | the transfer finishes in the update at 10260 with 12 bytes left; the busy bit clears on a read at or after 12540 |
| 24 | H40 active, copy 0x40 bytes | finishes in the update at 23940 with 1 byte left; busy clears at or after 24320 |
| 25 | H32 active, fill 0x40 bytes | finishes in the update at 13680 with 2 bytes left; busy clears at or after 14107 |

The per-line numbers in the table were measured by arming a long transfer and reading the
address/length after each update; the freeze values are the measured CPU counter after the
arming call.  The fill/copy busy end times are computed from the last budget and confirmed by
polling the busy bit.

## 5. Horizontal-interrupt counter

`docs/hw/gpgx_behaviour.md` sections 1 and 2 give the counter's place in the frame and the
interrupt-enable/acknowledge rules.  This section gives the tick lines and the vectors.

### 5.1 State and rule

The VDP keeps a down-counter and a pending flag.  One "tick" does the following:

- if the counter is 0: load it from register 10, set the HINT pending flag, and (if register 0
  bit 4 is set) request level 4;
- otherwise: subtract 1.

The pending flag is set regardless of the enable.  The level-4 request exists only while
register 0 bit 4 is set and the pending flag is set; clearing the enable drops the level, and
setting the enable while the flag is set raises it (the same rule as the VINT enable).

Acknowledging level 4 clears the pending flag.  Acknowledging level 6 (VINT) does not clear it;
if it is still pending and enabled, the level falls to 4 after the VINT acknowledgement.

### 5.2 When it ticks and reloads

- At the start of line 261 the counter is loaded from register 10 (not ticked).
- At the start of line 224 it is ticked once.
- At the start of every line 0..223 it is ticked once.
- It does not tick on lines 225..260.

Consequences:

- register 10 = 0: the counter is 0 at every tick, so the interrupt is requested on line 224
  and on all 224 active lines: 225 requests per steady-state frame.
- register 10 = 15: requests on lines 15, 31, 47, ..., 223: 14 per frame.  (Line 224 is not a
  request line because the frame-start tick decrements the just-reloaded 15.)
- register 10 = 1: requests on lines 1, 3, 5, ..., 223: 112 per frame, no line 224.
- register 10 = 2: requests on lines 2, 5, 8, ..., 221 and on line 224: 75 per frame.
- register 10 = 3: requests on lines 3, 7, 11, ..., 223: 56 per frame.

The interrupt is taken at the next instruction boundary after the tick; the pending flag and
the level are set at the line start, but the handler's first instruction runs after the 68000
interrupt entry sequence.  In a CPU loop stepping 56 mclk at a time, the measured handler entry
on an HINT line is 308..362 mclk after the line start (the entry cost plus the step phase);
the line number is exact.

### 5.3 Test vectors

All vectors use register 0 = 0x14 (HINT enabled), register 1 = 0x64 (Mode 5, display, VINT and
DMA enabled) and start from the reloaded steady state.

| # | register 10 | expected request lines in one frame |
|---|---|---|
| 1 | 15, H40 | 15, 31, 47, 63, 79, 95, 111, 127, 143, 159, 175, 191, 207, 223 (14) |
| 2 | 15, H32 | the same 14 lines |
| 3 | 0, H40 | 224, then 0, 1, 2, ..., 223 (225) |
| 4 | 0, H32 | the same 225 lines |
| 5 | 1, H40 | 1, 3, 5, ..., 223 (112) |
| 6 | 1, H32 | the same 112 lines |
| 7 | 2, H40 | 2, 5, 8, ..., 221, then 224 (75) |
| 8 | 2, H32 | the same 75 lines |
| 9 | 3, H40 | 3, 7, 11, ..., 223 (56) |
| 10 | 3, H32 | the same 56 lines |
| 11 | 15, H40, frame 1 | the first request is on line 15, the last on line 223 |
| 12 | 15, H40, frame 2 | the same 14 lines (the reload at 261 restores the pattern) |
| 13 | any, at the start of line 261 | the counter equals register 10 before the line's CPU time |
| 14 | 0, H40, at line 224 | the frame-start tick itself requests the interrupt (not only the active lines) |
| 15 | 15, H40, request on line 15 | the handler entry is on line 15, at 308..362 mclk after the line start in a 56-mclk CPU loop |
| 16 | 15, H40, acknowledge level 4 | the pending flag clears and the level drops to 0; a VINT acknowledgement does not clear it |

The line lists and counts were measured by logging handler entries over three frames
(`build/diag/spec/probe_sched`, section 8).  Frame 0 is not used because the CPU starts at
line 191 and the scheduler replays the lines before that in one step; the first frame's
requests collapse.

## 6. I/O chip (sixteen registers)

`docs/hw/gpgx_behaviour.md` sections 6 and 7 describe the register map, the pad protocol and the
Z80-side registers.  This section gives the values and decoding this port must reproduce.  The
I/O chip has no H32/H40 and no display/blanking dimension; its vectors cover the registers and
the pad instead.

### 6.1 Address decoding

The 68000 sees the I/O chip at `0xA10000..0xA1001F`, one 16-bit slot per register:

- register offset `n` (0..15) is selected by bits 4..1 of the address; `0xA10000 + 2*n` and
  `0xA10001 + 2*n` address the same register;
- a byte read of either half returns the same byte; a word read returns the byte duplicated in
  both halves;
- a byte write to the odd address reaches the register; a byte write to the even address is
  ignored; a word write uses its low byte and reaches the register at the even address;
- only the first 32 bytes of page `0xA1` reach the chip (`(address & 0xE0) == 0`); other
  addresses in that page read 0xFF and ignore writes (except the Z80 control registers below).

The other registers in the page used by the game:

- `0xA11100` Z80 bus request; `0xA11200` Z80 reset.

### 6.2 Registers, reset values and rules

| n | register | reset | read | write |
|---|---|---|---|---|
| 0 | version | 0xA0 | fixed byte | ignored |
| 1 | port A data | 0x00 (reads 0x7F with no pad) | pad rule below | stored |
| 2 | port B data | 0x00 (reads 0x7F) | pad rule below | stored |
| 3 | port C data | 0x00 (reads 0x7F) | written bits plus 1s for inputs | stored |
| 4 | port A control | 0x00 | stored byte | stored |
| 5 | port B control | 0x00 | stored byte | stored |
| 6 | port C control | 0x00 | stored byte | stored |
| 7 | port A TxData | 0xFF | stored byte | stored |
| 8 | port A RxData | 0x00 | 0x00 | ignored |
| 9 | port A SCtrl | 0x00 | stored byte with bits 2..0 = 0 | stored with mask 0xF8 |
| 10 | port B TxData | 0xFF | stored byte | stored |
| 11 | port B RxData | 0x00 | 0x00 | ignored |
| 12 | port B SCtrl | 0x00 | stored byte with bits 2..0 = 0 | stored with mask 0xF8 |
| 13 | port C TxData | 0xFB | stored byte | stored |
| 14 | port C RxData | 0x00 | 0x00 | ignored |
| 15 | port C SCtrl | 0x00 | stored byte with bits 2..0 = 0 | stored with mask 0xF8 |

The version byte 0xA0 means: bit 7 = 1 (overseas), bit 6 = 0 (NTSC), bit 5 = 1 (no CD unit),
bits 4..0 = 0 (no boot ROM).  It is read-only.

### 6.3 Pad rule for port data registers 1 and 2

The control register's bits define which pins are outputs.  The returned byte is formed from
the written data register and the pad as follows:

- `mask = 0x80 | control`;
- bits set in `mask` return the written data register's bits;
- bits clear in `mask` return the pad's bits;
- bit 7 therefore always returns the written bit 7.

TH is the data register's bit 6 when the control register's bit 6 is 1 (output); otherwise TH
reads 1.  With TH = 1 the pad drives:

`D5 C, D4 B, D3 Right, D2 Left, D1 Down, D0 Up`, all active low, D6 = 1.

With TH = 0 the pad drives:

`D5 Start, D4 A, D3 0, D2 0, D1 Down, D0 Up`, active low, D6 = 0.

The pad state is a snapshot taken once per frame at the frame start; all reads in a frame see
the same buttons.  There is no 6-button mode and no TH switching latency in this port.

Port C has no pad: its input bits read 1 (`0x7F`), and the same mask rule applies.

### 6.4 Z80 bus and reset bits

- `0xA11100` bit 0 reads 0 when the 68000 has been granted the Z80 bus, 1 otherwise.  At reset
  it reads 1.  Writing a 1 (bit 0 of the byte, or bit 8 of a word) requests the bus; writing 0
  releases it.  Access to `0xA00000..0xA0FFFF` is possible only when both this request and the
  reset release below are asserted.
- `0xA11200` writing a 1 releases the Z80 from reset; writing 0 asserts reset.  At reset the
  Z80 is held in reset.  Reads of this address are open bus (0xFF).
- When the 68000 has the bus, `0xA00000..0xA0FFFF` reads and writes access the 8 KiB Z80 RAM,
  mirrored through the 32 KiB window (address bit 13 and the low 13 bits select the byte;
  `0xA00010` and `0xA02010` are the same byte).  Each access adds 7 mclk to the CPU counter.
  The YM2612 area (`0xA04000..`) returns 0x00 for the first four bytes and 0xFF otherwise; the
  0x6000..0x7FFF bank area returns 0xFF.  When the bus is not granted, reads return 0xFF and
  writes are ignored.

### 6.5 Reset effect

Resetting the platform:

- loads the sixteen register values above;
- sets both pad snapshots to "no buttons" (0);
- sets the Z80 state to "bus not requested, Z80 in reset";
- clears the 8 KiB Z80 RAM to 0.

### 6.6 Test vectors

All vectors start immediately after a platform reset.

| # | situation | expectation |
|---|---|---|
| 1 | read the 16 registers as bytes | A0, 7F, 7F, 7F, 00, 00, 00, FF, 00, 00, FF, 00, 00, FB, 00, 00 |
| 2 | read register 0 at either byte or as a word | A0, A0A0 |
| 3 | write 0x12 to register 0, read | still A0 |
| 4 | write 0x5A to register 1, no pad, TH input | reads 7F (written bit 7 = 0) |
| 5 | write 0xA5 to register 1, no pad | reads FF (bit 7 = 1 from data, low bits 7F from pad) |
| 6 | no pad, port A control = 0x40, data bit 6 = 1, read | 7F |
| 7 | no pad, same, data bit 6 = 0, read | 33 (TH = 0, pad low nibble 0, D3/D2 forced 0, D5/D4 idle high) |
| 8 | pad = Up, control 0x40, TH = 1 | 7E; TH = 0 gives 32 |
| 9 | pad = A (0x40), control 0x40, TH = 1 | 7F; TH = 0 gives 23 |
| 10 | pad = Up+A+B+C (0x71), control 0x40, TH = 1 | 4E; TH = 0 gives 22 |
| 11 | write 0x5A then 0xA5 to register 4 (port A control) | reads 5A then A5 |
| 12 | write 0x5A then 0xA5 to register 9 (SCtrl) | reads 58 then A0 (mask F8) |
| 13 | write 0x5A to register 8 (RxData), read | 00 |
| 14 | write 0x5A to register 7 (TxData), read | 5A |
| 15 | write 0x40 to the even byte `0xA10008`, read register 4 | 00 (even byte writes are ignored) |
| 16 | write the word 0x40FF to `0xA10002`, read port A with no pad | FF (low byte reaches register 1) |
| 17 | `0xA11100` after reset | 01 (bus not granted) |
| 18 | write 1 to `0xA11100`, read | 01 (request alone is not enough) |
| 19 | then write 1 to `0xA11200`, read `0xA11100` | 00 (bit 0 clear, bus granted) |
| 20 | write 0x5A to `0xA00010`, read `0xA00010` and `0xA02010` | 5A and 5A (mirror) |
| 21 | read `0xA04000`, `0xA04004` with the bus granted | 00, FF |
| 22 | write 0 to `0xA11100`, read `0xA00010` | FF (bus released) |
| 23 | word read of `0xA1000C` (register 6) | 0000 |
| 24 | read `0xA1000D` (register 6) after reset | 00, bit 6 clear (the boot probe) |

## 7. H counter and HV read

`docs/hw/gpgx_behaviour.md` section 4 describes the cycle-to-H mapping and the latch.  The H
value is independent of the display state and of whether the line is active, so the vectors
below cover both modes and the line edges rather than display on/off.

### 7.1 Word format and V counter

A read of `0xC00008`/`0xC0000C` (or the byte halves) returns `(V << 8) | H`:

- H is bits 7..0, the value from the mapping below for the line offset at the read time;
- V is bits 15..8, the line number as seen by the VDP: lines 0..234 return 0x00..0xEA, lines
  235..261 return 0xE5..0xFF (line - 262).

The H value does not depend on the display state, the VBLANK flag or whether the line is
active; it is a function of the offset only.  At offset 0 of an H40 line H is 0xA5; at offset
3419 it is 0xA4.  For H32 those values are 0x85 and 0x84.

### 7.2 H32 mapping

`p = offset in 0..3419`.

| p | H |
|---|---|
| 0..299 | 0x85 + floor(p / 20) |
| 300..759 | 0xE9 + floor((p - 300) / 20) |
| 760..3419 | floor((p - 760) / 20) |

This is 15 + 23 + 133 = 171 counts of 20 mclk each.  The sequence is 0x85..0x93, 0xE9..0xFF,
0x00..0x84.

### 7.3 H40 mapping

`p = offset in 0..3419`.

| p | H |
|---|---|
| 0..271 | 0xA5 + floor(p / 16) |
| 272..279 | 0xB6 |
| 280..287 | 0xE4 |
| 288..651 | 0xE5..0xF7 with the run lengths below |
| 652..3419 | 0xF8 + floor((p - 652) / 16), modulo 256 |

The 19 run lengths for 0xE5..0xF7 are:

| value | run (mclk) | first offset |
|---|---|---|
| E5 | 16 | 288 |
| E6 | 17 | 304 |
| E7 | 20 | 321 |
| E8 | 20 | 341 |
| E9 | 20 | 361 |
| EA | 18 | 381 |
| EB | 20 | 399 |
| EC | 20 | 419 |
| ED | 20 | 439 |
| EE | 19 | 459 |
| EF | 19 | 478 |
| F0 | 20 | 497 |
| F1 | 20 | 517 |
| F2 | 20 | 537 |
| F3 | 18 | 557 |
| F4 | 20 | 575 |
| F5 | 20 | 595 |
| F6 | 20 | 615 |
| F7 | 17 | 635 |

The region 652..3419 has 173 counts of 16 mclk: 0xF8..0xFF then 0x00..0xA4.

### 7.4 HV latch

- At reset the latch is armed with H = 0 and V = 0.  In Mode 4 only H is frozen: H reads 0 at
  every position and V runs.
- Changing register 0 bit 1 from 0 to 1 while Mode 5 is selected latches the current H and V;
  a latched Mode 5 read returns the stored word at every position.  Changing bit 1 from 1 to 0
  releases the latch and the counters run again.
- Entering Mode 5 (register 1 bit 2 changes from 0 to 1) clears the latch; if register 0 bit 1
  is already 1, it immediately latches the current H and V.
- Writing register 0 bit 1 in Mode 4 has no effect.
- The latched word has the same format as a free-running read at the latch instant.

### 7.5 Test vectors

All vectors use register 12 = 1 for H40 or 0 for H32 and a display-enabled Mode 5 setup, except
the latch vectors which state their mode.

| # | situation | expected H or HV |
|---|---|---|
| 1 | H40 offset 0 | H = A5 |
| 2 | H40 offset 271 | H = B5 |
| 3 | H40 offset 272 | H = B6 |
| 4 | H40 offset 280 | H = E4 |
| 5 | H40 offset 288 | H = E5 |
| 6 | H40 offset 303 | H = E5 |
| 7 | H40 offset 304 | H = E6 |
| 8 | H40 offset 320 | H = E6 |
| 9 | H40 offset 321 | H = E7 |
| 10 | H40 offset 651 | H = F7 |
| 11 | H40 offset 652 | H = F8 |
| 12 | H40 offset 779 | H = FF |
| 13 | H40 offset 780 | H = 00 |
| 14 | H40 offset 3419 | H = A4 |
| 15 | H32 offset 0 | H = 85 |
| 16 | H32 offset 299 | H = 93 |
| 17 | H32 offset 300 | H = E9 |
| 18 | H32 offset 759 | H = FF |
| 19 | H32 offset 760 | H = 00 |
| 20 | H32 offset 3419 | H = 84 |
| 21 | H32 offset 1000 | H = 0xE9 + floor(700/20) = 0x10C -> low byte 0x0C |
| 22 | line 0xEA, any offset | V = EA |
| 23 | line 0xEB | V = E5 |
| 24 | line 0x101 (257) | V = FB (257 - 262 = -5) |
| 25 | line 261 | V = FF |
| 26 | reset, Mode 4, line 0x40, offset 500 | HV = 0x4000 (H frozen at 0, V free) |
| 27 | reset, Mode 4, line 0x50, offset 900 | HV = 0x5000 |
| 28 | then write register 0 bit 1 = 1 while still in Mode 4, read at the same position | still 0x5000 (the latch bit has no effect in Mode 4) |
| 29 | then enter Mode 5 (register 1 = 0x44) at line 0x50 offset 900; move to line 0x60 offset 1500 and read | HV = 0x5007 at both positions (H = 07 at offset 900, V = 50; the Mode 5 entry latched it) |
| 30 | then write register 0 bit 1 = 0 at line 0x60 offset 1500 | HV = 0x6025 (free-running H32 H at 1500 is 0x25) |

Vector 29's H value: H32 offset 900 is in 760..3419: floor((900-760)/20) = 7, so H = 07.
Vector 30: floor((1500-760)/20) = 37 = 0x25.  Correct.

## 8. How the numbers were measured

All probes are throwaway files under `build/diag/spec/` (not project files).  They were built
and run through `./dev -- ...`, one at a time.  The current implementation matches the
reference on frames 0..167, so measuring it measures the reference behaviour for these
interfaces.

### 8.1 `probe_vdp`

Links `src/platform/vdp_io.c`, `io.c`, `bus.c` and `m68k_rt.c` with a small fake for the line
position (`hw_line_mclk`, `hw_scanline`).  It drives the public VDP entry points and prints:

- `slots`: one data-port write from an empty FIFO at every line offset, then polls status bit 9
  one mclk at a time.  The first time the bit sets is the completion.  Running the scan for a CRAM destination gives the slot table directly; the VRAM scan gives
  the same values one slot later, which confirms the two-slot width.  The change points also show the strict
  "first slot greater than the offset" rule.
- `edges`: the same measurement at the offsets around each slot (351/352, 819/820,
  3363/3364, 3379/3380 and the H32 equivalents).
- `four`, `burst`, `spaced`: bursts of writes at the same or different times; the completion
  times and the status-bit transitions are printed by polling.
- `stall`: four writes, then a fifth; the CPU counter after the fifth and the first time the
  full bit clears (measured in a separate run without the fifth write, so the scan does not
  disturb the ring).
- `status`: a scan of every offset for the HBLANK bit, the display-off and VBLANK cases, the
  bit-5/6 clear, the VINT latch and the busy latch.
- `dma`, `displayoff`, `short`, `shortblank`, `busy`, `bytes`: arming each DMA type with a
  chosen length, mode and display state, reading the destination address and the length/source
  registers after the arming call and after each line update, and polling the busy bit.  The
  freeze time is the CPU counter after the arming call.
- `hv`: reads the HV counter at every line offset and prints the run lengths.
- `latch`: the reset/Mode 4/Mode 5 latch sequence.
- `io`: the register reset values, write/readback for all 16 registers, pad truth-table cases,
  Z80 bus grant and the Z80 RAM mirror.

### 8.2 `probe_sched`

Links `src/platform/sched.c`, `io.c`, `bus.c` and `m68k_rt.c` with a CPU stepper that adds
56 mclk per iteration and fake VDP render/IRQ entry points that log the handler line and
offset.  It prints:

- the status byte at the frame start and at line 261 (VBLANK latch);
- the H-interrupt counter at every DMA update point (the counter is reloaded at line 261 and
  ticked at line 224 and on the active lines);
- the line and offset of every level-4 and level-6 handler entry.

It was run for register 10 = 0, 1, 2, 3, 15 in H40 and for 15 in H32; that produces the line
lists and counts in section 5.

### 8.3 Black-box procedures (hardware or reference)

The same facts can be measured without reading any source:

- **FIFO slots and completion times.**  A test program writes one word to the data port at a
  controlled line position (the HV counter gives the position) and then polls the status FIFO-
  empty bit.  The first poll that sets it is the completion.  Doing this for every offset
  gives the piecewise-constant completion function; the step positions are the slots, and the
  one-slot difference between a VRAM and a CRAM write separates the two slots of a word.
- **FIFO full and CPU hold.**  Write four words as fast as possible and time the fifth with a
  known instruction loop; the extra time is the hold.  Alternatively read the status full bit
  while a known number of entries are pending.
- **H counter.**  A loop that reads the HV counter with a known number of cycles per iteration
  maps the counter to the line position.  On the reference emulator the same is obtained from
  a diagnostic build, or by a test ROM whose loop is calibrated with the 68000 cycle table.
- **DMA rates and budgets.**  Program a long transfer, let it run for a known number of lines
  and count the bytes/words that arrived; the CPU freeze is the time between two known
  instructions around the arming write.
- **Reset values.**  Read all 16 I/O registers immediately after reset; the version byte
  encodes the console configuration (USA/NTSC/no CD/no boot ROM).
- **H/V latch.**  Set the latch at a known HV position, move the beam, read again.
- **VINT and HINT points.**  Enable the interrupt, run a calibrated delay loop and record the
  entry position; repeat with different delays to bracket the point.  The line is exact; the
  cycle is the last delay that does not take the interrupt plus the entry cost.

## 9. What is deliberately not specified

- The renderer (sprite limits, priority, shadow/highlight, plane scrolling) is not on the
  rewrite list and is described only by the existing tests.  It sets no status bits 5/6.
- The following renderer paths are described and not implemented, not exercised by any movie:
  - a register 0 write on an active line, with display enabled (register 1 bit 6 = 1) and the
    clock within the first 860 mclk, redraws the whole row from the current register and VRAM
    state; the conditions for its other bits are not claimed here;
  - a register 2, 3 or 4 write on an active line, with display enabled and the clock within the
    first 860 mclk, redraws the whole row from the current register and VRAM state;
  - a register 5 write on an active line, with display enabled and the clock within the first
    860 mclk, leaves the current row as drawn; the next row drawn uses sprites from the new
    table;
  - a vertical-scroll write with register 11 bit 2 set on an active line, with display enabled
    and the clock within the first 860 mclk, redraws the whole row from the current register and
    VRAM state; whether the value must change and what happens to out-of-range addresses are not
    claimed here.
- The following is the platform's behaviour here, not exercised by any movie:
  - a FIFO hold that carries the clock past the end of the line in which the write was issued:
    no row is recoloured by that write;
  - a write after the nominal start of the next line but before that next row is drawn: no row
    is recoloured by that write, and the next row is drawn with the new colour;
  - a word transferred by DMA into colour memory, and a word written by a fill into colour
    memory: neither recolours a row; the data-port word that starts a fill follows the data-port
    rule in section 11;
  - a display-width change: a recolour uses the width the row was drawn with; the separate
    full-row width-change redraw is not implemented and not exercised by any movie;
  - a Mode 4 row: the colour-write rule applies only to Mode 5 CPU data-port writes, so a Mode 4
    row is not recoloured by it;
  - a register 7 write while register 1 bit 2 is 0 (Mode 4): no row is recoloured.
  - a 240-line display: the platform applies the colour-write rule to lines 0..223 whatever the
    frame height (section 1.4); the reference applies it to lines 0..239, its active range for a
    240-line display.  [READ ONLY: reference source; differs from the platform, and no movie
    exercises it.]
- PAL, interlace, Mode 4 rendering, the 6-button pad, the YM2612 and the Z80 program are not
  modelled.  The I/O section specifies only what the current port returns for those areas.
- The exact instruction costs and the interrupt entry cost are the translator's contract
  (44 CPU cycles in this runtime, a documented difference from the reference's phase-dependent
  cost).  The platform timing rules above are independent of them: they only read and advance
  the CPU counter.
- The first frame after reset is not a steady-state frame (the CPU starts at line 191).  The
  tests and vectors that describe per-frame patterns use frame 1 onwards.
- The H-interrupt first-frame collapse, the DMA busy clear on the reset frame and the
  open-bus value of areas the game does not use are outside the comparison and are not pinned
  by vectors.  The implementation must keep the values the tests check and must not regress
  the frames-0..167 comparison.

## 10. Renderer: the sprite dot limit (MEASURED)

Section 9 leaves the renderer to its tests; this one rule is pinned because a movie showed it.

- In H40 a line holds at most 320 sprite pixels (H32: 256), counted in sprite-list order over
  the sprites that cover the line (x = 0 masking sprites excluded, as before).
- The sprite that crosses the limit is **drawn up to the limit**: its leftmost
  `limit - pixels_so_far` screen pixels are drawn, the rest of it and every later sprite on the
  line are not.  A sprite that ends exactly at the limit is drawn whole.
- Measured (black box, reference emulator): `round1_long` frame 3667, line 136, H40.  The
  sprites covering the line sum to 312 pixels before sprite #45 (16 pixels wide at x = 129);
  the reference shows that sprite's first 8 pixels (x = 129..136) and not its second cell, and
  not sprite #47 after it.  Rendering the reference's own state with the earlier rule (drop
  the whole crossing sprite) gave 14 frames of `round1_long` (3667, 3679, 3703, 3878, 3919,
  5975-5980, 6041, 6043, 6187; 1-13 pixels each) that differ from the reference picture; with
  this rule all 14 are pixel-identical.
- Not measured: an h-flipped crossing sprite.  The implementation clips in screen space (the
  leftmost pixels stay), which is what the unflipped measurement shows.
- Test: `tests/platform/test_render_sprites.c` (`./dev check-platform-render`).

## 11. Renderer: recolouring a drawn row after a colour-memory write (MEASURED)

This section applies to a 224-line NTSC Mode 5 display and its active lines 0..223.  A
240-line display is covered in section 9.  The frame-relative line start used below is `F(L)`
from section 0.

1. **Which write changes a stored colour, and the display condition.**  For a CPU data-port
   write whose destination is colour memory, the written 16-bit word contributes only its colour
   bits: bits 1-3 are the three red bits, bits 5-7 the three green bits, and bits 9-11 the three
   blue bits.  Bits 0, 4, 8 and 12-15 are ignored.  Only those nine colour bits are compared on
   both sides: bits 0, 4, 8 and 12-15 of the stored entry and of the written word take no part,
   so a write that differs from the stored entry only in those bits changes no stored colour and
   recolours no row.  [SEEN: `ignored_colour_bits` versus `changed_colour_bit`.]  The stored
   colour is unchanged, and no row is recoloured, when those nine bits are already stored.  A
   changed write recolours the drawn row only when the clock is from that line's nominal start
   through 860 mclk inclusive; 861 mclk does nothing.  For this comparison, the clock is the CPU
   master-clock counter after any full-FIFO hold of section 2.5, not the clock at which the write
   is issued; the line is the one containing the clock at which the write is issued, and that
   line's row is recoloured only if it has already been drawn.  The platform remembers only the
   most recently drawn row, recolours only when that remembered row is the line containing the
   clock at which the write is issued, and clears nothing extra at the frame boundary.  The
   reference keeps one stored pixel row that every row draw overwrites and has no line-identity
   test: a qualifying write on an active line recolours that line's row from the most recently
   drawn row's pixels even when that row is a different line, and it also clears nothing at the
   frame boundary.  [READ ONLY: the reference stores no line identity and no case draws a
   different active row before a write; differs from the platform.]
   For a write on line 224 this condition and the active-line condition of item 5 are pinned only
   together; see item 5.  If the display is enabled
   at the write, any changed entry recolours; if the display is disabled at the write, only a
   write to the entry register 7 selects at that moment recolours, and a write to any other
   entry does not.  [SEEN: `ignored_colour_bits` and
   `changed_colour_bit`; `last_clock_inside` and `first_clock_outside`; `display_off_border`,
   `display_off_nonborder` and `display_off_border_after_on`.]
   The platform and the reference agree whenever rows are drawn in frame order, because the row
   drawn last is the row of the line the write is issued on; they can differ only when a row
   other than the write's line was drawn last, which the frame order does not produce.  This
   claim is argued from the frame order (section 1.4), is not exercised by any case of the
   line-redraw test, and the whole-corpus picture comparison (every frame of every movie against
   the reference) is the evidence that would show it false; if a movie ever differs from the
   reference on a row that has a qualifying colour write, this rule is the first place to look.
   [READ ONLY: argued from the frame order, no case.]

2. **Register 7 writes.**  The border index is bits 0-5 of register 7.  A write that changes
   only bits 6-7 leaves the border index unchanged and recolours no row.  A write that changes
   bits 0-5 recolours the drawn row under the same line and +860 window rule; unlike a colour
   write it has no display-enabled condition, so it also recolours a display-disabled row.  The
   control port has no FIFO hold, so the clock judged is the clock at the write itself.  [SEEN:
   `reg7_bits_high` versus `reg7_bits_low`; `reg7_at_860` versus `reg7_outside`;
   `reg7_display_off_inside` versus `reg7_display_off_outside`.]

3. **What each pixel keeps.**  Every pixel of the drawn row keeps the colour entry it was drawn
   from, or keeps "backdrop", and keeps the brightness state it was drawn with (normal, shadow
   or highlight).  A recolour only looks those sources up in the current colour memory; it does
   not look again at planes, sprites, scrolling or priority.  A pixel drawn as backdrop shows,
   after a recolour, the colour of the entry register 7 selects at that moment, with the
   backdrop brightness state it was drawn with.  Pixels blanked by register 0 bit 5 count as
   backdrop.  A row drawn while the display is disabled has every pixel as backdrop with normal
   brightness.  [SEEN: `shadow_inside` keeps shadow brightness; `left_blank_border` includes the
   left blank columns in the recolour; `display_off_row` recolours the whole display-off row as
   backdrop; `display_off_border` and `reg7_display_off_inside` exercise the display-off
   backdrop path.]

4. **The recolour is at the write, with no coalescing.**  Each qualifying write recolours the
   row immediately.  For a colour-memory write the new colour is stored before the row is
   recoloured, and the recolour looks up colour memory as it stands after the store, so the row
   shows the new colour.  [SEEN: `inside_used` and `inside_border`.]  A later write outside the
   window to the same entry leaves the row alone, even though it changes the colour used by
   later lines.  Two qualifying writes inside the window each recolour, so the row ends with the
   second write's colour.  [SEEN: `late_write` keeps the first inside-window colour after a later
   outside-window write; `two_writes` and `equal_value` show the immediate and non-coalesced
   behaviour.]

5. **Which lines.**  The rule applies to active lines 0..223 of a 224-line display.  A write on
   line 224 or in the vertical blank recolours nothing.  [SEEN: `line0_inside` and
   `line223_inside` recolour; `line224_write` leaves row 224 alone.]
   The check pins this only jointly with the same-row condition: for a write on line 224 it
   asserts that no pixel of the whole picture buffer changes, which holds when either condition
   is present, so each of the two is unpinned alone and only the absence of both is caught.

**Drawn-row state across reset and saved states (platform rule).**  At reset, no row counts as
drawn: no write recolours a row until a row has been drawn after the reset.  The remembered drawn
row and the per-pixel source and brightness it keeps are not part of a saved state, and after a
saved state is restored no row counts as drawn until the next row is drawn.

Test: `tests/platform/check_line_redraw.py`, against the reference at test time.  The
paired-control list also requires each row that must stay unchanged to differ from a sibling
case that differs only in the one condition.
